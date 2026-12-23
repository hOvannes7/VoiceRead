//! Окно настроек в стиле VoiceType: сайдбар со страницами, карточки, списки, числовые поля,
//! чипы, слайдер и плитки стилей. Формы рисуются tiny-skia, текст — GDI; отрисовка в `draw.rs`,
//! здесь — окно Win32, мышь и клавиатура.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use tiny_skia::{Color, FilterQuality, Paint, Pattern, Pixmap, SpreadMode, Transform};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, GdiFlush, InvalidateRect, SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CLEARTYPE_QUALITY, DIB_RGB_COLORS, HDC, HFONT, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::i18n::{self, Lang, K, tr};
use crate::render::{self, Style};
use crate::settings::{Settings, Side};
use crate::{log_line, send_ui, UiEvent};

mod draw;
use draw::*;

static OPEN: AtomicBool = AtomicBool::new(false);

// ----------------------------------------------------------------------------- геометрия (логические px, как у VoiceType)
const WIN_W: f32 = 700.0;
const WIN_H: f32 = 650.0;
const SIDEBAR: f32 = 176.0;
const CX: f32 = SIDEBAR + 24.0;
const CW: f32 = WIN_W - CX - 24.0;
const CARD_Y: f32 = 92.0;
const PADX: f32 = 20.0;
const FOOT_Y: f32 = WIN_H - 56.0;
const FIELD_H: f32 = 30.0;
/// Левый край числовых полей: справа от них — единица измерения.
const NUM_X: f32 = CX + CW - PADX - 36.0 - 8.0 - 84.0;
const SLIDER_X: f32 = CX + PADX + 8.0;
const SLIDER_W: f32 = CW - 2.0 * PADX - 16.0;

const WM_MOUSELEAVE_: u32 = 0x02A3;
const WM_DPICHANGED_: u32 = 0x02E0;

const CHIPS: [(f64, K); 4] = [(2.0, K::Chip2s), (5.0, K::Chip5s), (10.0, K::Chip10s), (0.0, K::ChipNever)];
const HOTKEYS: [&str; 5] = ["ctrl+alt+s", "ctrl+shift+s", "ctrl+alt+q", "ctrl+shift+q", ""];
const PAGES: usize = 4;
const VOICE_COUNT: usize = 3;

fn nav_label(i: usize) -> &'static str {
    tr(match i {
        0 => K::NavVoice,
        1 => K::NavButton,
        2 => K::NavControls,
        _ => K::NavGeneral,
    })
}

fn nav_sub(i: usize) -> &'static str {
    tr(match i {
        0 => K::NavVoiceSub,
        1 => K::NavButtonSub,
        2 => K::NavControlsSub,
        _ => K::NavGeneralSub,
    })
}

fn voice_title(i: usize) -> &'static str {
    tr(match i {
        0 => K::VoiceFemale,
        1 => K::VoiceMale,
        _ => K::VoiceMale2,
    })
}

fn chip_label(i: usize) -> &'static str {
    tr(CHIPS[i].1)
}

type Rect4 = (f32, f32, f32, f32);

/// Числовые настройки, которые вводятся в поле.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Size,
    Offset,
    Hide,
}

impl Field {
    fn range(self) -> (i32, i32) {
        match self {
            Field::Size => (36, 80),
            Field::Offset => (0, 30),
            Field::Hide => (0, 60),
        }
    }

    fn value(self, s: &Settings) -> i32 {
        match self {
            Field::Size => s.button_size.round() as i32,
            Field::Offset => s.button_offset,
            Field::Hide => s.auto_hide_sec.round() as i32,
        }
    }

    fn set(self, s: &mut Settings, v: i32) {
        let (lo, hi) = self.range();
        let v = v.clamp(lo, hi);
        match self {
            Field::Size => s.button_size = v as f32,
            Field::Offset => s.button_offset = v,
            Field::Hide => s.auto_hide_sec = v as f64,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Id {
    Nav(usize),
    Voice,
    Speed,
    /// Живость голоса (noise_scale)
    Noise,
    /// Разброс темпа (noise_scale_w)
    NoiseW,
    Style(Style),
    Side(Side),
    Num(Field),
    Chip(usize),
    Hotkey,
    Language,
    Autostart,
    Reset,
    Done,
}

struct Region {
    id: Id,
    /// логические px
    rect: Rect4,
}

/// Незавершённый ввод в числовое поле.
struct Edit {
    field: Field,
    text: String,
    /// всё выделено: первая цифра заменит значение
    fresh: bool,
}

struct Ui {
    settings: Settings,
    page: usize,
    regions: Vec<Region>,
    hover: Option<Id>,
    pressed: Option<Id>,
    focus: Option<Id>,
    /// фокус получен с клавиатуры — только тогда рисуется кольцо
    keyboard: bool,
    edit: Option<Edit>,
    /// какой ползунок сейчас тянут
    drag: Option<Id>,
}

impl Ui {
    fn new(settings: Settings) -> Ui {
        Ui {
            settings,
            page: 0,
            regions: Vec::new(),
            hover: None,
            pressed: None,
            focus: None,
            keyboard: false,
            edit: None,
            drag: None,
        }
    }
}

/// Что должно сделать окно после обработки ввода (вне заимствования состояния).
enum Action {
    None,
    Close,
    Menu { id: Id, items: Vec<String>, current: usize, anchor: (f32, f32) },
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn with_ui<R: Default>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|u| u.borrow_mut().as_mut().map(f).unwrap_or_default())
}

fn changed(ui: &Ui) {
    send_ui(UiEvent::SettingsChanged(ui.settings.clone()));
}

/// Меняет настройки и сообщает приложению, только если что-то действительно изменилось.
fn update(ui: &mut Ui, f: impl FnOnce(&mut Settings)) {
    let mut next = ui.settings.clone();
    f(&mut next);
    if next != ui.settings {
        ui.settings = next;
        changed(ui);
    }
}

fn begin_edit(ui: &mut Ui, field: Field) {
    if ui.edit.as_ref().is_none_or(|e| e.field != field) {
        commit(ui);
        ui.edit = Some(Edit { field, text: field.value(&ui.settings).to_string(), fresh: true });
    }
}

/// Применяет введённое в поле; нетронутое или пустое поле настройку не меняет.
fn commit(ui: &mut Ui) {
    if let Some(e) = ui.edit.take() {
        if !e.fresh {
            if let Ok(v) = e.text.parse::<i32>() {
                update(ui, |s| e.field.set(s, v));
            }
        }
    }
}

fn type_char(ui: &mut Ui, ch: char) {
    let Some(e) = ui.edit.as_mut() else { return };
    if ch.is_ascii_digit() {
        if e.fresh {
            e.text.clear();
        }
        if e.text.len() < 3 {
            e.text.push(ch);
        }
        e.fresh = false;
    } else if ch == '\u{8}' {
        if e.fresh {
            e.text.clear();
        } else {
            e.text.pop();
        }
        e.fresh = false;
    }
}

/// Стрелки и колесо: шаг по числовому полю или ползунку.
fn step(ui: &mut Ui, id: Id, delta: i32) {
    match id {
        Id::Speed => update(ui, |s| {
            s.speed = (((s.speed * 20.0).round() + delta as f32) / 20.0).clamp(0.5, 2.0);
        }),
        Id::Noise => update(ui, |s| {
            s.noise_scale = (((s.noise_scale * 20.0).round() + delta as f32) / 20.0).clamp(0.0, 1.0);
        }),
        Id::NoiseW => update(ui, |s| {
            s.noise_scale_w = (((s.noise_scale_w * 20.0).round() + delta as f32) / 20.0).clamp(0.0, 1.0);
        }),
        Id::Num(field) => {
            commit(ui);
            update(ui, |s| field.set(s, field.value(s) + delta));
        }
        _ => {}
    }
}

/// Перетаскивание ползунка: шаг 0,05 по всей шкале.
fn drag_slider(ui: &mut Ui, id: Id, x: f32) {
    let t = ((x - SLIDER_X) / SLIDER_W).clamp(0.0, 1.0);
    match id {
        Id::Speed => update(ui, |s| s.speed = (((0.5 + t * 1.5) * 20.0).round() / 20.0).clamp(0.5, 2.0)),
        Id::Noise => update(ui, |s| s.noise_scale = ((t * 20.0).round() / 20.0).clamp(0.0, 1.0)),
        Id::NoiseW => update(ui, |s| s.noise_scale_w = ((t * 20.0).round() / 20.0).clamp(0.0, 1.0)),
        _ => {}
    }
}

fn hotkey_title(hotkey: &str) -> String {
    if hotkey.trim().is_empty() {
        return tr(K::HotkeyNotSet).into();
    }
    let parts: Vec<String> = hotkey
        .split('+')
        .filter_map(|p| {
            let mut c = p.trim().chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect();
    parts.join("+")
}

/// Варианты хоткея; своя комбинация из settings.txt остаётся в списке.
fn hotkey_choices(current: &str) -> Vec<String> {
    let mut list: Vec<String> = HOTKEYS.iter().map(|s| s.to_string()).collect();
    if !list.iter().any(|h| h == current) {
        list.insert(0, current.to_string());
    }
    list
}

fn activate(ui: &mut Ui, id: Id) -> Action {
    let anchor = ui.regions.iter().find(|r| r.id == id).map_or((0.0, 0.0), |r| (r.rect.0, r.rect.1 + r.rect.3 + 2.0));
    match id {
        Id::Nav(p) => ui.page = p.min(PAGES - 1),
        Id::Voice => {
            let items = (0..VOICE_COUNT).map(|i| voice_title(i).to_string()).collect();
            return Action::Menu {
                id,
                items,
                current: (ui.settings.voice as usize).min(VOICE_COUNT - 1),
                anchor,
            };
        }
        Id::Hotkey => {
            let list = hotkey_choices(&ui.settings.hotkey);
            let current = list.iter().position(|h| *h == ui.settings.hotkey).unwrap_or(0);
            let items = list.iter().map(|h| hotkey_title(h)).collect();
            return Action::Menu { id, items, current, anchor };
        }
        Id::Language => {
            let items = Lang::ALL.iter().map(|l| l.title().to_string()).collect();
            let current = Lang::ALL.iter().position(|l| *l == ui.settings.language).unwrap_or(0);
            return Action::Menu { id, items, current, anchor };
        }
        Id::Autostart => update(ui, |s| s.autostart = !s.autostart),
        Id::Style(style) => update(ui, |s| s.style = style),
        Id::Side(side) => update(ui, |s| s.side = side),
        Id::Chip(i) => update(ui, |s| s.auto_hide_sec = CHIPS[i].0),
        Id::Num(field) => begin_edit(ui, field),
        Id::Reset => {
            ui.edit = None;
            update(ui, |s| *s = Settings { hotkey: s.hotkey.clone(), language: s.language, ..Settings::default() });
        }
        Id::Done => return Action::Close,
        Id::Speed | Id::Noise | Id::NoiseW => {}
    }
    Action::None
}

fn choose(ui: &mut Ui, id: Id, index: usize) {
    match id {
        Id::Voice => update(ui, |s| s.voice = (index as u16).min(VOICE_COUNT as u16 - 1)),
        Id::Language => {
            if let Some(lang) = Lang::ALL.get(index).copied() {
                update(ui, |s| s.language = lang);
                i18n::set_language(lang);
            }
        }
        Id::Hotkey => {
            if let Some(h) = hotkey_choices(&ui.settings.hotkey).get(index) {
                let h = h.clone();
                update(ui, |s| s.hotkey = h);
            }
        }
        _ => {}
    }
}

fn key_down(ui: &mut Ui, vk: u32, shift: bool) -> Action {
    const TAB: u32 = 0x09;
    const RETURN: u32 = 0x0D;
    const ESCAPE: u32 = 0x1B;
    const SPACE: u32 = 0x20;
    match vk {
        TAB if !ui.regions.is_empty() => {
            commit(ui);
            let n = ui.regions.len();
            let at = ui.focus.and_then(|f| ui.regions.iter().position(|r| r.id == f));
            let next = match at {
                Some(i) if shift => (i + n - 1) % n,
                Some(i) => (i + 1) % n,
                None if shift => n - 1,
                None => 0,
            };
            let id = ui.regions[next].id;
            ui.focus = Some(id);
            ui.keyboard = true;
            if let Id::Num(field) = id {
                begin_edit(ui, field);
            }
        }
        RETURN if ui.edit.is_some() => commit(ui),
        ESCAPE if ui.edit.is_some() => ui.edit = None,
        ESCAPE => return Action::Close,
        RETURN | SPACE => {
            // без фокуса Enter — «Готово», как кнопка по умолчанию
            let id = ui.focus.filter(|f| ui.regions.iter().any(|r| r.id == *f));
            match id {
                Some(id) => return activate(ui, id),
                None if vk == RETURN => return Action::Close,
                None => {}
            }
        }
        // Left / Down уменьшают, Right / Up увеличивают
        0x25 | 0x28 => {
            if let Some(id) = ui.focus {
                step(ui, id, -1);
            }
        }
        0x26 | 0x27 => {
            if let Some(id) = ui.focus {
                step(ui, id, 1);
            }
        }
        _ => {}
    }
    Action::None
}

fn hit_test(ui: &Ui, x: f32, y: f32) -> Option<Id> {
    ui.regions
        .iter()
        .find(|r| x >= r.rect.0 && x < r.rect.0 + r.rect.2 && y >= r.rect.1 && y < r.rect.1 + r.rect.3)
        .map(|r| r.id)
}

// ----------------------------------------------------------------------------- окно
pub fn open(initial: Settings) {
    if OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = run_window(initial) {
            log_line(&format!("окно настроек: {e}"));
        }
        OPEN.store(false, Ordering::SeqCst);
    });
}

const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
const EX_STYLE: u32 = WS_EX_APPWINDOW;

/// Внешний размер окна для DPI.
fn outer_size(dpi: u32) -> (i32, i32) {
    let k = dpi as f32 / 96.0;
    let mut r = RECT { left: 0, top: 0, right: (WIN_W * k).round() as i32, bottom: (WIN_H * k).round() as i32 };
    unsafe {
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, EX_STYLE, dpi);
    }
    (r.right - r.left, r.bottom - r.top)
}

fn run_window(initial: Settings) -> Result<(), String> {
    i18n::set_language(initial.language);
    UI.with(|u| *u.borrow_mut() = Some(Ui::new(initial)));
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let class_name: Vec<u16> = "VoiceReadSettings\0".encode_utf16().collect();
        let title: Vec<u16> = tr(K::WindowTitle).encode_utf16().chain(Some(0)).collect();
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinstance;
        wc.hIcon = LoadIconW(hinstance, 1 as *const u16);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);

        // масштаб — по DPI монитора под курсором, как у VoiceType
        let (cx, cy) = crate::win::cursor_pos();
        let dpi = ((crate::win::dpi_scale_at(cx, cy) * 96.0).round() as u32).max(96);
        let (w, h) = outer_size(dpi);
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0);
        let x = work.left + ((work.right - work.left - w) / 2).max(0);
        let y = work.top + ((work.bottom - work.top - h) / 2).max(0);
        let hwnd = CreateWindowExW(
            EX_STYLE,
            class_name.as_ptr(),
            title.as_ptr(),
            STYLE,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinstance,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW: не удалось создать окно".into());
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn scale_of(hwnd: HWND) -> f32 {
    (unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0).min(4.0)
}

fn mouse_logical(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let x = (lparam & 0xFFFF) as i16 as f32;
    let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
    let s = scale_of(hwnd);
    (x / s, y / s)
}

fn redraw(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

/// Выполняет действие. Меню открывается без заимствования состояния: у него свой цикл сообщений.
unsafe fn perform(hwnd: HWND, action: Action) {
    match action {
        Action::None => {}
        Action::Close => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        Action::Menu { id, items, current, anchor } => {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            for (i, item) in items.iter().enumerate() {
                let text: Vec<u16> = item.encode_utf16().chain(Some(0)).collect();
                let flags = if i == current { MF_STRING | MF_CHECKED } else { MF_STRING };
                AppendMenuW(menu, flags, i + 1, text.as_ptr());
            }
            let k = scale_of(hwnd);
            let mut p = POINT { x: (anchor.0 * k).round() as i32, y: (anchor.1 * k).round() as i32 };
            ClientToScreen(hwnd, &mut p);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, hwnd, null());
            DestroyMenu(menu);
            if cmd > 0 {
                with_ui(|ui| choose(ui, id, cmd as usize - 1));
            }
        }
    }
    let title: Vec<u16> = tr(K::WindowTitle).encode_utf16().chain(Some(0)).collect();
    SetWindowTextW(hwnd, title.as_ptr());
    redraw(hwnd);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            let (w, h) = (rect.right.max(1), rect.bottom.max(1));
            let k = scale_of(hwnd);
            with_ui(|ui| {
                with_frame(ui, k, w, h, |dc, _| {
                    BitBlt(hdc, 0, 0, w, h, dc, 0, 0, SRCCOPY);
                })
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => 1,
        WM_MOUSEMOVE => {
            let (x, y) = mouse_logical(hwnd, lparam);
            let (dirty, over_field) = with_ui(|ui| {
                if let Some(id) = ui.drag {
                    drag_slider(ui, id, x);
                    return (true, false);
                }
                let hit = hit_test(ui, x, y);
                let dirty = hit != ui.hover;
                ui.hover = hit;
                (dirty, matches!(hit, Some(Id::Num(_))))
            });
            SetCursor(LoadCursorW(null_mut(), if over_field { IDC_IBEAM } else { IDC_ARROW }));
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            if dirty {
                redraw(hwnd);
            }
            0
        }
        WM_MOUSELEAVE_ => {
            with_ui(|ui| ui.hover = None);
            redraw(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = mouse_logical(hwnd, lparam);
            SetCapture(hwnd);
            with_ui(|ui| {
                let hit = hit_test(ui, x, y);
                ui.keyboard = false;
                ui.focus = hit;
                ui.hover = hit;
                ui.pressed = hit;
                match hit {
                    Some(Id::Num(field)) => begin_edit(ui, field),
                    _ => commit(ui),
                }
                if matches!(hit, Some(Id::Speed | Id::Noise | Id::NoiseW)) {
                    ui.drag = hit;
                    if let Some(id) = hit {
                        drag_slider(ui, id, x);
                    }
                }
            });
            redraw(hwnd);
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = mouse_logical(hwnd, lparam);
            ReleaseCapture();
            // как у обычной кнопки: срабатывает, если отпустили на том же элементе
            let action = UI.with(|u| {
                let mut guard = u.borrow_mut();
                let Some(ui) = guard.as_mut() else { return Action::None };
                ui.drag = None;
                match ui.pressed.take() {
                    Some(id) if hit_test(ui, x, y) == Some(id) && !matches!(id, Id::Num(_)) => activate(ui, id),
                    _ => Action::None,
                }
            });
            perform(hwnd, action);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = if ((wparam >> 16) as u16 as i16) > 0 { 1 } else { -1 };
            with_ui(|ui| {
                // колесо меняет только то, что выбрано и под курсором
                if let Some(id) = ui.hover.filter(|id| ui.focus == Some(*id)) {
                    step(ui, id, delta);
                }
            });
            redraw(hwnd);
            0
        }
        WM_KEYDOWN => {
            let shift = GetKeyState(0x10) < 0;
            let action = UI.with(|u| {
                u.borrow_mut().as_mut().map_or(Action::None, |ui| key_down(ui, wparam as u32, shift))
            });
            perform(hwnd, action);
            0
        }
        WM_CHAR => {
            with_ui(|ui| {
                if let Some(ch) = char::from_u32(wparam as u32) {
                    type_char(ui, ch);
                }
            });
            redraw(hwnd);
            0
        }
        WM_KILLFOCUS => {
            with_ui(commit);
            redraw(hwnd);
            0
        }
        WM_DPICHANGED_ => {
            let suggested = &*(lparam as *const RECT);
            let (w, h) = outer_size((wparam & 0xFFFF) as u32);
            SetWindowPos(hwnd, null_mut(), suggested.left, suggested.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            redraw(hwnd);
            0
        }
        WM_CLOSE => {
            with_ui(commit);
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PNG всех страниц окна при 125% — с текстом, тем же кодом, что и на экране.
    #[test]
    fn preview_dump() {
        let k = 1.25f32;
        let (w, h) = ((WIN_W * k) as i32, (WIN_H * k) as i32);
        let save = |ui: &mut Ui, name: &str| {
            with_frame(ui, k, w, h, |_, bgra| {
                let mut pix = Pixmap::new(w as u32, h as u32).unwrap();
                for (src, out) in bgra.chunks_exact(4).zip(pix.data_mut().chunks_exact_mut(4)) {
                    out.copy_from_slice(&[src[2], src[1], src[0], 255]);
                }
                let path = std::env::temp_dir().join(format!("VoiceRead-settings-{name}.png"));
                pix.save_png(&path).expect("save png");
                eprintln!("PNG: {}", path.display());
            });
        };
        let en = std::env::var("VOICEREAD_TEST_LANG").as_deref() == Ok("en");
        i18n::set_language(if en { Lang::En } else { Lang::Ru });
        let suffix = if en { "-en" } else { "" };
        let mut ui = Ui::new(Settings::default());
        for page in 0..PAGES {
            ui.page = page;
            save(&mut ui, &format!("page{page}{suffix}"));
        }
        // состояния: фокус с клавиатуры, ввод в поле, наведение, другой стиль
        ui.page = 1;
        ui.settings.style = Style::Green;
        ui.settings.side = Side::Right;
        ui.hover = Some(Id::Style(Style::Glass));
        begin_edit(&mut ui, Field::Size);
        save(&mut ui, "states");
    }

    /// Иконка программы (синий круг с динамиком) в формате ICO: 16..256 px, кадры — PNG.
    #[test]
    fn icon_dump() {
        let sizes: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
        let mut pngs: Vec<(u32, Vec<u8>)> = Vec::new();
        for sz in sizes {
            let mut pix = Pixmap::new(sz, sz).unwrap();
            let d = sz as f32 * 0.92;
            render::draw_app_badge(&mut pix, sz as f32 / 2.0, sz as f32 / 2.0, d);
            let path = std::env::temp_dir().join(format!("VoiceRead-icon-{sz}.png"));
            pix.save_png(&path).unwrap();
            pngs.push((sz, std::fs::read(&path).unwrap()));
        }
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(pngs.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * pngs.len();
        for (sz, data) in &pngs {
            let dim = if *sz >= 256 { 0 } else { *sz as u8 };
            out.push(dim);
            out.push(dim);
            out.push(0);
            out.push(0);
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&32u16.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += data.len();
        }
        for (_, data) in &pngs {
            out.extend_from_slice(data);
        }
        let path = std::env::temp_dir().join("VoiceRead-new.ico");
        std::fs::write(&path, &out).unwrap();
        eprintln!("ICO: {}", path.display());
    }

    #[test]
    fn number_field_input() {
        let mut ui = Ui::new(Settings::default());
        // нетронутое поле ничего не меняет (автоскрытие 4 с остаётся)
        begin_edit(&mut ui, Field::Hide);
        commit(&mut ui);
        assert_eq!(ui.settings.auto_hide_sec, 4.0);
        // ввод заменяет значение и ограничивается диапазоном
        begin_edit(&mut ui, Field::Size);
        "999".chars().for_each(|c| type_char(&mut ui, c));
        commit(&mut ui);
        assert_eq!(ui.settings.button_size, 80.0);
        // пустое поле значение не трогает
        begin_edit(&mut ui, Field::Offset);
        type_char(&mut ui, '\u{8}');
        commit(&mut ui);
        assert_eq!(ui.settings.button_offset, 10);
        step(&mut ui, Id::Num(Field::Offset), 100);
        assert_eq!(ui.settings.button_offset, 30);
    }

    #[test]
    fn keyboard_and_reset() {
        let mut ui = Ui::new(Settings { hotkey: "ctrl+alt+f9".into(), speed: 1.5, ..Settings::default() });
        let mut pix = Pixmap::new(875, 813).unwrap();
        draw_ui(&mut pix, &mut ui, 1.25);
        // своя комбинация из файла остаётся в списке
        assert_eq!(hotkey_choices(&ui.settings.hotkey).len(), HOTKEYS.len() + 1);
        key_down(&mut ui, 0x09, true); // Shift+Tab — на «Готово»
        assert_eq!(ui.focus, Some(Id::Done));
        assert!(matches!(key_down(&mut ui, 0x0D, false), Action::Close));
        activate(&mut ui, Id::Reset);
        assert_eq!(ui.settings.speed, 1.0);
        assert_eq!(ui.settings.hotkey, "ctrl+alt+f9");
    }

    /// Строка переключателя кликабельна и подсвечивается целиком, как в VoiceType.
    #[test]
    fn switch_row_covers_whole_row() {
        let mut ui = Ui::new(Settings::default());
        ui.page = PAGES - 1;
        let mut pix = Pixmap::new(875, 813).unwrap();
        draw_ui(&mut pix, &mut ui, 1.25);
        let row = ui.regions.iter().find(|r| r.id == Id::Autostart).expect("region").rect;
        assert_eq!(row, (CX + 1.0, CARD_Y + 74.0 + 8.0, CW - 2.0, 52.0));
        // попадание по тексту слева, а не только по тумблеру
        assert_eq!(hit_test(&ui, CX + PADX + 5.0, row.1 + 10.0), Some(Id::Autostart));
        // наведение на строку даёт подсветку (пиксель внутри строки меняет цвет)
        let bg = pix.clone();
        ui.hover = Some(Id::Autostart);
        draw_ui(&mut pix, &mut ui, 1.25);
        let px = |p: &Pixmap, x: u32, y: u32| {
            let i = ((y * p.width() + x) * 4) as usize;
            [p.data()[i], p.data()[i + 1], p.data()[i + 2]]
        };
        let (x, y) = (((CX + 1.0 + 4.0) * 1.25) as u32, ((row.1 + 4.0) * 1.25) as u32);
        assert_ne!(px(&bg, x, y), px(&pix, x, y));
    }

    #[test]
    fn general_page_and_localization() {
        let mut ui = Ui::new(Settings::default());
        ui.page = PAGES - 1;
        let mut pix = Pixmap::new(875, 813).unwrap();
        draw_ui(&mut pix, &mut ui, 1.25);
        activate(&mut ui, Id::Autostart);
        assert!(ui.settings.autostart);
        activate(&mut ui, Id::Autostart);
        assert!(!ui.settings.autostart);
        assert_eq!(Lang::from_config("en"), Lang::En);
        assert_eq!(Lang::Ru.config_name(), "ru");
        assert_eq!(crate::i18n::tr_for(Lang::En, K::NavGeneral), "General");
        assert_eq!(crate::i18n::tr_for(Lang::Ru, K::NavGeneral), "Общее");
    }

    #[test]
    fn noise_sliders() {
        let mut ui = Ui::new(Settings::default());
        assert!((ui.settings.noise_scale - 0.2).abs() < 1e-6);
        assert_eq!(ui.settings.noise_scale_w, 0.0);
        drag_slider(&mut ui, Id::Noise, SLIDER_X + SLIDER_W * 0.5);
        assert!((ui.settings.noise_scale - 0.5).abs() < 1e-6);
        drag_slider(&mut ui, Id::Noise, SLIDER_X - 50.0);
        assert_eq!(ui.settings.noise_scale, 0.0);
        step(&mut ui, Id::NoiseW, 2);
        assert!((ui.settings.noise_scale_w - 0.10).abs() < 1e-6);
        step(&mut ui, Id::Noise, 100);
        assert_eq!(ui.settings.noise_scale, 1.0);
        step(&mut ui, Id::NoiseW, -100);
        assert_eq!(ui.settings.noise_scale_w, 0.0);
    }

    /// Кнопка в `Playing` на демо-уровнях: строки — стили, колонки — размеры 36, 52, 80 px
    /// (при 100% DPI) и 52 px в тишине.
    #[test]
    fn playing_dump() {
        use crate::render::{Frame, Metrics, Mode};
        const DEMO: [f32; 14] = [0.1, 0.3, 0.7, 0.9, 0.5, 0.2, 0.0, 0.4, 0.8, 1.0, 0.6, 0.85, 0.45, 0.7];
        let mut sheet = Pixmap::new(880, 330).unwrap();
        sheet.fill(Color::from_rgba8(C_BG[0] as u8, C_BG[1] as u8, C_BG[2] as u8, 255));
        for (row, style) in Style::ALL.into_iter().enumerate() {
            for (col, (size, levels)) in [(36.0, DEMO), (52.0, DEMO), (80.0, DEMO), (52.0, [0.0; 14])].into_iter().enumerate() {
                let m = Metrics::new(size, 1.0);
                let (w, h) = m.win_size(Mode::Playing);
                let mut pix = Pixmap::new(w as u32, h as u32).unwrap();
                let frame = Frame { mode: Mode::Playing, t: 0.4, hover: 0.0, press: 0.0, appear: 1.0, shake: 0.0, style, levels: &levels, morph: 1.0, backdrop: None };
                render::render(&mut pix, &m, &frame);
                let (x, y) = ([0, 160, 370, 670][col] + 5, row as i32 * 110 + (110 - h) / 2);
                sheet.draw_pixmap(x, y, pix.as_ref(), &Default::default(), Transform::identity(), None);
            }
        }
        sheet.save_png(std::env::temp_dir().join("VoiceRead-playing.png")).unwrap();
    }
}
