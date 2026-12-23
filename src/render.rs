//! Отрисовка плавающей кнопки: перенесена из VoiceType (круг -> капсула со «стоп» и волной), вместо микрофона — динамик.

use voiceread::envelope::LEVEL_BARS;
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder, Pattern,
    Pixmap, Point, Shader, SpreadMode, Stroke, Transform,
};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Idle,
    Busy,
    Playing,
    Error,
}

/// Оформление кнопки.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Style {
    /// Синяя «классика».
    #[default]
    Classic,
    /// Матовое стекло в духе Apple: полупрозрачно, минимально.
    Glass,
    /// Зелёная палитра с мятными акцентами.
    Green,
}

impl Style {
    pub fn from_config(s: &str) -> Style {
        match s {
            "glass" => Style::Glass,
            "green" | "sber" => Style::Green,
            _ => Style::Classic,
        }
    }
    pub fn config_name(self) -> &'static str {
        match self {
            Style::Classic => "classic",
            Style::Glass => "glass",
            Style::Green => "green",
        }
    }
    pub fn title(self) -> &'static str {
        crate::i18n::tr(match self {
            Style::Classic => crate::i18n::K::StyleClassic,
            Style::Glass => crate::i18n::K::StyleGlass,
            Style::Green => crate::i18n::K::StyleGreen,
        })
    }
    pub const ALL: [Style; 3] = [Style::Classic, Style::Glass, Style::Green];
}

/// Размеры кнопки в физических пикселях.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// Диаметр круглой кнопки.
    pub d: f32,
    /// Ширина капсулы (запись / распознавание).
    pub pill_w: f32,
    /// Поле вокруг фигуры под тень.
    pub pad: f32,
    /// Пикселей на логический пиксель (DPI / 96).
    pub s: f32,
}

impl Metrics {
    pub fn new(d_logical: f32, scale: f32) -> Metrics {
        let s = scale.clamp(0.5, 4.0);
        let d = (d_logical.clamp(28.0, 96.0) * s).round();
        Metrics {
            d,
            pill_w: (d * 3.7).round(),
            pad: (d * 0.26).round().max(6.0),
            s,
        }
    }

    /// Размер окна (в пикселях) для режима.
    pub fn win_size(&self, mode: Mode) -> (i32, i32) {
        let w = match mode {
            Mode::Playing | Mode::Busy => self.pill_w,
            _ => self.d,
        };
        ((w + 2.0 * self.pad) as i32, (self.d + 2.0 * self.pad) as i32)
    }
}

/// Мгновенное состояние анимации.
pub struct Frame<'a> {
    pub mode: Mode,
    /// Часы анимации, секунды.
    pub t: f32,
    /// 0 — круг, 1 — полностью развёрнутая капсула.
    pub morph: f32,
    /// 0..1 — курсор над кнопкой.
    pub hover: f32,
    /// 0..1 — кнопка нажата.
    pub press: f32,
    /// 0..1 — появление.
    pub appear: f32,
    /// Смещение по X в логических пикселях (дрожание в режиме ошибки).
    pub shake: f32,
    /// Недавние уровни звука 0..1, самый новый — последний.
    pub levels: &'a [f32],
    pub style: Style,
    /// Для стиля «Стекло»: размытый снимок экрана под окном (левый верхний угол совпадает с окном).
    pub backdrop: Option<&'a Pixmap>,
}

pub type Rgb = [f32; 3];

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn col(c: Rgb, a: f32) -> Color {
    Color::from_rgba8(
        c[0].round().clamp(0.0, 255.0) as u8,
        c[1].round().clamp(0.0, 255.0) as u8,
        c[2].round().clamp(0.0, 255.0) as u8,
        a.round().clamp(0.0, 255.0) as u8,
    )
}

pub fn solid(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(col(c, a));
    p.anti_alias = true;
    p
}

pub fn vgrad(y0: f32, y1: f32, top: Rgb, bot: Rgb, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    let shader: Option<Shader<'static>> = LinearGradient::new(
        Point::from_xy(0.0, y0),
        Point::from_xy(0.0, y1.max(y0 + 1.0)),
        vec![GradientStop::new(0.0, col(top, alpha)), GradientStop::new(1.0, col(bot, alpha))],
        SpreadMode::Pad,
        Transform::identity(),
    );
    match shader {
        Some(s) => p.shader = s,
        None => p.set_color(col(top, alpha)),
    }
    p
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn fill_rrect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, paint: &Paint) {
    if let Some(p) = rrect(x, y, w, h, r) {
        pix.fill_path(&p, paint, FillRule::Winding, Transform::identity(), None);
    }
}

pub fn stroke_rrect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, paint: &Paint) {
    if let Some(p) = rrect(x, y, w, h, r) {
        pix.stroke_path(&p, paint, &round_stroke(width), Transform::identity(), None);
    }
}

pub fn fill_circle(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, paint: &Paint) {
    if r <= 0.0 {
        return;
    }
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        pix.fill_path(&p, paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn round_stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }
}

pub fn stroke_circle(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, width: f32, paint: &Paint) {
    if r <= 0.0 {
        return;
    }
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        pix.stroke_path(&p, paint, &round_stroke(width), Transform::identity(), None);
    }
}

pub fn line(pix: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, paint: &Paint) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(p) = pb.finish() {
        pix.stroke_path(&p, paint, &round_stroke(width), Transform::identity(), None);
    }
}

/// Дуга окружности (углы в градусах, по часовой стрелке в экранных координатах).
fn arc_path(cx: f32, cy: f32, r: f32, start_deg: f32, sweep_deg: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let start = start_deg.to_radians();
    let sweep = sweep_deg.to_radians();
    let n = ((sweep.abs() / std::f32::consts::FRAC_PI_2).ceil() as usize).max(1);
    let step = sweep / n as f32;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    let mut a = start;
    pb.move_to(cx + r * a.cos(), cy + r * a.sin());
    for _ in 0..n {
        let b = a + step;
        let (x0, y0) = (cx + r * a.cos(), cy + r * a.sin());
        let (x3, y3) = (cx + r * b.cos(), cy + r * b.sin());
        pb.cubic_to(
            x0 - k * a.sin(),
            y0 + k * a.cos(),
            x3 + k * b.sin(),
            y3 - k * b.cos(),
            x3,
            y3,
        );
        a = b;
    }
    pb.finish()
}

fn stroke_arc(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, start: f32, sweep: f32, width: f32, paint: &Paint) {
    if let Some(p) = arc_path(cx, cy, r, start, sweep) {
        pix.stroke_path(&p, paint, &round_stroke(width), Transform::identity(), None);
    }
}

/// Мягкая тень: стопка расширяющихся полупрозрачных скруглённых прямоугольников.
fn shadow(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, s: f32, strength: f32) {
    let layers = 9;
    let dy = 1.6 * s;
    for i in 0..layers {
        let f = i as f32 / layers as f32;
        let e = i as f32 * 1.15 * s;
        let a = 30.0 * strength * (1.0 - f).powf(2.4);
        let paint = solid([15.0, 23.0, 42.0], a);
        fill_rrect(pix, x - e, y + dy - e, w + 2.0 * e, h + 2.0 * e, r + e, &paint);
    }
}

/// Иконка микрофона. `cx, cy` — центр, `h` — высота значка в пикселях.
fn draw_speaker(pix: &mut Pixmap, cx: f32, cy: f32, h: f32, color: Rgb, alpha: f32) {
    let d = h / 0.62;
    let p = solid(color, alpha);
    fill_rrect(pix, cx - 0.28 * d, cy - 0.085 * d, 0.13 * d, 0.17 * d, 0.035 * d, &p);
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 0.17 * d, cy - 0.085 * d);
    pb.line_to(cx + 0.03 * d, cy - 0.235 * d);
    pb.line_to(cx + 0.03 * d, cy + 0.235 * d);
    pb.line_to(cx - 0.17 * d, cy + 0.085 * d);
    pb.close();
    if let Some(path) = pb.finish() {
        pix.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
    }
    for r in [0.135_f32, 0.235] {
        stroke_arc(pix, cx + 0.03 * d, cy, r * d, -52.0, 104.0, 0.062 * d, &p);
    }
}

const WHITE: Rgb = [255.0, 255.0, 255.0];
const BLUE_TOP: Rgb = [96.0, 165.0, 250.0];
const BLUE_BOT: Rgb = [37.0, 99.0, 235.0];
const BLUE_TOP_HOVER: Rgb = [125.0, 183.0, 255.0];
const BLUE_BOT_HOVER: Rgb = [59.0, 123.0, 246.0];
const PILL_TOP: Rgb = [43.0, 52.0, 69.0];
const PILL_BOT: Rgb = [22.0, 28.0, 40.0];
const RED_TOP: Rgb = [252.0, 129.0, 129.0];
const RED_BOT: Rgb = [220.0, 38.0, 38.0];
const SLATE_TOP: Rgb = [100.0, 116.0, 139.0];
const SLATE_BOT: Rgb = [51.0, 65.0, 85.0];
const AMBER_TOP: Rgb = [252.0, 211.0, 77.0];
const AMBER_BOT: Rgb = [245.0, 158.0, 11.0];

/// Рисует один кадр в `pix` (размер = `m.win_size(mode)`); предыдущее содержимое стирается.
pub fn render(pix: &mut Pixmap, m: &Metrics, f: &Frame) {
    pix.fill(Color::TRANSPARENT);
    match f.style {
        Style::Classic => render_classic(pix, m, f),
        Style::Glass => render_glass(pix, m, f),
        Style::Green => render_green(pix, m, f),
    }
    apply_appear(pix, f.appear);
}

fn apply_appear(pix: &mut Pixmap, appear: f32) {
    if appear < 0.999 {
        let a = smooth(appear);
        for p in pix.data_mut() {
            *p = (*p as f32 * a) as u8;
        }
    }
}

fn render_classic(pix: &mut Pixmap, m: &Metrics, f: &Frame) {
    pix.fill(Color::TRANSPARENT);
    let s = m.s;
    let d = m.d;
    let pill = matches!(f.mode, Mode::Playing | Mode::Busy);

    let morph = if pill { smooth(f.morph) } else { 0.0 };
    let w0 = d + (m.pill_w - d) * morph;
    let k = (0.86 + 0.14 * smooth(f.appear)) * (1.0 + 0.05 * f.hover) * (1.0 - 0.07 * f.press);
    let (w, h) = (w0 * k, d * k);
    // Левый край фиксирован: «стоп» остаётся ровно там, где была кнопка микрофона.
    let shake = f.shake * s;
    let x = m.pad + (d - d * k) / 2.0 + shake;
    let y = m.pad + (d - h) / 2.0;
    let r = h / 2.0;
    let cy = y + r;

    shadow(pix, x, y, w, h, r, s, if pill { 1.15 } else { 1.0 });

    match f.mode {
        Mode::Idle | Mode::Error => {
            let (top, bot) = if f.mode == Mode::Error {
                (AMBER_TOP, AMBER_BOT)
            } else {
                (mix(BLUE_TOP, BLUE_TOP_HOVER, f.hover), mix(BLUE_BOT, BLUE_BOT_HOVER, f.hover))
            };
            let paint = vgrad(y, y + h, top, bot, 255.0);
            fill_circle(pix, x + r, cy, r, &paint);
            // стеклянная кромка
            stroke_circle(pix, x + r, cy, r - 0.6 * s, 1.1 * s, &solid(WHITE, 60.0));
            if f.mode == Mode::Error {
                let p = solid(WHITE, 255.0);
                line(pix, x + r, cy - 0.20 * h, x + r, cy + 0.04 * h, 0.095 * h, &p);
                fill_circle(pix, x + r, cy + 0.20 * h, 0.058 * h, &p);
            } else {
                draw_speaker(pix, x + r, cy, 0.50 * h, WHITE, 255.0);
            }
        }
        Mode::Playing | Mode::Busy => {
            // капсула
            fill_rrect(pix, x, y, w, h, r, &vgrad(y, y + h, PILL_TOP, PILL_BOT, 248.0));
            stroke_rrect(pix, x + 0.5 * s, y + 0.5 * s, w - s, h - s, r, 1.0 * s, &solid(WHITE, 28.0));

            let inset = 4.0 * s * k;
            let br = r - inset; // радиус левой круглой кнопки
            let bcx = x + r;
            if f.mode == Mode::Playing {
                // пульсирующее кольцо
                let ph = (f.t * 0.85) % 1.0;
                let grow = inset * 0.85 * ph;
                stroke_circle(pix, bcx, cy, br + grow, 1.6 * s, &solid(RED_TOP, 150.0 * (1.0 - ph)));
                fill_circle(pix, bcx, cy, br, &vgrad(y + inset, y + h - inset, RED_TOP, RED_BOT, 255.0));
                stroke_circle(pix, bcx, cy, br - 0.5 * s, 1.0 * s, &solid(WHITE, 55.0));
                // значок «стоп»
                let sq = 0.30 * h;
                fill_rrect(pix, bcx - sq / 2.0, cy - sq / 2.0, sq, sq, sq * 0.24, &solid(WHITE, 255.0));
            } else {
                fill_circle(pix, bcx, cy, br, &vgrad(y + inset, y + h - inset, SLATE_TOP, SLATE_BOT, 255.0));
                stroke_circle(pix, bcx, cy, br - 0.5 * s, 1.0 * s, &solid(WHITE, 40.0));
                let sr = br * 0.46;
                let sw = (2.4 * s).max(1.6);
                stroke_circle(pix, bcx, cy, sr, sw, &solid(WHITE, 55.0));
                stroke_arc(pix, bcx, cy, sr, (f.t * 430.0) % 360.0, 100.0, sw, &solid(WHITE, 255.0));
            }

            // волна справа
            let fade = smooth((morph - 0.55) / 0.45);
            if fade > 0.01 {
                let bx0 = x + h + 8.0 * s * k;
                let bx1 = x + w - 16.0 * s * k;
                let n = LEVEL_BARS;
                let pitch = (bx1 - bx0) / n as f32;
                if pitch > 1.0 {
                    let bw = (pitch * 0.5).max(1.6 * s);
                    let min_h = 0.085 * h;
                    let max_h = 0.62 * h;
                    for i in 0..n {
                        let amp = if f.mode == Mode::Playing {
                            // levels: самый новый — справа
                            let idx = f.levels.len() as isize - (n - i) as isize;
                            if idx >= 0 { f.levels[idx as usize] } else { 0.0 }
                        } else {
                            (0.30 + 0.22 * (f.t * 5.2 - i as f32 * 0.55).sin()).clamp(0.0, 1.0)
                        };
                        let taper = 0.62 + 0.38 * (std::f32::consts::PI * (i as f32 + 0.5) / n as f32).sin();
                        let a = (amp.clamp(0.0, 1.0).powf(0.75) * taper).clamp(0.0, 1.0);
                        let bh = min_h + a * (max_h - min_h);
                        let cx = bx0 + pitch * (i as f32 + 0.5);
                        let (color, alpha) = if f.mode == Mode::Playing {
                            (WHITE, (80.0 + 165.0 * (i as f32 + 1.0) / n as f32) * fade)
                        } else {
                            (BLUE_TOP, (120.0 + 100.0 * (0.5 + 0.5 * (f.t * 5.2 - i as f32 * 0.55).sin())) * fade)
                        };
                        line(pix, cx, cy - bh / 2.0 + bw / 2.0, cx, cy + bh / 2.0 - bw / 2.0, bw, &solid(color, alpha));
                    }
                }
            }
        }
    }

    // появление — ещё и прозрачность
    if f.appear < 0.999 {
        let a = smooth(f.appear);
        for p in pix.data_mut() {
            *p = (*p as f32 * a) as u8;
        }
    }
}const SB_TOP: Rgb = [92.0, 205.0, 104.0];
const SB_BOT: Rgb = [28.0, 150.0, 52.0];
const SB_DEEP: Rgb = [18.0, 120.0, 44.0];
const SB_LIME: Rgb = [190.0, 214.0, 60.0];
const SB_MINT: Rgb = [122.0, 214.0, 120.0];
const AMBER: Rgb = [255.0, 159.0, 10.0];

struct Geo {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    cy: f32,
    k: f32,
    s: f32,
    morph: f32,
}

fn geometry(m: &Metrics, f: &Frame) -> Geo {
    let s = m.s;
    let d = m.d;
    let pill = matches!(f.mode, Mode::Playing | Mode::Busy);
    let morph = if pill { smooth(f.morph) } else { 0.0 };
    let w0 = d + (m.pill_w - d) * morph;
    let k = (0.86 + 0.14 * smooth(f.appear)) * (1.0 + 0.05 * f.hover) * (1.0 - 0.07 * f.press);
    let (w, h) = (w0 * k, d * k);
    let x = m.pad + (d - d * k) / 2.0 + f.shake * s;
    let y = m.pad + (d - h) / 2.0;
    Geo { x, y, w, h, r: h / 2.0, cy: y + h / 2.0, k, s, morph }
}

fn fade_alpha(pix: &mut Pixmap, appear: f32) {
    if appear < 0.999 {
        let a = smooth(appear);
        for p in pix.data_mut() {
            *p = (*p as f32 * a) as u8;
        }
    }
}

/// Вертикальный градиент с разной прозрачностью на концах.
fn vgrad2(y0: f32, y1: f32, c0: Rgb, a0: f32, c1: Rgb, a1: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    let shader = LinearGradient::new(
        Point::from_xy(0.0, y0),
        Point::from_xy(0.0, y1.max(y0 + 1.0)),
        vec![GradientStop::new(0.0, col(c0, a0)), GradientStop::new(1.0, col(c1, a1))],
        SpreadMode::Pad,
        Transform::identity(),
    );
    match shader {
        Some(s) => p.shader = s,
        None => p.set_color(col(c0, a0)),
    }
    p
}

/// Столбики волны уровня звука (общий код для «Классики» и «Стекла»).
fn draw_level_bars(pix: &mut Pixmap, g: &Geo, f: &Frame, color: impl Fn(usize, usize, f32) -> (Rgb, f32)) {
    let fade = smooth((g.morph - 0.55) / 0.45);
    if fade <= 0.01 {
        return;
    }
    let (s, k) = (g.s, g.k);
    let bx0 = g.x + g.h + 8.0 * s * k;
    let bx1 = g.x + g.w - 16.0 * s * k;
    let n = LEVEL_BARS;
    let pitch = (bx1 - bx0) / n as f32;
    if pitch <= 1.0 {
        return;
    }
    let bw = (pitch * 0.5).max(1.6 * s);
    let (min_h, max_h) = (0.085 * g.h, 0.62 * g.h);
    for i in 0..n {
        let amp = if f.mode == Mode::Playing {
            let idx = f.levels.len() as isize - (n - i) as isize;
            if idx >= 0 { f.levels[idx as usize] } else { 0.0 }
        } else {
            (0.30 + 0.22 * (f.t * 5.2 - i as f32 * 0.55).sin()).clamp(0.0, 1.0)
        };
        let taper = 0.62 + 0.38 * (std::f32::consts::PI * (i as f32 + 0.5) / n as f32).sin();
        let a = (amp.clamp(0.0, 1.0).powf(0.75) * taper).clamp(0.0, 1.0);
        let bh = min_h + a * (max_h - min_h);
        let cx = bx0 + pitch * (i as f32 + 0.5);
        let wave = 0.5 + 0.5 * (f.t * 5.2 - i as f32 * 0.55).sin();
        let (c, alpha) = color(i, n, wave);
        line(pix, cx, g.cy - bh / 2.0 + bw / 2.0, cx, g.cy + bh / 2.0 - bw / 2.0, bw, &solid(c, alpha * fade));
    }
}

// ====================================================================== «Стекло»

/// Средняя яркость (0..1) участка снимка — по ней выбираем тёмный или светлый значок.
fn avg_luma(bd: &Pixmap, x: f32, y: f32, w: f32, h: f32) -> f32 {
    let (bw, bh) = (bd.width() as i32, bd.height() as i32);
    let (x0, y0) = ((x as i32).clamp(0, bw - 1), (y as i32).clamp(0, bh - 1));
    let (x1, y1) = (((x + w) as i32).clamp(x0 + 1, bw), ((y + h) as i32).clamp(y0 + 1, bh));
    let data = bd.data();
    let (mut sum, mut n) = (0.0f32, 0.0f32);
    let mut yy = y0;
    while yy < y1 {
        let mut xx = x0;
        while xx < x1 {
            let i = ((yy * bw + xx) * 4) as usize;
            sum += 0.2126 * data[i] as f32 + 0.7152 * data[i + 1] as f32 + 0.0722 * data[i + 2] as f32;
            n += 1.0;
            xx += 3;
        }
        yy += 3;
    }
    if n > 0.0 { sum / n / 255.0 } else { 0.8 }
}

fn render_glass(pix: &mut Pixmap, m: &Metrics, f: &Frame) {
    pix.fill(Color::TRANSPARENT);
    let g = geometry(m, f);
    let (s, x, y, w, h, r, cy) = (g.s, g.x, g.y, g.w, g.h, g.r, g.cy);
    let pill = matches!(f.mode, Mode::Playing | Mode::Busy);

    let lum = f.backdrop.map_or(0.85, |b| avg_luma(b, x, y, w, h));
    let light = lum > 0.52;
    let ink: Rgb = if light { [29.0, 29.0, 33.0] } else { [255.0, 255.0, 255.0] };

    shadow(pix, x, y, w, h, r, s, if light { 0.55 } else { 0.8 });

    // 1. размытый снимок экрана внутри формы
    let path = rrect(x, y, w, h, r);
    if let Some(p) = &path {
        match f.backdrop {
            Some(bd) => {
                let mut paint = Paint::default();
                paint.anti_alias = true;
                paint.shader = Pattern::new(bd.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, Transform::identity());
                pix.fill_path(p, &paint, FillRule::Winding, Transform::identity(), None);
            }
            None => pix.fill_path(p, &solid([232.0, 236.0, 244.0], 235.0), FillRule::Winding, Transform::identity(), None),
        }
        // 2. «молочная» вуаль: светлая поверх светлого фона, тёмная поверх тёмного
        let hv = f.hover * 0.25;
        let veil = if light {
            vgrad2(y, y + h, WHITE, 150.0 + 60.0 * hv, [240.0, 242.0, 248.0], 92.0 + 40.0 * hv)
        } else {
            vgrad2(y, y + h, [60.0, 64.0, 78.0], 120.0 + 40.0 * hv, [18.0, 20.0, 28.0], 112.0)
        };
        pix.fill_path(p, &veil, FillRule::Winding, Transform::identity(), None);
    }
    // 3. кромка: яркий верх, тонкий низ — «толщина» стекла
    let rim = vgrad2(y, y + h, WHITE, if light { 235.0 } else { 150.0 }, WHITE, if light { 70.0 } else { 36.0 });
    stroke_rrect(pix, x + 0.5 * s, y + 0.5 * s, w - s, h - s, r, 1.1 * s, &rim);
    // блик у верхней кромки
    let hl = solid(WHITE, if light { 170.0 } else { 70.0 });
    line(pix, x + r * 0.75, y + 2.2 * s, x + w - r * 0.75, y + 2.2 * s, 1.0 * s, &hl);

    let bcx = x + r;
    let inset = 4.0 * s * g.k;
    let br = r - inset;
    match f.mode {
        Mode::Idle => draw_speaker(pix, bcx, cy, 0.48 * h, ink, 235.0),
        Mode::Error => {
            fill_circle(pix, bcx, cy, br + inset * 0.4, &vgrad(y, y + h, [255.0, 196.0, 64.0], AMBER, 235.0));
            stroke_circle(pix, bcx, cy, br + inset * 0.4 - 0.5 * s, 1.0 * s, &solid(WHITE, 90.0));
            let p = solid(WHITE, 255.0);
            line(pix, bcx, cy - 0.20 * h, bcx, cy + 0.04 * h, 0.095 * h, &p);
            fill_circle(pix, bcx, cy, 0.0, &p);
            fill_circle(pix, bcx, cy + 0.20 * h, 0.058 * h, &p);
        }
        Mode::Playing | Mode::Busy => {
            if f.mode == Mode::Playing {
                let ph = (f.t * 0.85) % 1.0;
                stroke_circle(pix, bcx, cy, br + inset * 0.85 * ph, 1.5 * s, &solid([255.0, 69.0, 58.0], 140.0 * (1.0 - ph)));
                fill_circle(pix, bcx, cy, br, &vgrad(y + inset, y + h - inset, [255.0, 112.0, 102.0], [255.0, 59.0, 48.0], 242.0));
                stroke_circle(pix, bcx, cy, br - 0.5 * s, 1.0 * s, &solid(WHITE, 90.0));
                let sq = 0.28 * h;
                fill_rrect(pix, bcx - sq / 2.0, cy - sq / 2.0, sq, sq, sq * 0.28, &solid(WHITE, 255.0));
            } else {
                fill_circle(pix, bcx, cy, br, &solid(ink, if light { 18.0 } else { 30.0 }));
                let sr = br * 0.46;
                let sw = (2.0 * s).max(1.4);
                stroke_circle(pix, bcx, cy, sr, sw, &solid(ink, 50.0));
                stroke_arc(pix, bcx, cy, sr, (f.t * 430.0) % 360.0, 100.0, sw, &solid(ink, 235.0));
            }
            if f.mode == Mode::Playing {
                draw_level_bars(pix, &g, f, |i, n, _| (ink, 70.0 + 165.0 * (i as f32 + 1.0) / n as f32));
            } else {
                draw_level_bars(pix, &g, f, |_, _, wave| (ink, 90.0 + 130.0 * wave));
            }
        }
    }
    let _ = pill;
    fade_alpha(pix, f.appear);
}

// ====================================================================== «Зелёный»

fn shadow_tint(pix: &mut Pixmap, g: &Geo, tint: Rgb, strength: f32) {
    let layers = 9;
    let dy = 1.8 * g.s;
    for i in 0..layers {
        let fr = i as f32 / layers as f32;
        let e = i as f32 * 1.2 * g.s;
        let a = 34.0 * strength * (1.0 - fr).powf(2.2);
        fill_rrect(pix, g.x - e, g.y + dy - e, g.w + 2.0 * e, g.h + 2.0 * e, g.r + e, &solid(tint, a));
    }
}

/// Плавные «живые» волны (три наложенных синусоиды) между x0 и x1.
fn draw_green_waves(pix: &mut Pixmap, g: &Geo, x0: f32, x1: f32, amp: f32, t: f32, alpha: f32) {
    if x1 - x0 < 8.0 {
        return;
    }
    let max_a = g.h * 0.30;
    let waves: [(Rgb, f32, f32, f32, f32); 3] = [
        (SB_DEEP, 1.00, 1.7, 1.00, 0.0),
        (SB_MINT, 0.75, 2.4, -1.35, 1.3),
        (SB_LIME, 0.55, 3.1, 1.80, 2.6),
    ];
    for (c, am, freq, speed, phase) in waves {
        let mut pb = PathBuilder::new();
        let steps = ((x1 - x0) / (2.0 * g.s)).max(8.0) as usize;
        for i in 0..=steps {
            let u = i as f32 / steps as f32;
            let env = (std::f32::consts::PI * u).sin().max(0.0).powf(1.15);
            let ang = std::f32::consts::TAU * freq * u + t * speed * 3.0 + phase;
            let px = x0 + (x1 - x0) * u;
            let py = g.cy + max_a * amp * am * env * ang.sin();
            if i == 0 { pb.move_to(px, py) } else { pb.line_to(px, py) }
        }
        if let Some(p) = pb.finish() {
            let a = if c == SB_DEEP { 235.0 } else { 190.0 };
            pix.stroke_path(&p, &solid(c, a * alpha), &round_stroke(2.1 * g.s), Transform::identity(), None);
        }
    }
}

fn render_green(pix: &mut Pixmap, m: &Metrics, f: &Frame) {
    pix.fill(Color::TRANSPARENT);
    let g = geometry(m, f);
    let (s, x, y, w, h, r, cy) = (g.s, g.x, g.y, g.w, g.h, g.r, g.cy);
    let pill = matches!(f.mode, Mode::Playing | Mode::Busy);
    let bcx = x + r;
    let inset = 4.0 * s * g.k;
    let br = r - inset;

    if pill {
        shadow_tint(pix, &g, [20.0, 90.0, 40.0], 0.8);
        fill_rrect(pix, x, y, w, h, r, &vgrad(y, y + h, [255.0, 255.0, 255.0], [240.0, 247.0, 242.0], 252.0));
        stroke_rrect(pix, x + 0.5 * s, y + 0.5 * s, w - s, h - s, r, 1.0 * s, &solid([200.0, 222.0, 207.0], 255.0));
        if f.mode == Mode::Playing {
            let ph = (f.t * 0.85) % 1.0;
            stroke_circle(pix, bcx, cy, br + inset * 0.85 * ph, 1.6 * s, &solid(SB_MINT, 170.0 * (1.0 - ph)));
            fill_circle(pix, bcx, cy, br, &vgrad(y + inset, y + h - inset, SB_TOP, SB_BOT, 255.0));
            stroke_circle(pix, bcx, cy, br - 0.5 * s, 1.0 * s, &solid(WHITE, 70.0));
            let sq = 0.30 * h;
            fill_rrect(pix, bcx - sq / 2.0, cy - sq / 2.0, sq, sq, sq * 0.26, &solid(WHITE, 255.0));
        } else {
            fill_circle(pix, bcx, cy, br, &solid([224.0, 242.0, 228.0], 255.0));
            let sr = br * 0.46;
            let sw = (2.4 * s).max(1.6);
            stroke_circle(pix, bcx, cy, sr, sw, &solid(SB_MINT, 120.0));
            stroke_arc(pix, bcx, cy, sr, (f.t * 430.0) % 360.0, 100.0, sw, &solid(SB_BOT, 255.0));
        }
        let fade = smooth((g.morph - 0.55) / 0.45);
        let wx0 = x + h + 6.0 * s * g.k;
        let wx1 = x + w - 14.0 * s * g.k;
        let amp = if f.mode == Mode::Playing {
            let n = f.levels.len();
            let l = |i: usize| if n > i { f.levels[n - 1 - i] } else { 0.0 };
            (0.12 + 0.95 * (l(0) * 0.5 + l(1) * 0.3 + l(2) * 0.2)).clamp(0.12, 1.0)
        } else {
            0.45 + 0.20 * (f.t * 2.4).sin()
        };
        draw_green_waves(pix, &g, wx0, wx1, amp, f.t, fade);
    } else {
        let (top, bot, glow) = if f.mode == Mode::Error {
            ([255.0, 196.0, 64.0], AMBER, [200.0, 120.0, 10.0])
        } else {
            (SB_TOP, SB_BOT, [20.0, 110.0, 44.0])
        };
        shadow_tint(pix, &g, glow, 0.9 + 0.5 * f.hover);
        fill_circle(pix, bcx, cy, r, &vgrad(y, y + h, top, bot, 255.0));
        // лаймовая «подсветка» снизу-справа — отсылка к градиенту бренда
        if f.mode != Mode::Error {
            fill_circle(pix, bcx + 0.34 * r, cy + 0.42 * r, 0.62 * r, &solid(SB_LIME, 26.0 + 22.0 * f.hover));
        }
        stroke_circle(pix, bcx, cy, r - 0.6 * s, 1.1 * s, &solid(WHITE, 75.0));
        if f.mode == Mode::Error {
            let p = solid(WHITE, 255.0);
            line(pix, bcx, cy - 0.20 * h, bcx, cy + 0.04 * h, 0.095 * h, &p);
            fill_circle(pix, bcx, cy + 0.20 * h, 0.058 * h, &p);
        } else {
            draw_speaker(pix, bcx, cy, 0.50 * h, WHITE, 255.0);
        }
    }
    fade_alpha(pix, f.appear);
}

// ====================================================================== снимок фона для стекла

/// Значок программы для окна настроек: синий круг с динамиком, без тени.
pub fn draw_app_badge(pix: &mut Pixmap, cx: f32, cy: f32, d: f32) {
    let r = d / 2.0;
    fill_circle(pix, cx, cy, r, &vgrad(cy - r, cy + r, BLUE_TOP, BLUE_BOT, 255.0));
    draw_speaker(pix, cx, cy, 0.50 * d, WHITE, 255.0);
}

/// Иконка для трея (RGBA, size x size).
pub fn tray_icon_rgba(size: u32) -> Vec<u8> {
    let mut pix = match Pixmap::new(size, size) {
        Some(p) => p,
        None => return vec![0; (size * size * 4) as usize],
    };
    let side = size as f32;
    let d = (side * 0.86).round();
    let m = Metrics {
        d,
        pad: (side - d) / 2.0,
        s: 1.0,
        pill_w: d,
    };
    let f = Frame {
        mode: Mode::Idle,
        t: 0.0,
        hover: 0.0,
        press: 0.0,
        appear: 1.0,
        shake: 0.0,
        style: Style::Classic,
        levels: &[],
        morph: 0.0,
        backdrop: None,
    };
    render(&mut pix, &m, &f);
    pix.data().to_vec()
}
