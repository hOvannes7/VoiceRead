//! Вспомогательный Win32: DPI, мониторы, глобальный хоткей, хук мыши, Ctrl+C / Ctrl+V, буфер обмена, single instance.


use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM, ERROR_ALREADY_EXISTS,
};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows_sys::Win32::System::Threading::CreateEventW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_OK, MB_ICONINFORMATION, MB_SETFOREGROUND,
    CallNextHookEx, DispatchMessageW, GetAncestor, GetClassNameW, GetCursorPos, GetMessageW,
    SetWindowsHookExW, TranslateMessage, WindowFromPoint, GA_ROOT, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_LBUTTONDOWN,
    WM_LBUTTONUP,
};

pub fn set_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn root_window_at(x: i32, y: i32) -> isize {
    unsafe {
        let hwnd = WindowFromPoint(POINT { x, y });
        if hwnd.is_null() {
            return 0;
        }
        GetAncestor(hwnd, GA_ROOT) as isize
    }
}

pub fn cursor_pos() -> (i32, i32) {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        (p.x, p.y)
    }
}

pub fn class_name(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

pub fn work_area_for_point(x: i32, y: i32) -> RECT {
    unsafe {
        let hm = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hm, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

pub fn dpi_scale_at(x: i32, y: i32) -> f32 {
    unsafe {
        let hm = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx > 0 {
            dx as f32 / 96.0
        } else {
            1.0
        }
    }
}

// ---------------- clipboard helpers ----------------

/// Что лежало в буфере обмена до чтения выделения (текст или картинка; остальные форматы вернуть нельзя).
#[derive(Clone)]
enum SavedClipboard {
    Text(String),
    Image(arboard::ImageData<'static>),
    Nothing,
}

/// Номер «поколения» буфера обмена: Windows увеличивает его при каждой записи в буфер.
pub fn clipboard_seq() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

fn get_clipboard_text_res() -> Result<String, arboard::Error> {
    let mut cb = arboard::Clipboard::new()?;
    cb.get_text()
}

fn save_clipboard() -> SavedClipboard {
    for attempt in 0..4 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(40));
        }
        let Ok(mut cb) = arboard::Clipboard::new() else {
            continue;
        };
        match cb.get_text() {
            Ok(t) => return SavedClipboard::Text(t),
            Err(arboard::Error::ClipboardOccupied) => continue,
            Err(_) => {}
        }
        match cb.get_image() {
            Ok(img) => return SavedClipboard::Image(img.to_owned_img()),
            Err(arboard::Error::ClipboardOccupied) => continue,
            Err(_) => {}
        }
        return SavedClipboard::Nothing;
    }
    SavedClipboard::Nothing
}

/// Возвращает старое содержимое буфера. Менеджеры буфера (Ditto, буфер Office, браузеры)
/// могут держать его открытым дольше, чем внутренние 25 мс arboard, поэтому несколько попыток.
fn restore_clipboard(saved: SavedClipboard) -> bool {
    for attempt in 0..8 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
        let Ok(mut cb) = arboard::Clipboard::new() else {
            continue;
        };
        let ok = match &saved {
            SavedClipboard::Text(t) => cb.set_text(t.clone()).is_ok(),
            SavedClipboard::Image(img) => cb.set_image(img.clone()).is_ok(),
            SavedClipboard::Nothing => return true,
        };
        if ok {
            return true;
        }
    }
    false
}

/// В буфере всё ещё наш текст? Сначала смотрим на номер поколения (быстро, без открытия буфера):
/// если он не менялся — точно наш. Если изменился или недоступен — сверяем текст: менеджер
/// буфера мог переписать его, не изменив содержимое. `None` — буфер занят, можно повторить.
fn clipboard_still_ours(our_seq: u32, text: &str) -> Option<bool> {
    let cur = clipboard_seq();
    if cur != 0 && cur == our_seq {
        return Some(true);
    }
    match get_clipboard_text_res() {
        Ok(t) => Some(t == text),
        Err(arboard::Error::ClipboardOccupied) => None,
        Err(_) => Some(false),
    }
}

/// Копирует выделение активного окна через Ctrl+C, читает его и возвращает буфер обмена как было.
/// Старое содержимое возвращается, только если в буфере всё ещё наш текст: если пользователь
/// успел скопировать что-то своё или менеджер буфера подменил содержимое — не затираем.
/// Возвращает `None`, если после Ctrl+C в буфере не появилось нового текста.
pub fn copy_selection_restore() -> Option<String> {
    let saved = save_clipboard();
    let before = clipboard_seq();
    send_ctrl_c();
    let after = clipboard_seq();
    if after == before {
        return None;
    }
    let mut text = String::new();
    for attempt in 0..4 {
        match get_clipboard_text_res() {
            Ok(t) => {
                text = t;
                break;
            }
            Err(arboard::Error::ClipboardOccupied) => {
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
            Err(_) => break,
        }
    }
    for attempt in 0..4 {
        match clipboard_still_ours(after, &text) {
            Some(true) => {
                restore_clipboard(saved);
                break;
            }
            Some(false) => break,
            None => {
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(80));
                }
            }
        }
    }
    if text.is_empty() { None } else { Some(text) }
}

// ---------------- synthetic keys ----------------

fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

fn wait_modifiers_released(max: Duration) {
    let t0 = Instant::now();
    while t0.elapsed() < max {
        let any = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(key_down);
        if !any {
            return;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
}

fn send_key(vk: VIRTUAL_KEY, ctrl: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_VSC};
    unsafe {
        let press = |k: VIRTUAL_KEY, up: bool| {
            let scan = MapVirtualKeyW(k as u32, MAPVK_VK_TO_VSC) as u16;
            let flags = if up { KEYEVENTF_KEYUP } else { 0 };
            let inp = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: k,
                        wScan: scan,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let _ = SendInput(1, &inp, std::mem::size_of::<INPUT>() as i32);
        };
        if ctrl {
            press(VK_CONTROL, false);
            std::thread::sleep(Duration::from_millis(15));
        }
        press(vk, false);
        std::thread::sleep(Duration::from_millis(15));
        press(vk, true);
        std::thread::sleep(Duration::from_millis(10));
        if ctrl {
            press(VK_CONTROL, true);
        }
    }
}

/// Отправляет Ctrl+C в активное окно: копирует выделение в буфер.
pub fn send_ctrl_c() {
    let before = clipboard_seq();
    wait_modifiers_released(Duration::from_millis(700));
    std::thread::sleep(Duration::from_millis(25));
    send_key(b'C' as u16, true);
    // ждём, пока приложение положит что-то новое в буфер
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(450) {
        if clipboard_seq() != before {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    std::thread::sleep(Duration::from_millis(20));
}

// ---------------- global hotkey (RegisterHotKey) ----------------

pub fn register_hotkey(hwnd: HWND, hotkey: &str, id: i32) -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey,
    };
    let (mods, vk) = parse_hotkey(hotkey)?;
    unsafe {
        if RegisterHotKey(hwnd, id, mods, vk) == 0 {
            return Err(format!("«{hotkey}» уже занята другой программой или Windows"));
        }
    }
    Ok(())
}

pub fn unregister_hotkey(hwnd: HWND, id: i32) {
    unsafe {
        let _ = windows_sys::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey(hwnd, id);
    }
}

pub fn parse_hotkey(s: &str) -> Result<(u32, u32), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN};
    let mut mods = MOD_NOREPEAT;
    let mut vk: Option<u32> = None;
    for part in s.to_lowercase().split('+') {
        let p = part.trim();
        match p {
            "ctrl" | "control" | "ctl" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "alt" | "option" => mods |= MOD_ALT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            "" => {}
            other => {
                if vk.is_some() {
                    return Err(format!("не понимаю сочетание «{s}»"));
                }
                vk = Some(key_to_vk(other).ok_or_else(|| format!("не понимаю клавишу «{other}»"))?);
            }
        }
    }
    let vk = vk.ok_or_else(|| format!("в сочетании «{s}» нет клавиши"))?;
    Ok((mods, vk))
}

pub fn key_to_vk(name: &str) -> Option<u32> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(VK_F1 as u32 + n - 1);
        }
    }
    let v = match name {
        "space" | "пробел" => VK_SPACE as u32,
        "esc" | "escape" => VK_ESCAPE as u32,
        "tab" => VK_TAB as u32,
        "enter" | "return" => VK_RETURN as u32,
        "backspace" => VK_BACK as u32,
        "insert" | "ins" => VK_INSERT as u32,
        "delete" | "del" => VK_DELETE as u32,
        "home" => VK_HOME as u32,
        "end" => VK_END as u32,
        "pgup" | "pageup" => VK_PRIOR as u32,
        "pgdn" | "pagedown" => VK_NEXT as u32,
        "up" => VK_UP as u32,
        "down" => VK_DOWN as u32,
        "left" => VK_LEFT as u32,
        "right" => VK_RIGHT as u32,
        "`" | "~" | "ё" => VK_OEM_3 as u32,
        _ => {
            if name.chars().count() == 1 {
                let c = name.chars().next().unwrap().to_ascii_uppercase();
                if c.is_ascii_alphanumeric() {
                    c as u32
                } else {
                    return None;
                }
            } else {
                return None;
            }
        }
    };
    Some(v)
}

// ---------------- single instance ----------------

pub fn acquire_single_instance() -> Option<HANDLE> {
    let name: Vec<u16> = "Local\\VoiceReadSingleInstanceEvent\0".encode_utf16().collect();
    unsafe {
        let h = CreateEventW(std::ptr::null(), 1, 0, name.as_ptr());
        if h.is_null() {
            return Some(std::ptr::null_mut());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            None
        } else {
            Some(h)
        }
    }
}

// ---------------- low level mouse hook ----------------

struct HookState {
    down: Option<(i32, i32)>,
    last_up: Option<(Instant, i32, i32)>,
}

static HOOK_STATE: std::sync::Mutex<HookState> = std::sync::Mutex::new(HookState {
    down: None,
    last_up: None,
});

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam as u32;

        if msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP {
            let info = &*(lparam as *const MSLLHOOKSTRUCT);
            let (x, y) = (info.pt.x, info.pt.y);
            let mut trigger = false;
            if let Ok(mut st) = HOOK_STATE.lock() {
                if msg == WM_LBUTTONDOWN {
                    st.down = Some((x, y));
                } else {
                    let now = Instant::now();
                    let mut dragged = false;
                    if let Some((dx, dy)) = st.down.take() {
                        dragged = (x - dx).abs() > 5 || (y - dy).abs() > 5;
                    }
                    let mut multi = false;
                    if let Some((t, lx, ly)) = st.last_up {
                        multi = now.duration_since(t) <= Duration::from_millis(550)
                            && (x - lx).abs() <= 5
                            && (y - ly).abs() <= 5;
                    }
                    st.last_up = Some((now, x, y));
                    trigger = dragged || multi;
                }
            }
            if trigger {
                crate::send_ui(crate::UiEvent::Click { x, y });
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Хук мыши в отдельном потоке: шлёт в UI координаты каждого отпускания ЛКМ.
pub fn spawn_mouse_hook() {
    std::thread::spawn(|| unsafe {
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), std::ptr::null_mut(), 0);
        if hook.is_null() {
            crate::log_line("Не удалось поставить хук мыши");
            return;
        }
        let _hook = hook;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) != 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

/// Простое окно с сообщением (без консоли).
pub fn message_box(title: &str, text: &str) {
    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let b: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), b.as_ptr(), t.as_ptr(), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
    }
}
// ---------------- автозапуск с Windows ----------------

/// Включает или выключает автозапуск: ключ `VoiceRead` в HKCU\...\CurrentVersion\Run.
pub fn set_autostart(enable: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
        .map_err(|e| format!("registry: {e}"))?;
    if enable {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let val = format!("\"{}\"", exe.display());
        key.set_value("VoiceRead", &val).map_err(|e| format!("registry set: {e}"))?;
    } else {
        let _ = key.delete_value("VoiceRead");
    }
    Ok(())
}

/// Есть ли запись автозапуска VoiceRead в реестре.
pub fn autostart_enabled() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", KEY_READ)
        .and_then(|k| k.get_value::<String, _>("VoiceRead"))
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}