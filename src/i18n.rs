//! Локализация интерфейса: русский и английский.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    Ru,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Ru, Lang::En];

    pub fn from_config(s: &str) -> Lang {
        match s.trim().to_lowercase().as_str() {
            "en" | "eng" | "english" => Lang::En,
            _ => Lang::Ru,
        }
    }

    pub fn config_name(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }

    /// Название языка на нём самом — одинаково для любой локализации.
    pub fn title(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
        }
    }

    fn index(self) -> u8 {
        match self {
            Lang::Ru => 0,
            Lang::En => 1,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Применяет язык интерфейса. Возвращает true, если язык действительно сменился.
pub fn set_language(lang: Lang) -> bool {
    CURRENT.swap(lang.index(), Ordering::Relaxed) != lang.index()
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == 1 { Lang::En } else { Lang::Ru }
}

/// Ключи строк интерфейса.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    WindowTitle,
    ErrorTitle,
    NavVoice,
    NavButton,
    NavControls,
    NavGeneral,
    NavVoiceSub,
    NavButtonSub,
    NavControlsSub,
    NavGeneralSub,
    Reset,
    Done,
    Voice,
    VoiceFemale,
    VoiceMale,
    VoiceMale2,
    SpeedTitle,
    SpeedDesc,
    LivelinessTitle,
    LivelinessDesc,
    TempoTitle,
    TempoDesc,
    HideTitle,
    HideDesc,
    UnitSec,
    Chip2s,
    Chip5s,
    Chip10s,
    ChipNever,
    StyleTitle,
    StyleDesc,
    StyleClassic,
    StyleGlass,
    StyleGreen,
    SideTitle,
    SideDesc,
    SideLeft,
    SideRight,
    SizeTitle,
    SizeDesc,
    OffsetTitle,
    OffsetDesc,
    HotkeyTitle,
    HotkeyDesc,
    HotkeyHint,
    HotkeyNotSet,
    AboutTagline,
    AboutModel,
    AboutModelDesc,
    AboutReading,
    AboutReadingDesc,
    AboutSettingsFile,
    LangTitle,
    LangDesc,
    AutostartTitle,
    AutostartDesc,
    GeneralHint,
    TraySpeak,
    TraySettings,
    TrayVoiceFemale,
    TrayVoiceMale,
    TrayVoiceMale2,
    TraySideLeft,
    TraySideRight,
    TrayQuit,
    TrayTooltip,
    HotkeyBusy,
    AlreadyRunning,
    OverlayCreateFailed,
    ModelErrorTitle,
    NoTextSelected,
    CopyFailed,
    EngineNotLoaded,
    AudioNotOpen,
    Silence,
}

pub fn tr(k: K) -> &'static str {
    tr_for(current(), k)
}

pub fn tr_for(lang: Lang, k: K) -> &'static str {
    match lang {
        Lang::Ru => ru(k),
        Lang::En => en(k),
    }
}

fn ru(k: K) -> &'static str {
    use K::*;
    match k {
        WindowTitle => "VoiceRead — настройки",
        ErrorTitle => "ошибка",
        NavVoice => "Озвучка",
        NavButton => "Кнопка",
        NavControls => "Управление",
        NavGeneral => "Общее",
        NavVoiceSub => "Голос, скорость речи и скрытие кнопки",
        NavButtonSub => "Плавающая кнопка рядом с курсором",
        NavControlsSub => "Горячая клавиша и сведения о программе",
        NavGeneralSub => "Язык интерфейса и автозапуск",
        Reset => "Сбросить",
        Done => "Готово",
        Voice => "Голос",
        VoiceFemale => "Женский (voice_1)",
        VoiceMale => "Мужской (voice_2)",
        VoiceMale2 => "Мужской 2 (voice_3)",
        SpeedTitle => "Скорость речи",
        SpeedDesc => "От 0,5× (медленнее) до 2,0× (быстрее)",
        LivelinessTitle => "Живость голоса",
        LivelinessDesc => "Тембр и интонация; 0 — ровно и механично",
        TempoTitle => "Разброс темпа",
        TempoDesc => "Неравномерность длительности; 0 — ровный темп",
        HideTitle => "Скрывать кнопку через",
        HideDesc => "0 — не скрывать",
        UnitSec => "сек",
        Chip2s => "2 с",
        Chip5s => "5 с",
        Chip10s => "10 с",
        ChipNever => "Не скрывать",
        StyleTitle => "Стиль кнопки",
        StyleDesc => "Как выглядит кнопка рядом с курсором",
        StyleClassic => "Классика",
        StyleGlass => "Стекло",
        StyleGreen => "Зелёный",
        SideTitle => "Сторона кнопки",
        SideDesc => "Слева — не мешает кнопке VoiceType",
        SideLeft => "Слева",
        SideRight => "Справа",
        SizeTitle => "Размер кнопки",
        SizeDesc => "Диаметр при масштабе 100%, от 36 до 80",
        OffsetTitle => "Отступ от курсора",
        OffsetDesc => "Расстояние от курсора, от 0 до 30",
        HotkeyTitle => "Горячая клавиша",
        HotkeyDesc => "Выберите сочетание из списка.\nОно работает в любом окне.",
        HotkeyHint => "Выделите текст и нажмите горячую клавишу — VoiceRead его озвучит.",
        HotkeyNotSet => "Не назначена",
        AboutTagline => "Локальная озвучка выделенного текста",
        AboutModel => "Модель",
        AboutModelDesc => "GigaEdge TTS, 3 голоса, 24 кГц, офлайн",
        AboutReading => "Чтение текста",
        AboutReadingDesc => "Числа, даты, деньги, латиница, вопросы с интонацией",
        AboutSettingsFile => "Файл настроек",
        LangTitle => "Язык интерфейса",
        LangDesc => "Язык меню и окна настроек",
        AutostartTitle => "Запускать вместе с Windows",
        AutostartDesc => "Автоматически запускать VoiceRead при входе в систему",
        GeneralHint => "Изменения применяются сразу.",
        TraySpeak => "Озвучить выделенное",
        TraySettings => "Настройки…",
        TrayVoiceFemale => "Голос: женский",
        TrayVoiceMale => "Голос: мужской",
        TrayVoiceMale2 => "Голос: мужской 2",
        TraySideLeft => "Кнопка слева от курсора",
        TraySideRight => "Кнопка справа от курсора",
        TrayQuit => "Выход",
        TrayTooltip => "VoiceRead — озвучка выделенного текста",
        HotkeyBusy => "хоткей недоступен",
        AlreadyRunning => "VoiceRead уже запущен — ищите синий значок с динамиком в трее рядом с часами.",
        OverlayCreateFailed => "Не удалось создать окно кнопки",
        ModelErrorTitle => "VoiceRead — ошибка модели",
        NoTextSelected => "нет выделенного текста",
        CopyFailed => "не удалось скопировать выделение",
        EngineNotLoaded => "движок не загрузился",
        AudioNotOpen => "аудиовыход не открыт",
        Silence => "модель вернула тишину",
    }
}

fn en(k: K) -> &'static str {
    use K::*;
    match k {
        WindowTitle => "VoiceRead — settings",
        ErrorTitle => "error",
        NavVoice => "Speech",
        NavButton => "Button",
        NavControls => "Controls",
        NavGeneral => "General",
        NavVoiceSub => "Voice, speech rate and auto-hide",
        NavButtonSub => "Floating button next to the cursor",
        NavControlsSub => "Hotkey and app info",
        NavGeneralSub => "Interface language and startup",
        Reset => "Reset",
        Done => "Done",
        Voice => "Voice",
        VoiceFemale => "Female (voice_1)",
        VoiceMale => "Male (voice_2)",
        VoiceMale2 => "Male 2 (voice_3)",
        SpeedTitle => "Speech rate",
        SpeedDesc => "From 0.5× (slower) to 2.0× (faster)",
        LivelinessTitle => "Voice liveliness",
        LivelinessDesc => "Timbre and intonation; 0 — flat and mechanical",
        TempoTitle => "Tempo variation",
        TempoDesc => "Duration variation; 0 — even pace",
        HideTitle => "Hide button after",
        HideDesc => "0 — never hide",
        UnitSec => "sec",
        Chip2s => "2 s",
        Chip5s => "5 s",
        Chip10s => "10 s",
        ChipNever => "Never",
        StyleTitle => "Button style",
        StyleDesc => "How the button near the cursor looks",
        StyleClassic => "Classic",
        StyleGlass => "Glass",
        StyleGreen => "Green",
        SideTitle => "Button side",
        SideDesc => "Left — keeps clear of the VoiceType button",
        SideLeft => "Left",
        SideRight => "Right",
        SizeTitle => "Button size",
        SizeDesc => "Diameter at 100% scale, 36 to 80",
        OffsetTitle => "Cursor offset",
        OffsetDesc => "Distance from the cursor, 0 to 30",
        HotkeyTitle => "Hotkey",
        HotkeyDesc => "Pick a combination from the list.\nIt works in any window.",
        HotkeyHint => "Select text and press the hotkey — VoiceRead will read it aloud.",
        HotkeyNotSet => "Not assigned",
        AboutTagline => "Local text-to-speech for selected text",
        AboutModel => "Model",
        AboutModelDesc => "GigaEdge TTS, 3 voices, 24 kHz, offline",
        AboutReading => "Text reading",
        AboutReadingDesc => "Numbers, dates, money, Latin script, questions with intonation",
        AboutSettingsFile => "Settings file",
        LangTitle => "Interface language",
        LangDesc => "Language of menus and the settings window",
        AutostartTitle => "Launch at Windows startup",
        AutostartDesc => "Start VoiceRead automatically when you sign in",
        GeneralHint => "Changes are applied immediately.",
        TraySpeak => "Read selection aloud",
        TraySettings => "Settings…",
        TrayVoiceFemale => "Voice: Female",
        TrayVoiceMale => "Voice: Male",
        TrayVoiceMale2 => "Voice: Male 2",
        TraySideLeft => "Button left of cursor",
        TraySideRight => "Button right of cursor",
        TrayQuit => "Quit",
        TrayTooltip => "VoiceRead — read selected text aloud",
        HotkeyBusy => "hotkey unavailable",
        AlreadyRunning => "VoiceRead is already running — look for the blue speaker icon in the system tray near the clock.",
        OverlayCreateFailed => "Failed to create the button window",
        ModelErrorTitle => "VoiceRead — model error",
        NoTextSelected => "no text selected",
        CopyFailed => "failed to copy the selection",
        EngineNotLoaded => "the engine failed to load",
        AudioNotOpen => "audio output is not open",
        Silence => "the model returned silence",
    }
}
