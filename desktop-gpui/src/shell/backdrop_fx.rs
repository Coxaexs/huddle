//! The web's two theme backdrops, mounted behind the app by chat-shell-view.tsx: the Matrix digital
//! rain (components/matrix-rain.tsx, under the "matrix" theme) and the Star Wars starfield
//! (components/starfield.tsx, under "star-wars"). Painted on a GPUI canvas and redrawn every frame
//! while shown. Off under Eco mode, or when the "Profile & background particles" switch is off.

use std::cell::RefCell;
use std::time::Instant;

use gpui::{AnyElement, App, Bounds, Context, Hsla, IntoElement, Pixels, Rgba, TextRun, Window, canvas, fill, point, px, size, SharedString, prelude::*};

use crate::shell::Shell;

/// Starfield: depth units per second towards the viewer (starfield.tsx CRUISE).
const CRUISE: f32 = 0.012;
/// Starfield tints (starfield.tsx TINTS).
const TINTS: [[f32; 3]; 6] = [[255., 255., 255.], [255., 255., 255.], [255., 255., 255.], [206., 224., 255.], [180., 205., 255.], [255., 236., 200.]];
/// Rain: katakana, digits and a few symbols (matrix-rain.tsx GLYPHS).
const GLYPHS: &str = "ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾖﾗﾘﾙﾚﾛﾜﾝ0123456789:=*+-<>|¦";
/// Rain: the cell size, and one step of the web's 50 ms frame.
const CELL: f32 = 18.;
const RAIN_TICK: f32 = 0.05;
/// Rain: matrix.css sets the canvas to 28% opacity.
const RAIN_OPACITY: f32 = 0.28;
/// Rain: how many cells of trail to draw above each head (the rest have faded out).
const TRAIL: usize = 10;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Stars,
    Rain,
}

/// A small xorshift generator: the backdrop needs random numbers, not a crate.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

struct Star {
    x: f32,
    y: f32,
    z: f32,
    tint: [f32; 3],
    twinkle: f32,
}

/// Everything the animation remembers between frames.
struct Fx {
    w: f32,
    h: f32,
    last: Option<Instant>,
    rng: Rng,
    stars: Vec<Star>,
    scale: f32,
    spread: (f32, f32),
    /// Rain columns: (row of the head, rows per tick).
    cols: Vec<(f32, f32)>,
    acc: f32,
    tick: u32,
}

thread_local! {
    static FX: RefCell<Option<Fx>> = RefCell::new(None);
}

fn spawn(rng: &mut Rng, far: bool, spread: (f32, f32)) -> Star {
    let z = if far { 0.7 + rng.unit() * 0.3 } else { 0.06 + rng.unit() * 0.94 };
    let x = (rng.unit() * 2. - 1.) * spread.0 * z;
    let y = (rng.unit() * 2. - 1.) * spread.1 * z;
    let tint = TINTS[(rng.unit() * TINTS.len() as f32) as usize % TINTS.len()];
    let twinkle = rng.unit() * std::f32::consts::TAU;
    Star { x, y, z, tint, twinkle }
}

impl Fx {
    fn new() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        Fx { w: 0., h: 0., last: None, rng: Rng(seed | 1), stars: Vec::new(), scale: 1., spread: (1., 1.), cols: Vec::new(), acc: 0., tick: 0 }
    }

    /// Starts over for a new window size (the web does the same on resize).
    fn resize(&mut self, w: f32, h: f32) {
        self.w = w;
        self.h = h;
        self.scale = w.max(h) * 0.55;
        self.spread = (w / 2. / self.scale, h / 2. / self.scale);
        let count = ((w * h) / 2000.).round().clamp(160., 900.) as usize;
        let spread = self.spread;
        let rng = &mut self.rng;
        self.stars = (0..count).map(|_| spawn(rng, false, spread)).collect();
        let columns = (w / CELL).ceil() as usize;
        self.cols = (0..columns).map(|_| (rng.unit() * -60., 0.35 + rng.unit() * 0.75)).collect();
    }
}

/// Which backdrop to show now, if any: the theme's own, unless Eco mode or the particles switch is off.
fn kind() -> Option<Kind> {
    if crate::theme::eco() || !particles_on() {
        return None;
    }
    match crate::theme::active_theme().as_str() {
        "matrix" => Some(Kind::Rain),
        "star-wars" => Some(Kind::Stars),
        _ => None,
    }
}

/// `profileParticles` in the saved extras (settings.rs), on unless switched off.
fn particles_on() -> bool {
    dirs::config_dir()
        .map(|d| d.join("Hoffle Lite").join("extras.json"))
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<std::collections::HashMap<String, bool>>(&b).ok())
        .and_then(|m| m.get("profileParticles").copied())
        .unwrap_or(true)
}

fn rgba(c: [f32; 3], a: f32) -> Hsla {
    Hsla::from(Rgba { r: c[0] / 255., g: c[1] / 255., b: c[2] / 255., a: a.clamp(0., 1.) })
}

fn draw_stars(fx: &mut Fx, dt: f32, ox: f32, oy: f32, window: &mut Window) {
    let (w, h) = (fx.w, fx.h);
    let (cx, cy, scale, spread) = (w / 2., h / 2., fx.scale, fx.spread);
    let stars = &mut fx.stars;
    let rng = &mut fx.rng;
    for s in stars.iter_mut() {
        s.z -= CRUISE * dt;
        if s.z <= 0.02 {
            *s = spawn(rng, true, spread);
            continue;
        }
        let sx = cx + s.x / s.z * scale;
        let sy = cy + s.y / s.z * scale;
        if sx < -50. || sx > w + 50. || sy < -50. || sy > h + 50. {
            *s = spawn(rng, true, spread);
            continue;
        }
        let near = 1. - s.z;
        s.twinkle += dt * 2.2;
        let alpha = (0.4 + near * 0.75).min(1.) * (0.75 + s.twinkle.sin() * 0.25);
        let dot = 1. + near * near * 1.8;
        let bounds = Bounds::new(point(px(ox + sx - dot / 2.), px(oy + sy - dot / 2.)), size(px(dot), px(dot)));
        window.paint_quad(fill(bounds, rgba(s.tint, alpha)));
    }
}

fn draw_glyph(window: &mut Window, cx: &mut App, ch: char, x: f32, y: f32, color: Hsla) {
    let font = gpui::font(crate::theme::MONO_FONT);
    let run = TextRun { len: ch.len_utf8(), font, color, background_color: None, underline: None, strikethrough: None };
    let line = window.text_system().shape_line(SharedString::from(ch.to_string()), px(CELL - 3.), &[run], None);
    let _ = line.paint(point(px(x), px(y)), px(CELL), window, cx);
}

fn draw_rain(fx: &mut Fx, dt: f32, ox: f32, oy: f32, window: &mut Window, cx: &mut App) {
    let (w, h) = (fx.w, fx.h);
    // The web's canvas is filled with #000400 and then faded at 28% opacity.
    window.paint_quad(fill(Bounds::new(point(px(ox), px(oy)), size(px(w), px(h))), rgba([0., 4., 0.], RAIN_OPACITY)));

    // The web steps the rain every 50 ms; keep that rhythm whatever the frame rate.
    fx.acc += dt;
    while fx.acc >= RAIN_TICK {
        fx.acc -= RAIN_TICK;
        fx.tick = fx.tick.wrapping_add(1);
        let rng = &mut fx.rng;
        for col in fx.cols.iter_mut() {
            col.0 += col.1;
            if col.0 * CELL > h && rng.unit() > 0.975 {
                col.0 = rng.unit() * -20.;
                col.1 = 0.35 + rng.unit() * 0.75;
            }
        }
    }

    let chars: Vec<char> = GLYPHS.chars().collect();
    let pick = |i: usize, row: u32, tick: u32| chars[((i as u32).wrapping_mul(73_856_093) ^ row.wrapping_mul(19_349_663) ^ tick.wrapping_mul(83_492_791)) as usize % chars.len()];
    let head_color = rgba([216., 255., 228.], RAIN_OPACITY);
    for (i, &(row, speed)) in fx.cols.iter().enumerate() {
        if row < 0. {
            continue;
        }
        let head = row.floor();
        let x = ox + i as f32 * CELL;
        // The head: nearly white.
        draw_glyph(window, cx, pick(i, head as u32, fx.tick), x, oy + head * CELL, head_color);
        // The trail above it, in the theme's green, fading as the web's canvas fade does (0.88 per frame).
        for d in 1..=TRAIL {
            let r = head - d as f32;
            if r < 0. {
                break;
            }
            let alpha = 0.85 * 0.88f32.powf(d as f32 / speed);
            draw_glyph(window, cx, pick(i, r as u32, fx.tick), x, oy + r * CELL, rgba([0., 200., 80.], alpha * RAIN_OPACITY));
        }
    }
}

fn paint(kind: Kind, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let now = Instant::now();
    FX.with(|cell| {
        let mut slot = cell.borrow_mut();
        let fx = slot.get_or_insert_with(Fx::new);
        if fx.w != w || fx.h != h || fx.stars.is_empty() {
            fx.resize(w, h);
        }
        let dt = fx.last.map(|t| (now - t).as_secs_f32()).unwrap_or(0.).min(0.1);
        fx.last = Some(now);
        match kind {
            Kind::Stars => draw_stars(fx, dt, ox, oy, window),
            Kind::Rain => draw_rain(fx, dt, ox, oy, window, cx),
        }
    });
    // Keep drawing while shown.
    window.request_animation_frame();
}

impl Shell {
    /// The Matrix rain or the starfield, behind the whole app, for the themes that have one.
    pub(super) fn render_backdrop_fx(&self, _window: &Window, _cx: &mut Context<Self>) -> Option<AnyElement> {
        let kind = kind()?;
        Some(
            canvas(|_, _, _| {}, move |bounds, _, window, cx| paint(kind, bounds, window, cx))
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .into_any_element(),
        )
    }
}
