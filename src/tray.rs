//! Иконка в системном трее и её меню.

use std::sync::Arc;

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::{tr, K};
use crate::render;
use crate::settings::Side;
use crate::{send_ui, UiEvent};

pub struct Tray {
    pub icon: TrayIcon,
    _menu: Menu,
    speak: MenuItem,
    voice_f: CheckMenuItem,
    voice_m: CheckMenuItem,
    voice_m2: CheckMenuItem,
    side_left: CheckMenuItem,
    side_right: CheckMenuItem,
    quit: MenuItem,
}

fn speak_label(hotkey: &str) -> String {
    if hotkey.trim().is_empty() {
        tr(K::TraySpeak).to_string()
    } else {
        format!("{} ({})", tr(K::TraySpeak), hotkey.to_uppercase())
    }
}

impl Tray {
    pub fn set_voice(&self, voice: usize) {
        self.voice_f.set_checked(voice == 0);
        self.voice_m.set_checked(voice == 1);
        self.voice_m2.set_checked(voice == 2);
    }

    pub fn set_side(&self, side: Side) {
        self.side_left.set_checked(side == Side::Left);
        self.side_right.set_checked(side == Side::Right);
    }

    pub fn set_tooltip(&self, text: &str) {
        let _ = self.icon.set_tooltip(Some(text));
    }

    /// Переподписывает пункты меню и подсказку под текущий язык интерфейса.
    pub fn update_texts(&self, hotkey: &str) {
        self.speak.set_text(speak_label(hotkey));
        self.voice_f.set_text(tr(K::TrayVoiceFemale));
        self.voice_m.set_text(tr(K::TrayVoiceMale));
        self.voice_m2.set_text(tr(K::TrayVoiceMale2));
        self.side_left.set_text(tr(K::TraySideLeft));
        self.side_right.set_text(tr(K::TraySideRight));
        self.quit.set_text(tr(K::TrayQuit));
        self.set_tooltip(tr(K::TrayTooltip));
    }
}

pub fn create(hotkey: &str, voice: usize, side: Side) -> Result<Tray, String> {
    let menu = Menu::new();
    let speak = MenuItem::with_id("speak", speak_label(hotkey), true, None);
    let voice_f = CheckMenuItem::with_id("voice0", tr(K::TrayVoiceFemale), true, voice == 0, None);
    let voice_m = CheckMenuItem::with_id("voice1", tr(K::TrayVoiceMale), true, voice == 1, None);
    let voice_m2 = CheckMenuItem::with_id("voice2", tr(K::TrayVoiceMale2), true, voice == 2, None);
    let side_left = CheckMenuItem::with_id("side_left", tr(K::TraySideLeft), true, side == Side::Left, None);
    let side_right = CheckMenuItem::with_id("side_right", tr(K::TraySideRight), true, side == Side::Right, None);
    let settings = MenuItem::with_id("settings", tr(K::TraySettings), true, None);
    let quit = MenuItem::with_id("quit", tr(K::TrayQuit), true, None);
    menu.append_items(&[
        &speak,
        &settings,
        &PredefinedMenuItem::separator(),
        &voice_f,
        &voice_m,
        &voice_m2,
        &PredefinedMenuItem::separator(),
        &side_left,
        &side_right,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .map_err(|e| format!("меню трея: {e}"))?;

    let rgba = render::tray_icon_rgba(64);
    let icon = Icon::from_rgba(rgba, 64, 64).map_err(|e| format!("значок трея: {e}"))?;
    let tray = TrayIconBuilder::new()
        .with_id("VoiceRead")
        .with_menu(Box::new(menu.clone()))
        .with_menu_on_left_click(false)
        .with_tooltip(tr(K::TrayTooltip))
        .with_icon(icon)
        .build()
        .map_err(|e| format!("иконка в трее: {e}"))?;

    MenuEvent::set_event_handler(Some(Arc::new(|event: MenuEvent| match event.id().as_ref() {
        "speak" => send_ui(UiEvent::TraySpeak),
        "settings" => send_ui(UiEvent::TraySettings),
        "voice0" => send_ui(UiEvent::TrayVoice(0)),
        "voice1" => send_ui(UiEvent::TrayVoice(1)),
        "voice2" => send_ui(UiEvent::TrayVoice(2)),
        "side_left" => send_ui(UiEvent::TraySide(Side::Left)),
        "side_right" => send_ui(UiEvent::TraySide(Side::Right)),
        "quit" => send_ui(UiEvent::Quit),
        _ => {}
    })));

    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            send_ui(UiEvent::TraySpeak);
        }
    }));

    Ok(Tray {
        icon: tray,
        _menu: menu,
        speak,
        voice_f,
        voice_m,
        voice_m2,
        side_left,
        side_right,
        quit,
    })
}
