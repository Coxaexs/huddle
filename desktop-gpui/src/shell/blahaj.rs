//! The desktop buddy (components/blahaj-buddy.tsx, theme CSS `.blahaj-buddy` / `.companion-*`): an
//! opt-in pet that floats at the bottom right (drag it anywhere), with a card of its own: Talk (boops
//! and thoughts), Focus (a break timer) and Tools (dice, coin, a scratchpad). Off until Settings →
//! Appearance → Extras switches it on; it goes to sleep from its own card and leaves a wake pill.
//!
//! The pill and its animal are one SVG painted by resvg every frame (float, squish, flapping fins),
//! because gpui cannot rotate a box. The animals themselves are tools/export-buddy.py's output.

use crate::i18n::{t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::textarea::{AreaEvent, TextArea};
use crate::theme::{MONO_FONT, Theme, mix};
use crate::ui;
use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, MouseButton, Subscription, Window, div, prelude::*, px, rgb};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::Shell;

// ---------- companions ----------

struct Companion {
    id: &'static str,
    name: &'static str,
    badge: &'static str,
    special_name: &'static str,
    special_desc: &'static str,
    particle: &'static str,
    /// The i18n key prefix and how many thoughts it has.
    thoughts: (&'static str, usize),
    sound: &'static str,
}

const COMPANIONS: [Companion; 8] = [
    Companion { id: "cozy", name: "Blåhaj", badge: "buddy.cozy.badge", special_name: "buddy.cozy.specialName", special_desc: "buddy.cozy.specialDesc", particle: "♥", thoughts: ("buddy.cozy.d", 9), sound: "chime" },
    Companion { id: "vampire", name: "Vlad", badge: "buddy.vampire.badge", special_name: "buddy.vampire.specialName", special_desc: "buddy.vampire.specialDesc", particle: "🦇", thoughts: ("buddy.vampire.d", 8), sound: "bell" },
    Companion { id: "matrix", name: "Unit-01", badge: "buddy.matrix.badge", special_name: "buddy.matrix.specialName", special_desc: "buddy.matrix.specialDesc", particle: "01", thoughts: ("buddy.matrix.d", 8), sound: "digital" },
    Companion { id: "dark-academia", name: "Archimedes", badge: "buddy.darkAcademia.badge", special_name: "buddy.darkAcademia.specialName", special_desc: "buddy.darkAcademia.specialDesc", particle: "✦", thoughts: ("buddy.darkAcademia.d", 8), sound: "quill" },
    Companion { id: "cyberpunk", name: "Byte", badge: "buddy.cyberpunk.badge", special_name: "buddy.cyberpunk.specialName", special_desc: "buddy.cyberpunk.specialDesc", particle: "⚡", thoughts: ("buddy.cyberpunk.d", 6), sound: "digital" },
    Companion { id: "amber", name: "Ember", badge: "buddy.amber.badge", special_name: "buddy.amber.specialName", special_desc: "buddy.amber.specialDesc", particle: "🔥", thoughts: ("buddy.amber.d", 4), sound: "chime" },
    Companion { id: "midnight", name: "Luna", badge: "buddy.midnight.badge", special_name: "buddy.midnight.specialName", special_desc: "buddy.midnight.specialDesc", particle: "⋆", thoughts: ("buddy.midnight.d", 4), sound: "chime" },
    Companion { id: "msn", name: "Clippy", badge: "buddy.msn.badge", special_name: "buddy.msn.specialName", special_desc: "buddy.msn.specialDesc", particle: "📎", thoughts: ("buddy.msn.d", 7), sound: "chime" },
];

/// COMPANIONS[themeId] || COMPANIONS.cozy (msn-dark is Clippy too).
fn companion(theme: &str) -> &'static Companion {
    let id = if theme.starts_with("msn") { "msn" } else { theme };
    COMPANIONS.iter().find(|c| c.id == id).unwrap_or(&COMPANIONS[0])
}

/// How the pill looks per theme: gradient angle and stops, border, outer glows and the inset glow.
struct Pill {
    angle: f32,
    from: (u32, f32),
    to: (u32, f32),
    border: (u32, f32),
    outer: &'static [(f32, f32, f32, u32, f32)],
    /// Inset: dy, blur, colour, alpha.
    inset: Option<(f32, f32, u32, f32)>,
}

fn pill(id: &str) -> Pill {
    match id {
        "vampire" => Pill { angle: 145., from: (0x18090f, 1.), to: (0x3a0815, 1.), border: (0xc8102e, 1.), outer: &[(0., 10., 28., 0xc8102e, 0.45)], inset: Some((0., 10., 0xc8102e, 0.35)) },
        "matrix" => Pill { angle: 145., from: (0x001205, 1.), to: (0x00280b, 1.), border: (0x00ff66, 1.), outer: &[(0., 0., 24., 0x00ff66, 0.4)], inset: Some((0., 10., 0x00ff66, 0.3)) },
        "dark-academia" => Pill { angle: 145., from: (0x1c140c, 1.), to: (0x332415, 1.), border: (0xc9a45c, 1.), outer: &[(0., 10., 28., 0x000000, 0.6)], inset: Some((0., 12., 0xc9a45c, 0.25)) },
        "cyberpunk" => Pill { angle: 145., from: (0x0c0c13, 1.), to: (0x181826, 1.), border: (0xfcee0a, 1.), outer: &[(0., 0., 24., 0xfcee0a, 0.38)], inset: Some((0., 12., 0x00f0ff, 0.3)) },
        "amber" => Pill { angle: 145., from: (0x1a120a, 1.), to: (0x382414, 1.), border: (0xe0a56a, 1.), outer: &[(0., 10., 26., 0xe0a56a, 0.45)], inset: None },
        "midnight" => Pill { angle: 145., from: (0x090e1a, 1.), to: (0x162035, 1.), border: (0x3b82f6, 1.), outer: &[(0., 10., 28., 0x3b82f6, 0.45)], inset: None },
        "msn" => Pill { angle: 180., from: (0x3a82ee, 1.), to: (0x104bad, 1.), border: (0x99c2f8, 1.), outer: &[(0., 10., 24., 0x1c5ec6, 0.5)], inset: None },
        _ => Pill { angle: 145., from: (0x5bcffa, 0.95), to: (0xf5abb9, 0.95), border: (0xffffff, 0.7), outer: &[(0., 10., 28., 0x141e37, 0.35)], inset: Some((2., 4., 0xffffff, 0.5)) },
    }
}

fn art(id: &str) -> Option<String> {
    let name = format!("images/buddy-{id}.svg");
    crate::assets::ASSETS.iter().find(|(p, _)| *p == name).map(|(_, b)| String::from_utf8_lossy(b).into_owned())
}

// ---------- state ----------

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Tab {
    #[default]
    Talk,
    Timer,
    Tools,
}

struct Drag {
    start: (f32, f32),
    initial: (f32, f32),
    moved: bool,
}

pub(super) struct Buddy {
    loaded: bool,
    enabled: bool,
    pos: Option<(f32, f32)>,
    drag: Option<Drag>,
    open: bool,
    opened_at: Instant,
    tab: Tab,
    thought: usize,
    boops: u32,
    booping: Option<Instant>,
    muted: bool,
    sleep_dock: bool,
    hover: bool,
    started: Instant,
    /// Dev: HOFFLE_DEV_BUDDY_AT=<s> holds the animations at that moment.
    frozen: Option<f32>,
    anim_running: bool,
    timer_seconds: u32,
    timer_total: u32,
    timer_running: bool,
    timer_alert: String,
    timer_gen: u64,
    dice_result: Option<i64>,
    dice_type: String,
    rolling: bool,
    roll_gen: u64,
    coin: Option<String>,
    flipping: bool,
    copied: bool,
    memo: String,
    custom: Option<Entity<TextInput>>,
    memo_box: Option<Entity<TextArea>>,
    subs: Vec<Subscription>,
}

impl Default for Buddy {
    fn default() -> Self {
        Self {
            loaded: false,
            enabled: false,
            pos: None,
            drag: None,
            open: false,
            opened_at: Instant::now(),
            tab: Tab::Talk,
            thought: 0,
            boops: 0,
            booping: None,
            muted: false,
            sleep_dock: false,
            hover: false,
            started: Instant::now(),
            frozen: None,
            anim_running: false,
            timer_seconds: 25 * 60,
            timer_total: 25 * 60,
            timer_running: false,
            timer_alert: String::new(),
            timer_gen: 0,
            dice_result: None,
            dice_type: "d20".into(),
            rolling: false,
            roll_gen: 0,
            coin: None,
            flipping: false,
            copied: false,
            memo: String::new(),
            custom: None,
            memo_box: None,
            subs: Vec::new(),
        }
    }
}

// ---------- persistence: huddle-blahaj (extras.json "buddy"), huddle-buddy-sound / -boops / -memo / -pos (buddy.json) ----------

fn config(file: &str) -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join(file))
}

fn read_json(file: &str) -> Value {
    config(file).and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

fn write_json(file: &str, value: &Value) {
    if let Some(path) = config(file) {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, serde_json::to_vec(value).unwrap_or_default());
    }
}

/// Merges one field into buddy.json.
fn save_field(key: &str, value: Value) {
    let mut all = read_json("buddy.json");
    if !all.is_object() {
        all = json!({});
    }
    all[key] = value;
    write_json("buddy.json", &all);
}

fn save_enabled(on: bool) {
    let mut all = read_json("extras.json");
    if !all.is_object() {
        all = json!({});
    }
    all["buddy"] = json!(on);
    write_json("extras.json", &all);
}

// ---------- animation maths ----------

/// cubic-bezier(x1, y1, x2, y2) at x.
fn bez(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    let curve = |a: f32, b: f32, t: f32| 3. * a * t * (1. - t) * (1. - t) + 3. * b * t * t * (1. - t) + t * t * t;
    let mut t = x;
    for _ in 0..8 {
        let dx = curve(x1, x2, t) - x;
        let d = 3. * x1 * (1. - t) * (1. - t) + 6. * (x2 - x1) * t * (1. - t) + 3. * (1. - x2) * t * t;
        if d.abs() < 1e-5 {
            break;
        }
        t = (t - dx / d).clamp(0., 1.);
    }
    curve(y1, y2, t)
}

fn ease_in_out(x: f32) -> f32 {
    bez(0.42, 0., 0.58, 1., x)
}

fn ease_out(x: f32) -> f32 {
    bez(0., 0., 0.58, 1., x)
}

/// 0 → 1 → 0 over `period` seconds, each half eased: the web's `0%, 100% {…} 50% {…}` keyframes.
fn there_and_back(t: f32, period: f32) -> f32 {
    let p = (t % period) / period;
    if p < 0.5 { ease_in_out(p * 2.) } else { ease_in_out(2. - p * 2.) }
}

/// What the avatar is doing: offset up (px), rotation (deg), scale x/y.
struct Pose {
    dy: f32,
    rot: f32,
    sx: f32,
    sy: f32,
}

impl Buddy {
    fn clock(&self) -> f32 {
        self.frozen.unwrap_or_else(|| self.started.elapsed().as_secs_f32())
    }

    /// companion-float, or companion-squish for the 0.55 s after a boop (the float starts over after).
    fn pose(&self) -> Pose {
        let mut origin = 0.;
        if let Some(b) = self.booping {
            let since = b.elapsed().as_secs_f32();
            let began = self.clock() - since.min(self.clock());
            if since < 0.55 {
                let p = since / 0.55;
                let lerp = |a: f32, b: f32, x: f32| a + (b - a) * ease_out(x);
                let (sx, sy, rot) = if p < 0.3 {
                    (lerp(1., 1.18, p / 0.3), lerp(1., 0.82, p / 0.3), lerp(0., 4., p / 0.3))
                } else if p < 0.6 {
                    (lerp(1.18, 0.92, (p - 0.3) / 0.3), lerp(0.82, 1.1, (p - 0.3) / 0.3), lerp(4., -3., (p - 0.3) / 0.3))
                } else {
                    (lerp(0.92, 1., (p - 0.6) / 0.4), lerp(1.1, 1., (p - 0.6) / 0.4), lerp(-3., 0., (p - 0.6) / 0.4))
                };
                return Pose { dy: 0., rot, sx, sy };
            }
            if since < 0.6 {
                return Pose { dy: 0., rot: 0., sx: 1., sy: 1. };
            }
            origin = began + 0.6;
        }
        let v = there_and_back((self.clock() - origin).max(0.), 3.5);
        Pose { dy: -8. * v, rot: -4. + 6. * v, sx: 1., sy: 1. }
    }

    fn animated(&self) -> bool {
        !crate::theme::eco() && self.frozen.is_none()
    }
}

// ---------- the picture ----------

const PAD: f32 = 14.;
const W: f32 = 74.;
const H: f32 = 60.;

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

/// The pill with its animal, as one SVG.
fn pill_svg(id: &str, pose: &Pose, flipper: f32, wing: f32, hover: bool) -> Option<String> {
    let look = pill(id);
    let mut animal = art(id)?;
    animal = animal.replace("width=\"72\" height=\"56\"", "x=\"8\" y=\"7\" width=\"58\" height=\"46\"");
    animal = animal.replace("<g data-anim=\"flipper\">", &format!("<g transform=\"rotate({flipper:.2} 40 33)\">"));
    animal = animal.replace("<g data-anim=\"wing-left\">", &format!("<g transform=\"rotate({wing:.2} 24 30)\">"));
    animal = animal.replace("<g data-anim=\"wing-right\">", &format!("<g transform=\"rotate({:.2} 48 30)\">", -wing));
    // linear-gradient(angle): the line through the centre that reaches the corners.
    let rad = look.angle.to_radians();
    let (dx, dy) = (rad.sin(), -rad.cos());
    let len = (W * dx).abs() + (H * dy).abs();
    let (x1, y1, x2, y2) = (W / 2. - dx * len / 2., H / 2. - dy * len / 2., W / 2. + dx * len / 2., H / 2. + dy * len / 2.);
    let inset = look.inset.map(|(dy, blur, color, alpha)| {
        format!(
            "<g clip-path=\"url(#inner)\"><path fill-rule=\"evenodd\" fill=\"{}\" fill-opacity=\"{alpha}\" filter=\"url(#blur)\" transform=\"translate(0 {dy})\" d=\"M-60 -60 H134 V120 H-60 Z M30 2.5 H44 A27.5 27.5 0 0 1 44 57.5 H30 A27.5 27.5 0 0 1 30 2.5 Z\"/></g>",
            hex(color)
        )
        .replace("filter=\"url(#blur)\"", &format!("filter=\"url(#blur{})\"", (blur * 10.) as i32))
    });
    let blur = look.inset.map(|(_, b, _, _)| b).unwrap_or(0.);
    let (cw, ch) = (W + 2. * PAD, H + 2. * PAD);
    Some(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{cw}" height="{ch}" viewBox="0 0 {cw} {ch}">
<defs>
<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"><stop offset="0" stop-color="{c1}" stop-opacity="{a1}"/><stop offset="1" stop-color="{c2}" stop-opacity="{a2}"/></linearGradient>
<clipPath id="inner"><rect x="2.5" y="2.5" width="69" height="55" rx="27.5"/></clipPath>
<filter id="ds" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="2" stdDeviation="2" flood-color="#000" flood-opacity="0.18"/></filter>
<filter id="blur{key}" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="{sd}"/></filter>
<filter id="br"><feComponentTransfer><feFuncR type="linear" slope="1.08"/><feFuncG type="linear" slope="1.08"/><feFuncB type="linear" slope="1.08"/></feComponentTransfer></filter>
</defs>
<g transform="translate({cx} {cy}) rotate({rot}) scale({sx} {sy}) translate(-37 -30)"{bright}>
<rect width="{W}" height="{H}" rx="30" fill="url(#g)"/>
{inset}
<rect x="1.25" y="1.25" width="71.5" height="57.5" rx="28.75" fill="none" stroke="{bc}" stroke-opacity="{ba}" stroke-width="2.5"/>
<g filter="url(#ds)">{animal}</g>
</g>
</svg>"##,
        c1 = hex(look.from.0),
        a1 = look.from.1,
        c2 = hex(look.to.0),
        a2 = look.to.1,
        key = (blur * 10.) as i32,
        sd = blur / 2.,
        cx = PAD + 37.,
        cy = PAD + 30.,
        rot = pose.rot,
        sx = pose.sx,
        sy = pose.sy,
        bright = if hover { " filter=\"url(#br)\"" } else { "" },
        inset = inset.unwrap_or_default(),
        bc = hex(look.border.0),
        ba = look.border.1,
    ))
}

fn pill_picture(id: &str, pose: &Pose, flipper: f32, wing: f32, hover: bool, scale: f32) -> Option<Arc<gpui::RenderImage>> {
    thread_local! {
        static CACHE: RefCell<HashMap<String, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    let q = |v: f32, step: f32| (v / step).round() * step;
    let (pose, flipper, wing) = (Pose { dy: 0., rot: q(pose.rot, 0.25), sx: q(pose.sx, 0.01), sy: q(pose.sy, 0.01) }, q(flipper, 0.5), q(wing, 0.5));
    let key = format!("{id}|{}|{}|{}|{flipper}|{wing}|{hover}|{scale}", pose.rot, pose.sx, pose.sy);
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(hit);
    }
    let svg = pill_svg(id, &pose, flipper, wing, hover)?;
    let mut options = resvg::usvg::Options::default();
    options.fontdb = crate::fonts::database();
    options.font_family = MONO_FONT.to_string();
    let tree = resvg::usvg::Tree::from_str(&svg, &options).ok()?;
    let (pw, ph) = (((W + 2. * PAD) * scale).ceil() as u32, ((H + 2. * PAD) * scale).ceil() as u32);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let mut data = Vec::with_capacity((pw * ph * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        data.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
    }
    let image = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_raw(pw, ph, data)?)]));
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 500 {
            c.clear();
        }
        c.insert(key, image.clone());
    });
    Some(image)
}

// ---------- sound (playSynthSound) ----------

/// One oscillator: wave, start, stop, level, the time its level has fallen to nothing, and its pitch over time.
struct Voice {
    wave: &'static str,
    start: f32,
    stop: f32,
    gain: f32,
    fade: f32,
    pitch: Box<dyn Fn(f32) -> f32>,
}

fn voice(wave: &'static str, start: f32, stop: f32, gain: f32, fade: f32, pitch: impl Fn(f32) -> f32 + 'static) -> Voice {
    Voice { wave, start, stop, gain, fade, pitch: Box::new(pitch) }
}

fn steady(f: f32) -> impl Fn(f32) -> f32 {
    move |_| f
}

fn voices(kind: &str) -> Vec<Voice> {
    match kind {
        // Gentle pastel harp arpeggio (C5, E5, G5).
        "chime" => [523.25, 659.25, 783.99].iter().enumerate().map(|(i, f)| voice("sine", i as f32 * 0.08, i as f32 * 0.08 + 0.34, 0.09, 0.32, steady(*f))).collect(),
        // Deep gothic cathedral toll.
        "bell" => vec![voice("sine", 0., 0.6, 0.14, 0.55, |t| if t < 0.5 { 220. * (0.5f32).powf(t / 0.5) } else { 110. })],
        // Matrix CRT glitch chirp.
        "digital" => vec![voice("square", 0., 0.18, 0.04, 0.16, |t| if t < 0.04 { 880. } else if t < 0.08 { 1760. } else { 440. })],
        // Antique parchment chime.
        "quill" => [659.25, 880.].iter().enumerate().map(|(i, f)| voice("sine", i as f32 * 0.1, i as f32 * 0.1 + 0.32, 0.08, 0.3, steady(*f))).collect(),
        // Celebratory completion chime (C5, G5, C6).
        "timer" => [523.25, 783.99, 1046.5].iter().enumerate().map(|(i, f)| voice("triangle", i as f32 * 0.12, i as f32 * 0.12 + 0.45, 0.12, 0.42, steady(*f))).collect(),
        // Rolling rattle.
        "dice" => vec![voice("triangle", 0., 0.12, 0.07, 0.1, |t| if t < 0.08 { 320. * (460f32 / 320.).powf(t / 0.08) } else { 460. })],
        _ => vec![voice("sine", 0., 0.26, 0.08, 0.25, steady(440.))],
    }
}

fn wav(kind: &str) -> Vec<u8> {
    const RATE: u32 = 44100;
    let voices = voices(kind);
    let length = voices.iter().map(|v| v.stop).fold(0., f32::max) + 0.05;
    let count = (length * RATE as f32) as usize;
    let mut samples = vec![0f32; count];
    for v in &voices {
        let mut phase = 0f32;
        for (i, out) in samples.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            if t < v.start || t > v.stop {
                continue;
            }
            let local = t - v.start;
            phase += (v.pitch)(local) / RATE as f32;
            let cycle = phase.fract();
            let wave = match v.wave {
                "square" => if cycle < 0.5 { 1. } else { -1. },
                "triangle" => 4. * (cycle - 0.5).abs() - 1.,
                _ => (cycle * std::f32::consts::TAU).sin(),
            };
            let level = if local < v.fade { v.gain * (0.0001 / v.gain).powf(local / v.fade) } else { 0. };
            *out += wave * level;
        }
    }
    let mut bytes = Vec::with_capacity(44 + count * 2);
    let data_len = (count * 2) as u32;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        bytes.extend_from_slice(&((s.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    bytes
}

// ---------- the Shell side ----------

fn white(alpha: f32) -> Hsla {
    gpui::hsla(0., 0., 1., alpha)
}

fn black(alpha: f32) -> Hsla {
    gpui::hsla(0., 0., 0., alpha)
}

impl Shell {
    fn buddy_sound(&self, kind: &str) {
        if self.buddy.muted || std::env::var_os("HOFFLE_DEV_MUTED").is_some() {
            return;
        }
        crate::sounds::play_clip(wav(kind), "wav");
    }

    fn buddy_load(&mut self) {
        if self.buddy.loaded {
            return;
        }
        let b = &mut self.buddy;
        b.loaded = true;
        b.enabled = read_json("extras.json")["buddy"].as_bool().unwrap_or(false);
        let saved = read_json("buddy.json");
        b.muted = saved["muted"].as_bool().unwrap_or(false);
        b.boops = saved["boops"].as_u64().unwrap_or(0) as u32;
        b.memo = saved["memo"].as_str().unwrap_or("").to_string();
        b.pos = match (saved["pos"]["x"].as_f64(), saved["pos"]["y"].as_f64()) {
            (Some(x), Some(y)) => Some((x as f32, y as f32)),
            _ => None,
        };
        // HOFFLE_DEV_BUDDY=<tab> (tests): the buddy on with its card open on that tab, saved settings untouched.
        if let Ok(spec) = std::env::var("HOFFLE_DEV_BUDDY") {
            b.enabled = true;
            b.open = spec != "closed";
            b.tab = match spec.as_str() {
                "timer" => Tab::Timer,
                "tools" => Tab::Tools,
                _ => Tab::Talk,
            };
            if spec == "sleep" {
                b.enabled = false;
                b.sleep_dock = true;
            }
            b.boops = std::env::var("HOFFLE_DEV_BUDDY_BOOPS").ok().and_then(|v| v.parse().ok()).unwrap_or(b.boops);
            b.pos = std::env::var("HOFFLE_DEV_BUDDY_POS").ok().and_then(|v| {
                let (x, y) = v.split_once(',')?;
                Some((x.parse().ok()?, y.parse().ok()?))
            });
        }
        b.frozen = std::env::var("HOFFLE_DEV_BUDDY_AT").ok().and_then(|v| v.parse().ok());
    }

    /// Settings → Appearance → Extras → Desktop buddy.
    pub(super) fn buddy_set_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.buddy_load();
        self.buddy.enabled = on;
        if on {
            self.buddy.sleep_dock = false;
        } else {
            self.buddy.open = false;
        }
        cx.notify();
    }

    fn buddy_boop(&mut self, cx: &mut Context<Self>) {
        let comp = companion(&crate::theme::active_theme());
        self.buddy.booping = Some(Instant::now());
        self.buddy.boops += 1;
        save_field("boops", json!(self.buddy.boops));
        self.buddy.thought = (self.buddy.thought + 1) % comp.thoughts.1;
        self.buddy_sound(comp.sound);
        cx.notify();
    }

    /// handlePutToSleep.
    fn buddy_sleep(&mut self, cx: &mut Context<Self>) {
        let comp = companion(&crate::theme::active_theme());
        self.buddy.open = false;
        self.buddy.enabled = false;
        self.buddy.sleep_dock = true;
        save_enabled(false);
        if let Some(s) = self.settings.as_mut() {
            s.set_extra("buddy", false);
        }
        self.toast(format!("{} went to sleep 💤. Wake them anytime or toggle in Settings.", comp.name), cx);
    }

    /// handleWakeUp.
    fn buddy_wake(&mut self, cx: &mut Context<Self>) {
        let comp = companion(&crate::theme::active_theme());
        self.buddy.enabled = true;
        self.buddy.sleep_dock = false;
        save_enabled(true);
        if let Some(s) = self.settings.as_mut() {
            s.set_extra("buddy", true);
        }
        self.toast(format!("{} is awake and happy to see you!", comp.name), cx);
        self.buddy_sound(comp.sound);
    }

    fn buddy_timer_start(&mut self, cx: &mut Context<Self>) {
        self.buddy.timer_running = true;
        self.buddy.timer_gen += 1;
        let generation = self.buddy.timer_gen;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let go = this
                    .update(cx, |this, cx| {
                        if this.buddy.timer_gen != generation || !this.buddy.timer_running {
                            return false;
                        }
                        if this.buddy.timer_seconds <= 1 {
                            this.buddy.timer_running = false;
                            this.buddy.timer_seconds = 0;
                            this.buddy.timer_alert = t("buddy.timerDone");
                            this.buddy_sound("timer");
                            cx.notify();
                            return false;
                        }
                        this.buddy.timer_seconds -= 1;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !go {
                    break;
                }
            }
        })
        .detach();
    }

    fn buddy_timer_stop(&mut self) {
        self.buddy.timer_running = false;
        self.buddy.timer_gen += 1;
    }

    /// executeRoll: the real /roll (the dice tumble), with a made-up answer if nothing comes back in 1.8 s.
    fn buddy_roll(&mut self, notation: String, cx: &mut Context<Self>) {
        let cleaned = notation.trim().to_string();
        if cleaned.is_empty() {
            return;
        }
        self.buddy.rolling = true;
        self.buddy.dice_type = if cleaned.starts_with("1d") { cleaned.replacen("1d", "d", 1) } else { cleaned.clone() };
        self.buddy.dice_result = None;
        self.buddy.roll_gen += 1;
        let generation = self.buddy.roll_gen;
        self.buddy_sound("dice");
        let command = if cleaned.starts_with('/') { cleaned.clone() } else { format!("/roll {cleaned}") };
        self.run_command(command, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1800)).await;
            this.update(cx, |this, cx| {
                if this.buddy.roll_gen != generation || !this.buddy.rolling {
                    return;
                }
                this.buddy.rolling = false;
                let lower = cleaned.to_lowercase();
                let (count, sides) = match lower.split_once('d') {
                    Some((c, rest)) if c.chars().all(|ch| ch.is_ascii_digit()) => {
                        let sides: String = rest.chars().take_while(char::is_ascii_digit).collect();
                        (c.parse::<i64>().unwrap_or(1).clamp(1, 10), sides.parse::<i64>().unwrap_or(20).max(2))
                    }
                    _ => (1, 20),
                };
                let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as i64).unwrap_or(7);
                let mut state = seed.max(1);
                let mut sum = 0;
                for _ in 0..count {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    sum += (state >> 33).rem_euclid(sides) + 1;
                }
                this.buddy.dice_result = Some(sum);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `huddle-dice-rolled`: the answer of a roll (any roll, not only the buddy's).
    pub(super) fn buddy_on_roll(&mut self, roll: &Value, cx: &mut Context<Self>) {
        if !self.buddy.loaded {
            return;
        }
        let Some(total) = roll.get("total").and_then(Value::as_f64) else { return };
        self.buddy.dice_result = Some(total as i64);
        if let Some(expression) = roll.get("expression").and_then(Value::as_str).filter(|e| !e.is_empty()) {
            self.buddy.dice_type = expression.to_string();
        }
        self.buddy.rolling = false;
        if total as i64 == 20 {
            self.buddy_sound("chime");
        }
        cx.notify();
    }

    fn buddy_flip(&mut self, cx: &mut Context<Self>) {
        self.buddy.flipping = true;
        self.buddy_sound("dice");
        self.run_command("/flip".to_string(), cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            this.update(cx, |this, cx| {
                let heads = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() % 2 == 0).unwrap_or(true);
                this.buddy.coin = Some(t(if heads { "buddy.heads" } else { "buddy.tails" }));
                this.buddy.flipping = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The text boxes, made when the card first needs them.
    fn buddy_inputs(&mut self, cx: &mut Context<Self>) {
        if self.buddy.custom.is_some() {
            return;
        }
        let custom = cx.new(|cx| {
            TextInput::new(t("buddy.customRollPlaceholder"), cx).look(Look { size: 11., line_height: 16.5, height: 16.5, color: Hsla::from(Theme::ink()), placeholder: Hsla::from(Theme::muted()).opacity(0.5) })
        });
        let memo = cx.new(|cx| TextArea::new(t("buddy.scratchpadPlaceholder"), cx).text(11., 16.5).min_height(43.).max_lines(3).color(Theme::ink()).placeholder_color(Hsla::from(Theme::muted()).opacity(0.5)).enter_newline());
        let text = self.buddy.memo.clone();
        memo.update(cx, |m, cx| m.set_value(text, cx));
        self.buddy.subs = vec![
            cx.subscribe(&custom, |this, input, event, cx| {
                if let InputEvent::Submit = event {
                    let text = input.read(cx).text();
                    if !text.trim().is_empty() && !this.buddy.rolling {
                        this.buddy_roll(text.trim().to_string(), cx);
                    }
                }
                cx.notify();
            }),
            cx.subscribe(&memo, |this, area, event, cx| {
                if let AreaEvent::Changed = event {
                    this.buddy.memo = area.read(cx).value();
                    save_field("memo", json!(this.buddy.memo));
                    cx.notify();
                }
            }),
        ];
        self.buddy.custom = Some(custom);
        self.buddy.memo_box = Some(memo);
    }

    /// Keeps the frames coming while the buddy floats.
    fn buddy_animate(&mut self, cx: &mut Context<Self>) {
        if self.buddy.anim_running || !self.buddy.animated() {
            return;
        }
        self.buddy.anim_running = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(40)).await;
                let go = this
                    .update(cx, |this, cx| {
                        if !(this.buddy.enabled || this.buddy.sleep_dock) || !this.buddy.animated() {
                            this.buddy.anim_running = false;
                            return false;
                        }
                        if this.buddy.enabled {
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !go {
                    break;
                }
            }
        })
        .detach();
    }

    // ---------- drawing ----------

    pub(super) fn render_buddy(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.buddy_load();
        let theme = crate::theme::active_theme();
        let comp = companion(&theme);
        let (vw, vh) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        if !self.buddy.enabled {
            return self.buddy.sleep_dock.then(|| self.render_sleep_dock(comp, cx));
        }
        self.buddy_animate(cx);
        let (max_x, max_y) = ((vw - 88.).max(12.), (vh - 88.).max(12.));
        let (px0, py0) = self.buddy.pos.unwrap_or(((vw - 98.).max(16.), (vh - 92.).max(16.)));
        let (x, y) = (px0.clamp(12., max_x), py0.clamp(12., max_y));
        self.buddy.pos = Some((x, y));
        let right_side = x > vw / 2.;
        let bottom_side = y > vh / 2.;

        let clock = self.buddy.clock();
        let animated = !crate::theme::eco();
        let pose = if animated { self.buddy.pose() } else { Pose { dy: 0., rot: 0., sx: 1., sy: 1. } };
        let flipper = if animated && comp.id == "cozy" { -14. * there_and_back(clock, 2.8) } else { 0. };
        let wing = if animated && comp.id == "vampire" { 8. * there_and_back(clock, 2.) } else { 0. };
        let look = pill(comp.id);
        let hover = self.buddy.hover;
        let scale = window.scale_factor();

        // The avatar button.
        let picture = pill_picture(comp.id, &pose, flipper, wing, hover, scale);
        let shadows: Vec<gpui::BoxShadow> = if hover && comp.id == "cozy" {
            vec![gpui::BoxShadow { color: gpui::hsla(0.6, 0.4, 0.22, 0.45), offset: gpui::point(px(0.), px(14.)), blur_radius: px(34.), spread_radius: px(0.) }]
        } else {
            look.outer
                .iter()
                .map(|&(dx, dy, blur, color, alpha)| gpui::BoxShadow { color: Hsla::from(rgb(color)).opacity(alpha), offset: gpui::point(px(dx), px(dy)), blur_radius: px(blur), spread_radius: px(0.) })
                .collect()
        };
        let boop_t = self.buddy.booping.map(|b| b.elapsed().as_secs_f32()).filter(|s| *s < 0.6 && animated);
        let mut avatar = div()
            .id("buddy-avatar")
            .relative()
            .top(px(pose.dy))
            .w(px(W))
            .h(px(H))
            .flex_none()
            .rounded_full()
            .shadow(shadows)
            .cursor(if self.buddy.drag.as_ref().is_some_and(|d| d.moved) { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::OpenHand })
            .occlude()
            .tooltip(ui::tooltip(tv("buddy.avatarTitle", &[("name", comp.name)])))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.buddy.hover = *hovered;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    let initial = this.buddy.pos.unwrap_or((0., 0.));
                    this.buddy.drag = Some(Drag { start: (f32::from(ev.position.x), f32::from(ev.position.y)), initial, moved: false });
                    cx.notify();
                }),
            );
        if let Some(picture) = picture {
            avatar = avatar.child(gpui::img(gpui::ImageSource::Render(picture)).absolute().left(px(-PAD)).top(px(-PAD)).w(px(W + 2. * PAD)).h(px(H + 2. * PAD)));
        }
        // The two sparks that fly up on a boop (blahaj-spark).
        if let Some(s) = boop_t {
            let spark = |delay: f32, icon: &'static str, left: f32, top: f32, color: Hsla| -> Option<AnyElement> {
                let p = (s - delay) / 0.8;
                if !(0. ..1.).contains(&p) {
                    return None;
                }
                let eased = ease_out(p);
                let opacity = if p < 0.3 { ease_out(p / 0.3) } else { 1. - ease_out((p - 0.3) / 0.7) };
                let size = 14. * (0.5 + 0.85 * eased);
                let rise = 8. - 30. * eased;
                Some(div().absolute().left(px(left + (14. - size) / 2.)).top(px(top + rise + (14. - size) / 2.)).child(ui::icon(icon, size, color.opacity(opacity))).into_any_element())
            };
            avatar = avatar.children(spark(0., "sparkles", 4.5, -7.5, Theme::lavender().into())).children(spark(0.08, "heart", 55.5, -9.5, rgb(0xf472b6).into()));
        }

        let mut aside = div().absolute().left(px(x)).top(px(y)).w(px(W)).h(px(H)).child(avatar);
        if self.buddy.open {
            self.buddy_inputs(cx);
            aside = aside.child(self.render_buddy_card(comp, right_side, bottom_side, vh, cx));
        }

        let mut root = div().absolute().top_0().left_0().size_full().child(aside);
        // Dragging: the pointer is followed anywhere in the window, like pointer capture.
        if self.buddy.drag.is_some() {
            root = root.child(
                div()
                    .id("buddy-drag")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .cursor(gpui::CursorStyle::ClosedHand)
                    .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                        let Some(drag) = this.buddy.drag.as_mut() else { return };
                        let (dx, dy) = (f32::from(ev.position.x) - drag.start.0, f32::from(ev.position.y) - drag.start.1);
                        if !drag.moved && dx.hypot(dy) > 5. {
                            drag.moved = true;
                        }
                        if drag.moved {
                            let next = ((drag.initial.0 + dx).clamp(12., max_x), (drag.initial.1 + dy).clamp(12., max_y));
                            this.buddy.pos = Some(next);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            let Some(drag) = this.buddy.drag.take() else { return };
                            if drag.moved {
                                if let Some((x, y)) = this.buddy.pos {
                                    save_field("pos", json!({ "x": x, "y": y }));
                                }
                            } else {
                                this.buddy.open = !this.buddy.open;
                                if this.buddy.open {
                                    this.buddy.opened_at = Instant::now();
                                    let sound = companion(&crate::theme::active_theme()).sound;
                                    this.buddy_sound(sound);
                                }
                            }
                            cx.notify();
                        }),
                    ),
            );
        }
        Some(root.into_any_element())
    }

    /// `.companion-sleep-dock`: the wake pill left when the buddy was put to sleep.
    fn render_sleep_dock(&self, comp: &'static Companion, cx: &mut Context<Self>) -> AnyElement {
        let pulse = 0.75 + 0.25 * (self.buddy.clock() * std::f32::consts::PI).cos();
        div()
            .absolute()
            .right(px(18.))
            .bottom(px(14.))
            .flex()
            .items_center()
            .gap(px(4.))
            .pl(px(10.))
            .pr(px(6.))
            .py(px(4.))
            .rounded_full()
            .bg(gpui::rgba(0x0f0c18e0))
            .border_1()
            .border_color(gpui::rgba(0xa855f759))
            .shadow(vec![gpui::BoxShadow { color: black(0.4), offset: gpui::point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.) }])
            .child(
                div()
                    .id("buddy-wake")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xe9d5ff))
                    .hover(|s| s.text_color(gpui::white()))
                    .tooltip(ui::tooltip(tv("buddy.wakeTitle", &[("name", comp.name)])))
                    .child(ui::icon("moon", 13., Hsla::from(rgb(0xd8b4fe)).opacity(pulse)))
                    .child(tv("buddy.wakeBtn", &[("name", comp.name)]))
                    .on_click(cx.listener(|this, _, _, cx| this.buddy_wake(cx))),
            )
            .child(
                div()
                    .id("buddy-wake-x")
                    .size(px(18.))
                    .rounded_full()
                    .bg(white(0.08))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(rgb(0x94a3b8))
                    .cursor_pointer()
                    .hover(|s| s.bg(white(0.2)).text_color(gpui::white()))
                    .tooltip(ui::tooltip(t("buddy.dismiss")))
                    .child("\u{d7}")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.buddy.sleep_dock = false;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// `.companion-popover`.
    fn render_buddy_card(&mut self, comp: &'static Companion, right_side: bool, bottom_side: bool, vh: f32, cx: &mut Context<Self>) -> AnyElement {
        let lavender: Hsla = Theme::lavender().into();
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let name = comp.name;
        let b = &self.buddy;
        // companion-pop (0.22 s): rises 8px as it appears.
        let rise = if b.frozen.is_some() { 0. } else { 8. * (1. - ease_out((b.opened_at.elapsed().as_secs_f32() / 0.22).min(1.))) };
        let mut card = div()
            .id("buddy-card")
            .absolute()
            .w(px(320.))
            .max_h(px(460f32.min(vh - 80.)))
            .overflow_y_scroll()
            .occlude()
            .px(px(16.))
            .py(px(14.))
            .rounded(px(20.))
            .border_1()
            .border_color(Theme::line())
            .bg(mix(Theme::panel(), 0.92, gpui::black()))
            .text_color(Hsla::from(rgb(0xe8e3f5)))
            .shadow(vec![
                gpui::BoxShadow { color: black(0.45), offset: gpui::point(px(0.), px(18.)), blur_radius: px(45.), spread_radius: px(0.) },
                gpui::BoxShadow { color: white(0.15), offset: gpui::point(px(0.), px(0.)), blur_radius: px(1.), spread_radius: px(0.) },
            ])
            .flex()
            .flex_col();
        // companion-pop fades in too (opacity covers the whole card).
        if rise > 0. {
            card = card.opacity(1. - rise / 8.);
        }
        card = if right_side { card.right(px(86.)) } else { card.left(px(86.)) };
        card = if bottom_side { card.bottom(px(-rise)) } else { card.top(px(rise)) };

        // Header.
        let head_button = |id: &'static str, icon: &'static str, tip: String, hover: Hsla| {
            let (mut d, c) = (
                div().id(id).size(px(26.)).flex_none().rounded(px(8.)).bg(white(0.05)).border_1().border_color(white(0.08)).flex().items_center().justify_center().cursor_pointer().tooltip(ui::tooltip(tip)),
                muted,
            );
            d = d.hover(move |s| s.bg(white(0.12))).child(ui::icon(icon, 13., c));
            let _ = hover;
            d
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .pb(px(10.))
            .border_b_1()
            .border_color(Theme::line())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .min_w_0()
                    .child(
                        div().flex().child(
                            div()
                                .px(px(7.))
                                .py(px(2.))
                                .rounded_full()
                                .border_1()
                                .border_color(lavender.opacity(0.3))
                                .bg(lavender.opacity(0.18))
                                .text_color(lavender)
                                .text_size(px(10.))
                                .line_height(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(comp.badge)),
                        ),
                    )
                    .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).child(name)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(div().id("buddy-grip").p(px(4.)).opacity(0.6).tooltip(ui::tooltip(t("buddy.dragHint"))).child(ui::icon("grip-horizontal", 13., muted)))
                    .child(head_button("buddy-sound", if b.muted { "volume-x" } else { "volume-2" }, t(if b.muted { "buddy.unmute" } else { "buddy.mute" }), ink).on_click(cx.listener(|this, _, _, cx| {
                        this.buddy.muted = !this.buddy.muted;
                        save_field("muted", json!(this.buddy.muted));
                        cx.notify();
                    })))
                    .child(head_button("buddy-sleep", "moon", t("buddy.sleepTitle"), rgb(0xc084fc).into()).on_click(cx.listener(|this, _, _, cx| this.buddy_sleep(cx))))
                    .child(head_button("buddy-close", "x", t("buddy.closeDialog"), rgb(0xf87171).into()).on_click(cx.listener(|this, _, _, cx| {
                        this.buddy.open = false;
                        cx.notify();
                    }))),
            );
        card = card.child(header);

        // Tabs.
        let tab_button = |id: &'static str, tab: Tab, icon: &'static str, label: String, on: bool| {
            let color: Hsla = if on { gpui::white() } else { muted };
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(7.))
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .cursor_pointer()
                .when(on, |d| d.bg(mix(lavender, 0.25, white(0.1))).shadow(vec![gpui::BoxShadow { color: black(0.2), offset: gpui::point(px(0.), px(2.)), blur_radius: px(6.), spread_radius: px(0.) }]))
                .when(!on, |d| d.hover(|s| s.text_color(ink)))
                .child(ui::icon(icon, 12., color))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.buddy.tab = tab;
                    cx.notify();
                }))
        };
        card = card.child(
            div()
                .flex()
                .gap(px(4.))
                .p(px(3.))
                .mt(px(10.))
                .mb(px(12.))
                .rounded(px(10.))
                .bg(black(0.25))
                .border_1()
                .border_color(white(0.05))
                .child(tab_button("buddy-tab-talk", Tab::Talk, "message-square", t("buddy.tab.talk"), b.tab == Tab::Talk))
                .child(tab_button("buddy-tab-timer", Tab::Timer, "timer", t("buddy.tab.focus"), b.tab == Tab::Timer))
                .child(tab_button("buddy-tab-tools", Tab::Tools, "wrench", t("buddy.tab.tools"), b.tab == Tab::Tools)),
        );

        card = match b.tab {
            Tab::Talk => card.child(self.buddy_talk(comp, cx)),
            Tab::Timer => card.child(self.buddy_timer(cx)),
            Tab::Tools => card.child(self.buddy_tools(cx)),
        };

        // Footer.
        card.child(
            div().flex().items_center().justify_center().mt(px(10.)).pt(px(8.)).border_t_1().border_color(white(0.06)).child(
                div()
                    .id("buddy-sleep-link")
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .text_color(muted)
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(0xc084fc)).underline())
                    .tooltip(ui::tooltip(t("buddy.hideWidgetTitle")))
                    .child(tv("buddy.putToSleep", &[("name", name)]))
                    .on_click(cx.listener(|this, _, _, cx| this.buddy_sleep(cx))),
            ),
        )
        .into_any_element()
    }

    fn buddy_panel() -> gpui::Div {
        div().flex().flex_col().px(px(12.)).py(px(10.)).rounded(px(12.)).bg(black(0.25)).border_1().border_color(white(0.06))
    }

    fn buddy_talk(&self, comp: &'static Companion, cx: &mut Context<Self>) -> gpui::Div {
        let lavender: Hsla = Theme::lavender().into();
        let muted: Hsla = Theme::muted().into();
        let b = &self.buddy;
        let thought = t(&format!("{}{}", comp.thoughts.0, b.thought % comp.thoughts.1));
        let rank = if b.boops >= 50 {
            "buddy.rank.legendary"
        } else if b.boops >= 30 {
            "buddy.rank.inseparable"
        } else if b.boops >= 15 {
            "buddy.rank.best"
        } else if b.boops >= 5 {
            "buddy.rank.good"
        } else {
            "buddy.rank.acquired"
        };
        // animate-pulse on the heart: 2 s, down to half strength in the middle.
        let pulse = 0.75 + 0.25 * (self.buddy.clock() * std::f32::consts::PI).cos();
        let primary_bg = lavender;
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                Self::buddy_panel()
                    .child(div().text_size(px(13.)).line_height(px(18.85)).text_color(rgb(0xf1f5f9)).child(format!("\u{201c}{thought}\u{201d}")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .mt(px(8.))
                            .pt(px(6.))
                            .border_t_1()
                            .border_color(white(0.06))
                            .text_size(px(10.))
                            .line_height(px(15.))
                            .text_color(muted)
                            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(lavender).child(t(rank)))
                            .child(format!("{} {}", b.boops, t(if b.boops == 1 { "buddy.boopSingle" } else { "buddy.boopPlural" }))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("buddy-boop")
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(10.))
                            .bg(primary_bg)
                            .text_color(gpui::white())
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .shadow(vec![gpui::BoxShadow { color: lavender.opacity(0.4), offset: gpui::point(px(0.), px(4.)), blur_radius: px(12.), spread_radius: px(0.) }])
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.92))
                            .child(ui::icon("heart", 13., Hsla::from(gpui::white()).opacity(pulse)))
                            .child(tv("buddy.boopBtn", &[("name", comp.name)]))
                            .on_click(cx.listener(|this, _, _, cx| this.buddy_boop(cx))),
                    )
                    .child(
                        div()
                            .id("buddy-thought")
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(10.))
                            .bg(white(0.08))
                            .border_1()
                            .border_color(white(0.1))
                            .text_color(rgb(0xe2e8f0))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .hover(|s| s.bg(white(0.14)))
                            .child(ui::icon("sparkles", 13., rgb(0xe2e8f0)))
                            .child(t("buddy.newThought"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let comp = companion(&crate::theme::active_theme());
                                this.buddy.thought = (this.buddy.thought + 1) % comp.thoughts.1;
                                this.buddy_sound(comp.sound);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("buddy-special")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(lavender.opacity(0.35))
                    .bg(mix(white(0.04), 0.5, white(0.08)))
                    .text_color(gpui::white())
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(move |s| s.bg(lavender.opacity(0.2)).border_color(lavender))
                    .tooltip(ui::tooltip(t(comp.special_desc)))
                    .child(comp.particle)
                    .child(t(comp.special_name))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let comp = companion(&crate::theme::active_theme());
                        this.buddy_boop(cx);
                        this.toast(tv("buddy.specialActivated", &[("name", comp.name), ("action", &t(comp.special_name))]), cx);
                    })),
            )
    }

    fn buddy_timer(&self, cx: &mut Context<Self>) -> gpui::Div {
        let lavender: Hsla = Theme::lavender().into();
        let muted: Hsla = Theme::muted().into();
        let b = &self.buddy;
        let progress = if b.timer_total > 0 { ((b.timer_total - b.timer_seconds.min(b.timer_total)) as f32 / b.timer_total as f32).clamp(0., 1.) } else { 0. };
        let preset = |id: &'static str, minutes: u32, label: String| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .py(px(5.))
                .rounded(px(8.))
                .bg(white(0.05))
                .border_1()
                .border_color(white(0.08))
                .text_color(muted)
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| s.bg(white(0.12)).text_color(gpui::white()))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.buddy_timer_stop();
                    this.buddy.timer_seconds = minutes * 60;
                    this.buddy.timer_total = minutes * 60;
                    this.buddy.timer_alert.clear();
                    cx.notify();
                }))
        };
        let running = b.timer_running;
        let mut display = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p(px(12.))
            .rounded(px(14.))
            .bg(black(0.3))
            .border_1()
            .border_color(white(0.06))
            .child(div().font_family(MONO_FONT).text_size(px(32.)).line_height(px(48.)).font_weight(FontWeight::BOLD).text_color(lavender).child(format!("{:02}:{:02}", b.timer_seconds / 60, b.timer_seconds % 60)))
            .child(div().w_full().h(px(5.)).mt(px(8.)).rounded_full().bg(white(0.08)).overflow_hidden().child(div().h_full().w(gpui::relative(progress)).rounded_full().bg(lavender)));
        if !b.timer_alert.is_empty() {
            display = display.child(div().mt(px(8.)).text_size(px(11.)).line_height(px(16.5)).text_color(rgb(0x34d399)).child(b.timer_alert.clone()));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(display)
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(preset("buddy-p5", 5, t("buddy.preset.5m")))
                    .child(preset("buddy-p15", 15, t("buddy.preset.15m")))
                    .child(preset("buddy-p25", 25, t("buddy.preset.25m"))),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("buddy-timer-go")
                            .flex_none()
                            .w(px(185.33))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(10.))
                            .bg(if running { Hsla::from(rgb(0xf59e0b)) } else { lavender })
                            .text_color(if running { Hsla::from(gpui::black()) } else { Hsla::from(gpui::white()) })
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(!running, |d| d.shadow(vec![gpui::BoxShadow { color: lavender.opacity(0.4), offset: gpui::point(px(0.), px(4.)), blur_radius: px(12.), spread_radius: px(0.) }]))
                            .cursor_pointer()
                            .child(ui::icon(if running { "pause" } else { "play" }, 13., if running { Hsla::from(gpui::black()) } else { Hsla::from(gpui::white()) }))
                            .child(t(if running { "buddy.pause" } else { "buddy.start" }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.buddy.timer_running {
                                    this.buddy_timer_stop();
                                } else {
                                    this.buddy_timer_start(cx);
                                }
                                this.buddy.timer_alert.clear();
                                this.buddy_sound("chime");
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("buddy-timer-reset")
                            .flex_none()
                            .w(px(92.67))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(10.))
                            .bg(white(0.08))
                            .border_1()
                            .border_color(white(0.1))
                            .text_color(rgb(0xe2e8f0))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .hover(|s| s.bg(white(0.14)))
                            .child(ui::icon("rotate-ccw", 13., rgb(0xe2e8f0)))
                            .child(t("buddy.reset"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.buddy_timer_stop();
                                this.buddy.timer_seconds = this.buddy.timer_total;
                                this.buddy.timer_alert.clear();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(gpui::rgba(0xfbbf2414))
                    .border_1()
                    .border_color(gpui::rgba(0xfbbf2433))
                    .text_size(px(11.))
                    .line_height(px(14.85))
                    .text_color(rgb(0xfde68a))
                    .child(ui::icon("coffee", 13., rgb(0xfbbf24)))
                    .child(div().flex_1().min_w_0().child(t("buddy.wellness"))),
            )
    }

    fn buddy_tools(&self, cx: &mut Context<Self>) -> gpui::Div {
        let lavender: Hsla = Theme::lavender().into();
        let muted: Hsla = Theme::muted().into();
        let b = &self.buddy;
        let title = |text: String| div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::BOLD).text_color(muted).child(crate::i18n::Upper::upper(text.as_str()));
        let badge = |bg: Hsla, fg: Hsla, border: Option<Hsla>| {
            div().px(px(7.)).py(px(2.)).rounded(px(6.)).bg(bg).text_color(fg).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::SEMIBOLD).border_color(border.unwrap_or_else(gpui::transparent_black)).when(border.is_some(), |d| d.border_1())
        };
        let mut head = div().flex().items_center().justify_between().mb(px(8.)).child(title(t("buddy.diceDecision")));
        if b.rolling {
            let pulse = 0.775 + 0.225 * (b.clock() * std::f32::consts::TAU).cos();
            head = head.child(badge(mix(Hsla::from(rgb(0xa78bfa)).opacity(0.25), 1., gpui::transparent_black()), Hsla::from(rgb(0xc4b5fd)).opacity(pulse), Some(Hsla::from(rgb(0xa78bfa)).opacity(0.4))).child(t("buddy.rolling3d")));
        } else if let Some(result) = b.dice_result {
            let (bg, fg, border): (Hsla, Hsla, Option<Hsla>) = if result == 20 {
                (Hsla::from(rgb(0x34d399)).opacity(0.25), rgb(0x6ee7b7).into(), Some(rgb(0x10b981).into()))
            } else if result == 1 {
                (Hsla::from(rgb(0xef4444)).opacity(0.25), rgb(0xfca5a5).into(), Some(rgb(0xef4444).into()))
            } else {
                (white(0.1), gpui::white(), None)
            };
            let extra = if result == 20 { t("buddy.nat20") } else if result == 1 { t("buddy.nat1") } else { String::new() };
            head = head.child(badge(bg, fg, border).flex().child(format!("{}: ", b.dice_type)).child(div().font_weight(FontWeight::BOLD).child(result.to_string())).child(extra));
        }
        if let Some(coin) = &b.coin {
            head = head.child(badge(white(0.1), gpui::white(), None).child(coin.clone()));
        }
        let tool = |id: &'static str, label: String, disabled: bool| {
            div()
                .id(id)
                .w(gpui::relative(0.5))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .px(px(4.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(white(0.06))
                .border_1()
                .border_color(white(0.08))
                .text_color(if disabled { mix(Theme::ink(), 0.55, Theme::panel()) } else { Hsla::from(Theme::ink()) })
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(FontWeight::SEMIBOLD)
                .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(white(0.14))))
                .child(label)
        };
        let (rolling, flipping) = (b.rolling, b.flipping);
        let cell = |d: gpui::Stateful<gpui::Div>| div().w(gpui::relative(0.5)).px(px(3.)).pb(px(6.)).child(d.w_full());
        let grid = div()
            .flex()
            .flex_wrap()
            .mx(px(-3.))
            .mb(px(-6.))
            .child(cell(tool("buddy-d20", t("buddy.rollD20"), rolling).on_click(cx.listener(|this, _, _, cx| {
                if !this.buddy.rolling {
                    this.buddy_roll("1d20".into(), cx)
                }
            }))))
            .child(cell(tool("buddy-d6", t("buddy.rollD6"), rolling).on_click(cx.listener(|this, _, _, cx| {
                if !this.buddy.rolling {
                    this.buddy_roll("1d6".into(), cx)
                }
            }))))
            .child(cell(tool("buddy-d100", t("buddy.rollD100"), rolling).on_click(cx.listener(|this, _, _, cx| {
                if !this.buddy.rolling {
                    this.buddy_roll("1d100".into(), cx)
                }
            }))))
            .child(cell(tool("buddy-flip", t("buddy.flipCoin"), flipping).on_click(cx.listener(|this, _, _, cx| {
                if !this.buddy.flipping {
                    this.buddy_flip(cx)
                }
            }))));
        let custom_text = b.custom.as_ref().map(|c| c.read(cx).text()).unwrap_or_default();
        let can_roll = !rolling && !custom_text.trim().is_empty();
        let roll_row = div()
            .flex()
            .gap(px(6.))
            .mt(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .bg(black(0.35))
                    .border_1()
                    .border_color(white(0.08))
                    .font_family(MONO_FONT)
                    .when_some(b.custom.clone(), |d, input| d.child(input)),
            )
            .child(
                div()
                    .id("buddy-roll-go")
                    .px(px(12.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .bg(if can_roll { lavender } else { mix(lavender, 0.5, Theme::panel()) })
                    .text_color(rgb(0x0f172a))
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(can_roll, |d| d.cursor_pointer())
                    .child(t("buddy.rollBtn"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let text = this.buddy.custom.as_ref().map(|c| c.read(cx).text()).unwrap_or_default();
                        if !text.trim().is_empty() && !this.buddy.rolling {
                            this.buddy_roll(text.trim().to_string(), cx);
                        }
                    })),
            );

        let memo_button = |id: &'static str, icon: Option<&'static str>, label: String| {
            let mut d = div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(3.))
                .px(px(6.))
                .py(px(2.))
                .rounded(px(5.))
                .bg(white(0.06))
                .border_1()
                .border_color(white(0.08))
                .text_size(px(10.))
                .line_height(px(15.))
                .text_color(rgb(0xcbd5e1))
                .cursor_pointer()
                .hover(|s| s.bg(white(0.15)).text_color(gpui::white()));
            if let Some(icon) = icon {
                d = d.child(ui::icon(icon, 11., rgb(0xcbd5e1)));
            }
            d.child(label)
        };
        let mut actions = div().flex().gap(px(6.)).child(
            memo_button("buddy-copy", Some(if b.copied { "check" } else { "copy" }), t(if b.copied { "buddy.copied" } else { "buddy.copy" })).tooltip(ui::tooltip(t("buddy.copyTitle"))).on_click(cx.listener(|this, _, _, cx| {
                if !this.buddy.memo.is_empty() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(this.buddy.memo.clone()));
                    this.buddy.copied = true;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(1400)).await;
                        this.update(cx, |this, cx| {
                            this.buddy.copied = false;
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                    cx.notify();
                }
            })),
        );
        if !b.memo.is_empty() {
            actions = actions.child(memo_button("buddy-clear", None, t("buddy.clear")).on_click(cx.listener(|this, _, _, cx| {
                this.buddy.memo.clear();
                save_field("memo", Value::Null);
                if let Some(m) = this.buddy.memo_box.clone() {
                    m.update(cx, |m, cx| m.clear(cx));
                }
                cx.notify();
            })));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(Self::buddy_panel().child(head).child(grid).child(roll_row))
            .child(
                Self::buddy_panel()
                    .child(div().flex().items_center().justify_between().mb(px(8.)).child(title(t("buddy.scratchpad"))).child(actions))
                    .child(
                        div()
                            .w_full()
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .bg(black(0.35))
                            .border_1()
                            .border_color(white(0.08))
                            .font_family(MONO_FONT)
                            .when_some(b.memo_box.clone(), |d, area| d.child(area)),
                    ),
            )
    }
}
