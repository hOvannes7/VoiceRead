//! Плавающая кнопка озвучки: слоистое окно без активации (WS_EX_LAYERED | WS_EX_NOACTIVATE),
//! рисование через tiny-skia + UpdateLayeredWindow.


use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use voiceread::envelope::LEVEL_BARS;
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GetWindowLongW, HWND_TOPMOST, IDC_HAND,
    LoadCursorW, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowLongW,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, ULW_ALPHA, WM_HOTKEY, WM_LBUTTONUP, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::render::{self, Frame, Metrics, Mode, Style};
use crate::settings::Side;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverlayState {
    Idle,
    Busy,
    Playing,
    Error,
}

impl OverlayState {
    fn mode(self) -> Mode {
        match self {
            OverlayState::Idle => Mode::Idle,
            OverlayState::Busy => Mode::Busy,
            OverlayState::Playing => Mode::Playing,
            OverlayState::Error => Mode::Error,
        }
    }
}

const FRAME_INTERVAL: Duration = Duration::from_millis(15);
const ERROR_SHOW: Duration = Duration::from_millis(1700);

pub struct Overlay {
    hwnd: HWND,
    pub state: OverlayState,
    visible: bool,
    native_shown: bool,
    size_logical: f32,
    scale: f32,
    style: Style,
    levels: [f32; LEVEL_BARS],
    side: Side,
    metrics: Metrics,
    anchor: (i32, i32),
    t0: Instant,
    last_tick: Instant,
    last_present: Instant,
    hover: f32,
    press: f32,
    appear: f32,
    morph: f32,
    press_until: Option<Instant>,
    hide_at: Option<Instant>,
    error_since: Option<Instant>,
    dirty: bool,
    pix: Pixmap,
    mem_dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    surf: (i32, i32),
}

unsafe extern "system" fn overlay_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONUP => {
            crate::send_ui(crate::UiEvent::OverlayClick);
            0
        }
        WM_HOTKEY => {
            crate::send_ui(crate::UiEvent::Hotkey);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn create_dib(mem_dc: HDC, w: i32, h: i32) -> Result<(HBITMAP, *mut u8), String> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..unsafe { std::mem::zeroed() }
        },
        ..unsafe { std::mem::zeroed() }
    };
    let mut bits: *mut c_void = null_mut();
    let bmp = unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if bmp.is_null() || bits.is_null() {
        return Err("CreateDIBSection: нет буфера".into());
    }
    Ok((bmp, bits as *mut u8))
}

impl Overlay {
    pub fn create(button_size: f32, scale: f32) -> Result<Overlay, String> {
        unsafe {
            let hinstance = GetModuleHandleW(null());
            let cursor = LoadCursorW(null_mut(), IDC_HAND);
            let class_name: Vec<u16> = "VoiceReadOverlay\0".encode_utf16().collect();
            let title: Vec<u16> = "VoiceRead\0".encode_utf16().collect();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(overlay_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: cursor,
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                16,
                16,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW: не удалось создать окно кнопки".into());
            }
            let size_logical = button_size.clamp(32.0, 96.0);
            let metrics = Metrics::new(size_logical, scale);
            let (sw, sh) = metrics.win_size(Mode::Idle);
            let mem_dc = CreateCompatibleDC(null_mut());
            let (bmp, bits) = create_dib(mem_dc, sw, sh)?;
            let old = SelectObject(mem_dc, bmp);
            let pix = Pixmap::new(sw as u32, sh as u32).ok_or("Pixmap::new")?;
            let now = Instant::now();
            Ok(Overlay {
                hwnd,
                state: OverlayState::Idle,
                visible: false,
                native_shown: false,
                size_logical,
                scale,
                style: Style::Classic,
                levels: [0.0; LEVEL_BARS],
                side: Side::Left,
                metrics,
                anchor: (0, 0),
                t0: now,
                last_tick: now,
                last_present: now,
                hover: 0.0,
                press: 0.0,
                appear: 0.0,
                morph: 0.0,
                press_until: None,
                hide_at: None,
                error_since: None,
                dirty: false,
                pix,
                mem_dc,
                bmp,
                old,
                bits,
                surf: (sw, sh),
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn state(&self) -> OverlayState {
        self.state
    }

    pub fn wants_frames(&self) -> bool {
        self.visible
    }

    pub fn set_style(&mut self, style: Style) {
        if self.style != style {
            self.style = style;
            self.dirty = true;
            if self.visible {
                self.present(false);
            }
        }
    }

    /// Уровни звука для волны в `Playing`; перерисуется на ближайшем `tick`.
    pub fn set_levels(&mut self, levels: [f32; LEVEL_BARS]) {
        self.levels = levels;
    }

    pub fn set_side(&mut self, side: Side) {
        self.side = side;
    }

    /// Меняет логический размер кнопки (и пересчитывает метрики под текущий DPI).
    pub fn set_button_size(&mut self, logical: f32) {
        let logical = logical.clamp(32.0, 96.0);
        if (logical - self.size_logical).abs() > 0.01 {
            self.size_logical = logical;
            self.rebuild_metrics();
            if self.visible {
                self.present(false);
            }
        }
    }

    fn rebuild_metrics(&mut self) {
        self.metrics = Metrics::new(self.size_logical, self.scale);
        self.dirty = true;
        if self.visible {
            self.clamp_anchor();
        }
    }

    fn clamp_anchor(&mut self) {
        let work = crate::win::work_area_for_point(self.anchor.0, self.anchor.1);
        let d = self.metrics.d as i32;
        self.anchor.0 = self.anchor.0.min(work.right + 1 - d).max(work.left);
        self.anchor.1 = self.anchor.1.min(work.bottom + 1 - d).max(work.top);
    }

    pub fn set_state(&mut self, st: OverlayState) {
        if self.state == st {
            return;
        }
        self.state = st;
        self.levels = [0.0; LEVEL_BARS];
        self.dirty = true;
        let now = Instant::now();
        match st {
            OverlayState::Idle => {
                self.error_since = None;
            }
            OverlayState::Busy => {
                self.hide_at = None;
                self.error_since = None;
                self.press_until = Some(now + Duration::from_millis(140));
            }
            OverlayState::Playing => {
                self.hide_at = None;
                self.error_since = None;
            }
            OverlayState::Error => {
                self.hide_at = None;
                self.error_since = Some(now);
            }
        }
        if self.visible {
            self.clamp_anchor();
        }
    }

    /// Показывает кнопку рядом с точкой (x, y): под курсором, а если снизу нет места — над ним.
    pub fn show_near(&mut self, x: i32, y: i32, offset: i32, auto_hide_sec: f64) {
        let scale = crate::win::dpi_scale_at(x, y);
        if (scale - self.scale).abs() > 0.01 {
            self.scale = scale;
            self.rebuild_metrics();
        }
        let work = crate::win::work_area_for_point(x, y);
        let d = self.metrics.d as i32;
        let gap = (offset.max(0) as f32 * self.scale).round() as i32;
        let (mut px, mut py) = match self.side {
            // Слева от курсора: правая грань кнопки на расстоянии gap от точки выделения.
            Side::Left => (x - gap - d, y - d / 2),
            // Справа: под курсором, а если снизу нет места — над ним.
            Side::Right => (x - d / 2, y + gap),
        };
        if self.side == Side::Right && py + d > work.bottom + 1 {
            py = y - gap - d;
        }
        // Не поместилась слева — показываем справа от курсора.
        if self.side == Side::Left && px < work.left {
            px = x + gap;
            if px + d > work.right + 1 {
                px = work.left;
            }
        }
        px = px.max(work.left).min(work.right + 1 - d);
        py = py.max(work.top).min(work.bottom + 1 - d);
        self.anchor = (px, py);
        if !self.visible {
            self.appear = 0.0;
            self.hover = 0.0;
            self.press = 0.0;
        }
        self.visible = true;
        self.hide_at = if auto_hide_sec > 0.0 && self.state == OverlayState::Idle {
            Some(Instant::now() + Duration::from_secs_f64(auto_hide_sec))
        } else {
            None
        };
        self.dirty = true;
        self.last_tick = Instant::now();
        self.present(true);
    }

    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.native_shown = false;
            self.hide_at = None;
            self.hover = 0.0;
            self.press = 0.0;
            self.appear = 0.0;
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn force_hide(&mut self) {
        self.hide();
        self.set_state(OverlayState::Idle);
    }

    /// Скрыть через заданное время (если состояние кнопки так и останется Idle).
    pub fn hide_in(&mut self, delay: Duration) {
        self.hide_at = Some(Instant::now() + delay);
        self.dirty = true;
    }

    pub fn flash_error(&mut self, near: (i32, i32), offset: i32) {
        self.state = OverlayState::Error;
        self.error_since = Some(Instant::now());
        self.hide_at = None;
        self.press_until = None;
        if self.visible {
            self.clamp_anchor();
            self.dirty = true;
            self.last_tick = Instant::now();
            self.present(false);
        } else {
            self.show_near(near.0, near.1, offset, 0.0);
        }
    }

    pub fn press_feedback(&mut self) {
        self.press_until = Some(Instant::now() + Duration::from_millis(130));
        self.dirty = true;
    }

    /// Левый край фигуры. Слева от курсора капсула растёт влево, справа — вправо;
    /// в обоих случаях не выходит за рабочую область.
    fn left(&self) -> i32 {
        let d = self.metrics.d as i32;
        if !matches!(self.state, OverlayState::Busy | OverlayState::Playing) {
            return self.anchor.0;
        }
        let w = self.metrics.pill_w as i32;
        let work = crate::win::work_area_for_point(self.anchor.0, self.anchor.1);
        let x = if self.side == Side::Left { self.anchor.0 + d - w } else { self.anchor.0 };
        x.min(work.right + 1 - w).max(work.left)
    }

    fn shape_rect(&self) -> (i32, i32, i32, i32) {
        let d = self.metrics.d as i32;
        let x = self.left();
        let w = match self.state {
            OverlayState::Busy | OverlayState::Playing => self.metrics.pill_w as i32,
            _ => d,
        };
        (x, self.anchor.1, x + w, self.anchor.1 + d)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        if !self.visible {
            return false;
        }
        let (l, t, r, b) = self.shape_rect();
        let m = (2.0 * self.scale) as i32;
        x >= l - m && x < r + m && y >= t - m && y < b + m
    }

    pub fn tick(&mut self, now: Instant, cursor: (i32, i32)) {
        if !self.visible {
            return;
        }
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.1);
        self.last_tick = now;
        let mut changed = std::mem::take(&mut self.dirty);

        if self.state == OverlayState::Idle {
            if let Some(t) = self.hide_at {
                if now >= t {
                    self.hide();
                    return;
                }
            }
        }
        if self.state == OverlayState::Error {
            if let Some(t0) = self.error_since {
                if now.duration_since(t0) >= ERROR_SHOW {
                    self.force_hide();
                    return;
                }
            }
        }

        let ease = |cur: &mut f32, target: f32, rate: f32| -> bool {
            let diff = target - *cur;
            if diff.abs() < 0.002 {
                if *cur != target {
                    *cur = target;
                    return true;
                }
                return false;
            }
            *cur += diff * (1.0 - (-dt * rate).exp());
            true
        };
        let hover_t = if self.contains(cursor.0, cursor.1) { 1.0 } else { 0.0 };
        changed |= ease(&mut self.hover, hover_t, 20.0);
        let press_t = match self.press_until {
            Some(t) if now < t => 1.0,
            _ => 0.0,
        };
        changed |= ease(&mut self.press, press_t, 30.0);
        changed |= ease(&mut self.appear, 1.0, 16.0);
        let pill = matches!(self.state, OverlayState::Busy | OverlayState::Playing);
        if pill {
            changed |= ease(&mut self.morph, 1.0, 14.0);
        } else {
            self.morph = 0.0;
        }
        if matches!(self.state, OverlayState::Busy | OverlayState::Playing | OverlayState::Error) {
            changed = true;
        }
        if changed && now.duration_since(self.last_present) >= FRAME_INTERVAL {
            self.present(false);
        } else if changed {
            self.dirty = true;
        }
    }

    fn ensure_surface(&mut self, w: i32, h: i32) {
        if self.surf == (w, h) {
            return;
        }
        unsafe {
            SelectObject(self.mem_dc, self.old);
            DeleteObject(self.bmp);
        }
        match create_dib(self.mem_dc, w, h) {
            Ok((bmp, bits)) => {
                self.bmp = bmp;
                self.bits = bits;
                self.old = unsafe { SelectObject(self.mem_dc, bmp) };
                self.surf = (w, h);
                if let Some(p) = Pixmap::new(w as u32, h as u32) {
                    self.pix = p;
                }
            }
            Err(e) => {
                crate::log_line(&format!("Кнопка: {e}"));
                self.bits = null_mut();
                self.surf = (0, 0);
            }
        }
    }

    fn present(&mut self, first: bool) {
        let now = Instant::now();
        self.last_present = now;
        let mode = self.state.mode();
        let (w, h) = self.metrics.win_size(self.state.mode());
        self.ensure_surface(w, h);
        if self.bits.is_null() || self.surf != (w, h) || self.pix.width() as i32 != w || self.pix.height() as i32 != h {
            return;
        }
        let t = now.duration_since(self.t0).as_secs_f32();
        let shake = match (self.state, self.error_since) {
            (OverlayState::Error, Some(t0)) => {
                let e = now.duration_since(t0).as_secs_f32();
                if e < 0.55 {
                    (e * 46.0).sin() * 3.5 * (1.0 - e / 0.55)
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let frame = Frame {
            mode,
            t,
            hover: self.hover,
            press: self.press,
            appear: self.appear,
            shake,
            style: self.style,
            levels: &self.levels,
            morph: self.morph,
            backdrop: None,
        };
        render::render(&mut self.pix, &self.metrics, &frame);

        unsafe {
            let dst = std::slice::from_raw_parts_mut(self.bits, (w * h * 4) as usize);
            for (px, out) in self
                .pix
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst.as_chunks_mut::<4>().0.iter_mut())
            {
                out[0] = px[2];
                out[1] = px[1];
                out[2] = px[0];
                out[3] = px[3];
            }
            let pad = self.metrics.pad as i32;
            let pt_dst = POINT {
                x: self.left() - pad,
                y: self.anchor.1 - pad,
            };
            let sz = SIZE { cx: w, cy: h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &pt_dst,
                &sz,
                self.mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
            if first || !self.native_shown {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
                self.native_shown = true;
            }
        }
    }

    /// Делает окно прозрачным для мыши, пока кнопка скрыта.
    pub fn set_click_through(&mut self, transparent: bool) {
        unsafe {
            let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            let new = if transparent {
                ex | WS_EX_TRANSPARENT
            } else {
                ex & !WS_EX_TRANSPARENT
            };
            if new != ex {
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, new as i32);
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.mem_dc);
            DestroyWindow(self.hwnd);
        }
    }
}
