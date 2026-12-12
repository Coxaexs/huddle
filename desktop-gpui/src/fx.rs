//! Camera effects (app/lib/virtual-background.ts): bokeh blur, virtual backdrops and the five
//! colour looks, applied to every camera picture before it is shown to you and sent.
//!
//! The web cuts the person out with MediaPipe's SelfieSegmentation; here Apple's Vision person
//! segmentation (VNGeneratePersonSegmentationRequest) makes the mask, on a worker thread, and the
//! newest mask is used for the next frame, as the web does (it also shows a plain blur or backdrop
//! until the first mask arrives). Everything else is plain pixel work on BGRA frames.
//! `HOFFLE_DEV_FAKE_MASK=1` swaps Vision for an ellipse in the middle (tests with the test
//! pattern, which has no person in it).
#![allow(unexpected_cfgs)]

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use cocoa::base::{id, nil};
use objc::{class, msg_send, sel, sel_impl};

#[link(name = "Vision", kind = "framework")]
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferCreate(alloc: *const c_void, w: usize, h: usize, format: u32, attrs: *const c_void, out: *mut *mut c_void) -> i32;
    fn CVPixelBufferLockBaseAddress(pb: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(pb: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(pb: *mut c_void) -> *mut u8;
    fn CVPixelBufferGetBytesPerRow(pb: *mut c_void) -> usize;
    fn CVPixelBufferGetWidth(pb: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(pb: *mut c_void) -> usize;
    fn CVPixelBufferRelease(pb: *mut c_void);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    None,
    Blur,
    Image,
    Studio,
    Cyberpunk,
    Sunset,
    Matrix,
    Cosmos,
}

impl Mode {
    pub fn id(self) -> &'static str {
        match self {
            Mode::None => "none",
            Mode::Blur => "blur",
            Mode::Image => "image",
            Mode::Studio => "studio",
            Mode::Cyberpunk => "cyberpunk",
            Mode::Sunset => "sunset",
            Mode::Matrix => "matrix",
            Mode::Cosmos => "cosmos",
        }
    }
    pub fn from_id(id: &str) -> Mode {
        [Mode::Blur, Mode::Image, Mode::Studio, Mode::Cyberpunk, Mode::Sunset, Mode::Matrix, Mode::Cosmos].into_iter().find(|m| m.id() == id).unwrap_or(Mode::None)
    }
}

/// What is switched on: the mode, the blur in px (4–36) and the backdrop ("preset:…" or "custom:…").
#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub mode: Mode,
    pub blur: u32,
    pub image: String,
}

impl Default for Config {
    fn default() -> Self {
        Self { mode: Mode::None, blur: 14, image: "preset:cyberpunk".into() }
    }
}

static CFG: Mutex<Option<Config>> = Mutex::new(None);
/// Bumped when the mode changes, so the old mask is dropped (setMode clears it on the web too).
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn dir() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite"))
}

/// Saved on this computer like huddle_camera_bg / huddle_camera_blur_amount / huddle_camera_bg_image.
pub fn config() -> Config {
    let mut guard = CFG.lock().unwrap();
    if guard.is_none() {
        let saved: serde_json::Value = dir().and_then(|d| std::fs::read(d.join("camera-fx.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let d = Config::default();
        // Tests: HOFFLE_DEV_FX_MODE=<mode> (and HOFFLE_DEV_FX_IMAGE) instead of the saved choice; nothing is written then.
        let saved = if std::env::var_os("HOFFLE_DEV_FX_MODE").is_some() {
            serde_json::json!({ "mode": std::env::var("HOFFLE_DEV_FX_MODE").unwrap_or_default(), "image": std::env::var("HOFFLE_DEV_FX_IMAGE").ok() })
        } else {
            saved
        };
        *guard = Some(Config {
            mode: saved["mode"].as_str().map(Mode::from_id).unwrap_or(d.mode),
            blur: saved["blur"].as_u64().map(|v| (v as u32).clamp(4, 36)).unwrap_or(d.blur),
            image: saved["image"].as_str().map(str::to_string).unwrap_or(d.image),
        });
    }
    guard.clone().unwrap()
}

pub fn set_config(next: Config) {
    let next = Config { blur: next.blur.clamp(4, 36), ..next };
    let old = config();
    if old.mode != next.mode {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
    if let Some(d) = dir().filter(|_| std::env::var_os("HOFFLE_DEV_FX_MODE").is_none()) {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("camera-fx.json"), serde_json::json!({ "mode": next.mode.id(), "blur": next.blur, "image": next.image }).to_string());
    }
    *CFG.lock().unwrap() = Some(next);
}

// ---- the backdrops ---------------------------------------------------------------------------

/// The seven built-in backdrops: (id, name, emoji, description, svg).
pub const PRESETS: [(&str, &str, &str, &str, &str); 7] = [
    ("preset:cyberpunk", "Cyberpunk Den", "🌆", "Neon lit battlestation room with purple and cyan glow", include_str!("../resources/camera-bg/cyberpunk.svg")),
    ("preset:office", "Cozy Bookshelf", "📚", "Modern minimalist wooden bookshelves with greenery and warm pendant lighting", include_str!("../resources/camera-bg/office.svg")),
    ("preset:cafe", "Rainy Cafe", "☕", "Atmospheric evening coffee shop with warm ambient lighting", include_str!("../resources/camera-bg/cafe.svg")),
    ("preset:sunset", "Golden Sunset", "🌅", "Vibrant golden hour gradient over quiet mountain peaks", include_str!("../resources/camera-bg/sunset.svg")),
    ("preset:lofi", "Lo-Fi Bedroom", "🎧", "Chill anime evening room with moonlit window and fairy lights", include_str!("../resources/camera-bg/lofi.svg")),
    ("preset:scifi", "Spaceship Bridge", "🚀", "Starship cockpit overlooking a ringed gas giant in outer space", include_str!("../resources/camera-bg/scifi.svg")),
    ("preset:studio", "Studio Spotlight", "🎙️", "Deep obsidian violet backdrop with smooth architectural spotlight", include_str!("../resources/camera-bg/studio.svg")),
];

#[derive(Clone, Debug)]
pub struct Custom {
    pub id: String,
    pub name: String,
}

fn custom_dir() -> Option<PathBuf> {
    Some(dir()?.join("camera-backgrounds"))
}

fn custom_file(id: &str) -> Option<PathBuf> {
    Some(custom_dir()?.join(format!("{}.img", id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_"))))
}

/// The uploaded backdrops, newest first (up to twelve, as the web keeps).
pub fn customs() -> Vec<Custom> {
    let saved: serde_json::Value = custom_dir().and_then(|d| std::fs::read(d.join("index.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    saved.as_array().map(|a| a.iter().filter_map(|v| Some(Custom { id: v["id"].as_str()?.into(), name: v["name"].as_str()?.into() })).collect()).unwrap_or_default()
}

fn write_customs(list: &[Custom]) {
    if let Some(d) = custom_dir() {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("index.json"), serde_json::Value::Array(list.iter().map(|c| serde_json::json!({ "id": c.id, "name": c.name })).collect()).to_string());
    }
}

/// saveCustomBackground: the picture is kept as it is, the list's name is the file name (30 letters).
pub fn save_custom(name: &str, source: &std::path::Path) -> Option<Custom> {
    let bytes = std::fs::read(source).ok()?;
    image::load_from_memory(&bytes).ok()?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    let id = format!("custom:{stamp}-{:04x}", (stamp as u64).wrapping_mul(2654435761) & 0xffff);
    std::fs::create_dir_all(custom_dir()?).ok()?;
    std::fs::write(custom_file(&id)?, bytes).ok()?;
    let item = Custom { id, name: name.chars().take(30).collect() };
    let mut list = customs();
    list.insert(0, item.clone());
    for old in list.split_off(list.len().min(12)) {
        let _ = custom_file(&old.id).map(std::fs::remove_file);
    }
    write_customs(&list);
    Some(item)
}

pub fn delete_custom(id: &str) {
    let list: Vec<Custom> = customs().into_iter().filter(|c| c.id != id).collect();
    write_customs(&list);
    if let Some(f) = custom_file(id) {
        let _ = std::fs::remove_file(f);
    }
}

/// A backdrop as BGRA, cover-fitted to w x h (drawCoverImage).
fn load_backdrop(id: &str, w: u32, h: u32) -> Option<Vec<u8>> {
    let rgba: Vec<u8> = if let Some(preset) = PRESETS.iter().find(|p| p.0 == id) {
        let tree = resvg::usvg::Tree::from_str(preset.4, &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        let scale = (w as f32 / size.width()).max(h as f32 / size.height());
        let (dx, dy) = ((w as f32 - size.width() * scale) / 2., (h as f32 - size.height() * scale) / 2.);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy), &mut pixmap.as_mut());
        pixmap.pixels().iter().flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), 255]
        }).collect()
    } else {
        let bytes = std::fs::read(custom_file(id)?).ok()?;
        let img = image::load_from_memory(&bytes).ok()?;
        img.resize_to_fill(w, h, image::imageops::FilterType::Triangle).to_rgba8().into_raw()
    };
    Some(rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect())
}

/// A backdrop for the picker's tiles, rendered once.
pub fn thumbnail(id: &str) -> Option<Arc<gpui::RenderImage>> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<String, Option<Arc<gpui::RenderImage>>>> = RefCell::new(HashMap::new());
    }
    if let Some(hit) = CACHE.with(|c| c.borrow().get(id).cloned()) {
        return hit;
    }
    let made = load_backdrop(id, 320, 180).and_then(|bgra| Some(Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(image::RgbaImage::from_raw(320, 180, bgra)?)]))));
    CACHE.with(|c| c.borrow_mut().insert(id.to_string(), made.clone()));
    made
}

// ---- Vision ----------------------------------------------------------------------------------

struct Mask {
    w: u32,
    h: u32,
    data: Vec<u8>,
}

struct Segmenter {
    tx: std::sync::mpsc::SyncSender<(Vec<u8>, u32, u32, u64)>,
}

/// Person segmentation of one BGRA picture: an 8-bit matte, 255 where a person is.
fn segment(bgra: &[u8], w: u32, h: u32) -> Option<Mask> {
    if std::env::var_os("HOFFLE_DEV_FAKE_MASK").is_some() {
        let mut data = vec![0u8; (w * h) as usize];
        let (cx, cy, rx, ry) = (w as f32 / 2., h as f32 * 0.55, w as f32 * 0.2, h as f32 * 0.42);
        for y in 0..h {
            for x in 0..w {
                let d = ((x as f32 - cx) / rx).powi(2) + ((y as f32 - cy) / ry).powi(2);
                data[(y * w + x) as usize] = (((1.1 - d) * 8.).clamp(0., 1.) * 255.) as u8;
            }
        }
        return Some(Mask { w, h, data });
    }
    objc::rc::autoreleasepool(|| {
        // SAFETY: Vision and CoreVideo calls on objects made and released here; the pixel buffer is
        // locked while written and while the matte is read.
        unsafe {
            let class = objc::runtime::Class::get("VNGeneratePersonSegmentationRequest")?;
            let mut pb: *mut c_void = std::ptr::null_mut();
            // kCVPixelFormatType_32BGRA
            if CVPixelBufferCreate(std::ptr::null(), w as usize, h as usize, 0x4247_5241, std::ptr::null(), &mut pb) != 0 || pb.is_null() {
                return None;
            }
            if CVPixelBufferLockBaseAddress(pb, 0) == 0 {
                let (base, stride) = (CVPixelBufferGetBaseAddress(pb), CVPixelBufferGetBytesPerRow(pb));
                for y in 0..h as usize {
                    std::ptr::copy_nonoverlapping(bgra.as_ptr().add(y * w as usize * 4), base.add(y * stride), w as usize * 4);
                }
                CVPixelBufferUnlockBaseAddress(pb, 0);
            }
            let request: id = msg_send![class, new];
            // Fast (2): the matte is made for every frame; kCVPixelFormatType_OneComponent8 ('L008').
            let _: () = msg_send![request, setQualityLevel: 2usize];
            let _: () = msg_send![request, setOutputPixelFormat: 0x4C30_3038u32];
            let options: id = msg_send![class!(NSDictionary), dictionary];
            let handler: id = msg_send![class!(VNImageRequestHandler), alloc];
            let handler: id = msg_send![handler, initWithCVPixelBuffer: pb options: options];
            let list: id = msg_send![class!(NSArray), arrayWithObject: request];
            let mut error: id = nil;
            let ok: bool = msg_send![handler, performRequests: list error: &mut error];
            let mut mask = None;
            if ok {
                let results: id = msg_send![request, results];
                let first: id = if results == nil { nil } else { msg_send![results, firstObject] };
                if first != nil {
                    let out: *mut c_void = msg_send![first, pixelBuffer];
                    if !out.is_null() && CVPixelBufferLockBaseAddress(out, 1) == 0 {
                        let (mw, mh, stride, base) = (CVPixelBufferGetWidth(out), CVPixelBufferGetHeight(out), CVPixelBufferGetBytesPerRow(out), CVPixelBufferGetBaseAddress(out));
                        if !base.is_null() && mw > 0 && mh > 0 {
                            let mut data = Vec::with_capacity(mw * mh);
                            for y in 0..mh {
                                data.extend_from_slice(std::slice::from_raw_parts(base.add(y * stride), mw));
                            }
                            mask = Some(Mask { w: mw as u32, h: mh as u32, data });
                        }
                        CVPixelBufferUnlockBaseAddress(out, 1);
                    }
                }
            }
            let _: () = msg_send![handler, release];
            let _: () = msg_send![request, release];
            CVPixelBufferRelease(pb);
            mask
        }
    })
}

impl Segmenter {
    fn start(latest: Arc<Mutex<Option<(u64, Mask)>>>) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<(Vec<u8>, u32, u32, u64)>(1);
        std::thread::Builder::new()
            .name("hoffle-segment".into())
            .spawn(move || {
                while let Ok((bgra, w, h, generation)) = rx.recv() {
                    if let Some(mask) = segment(&bgra, w, h) {
                        *latest.lock().unwrap() = Some((generation, mask));
                    }
                }
            })
            .ok();
        Self { tx }
    }
}

// ---- pixels ----------------------------------------------------------------------------------

/// One 3x3 colour matrix and offset (the CSS filter functions, 0..255 scale).
#[derive(Clone, Copy)]
struct Affine {
    m: [[f32; 3]; 3],
    o: [f32; 3],
}

impl Affine {
    const ID: Affine = Affine { m: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], o: [0.; 3] };
    fn then(self, next: Affine) -> Affine {
        let mut m = [[0.; 3]; 3];
        let mut o = next.o;
        for i in 0..3 {
            for j in 0..3 {
                for k in 0..3 {
                    m[i][j] += next.m[i][k] * self.m[k][j];
                }
            }
            for k in 0..3 {
                o[i] += next.m[i][k] * self.o[k];
            }
        }
        Affine { m, o }
    }
    fn contrast(c: f32) -> Affine {
        Affine { m: [[c, 0., 0.], [0., c, 0.], [0., 0., c]], o: [127.5 * (1. - c); 3] }
    }
    fn brightness(b: f32) -> Affine {
        Affine { m: [[b, 0., 0.], [0., b, 0.], [0., 0., b]], o: [0.; 3] }
    }
    fn saturate(s: f32) -> Affine {
        Affine {
            m: [[0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s], [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s], [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s]],
            o: [0.; 3],
        }
    }
    fn hue_rotate(deg: f32) -> Affine {
        let (s, c) = deg.to_radians().sin_cos();
        Affine {
            m: [
                [0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928],
                [0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283],
                [0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072],
            ],
            o: [0.; 3],
        }
    }
}

/// The look of each colour mode: its CSS filter chain.
fn look(mode: Mode) -> Affine {
    match mode {
        Mode::Studio => Affine::contrast(1.08).then(Affine::brightness(1.04)).then(Affine::saturate(1.1)),
        Mode::Cyberpunk => Affine::contrast(1.14).then(Affine::saturate(1.22)),
        Mode::Sunset => Affine::brightness(1.04).then(Affine::contrast(1.05)).then(Affine::saturate(1.2)),
        Mode::Matrix => Affine::contrast(1.08).then(Affine::hue_rotate(15.)),
        Mode::Cosmos => Affine::contrast(1.1).then(Affine::brightness(0.98)),
        _ => Affine::ID,
    }
}

type Stop = (f32, [f32; 4]);

fn ramp(stops: &[Stop], t: f32) -> [f32; 4] {
    let t = t.clamp(0., 1.);
    let mut prev = stops[0];
    if t <= prev.0 {
        return prev.1;
    }
    for &next in &stops[1..] {
        if t <= next.0 {
            let k = (t - prev.0) / (next.0 - prev.0).max(1e-6);
            return std::array::from_fn(|i| prev.1[i] + (next.1[i] - prev.1[i]) * k);
        }
        prev = next;
    }
    prev.1
}

/// A canvas two-circle radial gradient: where p sits along it, if it is painted at all.
fn radial_t(p: (f32, f32), c0: (f32, f32, f32), c1: (f32, f32, f32)) -> Option<f32> {
    let (cdx, cdy, dr) = (c1.0 - c0.0, c1.1 - c0.1, c1.2 - c0.2);
    let (pdx, pdy) = (p.0 - c0.0, p.1 - c0.1);
    let a = cdx * cdx + cdy * cdy - dr * dr;
    let b = pdx * cdx + pdy * cdy + c0.2 * dr;
    let c = pdx * pdx + pdy * pdy - c0.2 * c0.2;
    let fits = |t: f32| c0.2 + t * dr >= 0.;
    if a.abs() < 1e-6 {
        if b.abs() < 1e-6 {
            return None;
        }
        let t = c / (2. * b);
        return fits(t).then_some(t);
    }
    let disc = b * b - a * c;
    if disc < 0. {
        return None;
    }
    let root = disc.sqrt();
    let (t1, t2) = ((b + root) / a, (b - root) / a);
    let (hi, lo) = if t1 > t2 { (t1, t2) } else { (t2, t1) };
    if fits(hi) { Some(hi) } else if fits(lo) { Some(lo) } else { None }
}

/// The gradients a mode paints over the picture, as one premultiplied layer: rgb already times
/// alpha, and the inverse alpha the picture shows through with.
fn overlay(mode: Mode, blur_fallback: bool, w: u32, h: u32) -> Vec<[u8; 4]> {
    let (wf, hf) = (w as f32, h as f32);
    let (mn, mx) = (wf.min(hf), wf.max(hf));
    fn rgba(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
        [r / 255., g / 255., b / 255., a]
    }
    // A layer is a function from pixel to straight rgba; layers are put over each other in order.
    type Layer = Box<dyn Fn(f32, f32) -> [f32; 4]>;
    let mut layers: Vec<Layer> = Vec::new();
    let radial = |c0: (f32, f32, f32), c1: (f32, f32, f32), stops: Vec<Stop>| -> Layer {
        Box::new(move |x, y| match radial_t((x, y), c0, c1) {
            Some(t) => ramp(&stops, t),
            None => [0.; 4],
        })
    };
    let linear = |p0: (f32, f32), p1: (f32, f32), stops: Vec<Stop>| -> Layer {
        Box::new(move |x, y| {
            let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
            ramp(&stops, ((x - p0.0) * dx + (y - p0.1) * dy) / (dx * dx + dy * dy).max(1e-6))
        })
    };
    if blur_fallback {
        layers.push(radial((wf / 2., hf / 2., mn * 0.2), (wf / 2., hf / 2., mx * 0.55), vec![(0., rgba(0., 0., 0., 0.)), (1., rgba(10., 10., 20., 0.4))]));
    }
    match mode {
        Mode::Studio => layers.push(radial(
            (wf / 2., hf * 0.4, mn * 0.2),
            (wf / 2., hf / 2., mx * 0.7),
            vec![(0., rgba(255., 230., 180., 0.08)), (0.7, rgba(240., 160., 80., 0.12)), (1., rgba(20., 12., 10., 0.4))],
        )),
        Mode::Cyberpunk => {
            layers.push(linear((0., 0.), (wf * 0.4, 0.), vec![(0., rgba(0., 240., 255., 0.25)), (1., rgba(0., 240., 255., 0.))]));
            layers.push(linear((wf, 0.), (wf * 0.6, 0.), vec![(0., rgba(255., 0., 128., 0.25)), (1., rgba(255., 0., 128., 0.))]));
        }
        Mode::Sunset => layers.push(linear((0., 0.), (0., hf), vec![(0., rgba(255., 120., 80., 0.16)), (0.5, rgba(255., 180., 60., 0.12)), (1., rgba(90., 20., 80., 0.28))])),
        Mode::Matrix => layers.push(Box::new(|_, _| rgba(0., 30., 10., 0.22))),
        Mode::Cosmos => layers.push(radial(
            (wf * 0.8, hf * 0.2, 50.),
            (wf * 0.5, hf * 0.5, wf),
            vec![(0., rgba(147., 51., 234., 0.2)), (0.5, rgba(59., 130., 246., 0.15)), (1., rgba(15., 23., 42., 0.35))],
        )),
        _ => {}
    }
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            // Straight rgba over a transparent start.
            let (mut r, mut g, mut b, mut a) = (0f32, 0f32, 0f32, 0f32);
            for layer in &layers {
                let l = layer(x as f32 + 0.5, y as f32 + 0.5);
                let na = l[3] + a * (1. - l[3]);
                if na > 0. {
                    r = (l[0] * l[3] + r * a * (1. - l[3])) / na;
                    g = (l[1] * l[3] + g * a * (1. - l[3])) / na;
                    b = (l[2] * l[3] + b * a * (1. - l[3])) / na;
                }
                a = na;
            }
            out.push([(r * a * 255.) as u8, (g * a * 255.) as u8, (b * a * 255.) as u8, ((1. - a) * 255.) as u8]);
        }
    }
    out
}

/// `[r, g, b]` order for the colour looks, BGRA for the frame.
fn apply_look(look: &Affine, px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
        let m = &look.m;
        p[2] = (m[0][0] * r + m[0][1] * g + m[0][2] * b + look.o[0]).clamp(0., 255.) as u8;
        p[1] = (m[1][0] * r + m[1][1] * g + m[1][2] * b + look.o[1]).clamp(0., 255.) as u8;
        p[0] = (m[2][0] * r + m[2][1] * g + m[2][2] * b + look.o[2]).clamp(0., 255.) as u8;
    }
}

fn apply_overlay(layer: &[[u8; 4]], px: &mut [u8]) {
    for (p, o) in px.chunks_exact_mut(4).zip(layer) {
        let ia = o[3] as u32;
        p[0] = ((p[0] as u32 * ia) / 255) as u8 + o[2];
        p[1] = ((p[1] as u32 * ia) / 255) as u8 + o[1];
        p[2] = ((p[2] as u32 * ia) / 255) as u8 + o[0];
    }
}

fn blend_px(px: &mut [u8], w: u32, h: u32, x: i32, y: i32, rgb: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let at = ((y as u32 * w + x as u32) * 4) as usize;
    for k in 0..3 {
        px[at + k] = (px[at + k] as f32 * (1. - alpha) + rgb[2 - k] as f32 * alpha) as u8;
    }
}

/// 5x7 glyphs for the Matrix rain's "010189ABCDEFΣΩΨλπ" (a row is five bits).
const GLYPHS: [[u8; 7]; 17] = [
    [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
    [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
    [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
    [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x11, 0x0E],
    [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
    [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
    [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
    [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
    [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
    [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
    [0x1F, 0x10, 0x08, 0x04, 0x08, 0x10, 0x1F],
    [0x0E, 0x11, 0x11, 0x11, 0x0A, 0x0A, 0x1B],
    [0x15, 0x15, 0x15, 0x0E, 0x04, 0x04, 0x04],
    [0x10, 0x08, 0x04, 0x0A, 0x0A, 0x11, 0x11],
    [0x1F, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A],
    [0x04, 0x0E, 0x15, 0x15, 0x15, 0x0E, 0x04],
    [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
];

/// Cheap, repeatable noise for the rain and the stars (they need no better).
fn hash(n: u32) -> u32 {
    let mut x = n.wrapping_mul(0x9E37_79B1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^ (x >> 13)
}

/// The bokeh: the picture blurred (`sigma` px at full size), made at a quarter of the size and
/// stretched back, which is what a wide blur needs and costs a tenth.
fn blurred(px: &[u8], w: u32, h: u32, sigma: f32) -> Vec<u8> {
    let f = 4u32;
    let (sw, sh) = ((w / f).max(2), (h / f).max(2));
    let mut small = vec![0f32; (sw * sh * 3) as usize];
    for y in 0..sh {
        for x in 0..sw {
            let mut acc = [0u32; 3];
            let mut n = 0;
            for dy in 0..f {
                for dx in 0..f {
                    let (sx, sy) = ((x * f + dx).min(w - 1), (y * f + dy).min(h - 1));
                    let at = ((sy * w + sx) * 4) as usize;
                    acc[0] += px[at] as u32;
                    acc[1] += px[at + 1] as u32;
                    acc[2] += px[at + 2] as u32;
                    n += 1;
                }
            }
            let to = ((y * sw + x) * 3) as usize;
            for k in 0..3 {
                small[to + k] = acc[k] as f32 / n as f32;
            }
        }
    }
    // Three box passes each way make a good Gaussian.
    let radius = ((sigma / f as f32) * 0.87).round().max(1.) as i32;
    let mut tmp = vec![0f32; small.len()];
    for _ in 0..3 {
        box_pass(&small, &mut tmp, sw as i32, sh as i32, radius, true);
        box_pass(&tmp, &mut small, sw as i32, sh as i32, radius, false);
    }
    let mut out = vec![255u8; (w * h * 4) as usize];
    let xs: Vec<(usize, usize, f32)> = (0..w)
        .map(|x| {
            let fx = ((x as f32 + 0.5) / f as f32 - 0.5).clamp(0., (sw - 1) as f32);
            let x0 = fx.floor() as usize;
            (x0, (x0 + 1).min(sw as usize - 1), fx - x0 as f32)
        })
        .collect();
    for y in 0..h {
        let fy = ((y as f32 + 0.5) / f as f32 - 0.5).clamp(0., (sh - 1) as f32);
        let y0 = fy.floor() as usize;
        let (y1, ky) = ((y0 + 1).min(sh as usize - 1), fy - y0 as f32);
        for (x, &(x0, x1, kx)) in xs.iter().enumerate() {
            let to = ((y * w) as usize + x) * 4;
            for k in 0..3 {
                let at = |yy: usize, xx: usize| small[(yy * sw as usize + xx) * 3 + k];
                let top = at(y0, x0) * (1. - kx) + at(y0, x1) * kx;
                let bottom = at(y1, x0) * (1. - kx) + at(y1, x1) * kx;
                out[to + k] = (top * (1. - ky) + bottom * ky) as u8;
            }
        }
    }
    out
}

fn box_pass(src: &[f32], dst: &mut [f32], w: i32, h: i32, r: i32, horizontal: bool) {
    let (len, lines, step, line_step) = if horizontal { (w, h, 3, w * 3) } else { (h, w, w * 3, 3) };
    for line in 0..lines {
        let base = line * line_step;
        for k in 0..3 {
            let at = |i: i32| (base + i.clamp(0, len - 1) * step + k) as usize;
            let mut acc = 0f32;
            for i in -r..=r {
                acc += src[at(i)];
            }
            let n = (2 * r + 1) as f32;
            for i in 0..len {
                dst[(base + i * step + k) as usize] = acc / n;
                acc += src[at(i + r + 1)] - src[at(i - r)];
            }
        }
    }
}

/// Per-camera effect state: the mask worker, and what is worth keeping between frames.
pub struct Fx {
    latest: Arc<Mutex<Option<(u64, Mask)>>>,
    segmenter: Option<Segmenter>,
    backdrop: Option<(String, u32, u32, Option<Vec<u8>>)>,
    layer: Option<(Mode, bool, u32, u32, Vec<[u8; 4]>)>,
    drops: Vec<f32>,
    last_step: Option<Instant>,
    clock: Instant,
}

impl Default for Fx {
    fn default() -> Self {
        Self::new()
    }
}

impl Fx {
    pub fn new() -> Self {
        Self { latest: Arc::new(Mutex::new(None)), segmenter: None, backdrop: None, layer: None, drops: Vec::new(), last_step: None, clock: Instant::now() }
    }

    /// The picture with the effect on (tight BGRA), or None when no effect is on.
    pub fn process(&mut self, cfg: &Config, data: &[u8], stride: u32, w: u32, h: u32) -> Option<Vec<u8>> {
        if cfg.mode == Mode::None {
            return None;
        }
        // Tight copy: the effects work row after row.
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            px[y * w as usize * 4..(y + 1) * w as usize * 4].copy_from_slice(&data[y * stride as usize..y * stride as usize + w as usize * 4]);
        }
        match cfg.mode {
            Mode::Blur | Mode::Image => self.cut_out(cfg, &mut px, w, h),
            mode => self.look(mode, &mut px, w, h),
        }
        Some(px)
    }

    fn mask(&mut self, px: &[u8], w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
        let generation = GENERATION.load(Ordering::Relaxed);
        let segmenter = self.segmenter.get_or_insert_with(|| Segmenter::start(self.latest.clone()));
        // Asks for the next matte only when the worker is free: a slow Mac skips frames, not time.
        let scale = (640.0 / w as f32).min(1.);
        let (sw, sh) = (((w as f32 * scale) as u32).max(2) & !1, ((h as f32 * scale) as u32).max(2) & !1);
        let mut small = vec![0u8; (sw * sh * 4) as usize];
        for y in 0..sh {
            let sy = (y as u64 * h as u64 / sh as u64) as usize;
            for x in 0..sw {
                let sx = (x as u64 * w as u64 / sw as u64) as usize;
                let (from, to) = ((sy * w as usize + sx) * 4, ((y * sw + x) * 4) as usize);
                small[to..to + 4].copy_from_slice(&px[from..from + 4]);
            }
        }
        let _ = segmenter.tx.try_send((small, sw, sh, generation));
        let guard = self.latest.lock().unwrap();
        match guard.as_ref() {
            Some((g, mask)) if *g == generation => Some((mask.w, mask.h, mask.data.clone())),
            _ => None,
        }
    }

    /// blur and image: you stay sharp, the room behind goes blurred or becomes the backdrop.
    fn cut_out(&mut self, cfg: &Config, px: &mut Vec<u8>, w: u32, h: u32) {
        let mask = self.mask(px, w, h);
        let backdrop = if cfg.mode == Mode::Image {
            if self.backdrop.as_ref().is_none_or(|b| b.0 != cfg.image || b.1 != w || b.2 != h) {
                self.backdrop = Some((cfg.image.clone(), w, h, load_backdrop(&cfg.image, w, h)));
            }
            Some(self.backdrop.as_ref().and_then(|b| b.3.clone()).unwrap_or_else(|| [0x24, 0x13, 0x16, 255].repeat((w * h) as usize)))
        } else {
            None
        };
        let Some((mw, mh, matte)) = mask else {
            // While the first matte is being made: a plain blur with a vignette, or the backdrop alone.
            match backdrop {
                Some(back) => *px = back,
                None => {
                    *px = blurred(px, w, h, cfg.blur as f32);
                    self.paint_layer(Mode::Blur, true, px, w, h);
                }
            }
            return;
        };
        let back = backdrop.unwrap_or_else(|| blurred(px, w, h, cfg.blur as f32));
        // Where the matte says "person", the picture; elsewhere the background; the edge mixes.
        let xs: Vec<(usize, usize, f32)> = (0..w)
            .map(|x| {
                let fx = ((x as f32 + 0.5) * mw as f32 / w as f32 - 0.5).clamp(0., (mw - 1) as f32);
                let x0 = fx.floor() as usize;
                (x0, (x0 + 1).min(mw as usize - 1), fx - x0 as f32)
            })
            .collect();
        for y in 0..h as usize {
            let fy = ((y as f32 + 0.5) * mh as f32 / h as f32 - 0.5).clamp(0., (mh - 1) as f32);
            let y0 = fy.floor() as usize;
            let (y1, ky) = ((y0 + 1).min(mh as usize - 1), fy - y0 as f32);
            for (x, &(x0, x1, kx)) in xs.iter().enumerate() {
                let m = |yy: usize, xx: usize| matte[yy * mw as usize + xx] as f32;
                let a = ((m(y0, x0) * (1. - kx) + m(y0, x1) * kx) * (1. - ky) + (m(y1, x0) * (1. - kx) + m(y1, x1) * kx) * ky) / 255.;
                let at = (y * w as usize + x) * 4;
                for k in 0..3 {
                    px[at + k] = (back[at + k] as f32 + (px[at + k] as f32 - back[at + k] as f32) * a) as u8;
                }
            }
        }
    }

    fn paint_layer(&mut self, mode: Mode, blur_fallback: bool, px: &mut [u8], w: u32, h: u32) {
        if self.layer.as_ref().is_none_or(|l| l.0 != mode || l.1 != blur_fallback || l.2 != w || l.3 != h) {
            self.layer = Some((mode, blur_fallback, w, h, overlay(mode, blur_fallback, w, h)));
        }
        if let Some(l) = &self.layer {
            apply_overlay(&l.4, px);
        }
    }

    /// studio, cyberpunk, sunset, matrix, cosmos: a colour look, a gradient over it, and the
    /// moving parts of the last two.
    fn look(&mut self, mode: Mode, px: &mut [u8], w: u32, h: u32) {
        apply_look(&look(mode), px);
        self.paint_layer(mode, false, px, w, h);
        let now = Instant::now();
        let time_ms = self.clock.elapsed().as_millis() as u32;
        if mode == Mode::Matrix {
            let cols = (w / 20) as usize;
            if self.drops.len() != cols {
                self.drops = (0..cols).map(|i| -((hash(i as u32 + 7) % 50) as f32)).collect();
            }
            // The drops move every 50 ms; the glyphs show on those frames only, as on the web.
            if self.last_step.is_none_or(|t| now.duration_since(t).as_millis() > 50) {
                self.last_step = Some(now);
                for i in 0..cols {
                    let y = self.drops[i] * 18.;
                    if y > 0. && y < h as f32 {
                        let glyph = &GLYPHS[(hash(time_ms.wrapping_add(i as u32 * 31)) % 17) as usize];
                        for (row, bits) in glyph.iter().enumerate() {
                            for col in 0..5 {
                                if bits >> (4 - col) & 1 == 1 {
                                    for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                                        blend_px(px, w, h, (i * 20) as i32 + col * 2 + dx, y as i32 - 14 + row as i32 * 2 + dy, [0, 255, 128], 0.7);
                                    }
                                }
                            }
                        }
                    }
                    if y > h as f32 && hash(time_ms ^ (i as u32).wrapping_mul(977)) % 1000 > 975 {
                        self.drops[i] = 0.;
                    } else {
                        self.drops[i] += 1.;
                    }
                }
            }
        } else if mode == Mode::Cosmos {
            let seed = (time_ms / 200) as i32;
            for s in 0..25i32 {
                let sx = (s * 97 + seed * 13).rem_euclid(w as i32);
                let sy = (s * 61 + seed * 7).rem_euclid(h as i32);
                let r = s % 3 + 1;
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx * dx + dy * dy <= r * r {
                            blend_px(px, w, h, sx + dx, sy + dy, [255, 255, 255], 0.6);
                        }
                    }
                }
            }
        }
    }
}
