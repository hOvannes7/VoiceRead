//! Иконка в системном трее и её меню.

use std::sync::Arc;

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::render;
use crate::settings::Side;
use crate::{send_ui, UiEvent};

pub struct Tray {
    pub icon: TrayIcon,
    _menu: Menu,
    _speak: MenuItem,
    voice_f: CheckMenuItem,
    voice_m: CheckMenuItem,
    voice_m2: CheckMenuItem,
    side_left: CheckMenuItem,
    side_right: CheckMenuItem,
    _quit: MenuItem,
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
}

pub fn create(hotkey: &str, voice: usize, side: Side) -> Result<Tray, String> {
    let menu = Menu::new();
    let speak_label = if hotkey.trim().is_empty() {
        "Озвучить выделенное".to_string()
    } else {
        format!("Озвучить выделенное ({})", hotkey.to_uppercase())
    };
    let speak = MenuItem::with_id("speak", &speak_label, true, None);
    let voice_f = CheckMenuItem::with_id("voice0", "Голос: женский", true, voice == 0, None);
    let voice_m = CheckMenuItem::with_id("voice1", "Голос: мужской", true, voice == 1, None);
    let voice_m2 = CheckMenuItem::with_id("voice2", "Голос: мужской 2", true, voice == 2, None);
    let side_left = CheckMenuItem::with_id("side_left", "Кнопка слева от курсора", true, side == Side::Left, None);
    let side_right = CheckMenuItem::with_id("side_right", "Кнопка справа от курсора", true, side == Side::Right, None);
    let settings = MenuItem::with_id("settings", "Настройки…", true, None);
    let quit = MenuItem::with_id("quit", "Выход", true, None);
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
        .with_tooltip("VoiceRead — озвучка выделенного текста")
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
        _speak: speak,
        voice_f,
        voice_m,
        voice_m2,
        side_left,
        side_right,
        _quit: quit,
    })
}
