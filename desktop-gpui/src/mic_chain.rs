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

fn tone_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("HOFFLE_DEV_MIC_TONE").is_some())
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
    /// "none", "singer" (autotune), "vampire", "gramophone" or "character".
    pub effect: String,
    pub race: String,
    /// What measuring found of the voice (middle pitch Hz, brightness Hz), when it was measured.
    pub measured: Option<(f32, f32)>,
    pub delay_ms: u32,
}

impl Settings {
    fn idle(&self) -> bool {
        // Clarity alone is not worth a hook: libwebrtc's own high-pass already trims the rumble.
        !tone_on() && !self.gate && self.effect == "none" && self.delay_ms == 0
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

/// The pitch tuner of public/tune-worklet.js, as far as this app needs it: YIN on a copy decimated by four,
/// then pitch-synchronous overlap-add (two-period Hann grains laid a little closer or further apart than
/// they were taken). With `fixed` it moves every sound by those semitones (a character's voice); without,
/// it pulls the sung note onto the nearest semitone (the singing voice's autotune). With nothing to
/// correct, the grains go back where they came from and add up to the input unchanged.
struct Tune {
    low_rate: f32,
    hop_s: f32,
    min_tau: usize,
    max_tau: usize,
    max_period: i64,
    latency: i64,
    input: Vec<f32>,
    output: Vec<f32>,
    weight: Vec<f32>,
    written: i64,
    low: Vec<f32>,
    low_count: usize,
    since_yin: usize,
    diff: Vec<f32>,
    lp: Biquad,
    period: f32,
    voiced: bool,
    note: Option<f32>,
    centre: f32,
    unvoiced_for: f32,
    shift: f32,
    ratio: f32,
    retune: f32,
    settle: f32,
    synthesis: f64,
    analysis: f64,
    analysis_period: f64,
    fixed: Option<f32>,
}

const TUNE_RING: usize = 8192;
const TUNE_MASK: i64 = TUNE_RING as i64 - 1;
const TUNE_WINDOW: usize = 384;
const TUNE_HOP: usize = 64;
const TUNE_DECIMATE: usize = 4;
const UNVOICED_PERIOD: f32 = 256.;

impl Tune {
    fn new(rate: f32, fixed: Option<f32>) -> Self {
        let low_rate = rate / TUNE_DECIMATE as f32;
        let max_tau = (low_rate / 75.).ceil() as usize;
        let min_tau = (low_rate / 1100.).floor() as usize;
        let max_period = (rate / 75.).ceil() as i64;
        let hop_s = (TUNE_HOP * TUNE_DECIMATE) as f32 / rate;
        Self {
            low_rate,
            hop_s,
            min_tau,
            max_tau,
            max_period,
            latency: (2.6 * max_period as f32).ceil() as i64,
            input: vec![0.; TUNE_RING],
            output: vec![0.; TUNE_RING],
            weight: vec![0.; TUNE_RING],
            written: 0,
            low: vec![0.; 1024],
            low_count: 0,
            since_yin: 0,
            diff: vec![0.; max_tau + 2],
            lp: Biquad::design("lowpass", rate, 1500., 0.707, 0.),
            period: UNVOICED_PERIOD,
            voiced: false,
            note: None,
            centre: 0.,
            unvoiced_for: 0.,
            shift: 0.,
            ratio: 1.,
            retune: 1. - (-hop_s / 0.005).exp(),
            settle: 1. - (-hop_s / 0.06).exp(),
            synthesis: 0.,
            analysis: 0.,
            analysis_period: UNVOICED_PERIOD as f64,
            fixed,
        }
    }

    /// YIN over the newest window of the low-rate copy: the period in low-rate samples, or 0 for no pitch.
    fn detect(&mut self) -> f32 {
        let end = self.low_count;
        if end < TUNE_WINDOW + self.max_tau {
            return 0.;
        }
        let start = end - TUNE_WINDOW - self.max_tau;
        let at = |low: &[f32], i: usize| low[(start + i) & 1023];
        let energy: f32 = (0..TUNE_WINDOW).map(|j| at(&self.low, j).powi(2)).sum();
        if (energy / TUNE_WINDOW as f32).sqrt() < 0.006 {
            return 0.;
        }
        let d = &mut self.diff;
        let mut running = 0.;
        d[0] = 1.;
        let mut best = 0;
        for tau in 1..=self.max_tau {
            let mut sum = 0.;
            for j in 0..TUNE_WINDOW {
                let delta = at(&self.low, j) - at(&self.low, j + tau);
                sum += delta * delta;
            }
            running += sum;
            d[tau] = if running > 0. { sum * tau as f32 / running } else { 1. };
            if tau > self.min_tau + 1 && best == 0 && d[tau - 1] < 0.25 && d[tau - 1] <= d[tau] {
                best = tau - 1;
                break;
            }
        }
        if best == 0 {
            return 0.;
        }
        let (a, b, c) = (d[best - 1], d[best], d[best + 1]);
        let denom = a - 2. * b + c;
        best as f32 + if denom != 0. { 0.5 * (a - c) / denom } else { 0. }
    }

    fn analyse(&mut self) {
        let tau = self.detect();
        let mut target = 0.;
        if tau > 0. {
            let hz = self.low_rate / tau;
            let midi = 69. + 12. * (hz / 440.).log2();
            let near = midi.round();
            match self.note {
                None => {
                    self.centre = midi;
                    self.note = Some(near);
                }
                Some(note) => {
                    self.centre += (midi - self.centre) * self.settle;
                    let centre_near = self.centre.round();
                    if (self.centre - centre_near).abs() + 0.2 < (self.centre - note).abs() {
                        self.note = Some(centre_near);
                    } else if (midi - near).abs() + 0.5 < (midi - note).abs() {
                        self.note = Some(near);
                        self.centre = midi;
                    }
                }
            }
            if self.fixed.is_none() {
                target = (-(midi - self.note.unwrap_or(near))).clamp(-0.8, 0.8);
            }
            self.period = (tau * TUNE_DECIMATE as f32).clamp((self.min_tau * TUNE_DECIMATE) as f32, self.max_period as f32);
            self.voiced = true;
            self.unvoiced_for = 0.;
        } else {
            self.voiced = false;
            self.unvoiced_for += self.hop_s;
            if self.unvoiced_for > 0.12 {
                self.note = None;
            }
        }
        self.shift += (target - self.shift) * self.retune;
        if !self.voiced && self.shift.abs() < 0.002 {
            self.shift = 0.;
        }
        if let Some(f) = self.fixed {
            self.shift = f;
        }
        self.ratio = 2f32.powf(self.shift / 12.);
    }

    fn grain(&mut self, centre: i64, place: i64, half: i64) {
        for i in 0..2 * half {
            let w = 0.5 - 0.5 * (PI * i as f32 / half as f32).cos();
            let offset = i - half;
            let at = ((place + offset) & TUNE_MASK) as usize;
            self.output[at] += self.input[((centre + offset) & TUNE_MASK) as usize] * w;
            self.weight[at] += w;
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        self.input[(self.written & TUNE_MASK) as usize] = x;
        let y = self.lp.run(x);
        if self.written % TUNE_DECIMATE as i64 == 0 {
            self.low[self.low_count & 1023] = y;
            self.low_count += 1;
            self.since_yin += 1;
            if self.since_yin >= TUNE_HOP {
                self.since_yin = 0;
                self.analyse();
            }
        }
        self.written += 1;
        // Lay down every grain that reaches into the sample about to be read.
        let read = self.written - 1 - self.latency;
        let read_to = read + 1;
        while (self.synthesis as i64) - self.max_period < read_to {
            let half = (if self.voiced { self.period } else { UNVOICED_PERIOD }).round() as i64;
            if (self.synthesis as i64) - half >= read_to {
                break;
            }
            while self.analysis + self.analysis_period / 2. < self.synthesis {
                self.analysis += self.analysis_period;
                self.analysis_period = half as f64;
            }
            let newest = self.written - 1 - half;
            let centre = (self.analysis.round() as i64).min(newest);
            self.grain(centre, self.synthesis.round() as i64, half);
            self.synthesis += half as f64 / self.ratio as f64;
        }
        if read < 0 {
            return 0.;
        }
        let i = (read & TUNE_MASK) as usize;
        let out = self.output[i] / self.weight[i].max(0.1);
        self.output[i] = 0.;
        self.weight[i] = 0.;
        out
    }
}

/// A feed-forward compressor (Web Audio's DynamicsCompressorNode in spirit): threshold, knee, ratio, attack, release.
struct Comp {
    env: f32,
    attack: f32,
    release: f32,
    threshold: f32,
    knee: f32,
    ratio: f32,
}

impl Comp {
    fn new(rate: f32, threshold: f32, knee: f32, ratio: f32, attack: f32, release: f32) -> Self {
        Self { env: 0., attack: (-1. / (attack * rate)).exp(), release: (-1. / (release * rate)).exp(), threshold, knee, ratio }
    }
    fn run(&mut self, x: f32) -> f32 {
        let level = x.abs();
        let coeff = if level > self.env { self.attack } else { self.release };
        self.env = coeff * self.env + (1. - coeff) * level;
        let over = 20. * self.env.max(1e-6).log10() - self.threshold;
        let slope = 1. / self.ratio - 1.;
        let gain_db = if 2. * over < -self.knee {
            0.
        } else if 2. * over.abs() <= self.knee {
            slope * (over + self.knee / 2.).powi(2) / (2. * self.knee)
        } else {
            slope * over
        };
        x * 10f32.powf(gain_db / 20.)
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
    /// Before the compressor (the singing voice's rumble and boxiness cuts).
    pre: Vec<Biquad>,
    comp: Option<Comp>,
    stages: Vec<Biquad>,
    tune: Option<Tune>,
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
    /// How bright (spectral centroid, Hz) the result should sound.
    bright: f32,
}

fn race_preset(race: &str) -> Preset {
    let p = |pitch, low, presence, high, low_cut, drive, wobble, room, double, bright| Preset { pitch, low, presence, high, low_cut, drive, wobble, room, double, bright };
    match race {
        "dwarf" => p(-2.5, 5., 1., -3., 60., 1.4, 0., Some((0.9, 3., 0.55, 0.12)), None, 1300.),
        "elf" => p(1., -2., 1., 3.5, 140., 1., 0., Some((1.6, 2.6, 0.3, 0.1)), None, 2300.),
        "halfling" => p(2.5, -3., 3., 1.5, 170., 1., 0., None, None, 2400.),
        "gnome" => p(3.5, -4., 4., 2., 190., 1., 0., None, None, 2600.),
        "half-orc" => p(-3., 6., 2.5, -2., 55., 2., 0., None, None, 1400.),
        "tiefling" => p(-1., 2., 1., -2., 80., 1.2, 0., Some((1.4, 2.8, 0.6, 0.14)), Some((18., 0.35)), 1500.),
        "dragonborn" => p(-3.5, 6., 2., -2.5, 50., 2.4, 0., Some((1.2, 3., 0.6, 0.1)), None, 1250.),
        "goliath" => p(-2., 6., 1., -1., 50., 1.3, 0., Some((2., 2.4, 0.5, 0.12)), None, 1400.),
        "elder" => p(-0.5, -2., 2., -1.5, 150., 1.2, 0.07, Some((0.8, 3., 0.45, 0.08)), None, 1600.),
        "ghost" => p(-1., -3., 0., 2., 200., 1., 0.04, Some((3., 2., 0.35, 0.35)), Some((26., 0.5)), 2000.),
        _ => p(0., 0., 1.5, 0., 80., 1., 0., None, None, 1700.),
    }
}

/// designCharacterVoice (voice-effects.ts): the race's shape fitted to how this person sounds. A deep voice
/// is moved down less to be a dwarf (and more to be a gnome), staying within 80-320 Hz; a bright voice gets
/// more of its top taken off to sound dark. Returns the preset with the pitch (semitones) and air (dB) set.
pub fn design_character(race: &str, measured: Option<(f32, f32)>) -> (f32, f32) {
    let c = race_preset(race);
    let (mut pitch, mut high) = (c.pitch, c.high);
    if let Some((hz, bright)) = measured {
        if hz > 0. {
            let target = (hz * 2f32.powf(pitch / 12.)).clamp(80., 320.);
            pitch = 12. * (target / hz).log2();
        }
        if bright > 0. {
            high = (c.high + ((c.bright - bright) / c.bright) * 8.).clamp(-9., 7.);
        }
    }
    ((pitch * 10.).round() / 10., (high * 10.).round() / 10.)
}

/// The numbers the settings panel shows for a design: (pitch st, chest dB, air dB, room, double).
pub fn character_summary(race: &str, measured: Option<(f32, f32)>) -> (f32, f32, f32, bool, bool) {
    let c = race_preset(race);
    let (pitch, high) = design_character(race, measured);
    (pitch, c.low, high, c.room.is_some(), c.double.is_some())
}

impl Voice {
    fn new(effect: &str, race: &str, measured: Option<(f32, f32)>, rate: f32) -> Option<Self> {
        let f = |k: &str, hz, q, g| Biquad::design(k, rate, hz, q, g);
        let mut v = Voice { pre: vec![], comp: None, stages: vec![], tune: None, drive: 1., wobble: 0., double: None, room: None, dry: 1., out: 1., lfo: 0. };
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
            "singer" => {
                // The autotune first, then the polish a vocal gets before it sits on a track: the rumble
                // out, a little less boxiness, steady dynamics, presence and air, and a small quiet room.
                v.tune = Some(Tune::new(rate, None));
                v.pre = vec![f("highpass", 90., 0.7, 0.), f("peaking", 300., 1., -2.)];
                v.comp = Some(Comp::new(rate, -26., 12., 3., 0.006, 0.2));
                v.stages = vec![f("peaking", 3200., 0.9, 3.), f("highshelf", 10000., 1., 2.5)];
                v.room = Some(Room::new(rate, 0.45, 4., 0.4, 0.07));
                v.dry = 1.;
                v.out = 1.25;
            }
            "character" => {
                let c = race_preset(race);
                let (pitch, high) = design_character(race, measured);
                if pitch.abs() >= 0.2 {
                    v.tune = Some(Tune::new(rate, Some(pitch.clamp(-7., 7.))));
                }
                v.stages = vec![f("highpass", c.low_cut, 0.7, 0.), f("lowshelf", 220., 1., c.low), f("peaking", 2800., 0.9, c.presence), f("highshelf", 6000., 1., high)];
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
        if let Some(t) = self.tune.as_mut() {
            y = t.run(y);
        }
        for st in self.pre.iter_mut() {
            y = st.run(y);
        }
        if let Some(c) = self.comp.as_mut() {
            y = c.run(y);
        }
        // The gramophone's order is band, horn, saturation, low-pass: drive sits before the last stage.
        let last = self.stages.len();
        for (i, st) in self.stages.iter_mut().enumerate() {
            if self.drive > 1.05 && i + 1 == last && last > 1 && self.wobble == 0. && self.double.is_none() && self.room.is_some() && self.tune.is_none() && self.dry == 0.9 && self.out == 0.7 {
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
                voice: Voice::new(&self.settings.effect, &self.settings.race, self.settings.measured, r),
            })
            .collect();
    }

    fn process(&mut self, data: &mut [i16], channels: usize, rate: u32) {
        if self.rate != rate || self.channels.len() != channels {
            self.setup(channels, rate);
        }
        // Development: HOFFLE_DEV_MIC_TONE=1 swaps what the microphone heard for a made-up voice-like tone
        // (220 Hz and two harmonics, half a second on and off), so a test can unmute without any real audio.
        if tone_on() {
            let frames = data.len() / channels;
            for n in 0..frames {
                let t = (self.sample_n + n as u64) as f32 / rate as f32;
                let env = if (t * 2.).floor() as u64 % 2 == 0 { 1. } else { 0. };
                let v = ((2. * PI * 220. * t).sin() + 0.5 * (2. * PI * 440. * t).sin() + 0.25 * (2. * PI * 660. * t).sin()) * 0.15 * env;
                for c in 0..channels {
                    data[n * channels + c] = (v * 32767.) as i16;
                }
            }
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
            crate::trace(format!("mic chain: {} frames at {rate} Hz x{channels}, tone {}, input {db:.1} dB, gate {}, effect {}", self.sample_n, tone_on(), if self.gain > 0.5 { "open" } else { "closed" }, self.settings.effect));
        }
    }
}

/// Development: HOFFLE_DEV_CHAIN_TEST=1 runs a made-up tone (no device) through each effect and prints levels.
pub fn selftest() {
    let rate = 48000u32;
    let tone = |n: usize| -> Vec<i16> { (0..n).map(|i| (((i as f32 / rate as f32) * 220. * 2. * PI).sin() * 0.3 * 32767.) as i16 * if (i / 4800) % 10 < 7 { 1 } else { 0 }).collect() };
    let rms = |d: &[i16]| (d.iter().map(|&s| (s as f64 / 32768.).powi(2)).sum::<f64>() / d.len().max(1) as f64).sqrt();
    for (effect, race, gate, delay, clarity) in [("none", "human", false, 250u32, false), ("none", "human", true, 0, true), ("vampire", "human", false, 0, false), ("gramophone", "human", false, 0, false), ("character", "dwarf", false, 0, false), ("character", "ghost", false, 0, false), ("character", "gnome", false, 0, true), ("singer", "human", false, 0, false)] {
        let mut chain = Chain::new(Settings { gate, sensitivity: Some(-40.), clarity, effect: effect.into(), race: race.into(), measured: None, delay_ms: delay });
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
    // Pitch checks on a steady tone: a flat singer is pulled onto the note, a character is moved by its race.
    let hz_of = |d: &[i16]| {
        let tail = &d[d.len() * 6 / 10..];
        let crossings = tail.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
        crossings as f32 / (tail.len() as f32 / rate as f32)
    };
    for (effect, race, measured, hz, want) in [("singer", "human", None, 225., "220 (A3)"), ("singer", "human", None, 235., "233 (A#3)"), ("character", "dwarf", Some((220., 1700.)), 220., "190"), ("character", "gnome", Some((220., 1700.)), 220., "270"), ("none", "human", None, 220., "220")] {
        let mut chain = Chain::new(Settings { gate: false, sensitivity: None, clarity: false, effect: effect.into(), race: race.into(), measured, delay_ms: 0 });
        let mut d: Vec<i16> = (0..rate as usize * 3).map(|i| (((i as f32 / rate as f32) * hz * 2. * PI).sin() * 0.3 * 32767.) as i16).collect();
        for buf in d.chunks_mut(480) {
            chain.process(buf, 1, rate);
        }
        eprintln!("pitch {effect}/{race} {hz} Hz in -> {:.1} Hz out (wanted about {want})", hz_of(&d));
    }
    // Measuring a synthetic voice: a 150 Hz buzz with some harmonics.
    let voice: Vec<f32> = (0..rate as usize * 3).map(|i| { let t = i as f32 / rate as f32; ((2. * PI * 150. * t).sin() + 0.5 * (2. * PI * 300. * t).sin() + 0.3 * (2. * PI * 450. * t).sin()) * 0.2 }).collect();
    eprintln!("measure_voice (150 Hz buzz): {:?}", measure_voice(&voice, rate));
}

/// Runs mono samples through the chain the way a call would (gate, clarity, effect, delay), for the
/// record-a-sample test; the result is as long as the input.
pub fn process_offline(settings: Settings, input: &[f32], rate: u32) -> Vec<i16> {
    let mut chain = Chain::new(settings);
    let mut out: Vec<i16> = input.iter().map(|&x| (x.clamp(-1., 1.) * 32767.) as i16).collect();
    for buf in out.chunks_mut(480) {
        chain.process(buf, 1, rate);
    }
    out
}

/// measureVoice (voice-effects.ts): the middle of a voice's pitch (autocorrelation, 70-400 Hz) and how
/// bright it is (spectral centroid, 100 Hz - 8 kHz), from mono samples. Returns (pitch Hz, brightness Hz,
/// share of frames that were voiced); pitch 0 when nothing was heard.
pub fn measure_voice(samples: &[f32], rate: u32) -> (u32, u32, f32) {
    const N: usize = 2048;
    let hop = (rate as usize * 40) / 1000;
    let (min_lag, max_lag) = (rate as usize / 400, rate as usize / 70);
    let mut pitches = Vec::new();
    let mut centroids = Vec::new();
    let mut frames = 0usize;
    let mut at = 0;
    while at + N <= samples.len() {
        let frame = &samples[at..at + N];
        at += hop;
        frames += 1;
        let energy: f32 = frame.iter().map(|v| v * v).sum();
        if (energy / N as f32).sqrt() < 0.012 {
            continue;
        }
        let (mut best, mut best_lag) = (0f32, 0usize);
        for lag in min_lag..=max_lag {
            let (mut sum, mut a, mut b) = (0f32, 0f32, 0f32);
            for i in 0..N - lag {
                sum += frame[i] * frame[i + lag];
                a += frame[i] * frame[i];
                b += frame[i + lag] * frame[i + lag];
            }
            let r = sum / (a * b).max(1e-12).sqrt();
            if r > best {
                best = r;
                best_lag = lag;
            }
        }
        if best > 0.6 && best_lag > 0 {
            pitches.push(rate as f32 / best_lag as f32);
        }
        // Brightness: where the energy sits (a Hann-windowed FFT of the frame).
        let mut re: Vec<f32> = frame.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (2. * PI * i as f32 / N as f32).cos())).collect();
        let mut im = vec![0f32; N];
        fft(&mut re, &mut im);
        let (mut weighted, mut total) = (0f32, 0f32);
        for k in 0..N / 2 {
            let hz = k as f32 * rate as f32 / N as f32;
            if !(100. ..=8000.).contains(&hz) {
                continue;
            }
            let m = (re[k] * re[k] + im[k] * im[k]).sqrt();
            weighted += m * hz;
            total += m;
        }
        if total > 0. {
            centroids.push(weighted / total);
        }
    }
    let median = |mut v: Vec<f32>| {
        if v.is_empty() {
            return 0.;
        }
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };
    let voiced = if frames > 0 { pitches.len() as f32 / frames as f32 } else { 0. };
    (median(pitches).round() as u32, median(centroids).round() as u32, voiced)
}

/// An in-place radix-2 FFT (the length is a power of two).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2. * PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1f32, 0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}
