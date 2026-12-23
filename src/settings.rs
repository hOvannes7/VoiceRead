//! Настройки приложения: голос, скорость, стиль кнопки, сторона кнопки, размер и прочее.
//! Хранятся в `%LOCALAPPDATA%\VoiceRead\settings.txt` строками `ключ=значение`.

use crate::i18n::{self, K, Lang};
use crate::render::Style;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Side {
    /// Кнопка слева от курсора (по умолчанию — чтобы не мешать VoiceType).
    #[default]
    Left,
    Right,
}

impl Side {
    pub fn from_config(s: &str) -> Side {
        match s.trim() {
            "right" => Side::Right,
            _ => Side::Left,
        }
    }
    pub fn config_name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
    pub fn title(self) -> &'static str {
        i18n::tr(match self {
            Side::Left => K::SideLeft,
            Side::Right => K::SideRight,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub voice: u16,
    pub speed: f32,
    /// Живость голоса (noise_scale): тембр и интонация.
    pub noise_scale: f32,
    /// Разброс темпа (noise_scale_w): неравномерность длительности слогов.
    pub noise_scale_w: f32,
    pub style: Style,
    pub side: Side,
    pub auto_hide_sec: f64,
    pub button_size: f32,
    pub button_offset: i32,
    pub hotkey: String,
    pub language: Lang,
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            voice: 0,
            speed: 1.0,
            noise_scale: 0.2,
            noise_scale_w: 0.0,
            style: Style::Classic,
            side: Side::Left,
            auto_hide_sec: 4.0,
            button_size: 56.0,
            button_offset: 10,
            hotkey: "ctrl+alt+s".into(),
            language: Lang::Ru,
            autostart: false,
        }
    }
}

fn settings_path() -> std::path::PathBuf {
    crate::data_dir().join("settings.txt")
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Settings::default();
        // голос из старого voice.txt, если settings.txt ещё нет
        if let Ok(text) = std::fs::read_to_string(crate::data_dir().join("voice.txt")) {
            if let Ok(v) = text.trim().parse::<u16>() {
                s.voice = v.min(2);
            }
        }
        let mut has_autostart = false;
        if let Ok(text) = std::fs::read_to_string(settings_path()) {
            for raw in text.lines() {
                let line = raw.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((key, value)) = line.split_once('=') else { continue };
                let value = value.trim();
                match key.trim() {
                    "voice" => s.voice = value.parse::<u16>().unwrap_or(s.voice).min(2),
                    "speed" => s.speed = value.parse::<f32>().unwrap_or(s.speed).clamp(0.5, 2.0),
                    "noise_scale" => s.noise_scale = value.parse::<f32>().unwrap_or(s.noise_scale).clamp(0.0, 1.0),
                    "noise_scale_w" => s.noise_scale_w = value.parse::<f32>().unwrap_or(s.noise_scale_w).clamp(0.0, 1.0),
                    "style" => s.style = Style::from_config(value),
                    "side" => s.side = Side::from_config(value),
                    "auto_hide_sec" => s.auto_hide_sec = value.parse::<f64>().unwrap_or(s.auto_hide_sec).clamp(0.0, 60.0),
                    "button_size" => s.button_size = value.parse::<f32>().unwrap_or(s.button_size).clamp(32.0, 96.0),
                    "button_offset" => s.button_offset = value.parse::<i32>().unwrap_or(s.button_offset).clamp(0, 60),
                    "hotkey"
                        if !value.is_empty() => {
                            s.hotkey = value.to_string();
                        }
                    "language" => s.language = Lang::from_config(value),
                    "autostart" => {
                        s.autostart = matches!(value.to_lowercase().as_str(), "1" | "true" | "yes" | "on");
                        has_autostart = true;
                    }
                    _ => {}
                }
            }
        }
        if !has_autostart {
            s.autostart = crate::win::autostart_enabled();
        }
        s
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::data_dir());
        let text = format!(
            "voice={}\nspeed={:.2}\nnoise_scale={:.2}\nnoise_scale_w={:.2}\nstyle={}\nside={}\nauto_hide_sec={:.1}\nbutton_size={:.0}\nbutton_offset={}\nhotkey={}\nlanguage={}\nautostart={}\n",
            self.voice.min(2),
            self.speed.clamp(0.5, 2.0),
            self.noise_scale.clamp(0.0, 1.0),
            self.noise_scale_w.clamp(0.0, 1.0),
            self.style.config_name(),
            self.side.config_name(),
            self.auto_hide_sec.max(0.0),
            self.button_size.clamp(32.0, 96.0),
            self.button_offset.clamp(0, 60),
            self.hotkey.trim(),
            self.language.config_name(),
            if self.autostart { "true" } else { "false" },
        );
        let _ = std::fs::write(settings_path(), text);
        // синхронизируем старый voice.txt
        let _ = std::fs::write(crate::data_dir().join("voice.txt"), format!("{}\n", self.voice.min(2)));
    }
}
