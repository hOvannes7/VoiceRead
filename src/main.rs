#![windows_subsystem = "windows"]

mod gui;
mod i18n;
mod overlay;
mod render;
mod settings;
mod settings_window;
mod tray;
mod win;

use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand};
use voiceread::playback::AudioOut;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use voiceread::{find_dylib, find_root, Tts};
pub use gui::{send_ui, UiEvent};

pub static HAS_CONSOLE: AtomicBool = AtomicBool::new(false);

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(d).join("VoiceRead")
    } else {
        std::env::temp_dir().join("VoiceRead")
    }
}

pub fn log_line(msg: &str) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("VoiceRead.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 1_000_000 {
            let _ = std::fs::rename(&path, path.with_extension("log.old"));
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{ts}] {msg}");
    }
    if HAS_CONSOLE.load(Ordering::Relaxed) {
        eprintln!("[VoiceRead] {msg}");
    }
}

fn setup_cli_console() {
    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    unsafe {
        let attached = AttachConsole(ATTACH_PARENT_PROCESS) != 0;
        let valid = |h: HANDLE| !h.is_null() && h as isize != -1;
        let out_valid = valid(GetStdHandle(STD_OUTPUT_HANDLE));
        let err_valid = valid(GetStdHandle(STD_ERROR_HANDLE));
        if !out_valid || !err_valid {
            let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
            let h = CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            );
            if valid(h) {
                if !out_valid {
                    SetStdHandle(STD_OUTPUT_HANDLE, h);
                }
                if !err_valid {
                    SetStdHandle(STD_ERROR_HANDLE, h);
                }
            }
        }
        HAS_CONSOLE.store(attached || out_valid || err_valid, Ordering::Relaxed);
    }
}

#[derive(Parser)]
#[command(
    name = "VoiceRead",
    version,
    about = "Локальная озвучка русского текста. Без аргументов — иконка в трее и кнопка при выделении текста."
)]
struct Cli {
    /// Голос: voice_1 (женский), voice_2 (мужской), voice_3 (мужской 2) или номер диктора
    #[arg(long, global = true, default_value = "voice_1")]
    voice: String,
    /// Скорость речи: 0.25..4
    #[arg(long, global = true, default_value_t = 1.0)]
    speed: f32,
    /// Добавка к громкости в дБ, -60..40
    #[arg(long, global = true, default_value_t = 0.0)]
    gain_db: f32,
    /// Живость голоса (noise_scale), 0..1; по умолчанию из voice.json
    #[arg(long, global = true)]
    noise_scale: Option<f32>,
    /// Разброс темпа (noise_scale_w), 0..1; по умолчанию из voice.json
    #[arg(long, global = true)]
    noise_scale_w: Option<f32>,
    /// Потоки ONNX Runtime на модель
    #[arg(long, global = true, default_value_t = 4)]
    threads: usize,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Озвучить текст из аргументов
    Say {
        text: Vec<String>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        no_play: bool,
    },
    /// Скопировать выделение из активного окна (Ctrl+C), озвучить и выйти
    SpeakSelection {
        #[arg(long, default_value_t = 120)]
        delay_ms: u64,
    },
    /// Ждать глобальную горячую клавишу (консольный вариант)
    Listen {
        #[arg(long, default_value = "ctrl+alt+s")]
        hotkey: String,
        #[arg(long, default_value_t = 120)]
        delay_ms: u64,
    },
    /// Проверить загрузку модели и синтез тестовой фразы
    Check {
        #[arg(long, default_value = "check.wav")]
        out: PathBuf,
    },
}

fn parse_voice(v: &str) -> Result<usize> {
    match v.to_lowercase().as_str() {
        "voice_1" | "1" | "женский" | "female" | "f" | "ж" => Ok(0),
        "voice_2" | "2" | "мужской" | "male" | "m" | "м" => Ok(1),
        "voice_3" | "3" | "мужской 2" | "мужской2" | "male2" | "m2" | "м2" => Ok(2),
        other => other
            .parse::<usize>()
            .with_context(|| format!("не понимаю голос '{v}' (voice_1, voice_2, voice_3 или номер диктора)")),
    }
}

fn load_tts(cli: &Cli) -> Result<(Tts, usize, PathBuf)> {
    let root = find_root(None)?;
    let dylib = find_dylib(&root)?;
    let models_part = root.join("models").join("tts").join("model");
    let speaker = parse_voice(&cli.voice)?;
    let mut tts = Tts::load(&models_part, cli.threads, &dylib)?;
    tts.set_speed(cli.speed);
    tts.set_gain_db(cli.gain_db);
    if let Some(v) = cli.noise_scale {
        tts.set_noise_scale(v);
    }
    if let Some(v) = cli.noise_scale_w {
        tts.set_noise_scale_w(v);
    }
    Ok((tts, speaker, root))
}

fn run_cli() -> Result<()> {
    let cli = Cli::parse();
    match &cli.command {
        Command::Say { text, out, no_play } => {
            let text = text.join(" ");
            if text.trim().is_empty() {
                bail!("укажи текст: VoiceRead say \"привет, мир\"");
            }
            let (mut tts, speaker, _root) = load_tts(&cli)?;
            let started = Instant::now();
            let pcm = tts.synthesize(&text, speaker)?;
            if pcm.is_empty() {
                bail!("модель вернула тишину");
            }
            eprintln!(
                "[VoiceRead] {:.1} с звука за {:.2} с ({} символов)",
                pcm.len() as f32 / tts.sample_rate() as f32,
                started.elapsed().as_secs_f32(),
                text.chars().count()
            );
            if let Some(path) = out {
                voiceread::write_wav(path, &pcm, tts.sample_rate())?;
                eprintln!("[VoiceRead] сохранил {}", path.display());
            }
            if !no_play {
                let audio = AudioOut::new()?;
                audio.play(&pcm, tts.sample_rate());
                audio.wait();
            }
        }
        Command::SpeakSelection { delay_ms } => {
            let (mut tts, speaker, _root) = load_tts(&cli)?;
            let audio = AudioOut::new()?;
            std::thread::sleep(Duration::from_millis(*delay_ms));
            let text = win::copy_selection_restore().unwrap_or_default();
            if text.trim().is_empty() {
                bail!("не удалось скопировать выделение — выдели текст в другом окне и запусти ещё раз");
            }
            let pcm = tts.synthesize(text.trim(), speaker)?;
            audio.play(&pcm, tts.sample_rate());
            audio.wait();
        }
        Command::Listen { hotkey, delay_ms } => {
            use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
            let (mut tts, speaker, _root) = load_tts(&cli)?;
            let audio = AudioOut::new()?;
            let (mods, code) = parse_cli_hotkey(hotkey)?;
            let hotkey_obj = global_hotkey::hotkey::HotKey::new(Some(mods), code);
            let manager = GlobalHotKeyManager::new().context("менеджер горячих клавиш недоступен")?;
            manager
                .register(hotkey_obj)
                .with_context(|| format!("не удалось занять горячую клавишу {hotkey} — попробуй другую"))?;
            eprintln!("[VoiceRead] слушаю {hotkey}: выдели текст в любом приложении и нажми. Выход — Ctrl+C в этом окне.");
            let receiver = GlobalHotKeyEvent::receiver();
            let mut last: Option<(Instant, String)> = None;
            while let Ok(event) = receiver.recv() {
                if event.id() != hotkey_obj.id() || event.state() != HotKeyState::Pressed {
                    continue;
                }
                std::thread::sleep(Duration::from_millis(*delay_ms));
                let text = win::copy_selection_restore().unwrap_or_default();
                let text = text.trim().to_string();
                if text.is_empty() {
                    eprintln!("[VoiceRead] в буфере обмена пусто");
                    continue;
                }
                if let Some((t, prev)) = &last {
                    if *prev == text && t.elapsed() < Duration::from_millis(1500) {
                        continue;
                    }
                }
                last = Some((Instant::now(), text.clone()));
                match tts.synthesize(&text, speaker) {
                    Ok(pcm) if !pcm.is_empty() => {
                        eprintln!(
                            "[VoiceRead] синтез {:.1} с за {:.2} с",
                            pcm.len() as f32 / tts.sample_rate() as f32,
                            Instant::now().elapsed().as_secs_f32()
                        );
                        audio.play(&pcm, tts.sample_rate());
                    }
                    Ok(_) => eprintln!("[VoiceRead] тишина"),
                    Err(e) => eprintln!("[VoiceRead] ошибка: {e:#}"),
                }
            }
        }
        Command::Check { out } => {
            let (mut tts, speaker, _root) = load_tts(&cli)?;
            let text = "Привет! Это проверка локальной озвучки.";
            let pcm = tts.synthesize(text, speaker)?;
            voiceread::write_wav(out, &pcm, tts.sample_rate())?;
            eprintln!(
                "[VoiceRead] ок: {:.2} с звука, {} сэмплов, {} Гц -> {}",
                pcm.len() as f32 / tts.sample_rate() as f32,
                pcm.len(),
                tts.sample_rate(),
                out.display()
            );
        }
    }
    Ok(())
}

fn parse_cli_hotkey(s: &str) -> Result<(global_hotkey::hotkey::Modifiers, global_hotkey::hotkey::Code)> {
    use global_hotkey::hotkey::{Code, Modifiers};
    let mut mods = Modifiers::empty();
    let mut key: Option<Code> = None;
    for part in s.split('+') {
        let p = part.trim().to_lowercase();
        if p.is_empty() {
            continue;
        }
        if let Some(code) = cli_key_code(&p) {
            key = Some(code);
            continue;
        }
        match p.as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "win" | "super" | "cmd" | "meta" => mods |= Modifiers::META,
            _ => bail!("не понимаю часть горячей клавиши '{part}' (пример: ctrl+alt+s)"),
        }
    }
    let code = key.ok_or_else(|| anyhow!("в горячей клавише нет самой клавиши (пример: ctrl+alt+s)"))?;
    Ok((mods, code))
}

fn cli_key_code(p: &str) -> Option<global_hotkey::hotkey::Code> {
    use global_hotkey::hotkey::Code::*;
    let mut chars = p.chars();
    if p.chars().count() == 1 {
        let c = chars.next().unwrap();
        if c.is_ascii_alphabetic() {
            return Some(match c {
                'a' => KeyA, 'b' => KeyB, 'c' => KeyC, 'd' => KeyD, 'e' => KeyE, 'f' => KeyF, 'g' => KeyG,
                'h' => KeyH, 'i' => KeyI, 'j' => KeyJ, 'k' => KeyK, 'l' => KeyL, 'm' => KeyM, 'n' => KeyN,
                'o' => KeyO, 'p' => KeyP, 'q' => KeyQ, 'r' => KeyR, 's' => KeyS, 't' => KeyT, 'u' => KeyU,
                'v' => KeyV, 'w' => KeyW, 'x' => KeyX, 'y' => KeyY, 'z' => KeyZ,
                _ => return None,
            });
        }
        if c.is_ascii_digit() {
            return Some(match c {
                '0' => Digit0, '1' => Digit1, '2' => Digit2, '3' => Digit3, '4' => Digit4,
                '5' => Digit5, '6' => Digit6, '7' => Digit7, '8' => Digit8, '9' => Digit9,
                _ => return None,
            });
        }
    }
    match p {
        "space" => Some(Space),
        "enter" | "return" => Some(Enter),
        "tab" => Some(Tab),
        "f1" => Some(F1), "f2" => Some(F2), "f3" => Some(F3), "f4" => Some(F4),
        "f5" => Some(F5), "f6" => Some(F6), "f7" => Some(F7), "f8" => Some(F8),
        "f9" => Some(F9), "f10" => Some(F10), "f11" => Some(F11), "f12" => Some(F12),
        _ => None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() <= 1 {
        let cfg = settings::Settings::load();
        i18n::set_language(cfg.language);
        match find_root(None) {
            Ok(root) => gui::run(cfg, root, 4),
            Err(e) => {
                log_line(&format!("{e:#}"));
                let title = format!("VoiceRead — {}", i18n::tr(i18n::K::ErrorTitle));
                win::message_box(&title, &format!("{e:#}"));
            }
        }
        return;
    }
    setup_cli_console();
    if let Err(e) = run_cli() {
        eprintln!("Ошибка: {e:#}");
        std::process::exit(1);
    }
}
