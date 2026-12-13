//! The web's mic chain (lib/mic-chain.ts, lib/voice-effects.ts, public/mic-worklet.js), in Rust, run on
//! the captured microphone through the capture hook in vendor/webrtc-sys (adm_proxy.cpp CaptureFilter).
//!
//! With nothing to do (no gate, no clarity, no effect, no delay) the hook is not even registered, so
//! the capture path is the stock one. The hook runs before libwebrtc's echo canceller and noise
//! suppression, which sit inside its audio transport. Port notes against the web are in vendor/README.md.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

unsafe extern "C" {
    fn hoffle_set_capture_hook(hook: Option<unsafe extern "C" fn(*mut i16, usize, usize, u32)>);
}

/// What the chain does, from the saved mic settings.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    /// Noise gate (voice-activity mode only; push to talk and always-on skip it).
    pub gate: bool,
    /// Manual threshold in dBFS, or None for automatic.
    pub sensitivity: Option<f32>,
    /// Trim the rumble (high-pass 80 Hz).
    pub clarity: bool,
    /// "none", "singer" (not ported: plain), "vampire", "gramophone" or "character".
    pub effect: String,
    pub race: String,
    pub delay_ms: u32,
}

impl Settings {
    fn idle(&self) -> bool {
        // Clarity alone is not worth a hook: libwebrtc's own high-pass already trims the rumble.
        !self.gate && self.effect == "none" && self.delay_ms == 0
    }
}

/// Live levels for the meter: input dBFS x 10 (before the gate), whether the gate is open.
pub static INPUT_DB_X10: AtomicU32 = AtomicU32::new(0);
pub static GATE_OPEN: AtomicBool = AtomicBool::new(true);

static CHAIN: OnceLock<Mutex<Option<Chain>>> = OnceLock::new();
static ARMED: AtomicBool = AtomicBool::new(false);

fn slot() -> &'static Mutex<Option<Chain>> {
    CHAIN.get_or_init(|| Mutex::new(None))
}

/// Applies the settings: builds the chain and registers the hook, or removes it when there is nothing to do.
pub fn apply(settings: Settings) {
    crate::trace(format!("mic chain apply: {settings:?}"));
    let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
    if settings.idle() {
        // SAFETY: clears the hook; the C++ side reads it atomically.
        unsafe { hoffle_set_capture_hook(None) };
        ARMED.store(false, Ordering::Release);
        *guard = None;
        return;
    }
    if guard.as_ref().is_none_or(|c| c.settings != settings) {
        *guard = Some(Chain::new(settings));
    }
    if !ARMED.swap(true, Ordering::AcqRel) {
        // SAFETY: the callback matches the C++ signature and never blocks.
        unsafe { hoffle_set_capture_hook(Some(hook)) };
    }
}

unsafe extern "C" fn hook(samples: *mut i16, frames: usize, channels: usize, rate: u32) {
    // The chain is replaced only from the UI thread, briefly; skipping a buffer is better than waiting.
    let Some(mut guard) = slot().try_lock().ok() else { return };
    let Some(chain) = guard.as_mut() else { return };
    if samples.is_null() || channels == 0 || channels > 2 {
        return;
    }
    // SAFETY: the C++ side hands over `frames * channels` samples it owns for this call.
    let data = unsafe { std::slice::from_raw_parts_mut(samples, frames * channels) };
    chain.process(data, channels, rate);
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn identity() -> Self {
        Self { b0: 1., ..Default::default() }
    }
    fn set(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }
    /// RBJ cookbook, the same shapes Web Audio's BiquadFilterNode has.
    fn design(kind: &str, rate: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        let mut f = Self::identity();
        let w0 = 2. * PI * (freq / rate).clamp(0.0001, 0.49);
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2. * q.max(0.01));
        let a = 10f32.powf(gain_db / 40.);
        match kind {
            "highpass" => f.set((1. + cos) / 2., -(1. + cos), (1. + cos) / 2., 1. + alpha, -2. * cos, 1. - alpha),
            "lowpass" => f.set((1. - cos) / 2., 1. - cos, (1. - cos) / 2., 1. + alpha, -2. * cos, 1. - alpha),
            "peaking" => f.set(1. + alpha * a, -2. * cos, 1. - alpha * a, 1. + alpha / a, -2. * cos, 1. - alpha / a),
            "lowshelf" | "highshelf" => {
                let s = 2. * a.sqrt() * alpha;
                if kind == "lowshelf" {
                    f.set(a * ((a + 1.) - (a - 1.) * cos + s), 2. * a * ((a - 1.) - (a + 1.) * cos), a * ((a + 1.) - (a - 1.) * cos - s), (a + 1.) + (a - 1.) * cos + s, -2. * ((a - 1.) + (a + 1.) * cos), (a + 1.) + (a - 1.) * cos - s);
                } else {
                    f.set(a * ((a + 1.) + (a - 1.) * cos + s), -2. * a * ((a - 1.) + (a + 1.) * cos), a * ((a + 1.) + (a - 1.) * cos - s), (a + 1.) - (a - 1.) * cos + s, 2. * ((a - 1.) - (a + 1.) * cos), (a + 1.) - (a - 1.) * cos - s);
                }
            }
            _ => {}
        }
        f
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// A delay line with fractional reads.
struct Line {
    buf: Vec<f32>,
    pos: usize,
}

impl Line {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.; len.max(2)], pos: 0 }
    }
    fn push(&mut self, x: f32) {
        self.buf[self.pos] = x;
        self.pos = (self.pos + 1) % self.buf.len();
    }
    /// The sample `delay` samples ago (1 = the one just pushed).
    fn read(&self, delay: f32) -> f32 {
        let len = self.buf.len();
        let d = delay.clamp(1., (len - 2) as f32);
        let i = d.floor();
        let frac = d - i;
        let at = |k: usize| self.buf[(self.pos + len - k) % len];
        at(i as usize) * (1. - frac) + at(i as usize + 1) * frac
    }
}

/// A fixed pitch step with two crossfaded taps of a delay line (a granular shifter).
struct Shifter {
    line: Line,
    phase: f32,
    window: f32,
}

impl Shifter {
    fn new(rate: f32) -> Self {
        let window = rate * 0.045;
        Self { line: Line::new(window as usize * 2 + 8), phase: 0., window }
    }
    fn run(&mut self, x: f32, ratio: f32) -> f32 {
        self.line.push(x);
        // Each tap's delay sweeps through the window at (1 - ratio) per sample.
        self.phase = (self.phase + (1. - ratio) / self.window).rem_euclid(1.);
        let (p1, p2) = (self.phase, (self.phase + 0.5).rem_euclid(1.));
        let (g1, g2) = ((PI * p1).sin().powi(2), (PI * p2).sin().powi(2));
        self.line.read(1. + p1 * self.window) * g1 + self.line.read(1. + p2 * self.window) * g2
    }
}

/// Schroeder room: four damped combs and two all-passes, tuned to the web's impulse (seconds, decay, darkness).
struct Room {
    combs: Vec<(Line, f32, f32)>,
    aps: Vec<(Line, f32)>,
    dark: f32,
    wet: f32,
}

impl Room {
    fn new(rate: f32, seconds: f32, _decay: f32, darkness: f32, wet: f32) -> Self {
        // The web's noise burst falls by (1 - t/T)^decay; take the time to -60 dB as the reverb time.
        let rt60 = (seconds * 0.55).max(0.2);
        let combs = [0.0297f32, 0.0371, 0.0411, 0.0437]
            .iter()
            .map(|d| {
                let len = (d * rate) as usize;
                (Line::new(len + 2), 10f32.powf(-3. * d / rt60), 0.)
            })
            .collect();
        let aps = [0.005f32, 0.0017].iter().map(|d| (Line::new((d * rate) as usize + 2), 0.7)).collect();
        Self { combs, aps, dark: darkness.clamp(0., 0.95), wet }
    }
    fn run(&mut self, x: f32) -> f32 {
        let mut sum = 0.;
        for (line, g, lp) in &mut self.combs {
            let len = (line.buf.len() - 2) as f32;
            let y = line.read(len);
            *lp = *lp * self.dark + y * (1. - self.dark);
            line.push(x + *lp * *g);
            sum += y;
        }
        let mut y = sum * 0.25;
        for (line, g) in &mut self.aps {
            let len = (line.buf.len() - 2) as f32;
            let d = line.read(len);
            let w = y + d * *g;
            line.push(w);
            y = d - w * *g;
        }
        y * self.wet * 2.2
    }
}

struct Voice {
    stages: Vec<Biquad>,
    shifter: Option<(Shifter, f32)>,
    drive: f32,
    wobble: f32,
    double: Option<(Line, f32, f32, f32)>,
    room: Option<Room>,
    dry: f32,
    out: f32,
    lfo: f32,
}

struct Channel {
    hp: Biquad,
    delay: Line,
    voice: Option<Voice>,
}

struct Chain {
    settings: Settings,
    rate: u32,
    channels: Vec<Channel>,
    // Gate
    floor_db: f32,
    gain: f32,
    hold: u32,
    sample_n: u64,
    sample: Option<Sample>,
}

fn drive_curve(x: f32, amount: f32) -> f32 {
    (x * amount).tanh() / amount.tanh()
}

struct Preset {
    pitch: f32,
    low: f32,
    presence: f32,
    high: f32,
    low_cut: f32,
    drive: f32,
    wobble: f32,
    room: Option<(f32, f32, f32, f32)>,
    double: Option<(f32, f32)>,
}

fn race_preset(race: &str) -> Preset {
    let p = |pitch, low, presence, high, low_cut, drive, wobble, room, double| Preset { pitch, low, presence, high, low_cut, drive, wobble, room, double };
    match race {
        "dwarf" => p(-2.5, 5., 1., -3., 60., 1.4, 0., Some((0.9, 3., 0.55, 0.12)), None),
        "elf" => p(1., -2., 1., 3.5, 140., 1., 0., Some((1.6, 2.6, 0.3, 0.1)), None),
        "halfling" => p(2.5, -3., 3., 1.5, 170., 1., 0., None, None),
        "gnome" => p(3.5, -4., 4., 2., 190., 1., 0., None, None),
        "half-orc" => p(-3., 6., 2.5, -2., 55., 2., 0., None, None),
        "tiefling" => p(-1., 2., 1., -2., 80., 1.2, 0., Some((1.4, 2.8, 0.6, 0.14)), Some((18., 0.35))),
        "dragonborn" => p(-3.5, 6., 2., -2.5, 50., 2.4, 0., Some((1.2, 3., 0.6, 0.1)), None),
        "goliath" => p(-2., 6., 1., -1., 50., 1.3, 0., Some((2., 2.4, 0.5, 0.12)), None),
        "elder" => p(-0.5, -2., 2., -1.5, 150., 1.2, 0.07, Some((0.8, 3., 0.45, 0.08)), None),
        "ghost" => p(-1., -3., 0., 2., 200., 1., 0.04, Some((3., 2., 0.35, 0.35)), Some((26., 0.5))),
        _ => p(0., 0., 1.5, 0., 80., 1., 0., None, None),
    }
}

impl Voice {
    fn new(effect: &str, race: &str, rate: f32) -> Option<Self> {
        let f = |k: &str, hz, q, g| Biquad::design(k, rate, hz, q, g);
        let mut v = Voice { stages: vec![], shifter: None, drive: 1., wobble: 0., double: None, room: None, dry: 1., out: 1., lfo: 0. };
        match effect {
            "vampire" => {
                v.stages = vec![f("lowshelf", 220., 1., 7.), f("highshelf", 4500., 1., -7.)];
                v.double = Some((Line::new((0.1 * rate) as usize), 0.024, 0.55, 0.006));
                v.room = Some(Room::new(rate, 2.8, 2.4, 0.6, 0.32));
                v.dry = 0.85;
                v.out = 0.6;
            }
            "gramophone" => {
                v.stages = vec![f("highpass", 320., 0.8, 0.), f("peaking", 1400., 1.2, 5.)];
                v.drive = 2.2;
                v.stages.push(f("lowpass", 3600., 0.9, 0.));
                v.room = Some(Room::new(rate, 1.1, 3., 0.45, 0.2));
                v.dry = 0.9;
                v.out = 0.7;
            }
            "character" => {
                let c = race_preset(race);
                if c.pitch.abs() >= 0.2 {
                    v.shifter = Some((Shifter::new(rate), 2f32.powf(c.pitch / 12.)));
                }
                v.stages = vec![f("highpass", c.low_cut, 0.7, 0.), f("lowshelf", 220., 1., c.low), f("peaking", 2800., 0.9, c.presence), f("highshelf", 6000., 1., c.high)];
                v.drive = c.drive;
                v.wobble = c.wobble;
                v.double = c.double.map(|(ms, level)| (Line::new((0.1 * rate) as usize), ms / 1000., level, 0.004));
                v.room = c.room.map(|(s, d, k, w)| Room::new(rate, s, d, k, w));
                v.dry = 0.9;
                v.out = if c.drive > 1.5 || c.double.is_some() { 0.68 } else if c.low > 3. { 0.78 } else { 0.9 };
            }
            _ => return None,
        }
        Some(v)
    }

    fn run(&mut self, x: f32, rate: f32) -> f32 {
        let mut y = x;
        if let Some((s, ratio)) = self.shifter.as_mut() {
            y = s.run(y, *ratio);
        }
        // The gramophone's order is band, horn, saturation, low-pass: drive sits before the last stage.
        let last = self.stages.len();
        for (i, st) in self.stages.iter_mut().enumerate() {
            if self.drive > 1.05 && i + 1 == last && last > 1 && self.wobble == 0. && self.double.is_none() && self.room.is_some() && self.shifter.is_none() && self.dry == 0.9 && self.out == 0.7 {
                y = drive_curve(y, self.drive);
            }
            y = st.run(y);
        }
        if self.stages.len() != 3 || self.out != 0.7 {
            if self.drive > 1.05 {
                y = drive_curve(y, self.drive);
            }
        }
        if self.wobble > 0. {
            self.lfo = (self.lfo + 5.5 / rate).fract();
            y *= 1. - self.wobble + self.wobble * (2. * PI * self.lfo).sin();
        }
        let mut sum = y * self.dry;
        if let Some((line, ms, level, depth)) = self.double.as_mut() {
            line.push(y);
            let wobble = (2. * PI * (self.lfo + 0.3)).sin() * *depth;
            sum += line.read((*ms + wobble) * rate) * *level;
        }
        if let Some(room) = self.room.as_mut() {
            sum += room.run(y);
        }
        sum * self.out
    }
}

/// Record-a-sample tap: the chain's output for a few seconds.
struct Sample {
    want: usize,
    data: Vec<i16>,
    raw: Vec<i16>,
}

static SAMPLE_DONE: OnceLock<Mutex<Option<(Vec<i16>, Vec<i16>, u32)>>> = OnceLock::new();

/// Starts recording `seconds` of the chain's output (and the untouched capture); None while armed idle.
pub fn record_sample(seconds: f32, rate_hint: u32) {
    // The chain must be running to tap it; the caller applies a pass-through when nothing else is on.
    if let Some(chain) = slot().lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        chain.sample = Some(Sample { want: (seconds * rate_hint as f32) as usize, data: Vec::new(), raw: Vec::new() });
    }
}

/// The finished recording: (processed, raw, sample rate), once, mono.
pub fn take_sample() -> Option<(Vec<i16>, Vec<i16>, u32)> {
    SAMPLE_DONE.get()?.lock().ok()?.take()
}

impl Chain {
    fn new(settings: Settings) -> Self {
        Self { settings, rate: 0, channels: Vec::new(), floor_db: -60., gain: 1., hold: 0, sample_n: 0, sample: None }
    }

    fn setup(&mut self, channels: usize, rate: u32) {
        let r = rate as f32;
        self.rate = rate;
        self.channels = (0..channels)
            .map(|_| Channel {
                hp: Biquad::design("highpass", r, 80., 0.7, 0.),
                delay: Line::new((2.0 * r) as usize + 4),
                voice: Voice::new(&self.settings.effect, &self.settings.race, r),
            })
            .collect();
    }

    fn process(&mut self, data: &mut [i16], channels: usize, rate: u32) {
        if self.rate != rate || self.channels.len() != channels {
            self.setup(channels, rate);
        }
        let frames = data.len() / channels;
        let r = rate as f32;
        // The level arriving at the gate (RMS over this buffer, all channels).
        let sum: f32 = data.iter().map(|&s| (s as f32 / 32768.).powi(2)).sum();
        let rms = (sum / data.len().max(1) as f32).sqrt();
        let db = if rms > 1e-6 { 20. * rms.log10() } else { -120. };
        INPUT_DB_X10.store(((db.clamp(-120., 0.) + 120.) * 10.) as u32, Ordering::Relaxed);
        // Gate: manual threshold, or "auto": a floor that follows the quiet parts, open 12 dB above it.
        let mut target = 1.;
        if self.settings.gate {
            let threshold = match self.settings.sensitivity {
                Some(t) => t,
                None => {
                    self.floor_db = if db < self.floor_db { self.floor_db * 0.8 + db * 0.2 } else { self.floor_db + 0.15 * (db - self.floor_db).min(1.) * 0.05 };
                    self.floor_db = self.floor_db.clamp(-70., -35.);
                    self.floor_db + 12.
                }
            };
            if db >= threshold {
                self.hold = (0.25 * r) as u32;
            } else if self.hold > 0 {
                self.hold = self.hold.saturating_sub(frames as u32);
            }
            target = if self.hold > 0 { 1. } else { 0. };
            GATE_OPEN.store(target > 0.5, Ordering::Relaxed);
        } else {
            GATE_OPEN.store(true, Ordering::Relaxed);
        }
        let step_up = 1. / (0.005 * r);
        let step_down = 1. / (0.08 * r);
        let delay = self.settings.delay_ms as f32 * r / 1000.;
        let clarity = self.settings.clarity;
        for n in 0..frames {
            if self.gain < target {
                self.gain = (self.gain + step_up).min(target);
            } else if self.gain > target {
                self.gain = (self.gain - step_down).max(target);
            }
            for (c, ch) in self.channels.iter_mut().enumerate() {
                let i = n * channels + c;
                let mut x = data[i] as f32 / 32768.;
                if clarity {
                    x = ch.hp.run(x);
                }
                x *= self.gain;
                if let Some(v) = ch.voice.as_mut() {
                    x = v.run(x, r);
                }
                if delay >= 1. {
                    ch.delay.push(x);
                    x = ch.delay.read(delay);
                }
                data[i] = (x.clamp(-1., 1.) * 32767.) as i16;
            }
        }
        if let Some(s) = self.sample.as_mut() {
            for n in 0..frames {
                s.data.push(data[n * channels]);
            }
            if s.data.len() >= s.want {
                let done = self.sample.take().map(|s| (s.data, s.raw, rate));
                *SAMPLE_DONE.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner()) = done;
            }
        }
        self.sample_n += frames as u64;
        if self.sample_n % (rate as u64 * 2) < frames as u64 {
            crate::trace(format!("mic chain: {} frames at {rate} Hz x{channels}, input {db:.1} dB, gate {}, effect {}", self.sample_n, if self.gain > 0.5 { "open" } else { "closed" }, self.settings.effect));
        }
    }
}

/// Development: HOFFLE_DEV_CHAIN_TEST=1 runs a made-up tone (no device) through each effect and prints levels.
pub fn selftest() {
    let rate = 48000u32;
    let tone = |n: usize| -> Vec<i16> { (0..n).map(|i| (((i as f32 / rate as f32) * 220. * 2. * PI).sin() * 0.3 * 32767.) as i16 * if (i / 4800) % 10 < 7 { 1 } else { 0 }).collect() };
    let rms = |d: &[i16]| (d.iter().map(|&s| (s as f64 / 32768.).powi(2)).sum::<f64>() / d.len().max(1) as f64).sqrt();
    for (effect, race, gate, delay, clarity) in [("none", "human", false, 250u32, false), ("none", "human", true, 0, true), ("vampire", "human", false, 0, false), ("gramophone", "human", false, 0, false), ("character", "dwarf", false, 0, false), ("character", "ghost", false, 0, false), ("character", "gnome", false, 0, true)] {
        let mut chain = Chain::new(Settings { gate, sensitivity: Some(-40.), clarity, effect: effect.into(), race: race.into(), delay_ms: delay });
        let input = tone(rate as usize * 2);
        let mut out = input.clone();
        let t0 = std::time::Instant::now();
        // 10 ms buffers, as the device hands them over.
        for buf in out.chunks_mut(480) {
            chain.process(buf, 1, rate);
        }
        let took = t0.elapsed();
        let peak = out.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        let first_ms = out.iter().position(|&s| s.unsigned_abs() > 300).map(|i| i as f32 * 1000. / rate as f32);
        eprintln!("chain {effect}/{race} gate={gate} delay={delay}: in rms {:.3} -> out rms {:.3}, peak {peak}, first sound at {:?} ms, {:.2} ms of dsp per 2 s", rms(&input), rms(&out), first_ms, took.as_secs_f64() * 1000.);
    }
}
