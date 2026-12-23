//! Рисование окна настроек: формы (tiny-skia) и текст (GDI). Геометрия, палитра, формы и
//! состояния повторяют `settings_ui.rs` VoiceType, чтобы окна выглядели одним семейством.

use super::*;
use crate::render::{Frame, Metrics, Mode, Rgb};
use voiceread::envelope::LEVEL_BARS;

const C_WHITE: Rgb = [255.0, 255.0, 255.0];
pub(super) const C_BG: Rgb = [244.0, 245.0, 247.0];
const C_BORDER: Rgb = [226.0, 229.0, 235.0];
const C_FIELD_BORDER: Rgb = [203.0, 208.0, 216.0];
const C_FIELD_HOT: Rgb = [148.0, 163.0, 184.0];
const C_BTN_BORDER: Rgb = [209.0, 213.0, 219.0];
const C_ACCENT: Rgb = [37.0, 99.0, 235.0];
const C_ACCENT_HOVER: Rgb = [29.0, 78.0, 216.0];
const C_ACCENT_DOWN: Rgb = [30.0, 64.0, 175.0];
const C_ACCENT_SOFT: Rgb = [232.0, 240.0, 254.0];
const C_HOVER: Rgb = [241.0, 243.0, 246.0];
const C_DOWN: Rgb = [229.0, 231.0, 235.0];
const C_TRACK_OFF: Rgb = [203.0, 213.0, 225.0];
const C_TRACK_OFF_HOVER: Rgb = [176.0, 189.0, 206.0];
const C_SELECTION: Rgb = [191.0, 213.0, 254.0];
const T_MAIN: Rgb = [17.0, 24.0, 39.0];
const T_BODY: Rgb = [55.0, 65.0, 81.0];
const T_MUTED: Rgb = [107.0, 114.0, 128.0];

/// Стили текста эталона: кегль в пунктах и насыщенность.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ts {
    Body,
    Semi,
    Title,
    Small,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Align {
    Left,
    Center,
    Right,
    /// Несколько строк, от верхнего края.
    Wrap,
}

pub(super) struct TextItem {
    text: String,
    rect: Rect4,
    ts: Ts,
    color: Rgb,
    align: Align,
}

/// Холст одной отрисовки: координаты везде логические.
struct Canvas<'a> {
    pix: &'a mut Pixmap,
    k: f32,
    texts: Vec<TextItem>,
}

impl Canvas<'_> {
    fn text(&mut self, t: impl Into<String>, rect: Rect4, ts: Ts, color: Rgb, align: Align) {
        self.texts.push(TextItem { text: t.into(), rect, ts, color, align });
    }

    fn fill(&mut self, (x, y, w, h): Rect4, r: f32, c: Rgb) {
        let k = self.k;
        render::fill_rrect(self.pix, x * k, y * k, w * k, h * k, r * k, &render::solid(c, 255.0));
    }

    /// Рамка внутри прямоугольника; `bw` в логических px, но не тоньше одного физического.
    fn frame(&mut self, (x, y, w, h): Rect4, r: f32, bw: f32, c: Rgb) {
        let k = self.k;
        let b = (bw * k).max(1.0).floor().max(1.0);
        render::stroke_rrect(
            self.pix,
            x * k + b / 2.0,
            y * k + b / 2.0,
            w * k - b,
            h * k - b,
            r * k - b / 2.0,
            b,
            &render::solid(c, 255.0),
        );
    }

    fn boxed(&mut self, rc: Rect4, r: f32, fill: Rgb, border: Rgb, bw: f32) {
        self.fill(rc, r, fill);
        self.frame(rc, r, bw, border);
    }

    fn hline(&mut self, x: f32, y: f32, w: f32) {
        let k = self.k;
        render::fill_rrect(self.pix, x * k, (y * k).round(), w * k, 1.0, 0.0, &render::solid(C_BORDER, 255.0));
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, a: f32) {
        let k = self.k;
        render::fill_circle(self.pix, cx * k, cy * k, r * k, &render::solid(c, a));
    }

    fn card(&mut self, y: f32, h: f32) {
        self.boxed((CX, y, CW, h), 10.0, C_WHITE, C_BORDER, 0.8);
    }

    /// Заголовок строки и пояснение под ним (две строки, верхний край `y`).
    fn row(&mut self, y: f32, title: &str, desc: &str, w: f32) {
        self.text(title, (CX + PADX, y, w, 18.0), Ts::Semi, T_MAIN, Align::Left);
        self.text(desc, (CX + PADX, y + 19.0, w, 17.0), Ts::Small, T_MUTED, Align::Left);
    }
}

struct State {
    hot: bool,
    down: bool,
    focus: bool,
}

fn state(ui: &mut Ui, id: Id, rect: Rect4) -> State {
    ui.regions.push(Region { id, rect });
    State {
        hot: ui.hover == Some(id),
        down: ui.pressed == Some(id) && ui.hover == Some(id),
        focus: ui.focus == Some(id) && ui.keyboard,
    }
}

fn focus_ring(c: &mut Canvas, (x, y, w, h): Rect4, r: f32) {
    c.frame((x + 1.0, y + 1.0, w - 2.0, h - 2.0), r - 1.0, 2.0, C_ACCENT);
}

/// Выпадающий список.
fn select(c: &mut Canvas, ui: &mut Ui, id: Id, rc: Rect4, value: &str) {
    let st = state(ui, id, rc);
    let fill = if st.down { [246.0, 247.0, 249.0] } else { C_WHITE };
    let border = if st.hot || st.down { C_FIELD_HOT } else { C_FIELD_BORDER };
    c.boxed(rc, 6.0, fill, border, 0.8);
    if st.focus {
        c.frame(rc, 6.0, 2.0, C_ACCENT);
    }
    let (x, y, w, h) = rc;
    c.text(value, (x + 12.0, y, w - 42.0, h), Ts::Body, T_MAIN, Align::Left);
    let k = c.k;
    let (cx, cy, a) = ((x + w - 17.0) * k, (y + h / 2.0 + 0.5) * k, 4.2 * k);
    let p = render::solid(T_MUTED, 255.0);
    render::line(c.pix, cx - a, cy - a * 0.5, cx, cy + a * 0.5, 1.6 * k, &p);
    render::line(c.pix, cx, cy + a * 0.5, cx + a, cy - a * 0.5, 1.6 * k, &p);
}

/// Кнопка-чип: выбранная — мягкая синяя заливка и синяя рамка.
fn chip(c: &mut Canvas, ui: &mut Ui, id: Id, rc: Rect4, label: &str, selected: bool) {
    let st = state(ui, id, rc);
    let (fill, border, bw) = if selected {
        (C_ACCENT_SOFT, C_ACCENT, 2.0)
    } else if st.hot {
        (if st.down { C_DOWN } else { C_HOVER }, C_FIELD_HOT, 0.8)
    } else {
        (C_WHITE, C_FIELD_BORDER, 0.8)
    };
    c.boxed(rc, 10.0, fill, border, bw);
    if st.focus {
        focus_ring(c, rc, 10.0);
    }
    c.text(label, rc, Ts::Semi, if selected { C_ACCENT } else { T_MAIN }, Align::Center);
}

/// Числовое поле с единицей измерения справа, верхний край `y`.
fn number(c: &mut Canvas, ui: &mut Ui, field: Field, y: f32, unit: &str) {
    let id = Id::Num(field);
    let rc = (NUM_X, y, 84.0, FIELD_H);
    let st = state(ui, id, rc);
    let editing = ui.edit.as_ref().filter(|e| e.field == field).map(|e| (e.text.clone(), e.fresh));
    if editing.is_some() {
        c.boxed(rc, 6.0, C_WHITE, C_ACCENT, 2.0);
    } else {
        c.boxed(rc, 6.0, C_WHITE, if st.hot { C_FIELD_HOT } else { C_FIELD_BORDER }, 0.8);
        if st.focus {
            focus_ring(c, rc, 6.0);
        }
    }
    let value = match &editing {
        Some((text, fresh)) => {
            // ширина цифры Segoe UI 9 pt ≈ 6,6 логических px
            let tw = text.len() as f32 * 6.6;
            if *fresh {
                c.fill((NUM_X + 10.0, y + 6.0, tw, FIELD_H - 12.0), 1.0, C_SELECTION);
            } else {
                c.fill((NUM_X + 11.0 + tw, y + 7.0, 1.0, FIELD_H - 14.0), 0.0, T_MAIN);
            }
            text.clone()
        }
        None => field.value(&ui.settings).to_string(),
    };
    c.text(value, (NUM_X + 10.0, y, 68.0, FIELD_H), Ts::Body, T_MAIN, Align::Left);
    c.text(unit, (CX + CW - PADX - 36.0, y, 36.0, FIELD_H), Ts::Small, T_MUTED, Align::Left);
}

fn slider(c: &mut Canvas, ui: &mut Ui, id: Id, y: f32, t: f32) {
    let (x, w) = (SLIDER_X, SLIDER_W);
    let st = state(ui, id, (x - 8.0, y - 13.0, w + 16.0, 26.0));
    let active = st.hot || ui.drag == Some(id);
    c.fill((x - 2.0, y - 2.0, w + 4.0, 4.0), 2.0, C_TRACK_OFF);
    c.fill((x - 2.0, y - 2.0, w * t + 4.0, 4.0), 2.0, if active { C_ACCENT_HOVER } else { C_ACCENT });
    let kx = x + w * t;
    if st.focus {
        c.circle(kx, y, 12.5, C_ACCENT, 60.0);
    }
    c.circle(kx, y + 0.8, 9.0, [15.0, 23.0, 42.0], 45.0);
    c.circle(kx, y, 8.5, if active { C_ACCENT_HOVER } else { C_ACCENT }, 255.0);
    c.circle(kx, y, 5.5, C_WHITE, 255.0);
}

/// Фон превью «Стекла»: цветные «обои», чтобы была видна полупрозрачность.
fn glass_backdrop(w: u32, h: u32) -> Option<Pixmap> {
    let mut pix = Pixmap::new(w, h)?;
    for (i, p) in pix.data_mut().chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % w) as f32 / w as f32, (i as u32 / w) as f32 / h as f32);
        let c = render::mix([142.0, 182.0, 255.0], [222.0, 122.0, 248.0], x * 0.8 + y * 0.2);
        p.copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, 255]);
    }
    Some(pix)
}

/// Плитка стиля: круглая кнопка и капсула «идёт озвучка» на подложке, название под ними.
fn tile(c: &mut Canvas, ui: &mut Ui, style: Style, rc: Rect4, selected: bool) {
    let st = state(ui, Id::Style(style), rc);
    let (border, bw) = if selected {
        (C_ACCENT, 2.0)
    } else if st.hot {
        (C_FIELD_HOT, 0.8)
    } else {
        (C_FIELD_BORDER, 0.8)
    };
    c.boxed(rc, 10.0, if selected { C_ACCENT_SOFT } else { C_WHITE }, border, bw);
    if st.focus {
        focus_ring(c, rc, 10.0);
    }

    let k = c.k;
    let (x, y, w, h) = rc;
    let (px, py) = (((x + 8.0) * k).round(), ((y + 8.0) * k).round());
    let (pw, ph) = (((w - 16.0) * k).round(), ((h - 38.0) * k).round());
    let backdrop = if style == Style::Glass { glass_backdrop(c.pix.width(), c.pix.height()) } else { None };
    match &backdrop {
        Some(bd) => {
            let mut p = Paint::default();
            p.anti_alias = true;
            p.shader = Pattern::new(bd.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, Transform::identity());
            // градиент растянут на окно; сдвигаем, чтобы вся палитра попала в плитку
            p.shader.transform(Transform::from_row(pw / c.pix.width() as f32, 0.0, 0.0, ph / c.pix.height() as f32, px, py));
            render::fill_rrect(c.pix, px, py, pw, ph, 7.0 * k, &p);
        }
        None => render::fill_rrect(c.pix, px, py, pw, ph, 7.0 * k, &render::solid([240.0, 242.0, 246.0], 255.0)),
    }

    let m = Metrics::new(28.0, 0.8 * k);
    let gap = 9.0 * k;
    let x0 = px + (pw - (m.d + gap + m.pill_w)) / 2.0;
    let cy = py + ph / 2.0;
    let levels: [f32; LEVEL_BARS] = std::array::from_fn(|i| (0.25 + 0.7 * (i as f32 * 0.8).sin().abs()).min(1.0));
    for (mode, ox) in [(Mode::Idle, x0), (Mode::Playing, x0 + m.d + gap)] {
        let (ww, wh) = m.win_size(mode);
        let (wx, wy) = ((ox - m.pad).round() as i32, (cy - m.d / 2.0 - m.pad).round() as i32);
        let Some(mut wp) = Pixmap::new(ww as u32, wh as u32) else { continue };
        // «Стекло» берёт цвета подложки прямо из окна
        let crop = (style == Style::Glass)
            .then(|| tiny_skia::IntRect::from_xywh(wx.max(0), wy.max(0), ww as u32, wh as u32))
            .flatten()
            .and_then(|r| c.pix.as_ref().clone_rect(r));
        let frame = Frame {
            mode,
            t: 0.35,
            morph: if mode == Mode::Playing { 1.0 } else { 0.0 },
            hover: 0.0,
            press: 0.0,
            appear: 1.0,
            shake: 0.0,
            levels: &levels,
            style,
            backdrop: crop.as_ref(),
        };
        render::render(&mut wp, &m, &frame);
        c.pix.draw_pixmap(wx, wy, wp.as_ref(), &Default::default(), Transform::identity(), None);
    }
    let color = if selected { C_ACCENT } else { T_MAIN };
    c.text(style.title(), (x, y + h - 26.0, w, 22.0), Ts::Semi, color, Align::Center);
}

/// Рисует всё окно в `pix`, заполняет `ui.regions` и возвращает подписи для GDI.
pub(super) fn draw_ui(pix: &mut Pixmap, ui: &mut Ui, k: f32) -> Vec<TextItem> {
    ui.regions.clear();
    pix.fill(Color::from_rgba8(C_BG[0] as u8, C_BG[1] as u8, C_BG[2] as u8, 255));
    let mut c = Canvas { pix, k, texts: Vec::new() };

    c.fill((0.0, 0.0, SIDEBAR, WIN_H), 0.0, C_WHITE);
    c.fill((SIDEBAR - 1.0, 0.0, 1.0, WIN_H), 0.0, C_BORDER);
    render::draw_app_badge(c.pix, 35.0 * k, 35.0 * k, 30.0 * k);
    c.text("VoiceRead", (58.0, 20.0, 110.0, 30.0), Ts::Semi, T_MAIN, Align::Left);

    for i in 0..PAGES {
        let rc = (8.0, 76.0 + 40.0 * i as f32, SIDEBAR - 16.0, 36.0);
        let st = state(ui, Id::Nav(i), rc);
        let active = ui.page == i;
        if active {
            c.fill(rc, 8.0, C_ACCENT_SOFT);
            c.fill((rc.0, rc.1 + 9.0, 3.0, 18.0), 1.5, C_ACCENT);
        } else if st.hot {
            c.fill(rc, 8.0, C_HOVER);
        }
        if st.focus {
            focus_ring(&mut c, rc, 8.0);
        }
        let (ts, color) = if active { (Ts::Semi, C_ACCENT) } else { (Ts::Body, T_BODY) };
        c.text(nav_label(i), (rc.0 + 14.0, rc.1, rc.2 - 18.0, rc.3), ts, color, Align::Left);
    }

    c.text(nav_label(ui.page), (CX, 22.0, CW, 30.0), Ts::Title, T_MAIN, Align::Left);
    c.text(nav_sub(ui.page), (CX, 54.0, CW, 20.0), Ts::Body, T_MUTED, Align::Left);

    match ui.page {
        0 => page_voice(&mut c, ui),
        1 => page_button(&mut c, ui),
        _ => page_general(&mut c, ui),
    }

    // нижняя панель: обе кнопки справа, как «Отмена» и «Сохранить»
    c.hline(SIDEBAR, FOOT_Y - 12.0, WIN_W - SIDEBAR);
    let done = (WIN_W - 24.0 - 124.0, FOOT_Y, 124.0, 34.0);
    let reset = (done.0 - 10.0 - 100.0, FOOT_Y, 100.0, 34.0);

    let st = state(ui, Id::Reset, reset);
    let fill = if st.down { C_DOWN } else if st.hot { C_HOVER } else { C_WHITE };
    c.boxed(reset, 8.0, fill, C_BTN_BORDER, 0.8);
    if st.focus {
        focus_ring(&mut c, reset, 8.0);
    }
    c.text(tr(K::Reset), reset, Ts::Semi, T_MAIN, Align::Center);

    let st = state(ui, Id::Done, done);
    c.fill(done, 8.0, if st.down { C_ACCENT_DOWN } else if st.hot { C_ACCENT_HOVER } else { C_ACCENT });
    if st.focus {
        c.frame((done.0 + 2.0, done.1 + 2.0, done.2 - 4.0, done.3 - 4.0), 6.0, 1.6, C_WHITE);
    }
    c.text(tr(K::Done), done, Ts::Semi, C_WHITE, Align::Center);

    c.texts
}

fn page_voice(c: &mut Canvas, ui: &mut Ui) {
    let lw = CW - 2.0 * PADX;
    c.card(CARD_Y, 328.0);
    c.text(tr(K::Voice), (CX + PADX, CARD_Y + 16.0, lw, 18.0), Ts::Semi, T_MAIN, Align::Left);
    let voice = voice_title((ui.settings.voice as usize).min(VOICE_COUNT - 1));
    select(c, ui, Id::Voice, (CX + PADX, CARD_Y + 38.0, lw, FIELD_H), voice);
    c.hline(CX + PADX, CARD_Y + 84.0, lw);
    let vx = CX + CW - PADX - 80.0;

    c.row(CARD_Y + 96.0, tr(K::SpeedTitle), tr(K::SpeedDesc), 340.0);
    let value = format!("{}×", fmt_num(ui.settings.speed, 2));
    c.text(value, (vx, CARD_Y + 104.0, 80.0, 20.0), Ts::Semi, T_MAIN, Align::Right);
    slider(c, ui, Id::Speed, CARD_Y + 152.0, ((ui.settings.speed - 0.5) / 1.5).clamp(0.0, 1.0));

    c.row(CARD_Y + 172.0, tr(K::LivelinessTitle), tr(K::LivelinessDesc), 340.0);
    let value = fmt_num(ui.settings.noise_scale, 2);
    c.text(value, (vx, CARD_Y + 180.0, 80.0, 20.0), Ts::Semi, T_MAIN, Align::Right);
    slider(c, ui, Id::Noise, CARD_Y + 228.0, ui.settings.noise_scale.clamp(0.0, 1.0));

    c.row(CARD_Y + 248.0, tr(K::TempoTitle), tr(K::TempoDesc), 340.0);
    let value = fmt_num(ui.settings.noise_scale_w, 2);
    c.text(value, (vx, CARD_Y + 256.0, 80.0, 20.0), Ts::Semi, T_MAIN, Align::Right);
    slider(c, ui, Id::NoiseW, CARD_Y + 304.0, ui.settings.noise_scale_w.clamp(0.0, 1.0));

    let y = CARD_Y + 340.0;
    c.card(y, 126.0);
    c.row(y + 16.0, tr(K::HideTitle), tr(K::HideDesc), 250.0);
    number(c, ui, Field::Hide, y + 19.0, tr(K::UnitSec));
    c.hline(CX + PADX, y + 66.0, lw);
    let mut x = CX + PADX;
    for (i, (sec, _)) in CHIPS.iter().enumerate() {
        let w = if *sec == 0.0 { 112.0 } else { 64.0 };
        let selected = (ui.settings.auto_hide_sec - sec).abs() < 0.01;
        chip(c, ui, Id::Chip(i), (x, y + 78.0, w, 34.0), chip_label(i), selected);
        x += w + 8.0;
    }
}

fn page_button(c: &mut Canvas, ui: &mut Ui) {
    let lw = CW - 2.0 * PADX;
    c.card(CARD_Y, 144.0);
    c.row(CARD_Y + 10.0, tr(K::StyleTitle), tr(K::StyleDesc), lw);
    let tw = (lw - 20.0) / 3.0;
    for (i, style) in Style::ALL.into_iter().enumerate() {
        let rc = (CX + PADX + i as f32 * (tw + 10.0), CARD_Y + 50.0, tw, 84.0);
        tile(c, ui, style, rc, ui.settings.style == style);
    }

    let y = CARD_Y + 156.0;
    c.card(y, 186.0);
    c.row(y + 14.0, tr(K::SideTitle), tr(K::SideDesc), 240.0);
    let right = CX + CW - PADX;
    for (i, side) in [Side::Left, Side::Right].into_iter().enumerate() {
        let rc = (right - 176.0 + i as f32 * 92.0, y + 17.0, 84.0, 34.0);
        chip(c, ui, Id::Side(side), rc, side.title(), ui.settings.side == side);
    }
    c.hline(CX + PADX, y + 66.0, lw);
    let rows = [
        (Field::Size, tr(K::SizeTitle), tr(K::SizeDesc)),
        (Field::Offset, tr(K::OffsetTitle), tr(K::OffsetDesc)),
    ];
    for (j, (field, title, desc)) in rows.into_iter().enumerate() {
        let base = y + 74.0 + 52.0 * j as f32;
        c.row(base + 8.0, title, desc, NUM_X - CX - PADX - 8.0);
        number(c, ui, field, base + 11.0, "px");
    }

    // горячая клавиша — в самом низу раздела «Кнопка»
    let hy = y + 186.0 + 12.0;
    c.card(hy, 84.0);
    c.text(tr(K::HotkeyTitle), (CX + PADX, hy + 16.0, 200.0, 18.0), Ts::Semi, T_MAIN, Align::Left);
    let value = hotkey_title(&ui.settings.hotkey);
    select(c, ui, Id::Hotkey, (CX + PADX, hy + 38.0, 200.0, FIELD_H), &value);
    c.text(
        tr(K::HotkeyDesc),
        (CX + PADX + 214.0, hy + 36.0, lw - 214.0, 36.0),
        Ts::Small,
        T_MUTED,
        Align::Wrap,
    );
    c.text(
        tr(K::HotkeyHint),
        (CX, hy + 96.0, CW, 20.0),
        Ts::Small,
        T_MUTED,
        Align::Left,
    );
}

fn page_general(c: &mut Canvas, ui: &mut Ui) {
    let lw = CW - 2.0 * PADX;
    // как в VoiceType: карточка 60, поле 230×30 прижато вправо
    c.card(CARD_Y, 60.0);
    c.row(CARD_Y + 10.0, tr(K::LangTitle), tr(K::LangDesc), lw - 230.0 - 16.0);
    let lang = ui.settings.language.title();
    select(c, ui, Id::Language, (CX + CW - PADX - 230.0, CARD_Y + 15.0, 230.0, FIELD_H), lang);

    // карточка переключателя: 8 + 52 + 8, как `switch_rect` в VoiceType
    let y = CARD_Y + 74.0;
    c.card(y, 68.0);
    switch_row(
        c,
        ui,
        Id::Autostart,
        (CX + 1.0, y + 8.0, CW - 2.0, 52.0),
        tr(K::AutostartTitle),
        tr(K::AutostartDesc),
        ui.settings.autostart,
    );

    let hint_y = y + 84.0;
    c.text(tr(K::GeneralHint), (CX, hint_y, lw, 20.0), Ts::Small, T_MUTED, Align::Left);

    // сведения о программе (перенесены из раздела «Управление»)
    let about = hint_y + 32.0;
    c.card(about, 224.0);
    let version = format!("VoiceRead {}", env!("CARGO_PKG_VERSION"));
    let rows: [(String, &'static str); 4] = [
        (version, tr(K::AboutTagline)),
        (tr(K::AboutModel).to_string(), tr(K::AboutModelDesc)),
        (tr(K::AboutReading).to_string(), tr(K::AboutReadingDesc)),
        (tr(K::AboutSettingsFile).to_string(), "%LOCALAPPDATA%\\VoiceRead\\settings.txt"),
    ];
    for (i, (title, desc)) in rows.into_iter().enumerate() {
        let base = about + 8.0 + 52.0 * i as f32;
        if i > 0 {
            c.hline(CX + PADX, base, lw);
        }
        c.row(base + 8.0, &title, desc, lw);
    }
}

/// Строка-переключатель, как `ItemKind::Switch` в VoiceType: кликабельна и подсвечивается
/// (`C_HOVER`, радиус 8) при наведении на всю строку; тумблер 40×22 прижат к правому краю.
fn switch_row(c: &mut Canvas, ui: &mut Ui, id: Id, rc: Rect4, title: &str, desc: &str, on: bool) {
    let st = state(ui, id, rc);
    if st.hot {
        c.fill(rc, 8.0, C_HOVER);
    }
    if st.focus {
        focus_ring(c, rc, 8.0);
    }
    let (x, y, w, h) = rc;
    let text_w = w - PADX * 2.0 - 40.0 - 16.0;
    c.text(title, (x + PADX, y + 9.0, text_w, 18.0), Ts::Semi, T_MAIN, Align::Left);
    c.text(desc, (x + PADX, y + 27.0, text_w, 17.0), Ts::Small, T_MUTED, Align::Left);

    let (tw, th) = (40.0, 22.0);
    let tx = x + w - PADX - tw;
    let ty = y + (h - th) / 2.0;
    let track = match (on, st.hot) {
        (true, true) => C_ACCENT_HOVER,
        (true, false) => C_ACCENT,
        (false, true) => C_TRACK_OFF_HOVER,
        (false, false) => C_TRACK_OFF,
    };
    c.fill((tx, ty, tw, th), th / 2.0, track);
    let kr = th / 2.0 - 3.0;
    let kx = if on { tx + tw - th / 2.0 } else { tx + th / 2.0 };
    c.circle(kx, ty + th / 2.0 + 0.6, kr, [15.0, 23.0, 42.0], 40.0);
    c.circle(kx, ty + th / 2.0, kr, C_WHITE, 255.0);
}

/// Число с запятой или точкой в зависимости от языка интерфейса.
fn fmt_num(v: f32, dec: usize) -> String {
    let s = format!("{:.*}", dec, v);
    if i18n::current() == Lang::Ru { s.replace('.', ",") } else { s }
}

// ----------------------------------------------------------------------------- GDI: кадр с текстом
fn create_font(ts: Ts, k: f32) -> HFONT {
    let (pt, weight) = match ts {
        Ts::Body => (9.0, 400),
        Ts::Semi => (9.0, 600),
        Ts::Title => (17.0, 600),
        Ts::Small => (8.5, 400),
    };
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    // pt * dpi / 72, где dpi = 96 * k
    let height = -((pt * k * 96.0 / 72.0_f32).round() as i32);
    unsafe { CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY as u32, 0, face.as_ptr()) }
}

unsafe fn draw_texts(hdc: HDC, texts: &[TextItem], k: f32) {
    SetBkMode(hdc, 1); // TRANSPARENT
    for item in texts {
        let font = create_font(item.ts, k);
        let old = SelectObject(hdc, font as HGDIOBJ);
        let [r, g, b] = item.color;
        SetTextColor(hdc, (r as u32) | ((g as u32) << 8) | ((b as u32) << 16));
        let wide: Vec<u16> = item.text.encode_utf16().collect();
        let (x, y, w, h) = item.rect;
        let mut rc = RECT {
            left: (x * k).round() as i32,
            top: (y * k).round() as i32,
            right: ((x + w) * k).round() as i32,
            bottom: ((y + h) * k).round() as i32,
        };
        // DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS; для Wrap — DT_WORDBREAK
        let format = 0x800 // DT_NOPREFIX
            | match item.align {
                Align::Left => 0x20 | 0x4 | 0x8000,
                Align::Center => 0x20 | 0x4 | 0x1,
                Align::Right => 0x20 | 0x4 | 0x2,
                Align::Wrap => 0x10,
            };
        DrawTextW(hdc, wide.as_ptr(), wide.len() as i32, &mut rc, format);
        SelectObject(hdc, old);
        DeleteObject(font as HGDIOBJ);
    }
}

/// Готовый кадр (формы и текст) в DIB; `use_dc` получает DC с картинкой и её пиксели (BGRA).
pub(super) fn with_frame(ui: &mut Ui, k: f32, w: i32, h: i32, use_dc: impl FnOnce(HDC, &mut [u8])) {
    let Some(mut pix) = Pixmap::new(w as u32, h as u32) else { return };
    let texts = draw_ui(&mut pix, ui, k);
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut c_void = null_mut();
        let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
            for (px, out) in pix.data().chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                out.copy_from_slice(&[px[2], px[1], px[0], 255]);
            }
            draw_texts(dc, &texts, k);
            GdiFlush();
            use_dc(dc, dst);
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
    }
}
