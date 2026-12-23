//! GUI-режим: иконка в трее, плавающая кнопка при выделении, фоновый синтез и воспроизведение.


use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, PostMessageW, TranslateMessage, MSG, PM_REMOVE,
    QS_ALLINPUT,
};

use voiceread::envelope::{StreamEnvelope, LEVEL_BARS};

use crate::i18n::{self, K};
use crate::overlay::{Overlay, OverlayState};
use crate::settings::{Settings, Side};
use crate::tray::Tray;
use crate::{log_line, win};

pub enum UiEvent {
    Click { x: i32, y: i32 },
    SelectionChecked { token: u64, x: i32, y: i32, text: String },
    OverlayClick,
    Hotkey,
    TraySpeak,
    TraySettings,
    TrayVoice(usize),
    TraySide(Side),
    SettingsChanged(Settings),
    HotkeySelection { job: u32, text: String },
    StreamStarted { job: u32, playback: Arc<Playback> },
    SynthesisFailed { job: u32, error: String },
    EngineReady(Result<(), String>),
    Quit,
}
static UI_TX: OnceLock<Sender<UiEvent>> = OnceLock::new();
static WAKE_HWND: AtomicIsize = AtomicIsize::new(0);
const WM_WAKE: u32 = 0x8000 + 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppState {
    Idle,
    Busy,
    Playing,
}

static STATE: AtomicU16 = AtomicU16::new(0);
/// Номер текущей задачи: результаты старых задач отбрасываются.
static JOB: AtomicU32 = AtomicU32::new(0);
static SUPPRESS_CLICK: AtomicBool = AtomicBool::new(false);
static VOICE: AtomicU16 = AtomicU16::new(0);

pub fn current_state() -> AppState {
    match STATE.load(Ordering::SeqCst) {
        1 => AppState::Busy,
        2 => AppState::Playing,
        _ => AppState::Idle,
    }
}

fn set_state(st: AppState) {
    STATE.store(
        match st {
            AppState::Idle => 0,
            AppState::Busy => 1,
            AppState::Playing => 2,
        },
        Ordering::SeqCst,
    );
}

pub fn set_voice(v: u16) {
    VOICE.store(v.min(2), Ordering::SeqCst);
}

pub fn send_ui(ev: UiEvent) {
    if let Some(tx) = UI_TX.get() {
        let _ = tx.send(ev);
        let h = WAKE_HWND.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(h as HWND, WM_WAKE, 0 as WPARAM, 0 as LPARAM);
            }
        }
    }
}

/// Буфер вывода звука (~50 мс): позиция плеера опережает то, что слышно.
const OUTPUT_LATENCY: Duration = Duration::from_millis(60);

/// Идущее воспроизведение: огибающая пополняется по мере синтеза, главный цикл строит по ней волну.
pub struct Playback {
    envelope: Mutex<StreamEnvelope>,
    /// Позиция плеера в микросекундах; пишет главный цикл.
    position_us: AtomicU64,
}

impl Playback {
    fn new(sample_rate: u32) -> Playback {
        Playback { envelope: Mutex::new(StreamEnvelope::new(sample_rate)), position_us: AtomicU64::new(0) }
    }

    fn push_pcm(&self, pcm: &[f32]) {
        self.envelope.lock().unwrap_or_else(|p| p.into_inner()).push_pcm(pcm);
    }

    fn finish(&self) {
        self.envelope.lock().unwrap_or_else(|p| p.into_inner()).finish();
    }

    fn levels(&self) -> [f32; LEVEL_BARS] {
        let position = Duration::from_micros(self.position_us.load(Ordering::Relaxed));
        match position.checked_sub(OUTPUT_LATENCY) {
            Some(heard) => self.envelope.lock().unwrap_or_else(|p| p.into_inner()).recent(heard.as_secs_f32()),
            None => [0.0; LEVEL_BARS],
        }
    }
}

fn tts_slot() -> &'static Mutex<Option<voiceread::Tts>> {
    static SLOT: OnceLock<Mutex<Option<voiceread::Tts>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn audio_slot() -> &'static Mutex<Option<voiceread::playback::AudioOut>> {
    static SLOT: OnceLock<Mutex<Option<voiceread::playback::AudioOut>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Загружает модель и аудиовыход, если их ещё нет. Синтез и аудио на разных замках,
/// чтобы остановка и волна не ждали окончания синтеза.
fn ensure_engine(root: &std::path::Path, threads: usize) -> Result<(), String> {
    {
        let mut guard = tts_slot().lock().unwrap_or_else(|p| p.into_inner());
        if guard.is_none() {
            let dll = crate::find_dylib(root).map_err(|e| format!("{e:#}"))?;
            let models_part = root.join("models").join("tts").join("model");
            let tts = voiceread::Tts::load(&models_part, threads, &dll).map_err(|e| format!("{e:#}"))?;
            *guard = Some(tts);
        }
    }
    let mut guard = audio_slot().lock().unwrap_or_else(|p| p.into_inner());
    if guard.is_none() {
        *guard = Some(voiceread::playback::AudioOut::new().map_err(|e| format!("{e:#}"))?);
    }
    Ok(())
}

fn stop_audio() {
    let guard = audio_slot().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(audio) = guard.as_ref() {
        audio.stop();
    }
}

pub fn save_voice_setting(v: u16) {
    let _ = std::fs::create_dir_all(crate::data_dir());
    let _ = std::fs::write(crate::data_dir().join("voice.txt"), format!("{}\n", v.min(2)));
}

pub struct App {
    pub cfg: Settings,
    pub root: PathBuf,
    pub threads: usize,
    pub overlay: Overlay,
    pub tray: Option<Tray>,
    pub last_copy: String,
    pub last_copy_at: Option<Instant>,
    pub token: u64,
    pub quit: bool,
    pub hotkey_id: i32,
    pub playback: Option<Arc<Playback>>,
}

impl App {
    /// Применяет настройки на лету и сохраняет их.
    fn apply_settings(&mut self, s: Settings) {
        let hotkey_changed = s.hotkey != self.cfg.hotkey;
        let lang_changed = s.language != self.cfg.language;
        let autostart_changed = s.autostart != self.cfg.autostart;
        if lang_changed {
            i18n::set_language(s.language);
        }
        if autostart_changed {
            match win::set_autostart(s.autostart) {
                Ok(()) => log_line(if s.autostart { "автозапуск включён" } else { "автозапуск выключен" }),
                Err(e) => log_line(&format!("автозапуск: {e}")),
            }
        }
        if s.voice != self.cfg.voice {
            set_voice(s.voice);
            if let Some(t) = &self.tray {
                t.set_voice(s.voice as usize);
            }
        }
        if s.side != self.cfg.side {
            if let Some(t) = &self.tray {
                t.set_side(s.side);
            }
        }
        self.cfg = s.clone();
        self.overlay.set_style(s.style);
        self.overlay.set_side(s.side);
        self.overlay.set_button_size(s.button_size);
        if lang_changed || hotkey_changed {
            if let Some(t) = &self.tray {
                t.update_texts(&s.hotkey);
            }
        }
        if hotkey_changed
            && !self.cfg.hotkey.trim().is_empty() {
                match win::register_hotkey(self.overlay.hwnd(), &self.cfg.hotkey, self.hotkey_id) {
                    Ok(()) => log_line(&format!("хоткей {} зарегистрирован", self.cfg.hotkey)),
                    Err(e) => {
                        log_line(&format!("хоткей {}: {e}", self.cfg.hotkey));
                        if let Some(t) = &self.tray {
                            t.set_tooltip(&format!("VoiceRead — {}: {e}", i18n::tr(K::HotkeyBusy)));
                        }
                    }
                }
            }
        s.save();
        log_line(&format!(
            "настройки: голос={} скорость={:.2} живость={:.2} разброс_темпа={:.2} стиль={} сторона={} размер={:.0} отступ={} автоскрытие={:.0} хоткей={} язык={} автозапуск={}",
            s.voice,
            s.speed,
            s.noise_scale,
            s.noise_scale_w,
            s.style.config_name(),
            s.side.config_name(),
            s.button_size,
            s.button_offset,
            s.auto_hide_sec,
            s.hotkey,
            s.language.config_name(),
            s.autostart
        ));
    }

    fn flash_error(&mut self, why: &str) {
        log_line(&format!("ошибка: {why}"));
        self.overlay.flash_error(win::cursor_pos(), self.cfg.button_offset);
    }

    fn start_synthesis(&mut self, text: String) {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            self.flash_error(i18n::tr(K::NoTextSelected));
            return;
        }
        let job = JOB.fetch_add(1, Ordering::SeqCst) + 1;
        stop_audio();
        self.playback = None;
        set_state(AppState::Busy);
        self.overlay.set_state(OverlayState::Busy);
        let root = self.root.clone();
        let threads = self.threads;
        let voice = self.cfg.voice as usize;
        let speed = self.cfg.speed;
        let noise_scale = self.cfg.noise_scale;
        let noise_scale_w = self.cfg.noise_scale_w;
        std::thread::spawn(move || {
            if JOB.load(Ordering::SeqCst) != job {
                return;
            }
            let result = (|| -> Result<(), String> {
                ensure_engine(&root, threads)?;
                let mut guard = tts_slot().lock().unwrap_or_else(|p| p.into_inner());
                let tts = guard.as_mut().ok_or_else(|| i18n::tr(K::EngineNotLoaded).to_string())?;
                tts.set_speed(speed);
                tts.set_noise_scale(noise_scale);
                tts.set_noise_scale_w(noise_scale_w);
                let rate = tts.sample_rate();
                {
                    let audio_guard = audio_slot().lock().unwrap_or_else(|p| p.into_inner());
                    let audio = audio_guard.as_ref().ok_or_else(|| i18n::tr(K::AudioNotOpen).to_string())?;
                    if JOB.load(Ordering::SeqCst) != job {
                        return Ok(());
                    }
                    audio.start_stream(rate);
                }
                let playback = Arc::new(Playback::new(rate));
                send_ui(UiEvent::StreamStarted { job, playback: playback.clone() });
                let started = Instant::now();
                let mut samples = 0usize;
                let mut any_audio = false;
                tts.synthesize_streaming(&trimmed, voice, |chunk| {
                    if JOB.load(Ordering::SeqCst) != job {
                        return false;
                    }
                    any_audio = true;
                    samples += chunk.len();
                    playback.push_pcm(&chunk);
                    let audio_guard = audio_slot().lock().unwrap_or_else(|p| p.into_inner());
                    match audio_guard.as_ref() {
                        Some(audio) => audio.push_chunk(&chunk),
                        None => false,
                    }
                })
                .map_err(|e| format!("{e:#}"))?;
                if JOB.load(Ordering::SeqCst) != job {
                    return Ok(());
                }
                if !any_audio {
                    return Err(i18n::tr(K::Silence).into());
                }
                {
                    let audio_guard = audio_slot().lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(audio) = audio_guard.as_ref() {
                        audio.finish_stream();
                    }
                }
                playback.finish();
                log_line(&format!(
                    "синтез: {:.2} с звука (поток, за {:.2} с)",
                    samples as f32 / rate as f32,
                    started.elapsed().as_secs_f32()
                ));
                Ok(())
            })();
            if JOB.load(Ordering::SeqCst) != job {
                return;
            }
            if let Err(error) = result {
                stop_audio();
                send_ui(UiEvent::SynthesisFailed { job, error });
            }
        });
    }

    /// Передаёт кнопке текущие уровни и следит за концом воспроизведения.
    fn update_levels(&mut self) {
        if current_state() != AppState::Playing {
            self.playback = None;
            return;
        }
        let Some(playback) = self.playback.clone() else { return; };
        let (finished, position) = {
            let guard = audio_slot().lock().unwrap_or_else(|p| p.into_inner());
            match guard.as_ref() {
                Some(audio) => (audio.is_finished(), audio.position()),
                None => (true, Duration::ZERO),
            }
        };
        if finished {
            self.playback = None;
            set_state(AppState::Idle);
            self.overlay.set_state(OverlayState::Idle);
            self.overlay.hide_in(Duration::from_millis(900));
            log_line("воспроизведение завершено");
            return;
        }
        playback.position_us.store(position.as_micros() as u64, Ordering::Relaxed);
        self.overlay.set_levels(playback.levels());
    }

    fn stop_playback(&mut self) {
        JOB.fetch_add(1, Ordering::SeqCst);
        stop_audio();
        self.playback = None;
        set_state(AppState::Idle);
        self.overlay.set_state(OverlayState::Idle);
        self.overlay.hide_in(Duration::from_millis(500));
        log_line("воспроизведение остановлено");
    }

    fn handle(&mut self, ev: UiEvent) {
        match ev {
            UiEvent::Click { x, y } => {
                if SUPPRESS_CLICK.load(Ordering::SeqCst) {
                    return;
                }
                if current_state() != AppState::Idle {
                    return;
                }
                if self.overlay.is_visible() && self.overlay.contains(x, y) {
                    return;
                }
                let root = win::root_window_at(x, y);
                if root != 0 && win::class_name(root as HWND) == "VoiceReadOverlay" {
                    return;
                }
                self.token += 1;
                let token = self.token;
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(90));
                    SUPPRESS_CLICK.store(true, Ordering::SeqCst);
                    let text = win::copy_selection_restore().unwrap_or_default();
                    SUPPRESS_CLICK.store(false, Ordering::SeqCst);
                    send_ui(UiEvent::SelectionChecked { token, x, y, text });
                });
            }
            UiEvent::SelectionChecked { token, x, y, text } => {
                if token != self.token || current_state() != AppState::Idle {
                    return;
                }
                let trimmed = text.trim().to_string();
                if trimmed.is_empty() {
                    self.overlay.hide();
                    return;
                }
                if !self.last_copy.trim().is_empty() && trimmed == self.last_copy.trim() {
                    if let Some(t) = self.last_copy_at {
                        if t.elapsed() < Duration::from_millis(1200) {
                            self.overlay.hide();
                            return;
                        }
                    }
                }
                self.last_copy = trimmed;
                self.last_copy_at = Some(Instant::now());
                if self.overlay.state() == OverlayState::Error {
                    self.overlay.force_hide();
                }
                self.overlay.show_near(x, y, self.cfg.button_offset, self.cfg.auto_hide_sec);
                log_line(&format!(
                    "выделение найдено ({} симв.), кнопка у ({x},{y})",
                    self.last_copy.chars().count()
                ));
            }
            UiEvent::OverlayClick => {
                let (ccx, ccy) = win::cursor_pos();
                if !self.overlay.contains(ccx, ccy) {
                    return;
                }
                self.overlay.press_feedback();
                match current_state() {
                    AppState::Idle => {
                        let text = self.last_copy.clone();
                        if text.trim().is_empty() {
                            self.flash_error(i18n::tr(K::NoTextSelected));
                            return;
                        }
                        let (cx, cy) = win::cursor_pos();
                        if !self.overlay.is_visible() {
                            self.overlay.show_near(cx, cy, self.cfg.button_offset, 0.0);
                        }
                        self.start_synthesis(text);
                    }
                    AppState::Busy => {
                        JOB.fetch_add(1, Ordering::SeqCst);
                        stop_audio();
                        self.playback = None;
                        set_state(AppState::Idle);
                        self.overlay.set_state(OverlayState::Idle);
                        self.overlay.hide_in(Duration::from_millis(500));
                        log_line("синтез отменён");
                    }
                    AppState::Playing => self.stop_playback(),
                }
            }
            UiEvent::Hotkey | UiEvent::TraySpeak => {
                if current_state() != AppState::Idle {
                    return;
                }
                let (cx, cy) = win::cursor_pos();
                let job = JOB.fetch_add(1, Ordering::SeqCst) + 1;
                set_state(AppState::Busy);
                self.overlay.set_state(OverlayState::Busy);
                self.overlay.show_near(cx, cy, self.cfg.button_offset, 0.0);
                std::thread::spawn(move || {
                    SUPPRESS_CLICK.store(true, Ordering::SeqCst);
                    let text = win::copy_selection_restore().unwrap_or_default();
                    SUPPRESS_CLICK.store(false, Ordering::SeqCst);
                    if JOB.load(Ordering::SeqCst) == job {
                        send_ui(UiEvent::HotkeySelection { job, text });
                    }
                });
            }
            UiEvent::HotkeySelection { job, text } => {
                if job != JOB.load(Ordering::SeqCst) {
                    return;
                }
                if text.trim().is_empty() {
                    set_state(AppState::Idle);
                    self.flash_error(i18n::tr(K::CopyFailed));
                    return;
                }
                self.last_copy = text.trim().to_string();
                self.last_copy_at = Some(Instant::now());
                self.start_synthesis(text);
            }
            UiEvent::TrayVoice(v) => {
                let v = v as u16;
                self.cfg.voice = v;
                set_voice(v);
                if let Some(t) = &self.tray {
                    t.set_voice(v as usize);
                }
                save_voice_setting(v);
                self.cfg.save();
                let voice_name = match v {
                    0 => "женский",
                    1 => "мужской",
                    _ => "мужской 2",
                };
                log_line(&format!("голос: {voice_name}"));
            }
            UiEvent::TraySide(side) => {
                let mut s = self.cfg.clone();
                s.side = side;
                self.apply_settings(s);
            }
            UiEvent::TraySettings => {
                let s = self.cfg.clone();
                crate::settings_window::open(s);
            }
            UiEvent::SettingsChanged(s) => {
                self.apply_settings(s);
            }
            UiEvent::StreamStarted { job, playback } => {
                if job != JOB.load(Ordering::SeqCst) {
                    return;
                }
                self.playback = Some(playback);
                set_state(AppState::Playing);
                self.overlay.set_state(OverlayState::Playing);
            }
            UiEvent::SynthesisFailed { job, error } => {
                if job != JOB.load(Ordering::SeqCst) {
                    return;
                }
                stop_audio();
                self.playback = None;
                set_state(AppState::Idle);
                self.flash_error(&error);
            }
            UiEvent::EngineReady(res) => match res {
                Ok(()) => {
                    if let Some(t) = &self.tray {
                        t.set_tooltip(i18n::tr(K::TrayTooltip));
                    }
                }
                Err(e) => {
                    log_line(&format!("движок не загрузился: {e}"));
                    win::message_box(i18n::tr(K::ModelErrorTitle), &e);
                }
            },
            UiEvent::Quit => {
                self.quit = true;
            }
        }
    }
}

pub fn run(cfg: Settings, root: PathBuf, threads: usize) {
    std::panic::set_hook(Box::new(|info| {
        log_line(&format!("PANIC: {info}"));
    }));
    win::set_dpi_awareness();
    i18n::set_language(cfg.language);

    if win::acquire_single_instance().is_none() {
        log_line("VoiceRead уже запущен — второй экземпляр не нужен");
        win::message_box("VoiceRead", i18n::tr(K::AlreadyRunning));
        return;
    }

    if cfg.autostart {
        let _ = win::set_autostart(true);
    }
    set_voice(cfg.voice);
    let (tx, rx) = std::sync::mpsc::channel::<UiEvent>();
    let _ = UI_TX.set(tx);

    let (cx0, cy0) = win::cursor_pos();
    let overlay = match Overlay::create(cfg.button_size, win::dpi_scale_at(cx0, cy0)) {
        Ok(o) => o,
        Err(e) => {
            log_line(&format!("не удалось создать окно кнопки: {e}"));
            win::message_box("VoiceRead", &format!("{}: {e}", i18n::tr(K::OverlayCreateFailed)));
            return;
        }
    };
    WAKE_HWND.store(overlay.hwnd() as isize, Ordering::Relaxed);
    let mut overlay = overlay;
    overlay.set_style(cfg.style);
    overlay.set_side(cfg.side);

    let hotkey_id = 1;
    if !cfg.hotkey.trim().is_empty() {
        match win::register_hotkey(overlay.hwnd(), &cfg.hotkey, hotkey_id) {
            Ok(()) => log_line(&format!("хоткей {} зарегистрирован", cfg.hotkey)),
            Err(e) => log_line(&format!("горячая клавиша: {e}")),
        }
    }
    let tray = match crate::tray::create(&cfg.hotkey, cfg.voice as usize, cfg.side) {
        Ok(t) => Some(t),
        Err(e) => {
            log_line(&format!("трей: {e}"));
            None
        }
    };
    win::spawn_mouse_hook();

    let mut app = App {
        cfg,
        root,
        threads,
        overlay,
        tray,
        last_copy: String::new(),
        last_copy_at: None,
        token: 0,
        quit: false,
        hotkey_id,
        playback: None,
    };

    // прогреваем модель в фоне, чтобы первая озвучка была быстрой
    let root_warm = app.root.clone();
    std::thread::spawn(move || {
        let started = Instant::now();
        match ensure_engine(&root_warm, threads) {
            Ok(()) => {
                send_ui(UiEvent::EngineReady(Ok(())));
                log_line(&format!("движок готов за {:.1} с", started.elapsed().as_secs_f32()));
            }
            Err(e) => {
                send_ui(UiEvent::EngineReady(Err(e)));
            }
        }
    });

    log_line("VoiceRead запущен (трей)");
    if std::env::var("VOICEREAD_OPEN_SETTINGS").is_ok() {
        let s = app.cfg.clone();
        crate::settings_window::open(s);
    }

    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let mut quit = false;
        while let Ok(ev) = rx.try_recv() {
            app.handle(ev);
            if app.quit {
                quit = true;
                break;
            }
        }
        if quit {
            break;
        }
        app.update_levels();
        app.overlay.set_click_through(!app.overlay.is_visible());
        app.overlay.tick(Instant::now(), win::cursor_pos());
        let timeout_ms = if app.overlay.wants_frames() { 8 } else { 60 };
        unsafe {
            let _ = MsgWaitForMultipleObjects(0, std::ptr::null_mut(), 0, timeout_ms, QS_ALLINPUT);
        }
    }
    win::unregister_hotkey(app.overlay.hwnd(), app.hotkey_id);
    log_line("VoiceRead завершён");
}
