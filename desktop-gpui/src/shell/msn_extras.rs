//! The rest of MSN Messenger (msn-chrome.tsx, theme-css/msn.css): the display pictures beside a
//! conversation, the format toolbar over the typing box, the "Last message received" line, the
//! sign-in toasts, the winks menu, the nudge shake and the Sounds dialog.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, FontWeight, ObjectFit, Window, div, linear_color_stop, linear_gradient, prelude::*, px, rgb};

use super::{Act, Shell};
use crate::i18n::t;
use crate::model::Message;
use crate::ui;

const FONT: &str = "Tahoma";
const LINE: u32 = 0x9fb3dc;

/// Which format-bar popover is open: 0 none, 1 winks.
static POPOVER: AtomicUsize = AtomicUsize::new(0);
/// The Sounds dialog (Tools → Sounds).
pub(super) static SOUNDS_OPEN: AtomicBool = AtomicBool::new(false);
/// When the window last got nudged.
static SHAKE: Mutex<Option<Instant>> = Mutex::new(None);

/// Which dialog is open: 0 none, 2 backgrounds, 3 font, 4 display picture, 5 handwriting.
static DIALOG: AtomicUsize = AtomicUsize::new(0);
/// The Handwriting pad (HandwritingPad): strokes in canvas points, the pen and what is drawing.
#[derive(Default)]
struct Pad {
    strokes: Vec<(Vec<(f32, f32)>, u32, f32)>,
    ink: usize,
    width: usize,
    eraser: bool,
    drawing: bool,
}
static PAD: Mutex<Pad> = Mutex::new(Pad { strokes: Vec::new(), ink: 0, width: 0, eraser: false, drawing: false });
static PAD_ORIGIN: Mutex<(f32, f32)> = Mutex::new((0., 0.));
const INKS: [u32; 6] = [0x000000, 0xd4352b, 0x1c5ec6, 0x3fa82f, 0xe3a300, 0x8e3fbf];
const PEN_WIDTHS: [f32; 3] = [2., 3., 6.];
static PICTURE: AtomicUsize = AtomicUsize::new(usize::MAX);
static BACKGROUNDS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static MSN_FONT: Mutex<Option<MsnFont>> = Mutex::new(None);
static DRAFT: Mutex<Option<MsnFont>> = Mutex::new(None);
/// The wink playing over the conversation: its emoji and when it started.
static WINK: Mutex<Option<(&'static str, Instant)>> = Mutex::new(None);
static WINK_REQ: Mutex<Option<&'static str>> = Mutex::new(None);
thread_local! {
    static WINK_VIEW: std::cell::RefCell<Option<(crate::webview::WebOverlay, Instant)>> = const { std::cell::RefCell::new(None) };
}

/// MessageFont (lib/text-style.ts): what the Font dialog wraps around everything you send.
#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct MsnFont {
    font: String,
    color: String,
    size: String,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

const FONT_SIZES: [(&str, &str); 5] = [("8", "tiny"), ("9", "small"), ("10", ""), ("14", "big"), ("20", "huge")];
const FONT_COLORS: [(&str, u32); 13] = [
    ("red", 0xe5484d), ("orange", 0xf76b15), ("yellow", 0xe2b203), ("lime", 0x7bc043), ("green", 0x30a46c), ("teal", 0x12a594), ("cyan", 0x05a2c2),
    ("blue", 0x3e7bfa), ("navy", 0x1c3f95), ("purple", 0x8e4ec6), ("pink", 0xe93d82), ("brown", 0xa0632d), ("gray", 0x8b8d98),
];
/// MSN_BACKGROUNDS: id and name.
const BACKGROUND_LIST: [(&str, &str); 9] = [("none", "None"), ("sky", "Blue Sky"), ("dots", "Polka Dots"), ("hearts", "Hearts"), ("stripes", "Candy Stripes"), ("sunset", "Sunset"), ("grass", "Meadow"), ("night", "Starry Night"), ("checks", "Checkers")];

fn data_file(name: &str) -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join(name))
}

fn font_now() -> MsnFont {
    MSN_FONT.lock().unwrap().get_or_insert_with(|| data_file("msn-font.json").and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()).clone()
}

fn save_font(font: MsnFont) {
    if std::env::var_os("HOFFLE_THEME").is_none()
        && let Some(p) = data_file("msn-font.json")
    {
        let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
        let _ = std::fs::write(p, serde_json::to_vec(&font).unwrap_or_default());
    }
    *MSN_FONT.lock().unwrap() = Some(font);
}

/// applyMessageFont: wraps a message in the tags of the font you picked.
pub(in crate::shell) fn apply_message_font(text: String) -> String {
    if crate::theme::retro_skin() != Some("msn") {
        return text;
    }
    let f = font_now();
    if f == MsnFont::default() || text.trim().is_empty() || text.contains("```") {
        return text;
    }
    let (mut open, mut close) = (String::new(), String::new());
    let mut wrap = |tag: &str, arg: &str| {
        open.push_str(&if arg.is_empty() { format!("[{tag}]") } else { format!("[{tag}={arg}]") });
        close.insert_str(0, &format!("[/{tag}]"));
    };
    if !f.font.is_empty() {
        wrap("f", &f.font);
    }
    if !f.color.is_empty() {
        wrap("c", &f.color);
    }
    if !f.size.is_empty() {
        wrap("size", &f.size);
    }
    if f.bold {
        wrap("b", "");
    }
    if f.italic {
        wrap("i", "");
    }
    if f.underline {
        wrap("u", "");
    }
    if f.strike {
        wrap("s", "");
    }
    format!("{open}{text}{close}")
}

fn background_of(channel: &str) -> String {
    if let Ok(dev) = std::env::var("HOFFLE_DEV_MSN_BG") {
        return dev;
    }
    let mut guard = BACKGROUNDS.lock().unwrap();
    let map = guard.get_or_insert_with(|| data_file("msn-bg.json").and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
    map.get(channel).cloned().unwrap_or_else(|| "none".into())
}

fn set_background(channel: &str, id: &str) {
    background_of(channel);
    let mut guard = BACKGROUNDS.lock().unwrap();
    let map = guard.as_mut().unwrap();
    map.insert(channel.to_string(), id.to_string());
    if std::env::var_os("HOFFLE_THEME").is_none()
        && let Some(p) = data_file("msn-bg.json")
    {
        let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
        let _ = std::fs::write(p, serde_json::to_vec(map).unwrap_or_default());
    }
}

/// The conversation backgrounds of globals.css, drawn as SVG at `w` by `h`.
fn background_svg(id: &str, w: f32, h: f32) -> Option<String> {
    let body = match id {
        "sky" => format!(
            r##"<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#7fb6f0"/><stop offset=".6" stop-color="#b9dafa"/><stop offset="1" stop-color="#e4f1fd"/></linearGradient>
<pattern id="a" width="260" height="180" patternUnits="userSpaceOnUse"><ellipse cx="52" cy="45" rx="30" ry="11" fill="#fff" fill-opacity=".95"/></pattern>
<pattern id="b" width="320" height="220" patternUnits="userSpaceOnUse"><ellipse cx="224" cy="132" rx="40" ry="13" fill="#fff" fill-opacity=".9"/></pattern>
<pattern id="c" width="220" height="160" patternUnits="userSpaceOnUse"><ellipse cx="88" cy="136" rx="25" ry="9" fill="#fff" fill-opacity=".85"/></pattern></defs>
<rect width="{w}" height="{h}" fill="url(#g)"/><rect width="{w}" height="{h}" fill="url(#a)"/><rect width="{w}" height="{h}" fill="url(#b)"/><rect width="{w}" height="{h}" fill="url(#c)"/>"##
        ),
        "dots" => format!(
            r##"<defs><pattern id="a" width="34" height="34" patternUnits="userSpaceOnUse"><circle cx="0" cy="0" r="6" fill="#ffd1e6"/><circle cx="34" cy="0" r="6" fill="#ffd1e6"/><circle cx="0" cy="34" r="6" fill="#ffd1e6"/><circle cx="34" cy="34" r="6" fill="#ffd1e6"/><circle cx="17" cy="17" r="6" fill="#cfe6ff"/></pattern></defs><rect width="{w}" height="{h}" fill="#fff"/><rect width="{w}" height="{h}" fill="url(#a)"/>"##
        ),
        "hearts" => format!(
            r##"<defs><pattern id="a" width="48" height="48" patternUnits="userSpaceOnUse"><path d="M24 36s-11-6.8-11-14a6 6 0 0 1 11-3.3A6 6 0 0 1 35 22c0 7.2-11 14-11 14z" fill="#ffc2d6"/></pattern></defs><rect width="{w}" height="{h}" fill="#fff5f8"/><rect width="{w}" height="{h}" fill="url(#a)"/>"##
        ),
        "stripes" => format!(
            r##"<defs><pattern id="a" width="72" height="72" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="72" height="72" fill="#fff"/><rect x="18" width="18" height="72" fill="#e6f0fd"/><rect x="54" width="18" height="72" fill="#fdeef6"/></pattern></defs><rect width="{w}" height="{h}" fill="url(#a)"/>"##
        ),
        "sunset" => format!(
            r##"<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fbe3f2"/><stop offset=".55" stop-color="#ffd9b8"/><stop offset="1" stop-color="#ffc39a"/></linearGradient>
<radialGradient id="s" cx="{cx}" cy="{cy}" r="140" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#fff4b8"/><stop offset=".29" stop-color="#fff4b8"/><stop offset=".3" stop-color="#ffd278" stop-opacity=".6"/><stop offset="1" stop-color="#ffd278" stop-opacity="0"/></radialGradient></defs>
<rect width="{w}" height="{h}" fill="url(#g)"/><rect width="{w}" height="{h}" fill="url(#s)"/>"##,
            cx = w * 0.8,
            cy = h * 0.85
        ),
        "grass" => format!(
            r##"<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#d9f0ff"/><stop offset=".7" stop-color="#f4fbff"/><stop offset="1" stop-color="#e6f7d8"/></linearGradient></defs>
<rect width="{w}" height="{h}" fill="url(#g)"/><ellipse cx="{a}" cy="{h}" rx="{ra}" ry="40" fill="#8fd66e"/><ellipse cx="{b}" cy="{h}" rx="{rb}" ry="50" fill="#6fc24e"/>"##,
            a = w * 0.3,
            ra = w * 0.7,
            b = w * 0.85,
            rb = w * 0.6
        ),
        "night" => format!(
            r##"<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0f2150"/><stop offset="1" stop-color="#2b4a8f"/></linearGradient>
<pattern id="a" width="60" height="60" patternUnits="userSpaceOnUse"><circle cx="0" cy="0" r="1" fill="#fff"/><circle cx="60" cy="0" r="1" fill="#fff"/><circle cx="0" cy="60" r="1" fill="#fff"/><circle cx="60" cy="60" r="1" fill="#fff"/></pattern>
<pattern id="b" width="80" height="80" patternUnits="userSpaceOnUse" x="30" y="22"><circle cx="0" cy="0" r="1.5" fill="#fff7c2"/><circle cx="80" cy="0" r="1.5" fill="#fff7c2"/><circle cx="0" cy="80" r="1.5" fill="#fff7c2"/><circle cx="80" cy="80" r="1.5" fill="#fff7c2"/></pattern></defs>
<rect width="{w}" height="{h}" fill="url(#g)"/><rect width="{w}" height="{h}" fill="url(#a)"/><rect width="{w}" height="{h}" fill="url(#b)"/>"##
        ),
        "checks" => format!(
            r##"<defs><pattern id="a" width="40" height="40" patternUnits="userSpaceOnUse"><rect width="40" height="40" fill="#fff"/><rect x="20" width="20" height="20" fill="#e3edf9"/><rect y="20" width="20" height="20" fill="#e3edf9"/></pattern></defs><rect width="{w}" height="{h}" fill="url(#a)"/>"##
        ),
        _ => return None,
    };
    Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>"#))
}

/// An SVG drawn into a picture (cached by what it says and its size).
fn svg_image(key: &str, svg: &str, w: f32, h: f32, scale: f32) -> Option<std::sync::Arc<gpui::RenderImage>> {
    use std::cell::RefCell;
    thread_local! {
        static CACHE: RefCell<HashMap<String, Option<std::sync::Arc<gpui::RenderImage>>>> = RefCell::new(HashMap::new());
    }
    let key = format!("{key}|{w}|{h}|{scale}");
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let paint = || -> Option<std::sync::Arc<gpui::RenderImage>> {
        let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(pw.max(1), ph.max(1))?;
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(pw as f32 / size.width(), ph as f32 / size.height()), &mut pixmap.as_mut());
        let mut data = Vec::with_capacity((pw * ph * 4) as usize);
        for p in pixmap.pixels() {
            let c = p.demultiply();
            data.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
        }
        Some(std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_raw(pw, ph, data)?)])))
    };
    let result = paint();
    CACHE.with(|c| c.borrow_mut().insert(key, result.clone()));
    result
}

/// The stock display pictures (lib/msn-pictures.ts): id, name, SVG.
fn stock_pictures() -> Vec<(String, String, String)> {
    let Some((_, bytes)) = crate::assets::ASSETS.iter().find(|(p, _)| *p == "data/msn-pictures.json") else { return Vec::new() };
    let v: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
    v.as_array()
        .map(|a| a.iter().filter_map(|p| Some((p.get("id")?.as_str()?.to_string(), p.get("name")?.as_str()?.to_string(), p.get("svg")?.as_str()?.to_string()))).collect())
        .unwrap_or_default()
}

/// A Luna dialog: blue title bar with its close button, a body, over a dimmed window.
fn xp_dialog(id: &'static str, title: &str, width: f32, body: AnyElement, close: impl Fn(&mut Window, &mut gpui::App) + Clone + 'static) -> AnyElement {
    let on_close = close.clone();
    gpui::deferred(
        div()
            .id(gpui::SharedString::from(format!("{id}-backdrop")))
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::hsla(0., 0., 0., 0.35))
            .on_click(move |_, window, cx| close(window, cx))
            .child(
                div()
                    .id(id)
                    .w(px(width))
                    .border_1()
                    .border_color(rgb(0x0a246a))
                    .bg(rgb(0xece9d8))
                    .font_family(FONT)
                    .text_size(px(11.))
                    .text_color(rgb(0x000000))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h(px(26.))
                            .pl(px(8.))
                            .pr(px(3.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .bg(linear_gradient(180., linear_color_stop(rgb(0x3a80e0), 0.), linear_color_stop(rgb(0x0a50c8), 1.)))
                            .text_color(gpui::white())
                            .font_weight(FontWeight::BOLD)
                            .child(title.to_string())
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!("{id}-x")))
                                    .size(px(17.))
                                    .rounded(px(2.))
                                    .border_1()
                                    .border_color(gpui::white())
                                    .bg(linear_gradient(180., linear_color_stop(rgb(0xe98a7a), 0.), linear_color_stop(rgb(0xc9412c), 1.)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .child("×")
                                    .on_click(move |_, window, cx| on_close(window, cx)),
                            ),
                    )
                    .child(body),
            ),
    )
    .with_priority(9)
    .into_any_element()
}

fn xp_button(id: &'static str, label: &str, default: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .min_w(px(75.))
        .h(px(23.))
        .px(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(if default { rgb(0x1c5ec6) } else { rgb(0x003c74) })
        .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xece9d8), 1.)))
        .cursor_pointer()
        .child(label.to_string())
}

/// HOFFLE_DEV_MSN_DIALOG=2|3|4 (backgrounds, font, picture) and HOFFLE_DEV_MSN_WINK=1 open them at start.
pub(super) fn dev_hooks(cx: &mut Context<Shell>) {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(n) = std::env::var("HOFFLE_DEV_MSN_DIALOG").ok().and_then(|v| v.parse::<usize>().ok()) {
        *DRAFT.lock().unwrap() = Some(font_now());
        DIALOG.store(n, Ordering::Relaxed);
    }
    if std::env::var_os("HOFFLE_DEV_MSN_WINK").is_some() {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(7)).await;
            this.update(cx, |_, cx| Shell::retro_wink("kiss", "💋", cx)).ok();
        })
        .detach();
    }
}

pub(super) fn open_picture() {
    PICTURE.store(usize::MAX, Ordering::Relaxed);
    DIALOG.store(4, Ordering::Relaxed);
}

struct Toast {
    id: u64,
    user: String,
    name: String,
    glyph: String,
    color: String,
    picture: Option<String>,
    at: Instant,
}

#[derive(Default)]
struct Presence {
    seen: Option<HashSet<String>>,
    last_online: HashMap<String, Instant>,
    settled: Option<Instant>,
    next: u64,
    toasts: Vec<Toast>,
}

static PRESENCE: Mutex<Option<Presence>> = Mutex::new(None);

/// A picture in Messenger's square frame (`.msn-dp-image`: 2px corners, cover fit).
pub(in crate::shell) fn square_picture(picture: Option<String>, glyph: &str, color: &str, name: &str, size: f32, font: f32, radius: f32) -> AnyElement {
    let letter = move |glyph: &str, color: &str, name: &str| {
        let bg: gpui::Hsla = crate::theme::css_color(color).unwrap_or(gpui::rgb(0x3a6ea5).into());
        let face = if glyph.trim().is_empty() { name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() } else { glyph.to_string() };
        div().size(px(size)).flex_none().rounded(px(radius)).bg(bg).text_color(gpui::white()).flex().items_center().justify_center().text_size(px(font)).font_weight(FontWeight::BOLD).child(face).into_any_element()
    };
    match picture.filter(|p| !p.is_empty()) {
        Some(url) => {
            let (g, c, n) = (glyph.to_string(), color.to_string(), name.to_string());
            div()
                .size(px(size))
                .flex_none()
                .child(
                    gpui::img(ui::square(url)).size(px(size)).rounded(px(radius)).object_fit(ObjectFit::Cover).with_fallback(move || letter(&g, &c, &n)),
                )
                .into_any_element()
        }
        None => letter(glyph, color, name),
    }
}

fn frame(child: AnyElement, caption_id: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(108.))
                .h(px(108.))
                .p(px(5.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(0x8ea7d6))
                .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xe9eff9), 1.)))
                .overflow_hidden()
                .child(div().size(px(96.)).border_1().border_color(rgb(0xc3d1ea)).child(child)),
        )
        // The little drop-down arrow tab under the picture.
        .child(
            div()
                .id(caption_id)
                .mt(px(-1.))
                .w(px(22.))
                .h(px(11.))
                .rounded_b(px(4.))
                .border_1()
                .border_t_0()
                .border_color(rgb(0x8ea7d6))
                .bg(linear_gradient(180., linear_color_stop(rgb(0xf7f9fe), 0.), linear_color_stop(rgb(0xd4e0f5), 1.)))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(7.))
                .text_color(rgb(0x1b4a92))
                .child("▼"),
        )
}

impl Shell {
    /// MsnDisplayPictures: theirs at the top, yours at the bottom, beside the conversation.
    pub(in crate::shell) fn msn_dp_column(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.channel_id.as_ref()?;
        let them = match self.channel_id.as_deref().and_then(|c| self.dm(c)).filter(|_| self.home) {
            Some(dm) => square_picture(dm.user.avatar_url.clone(), &dm.user.avatar, &dm.user.color, dm.user.name(), 96., 40., 2.),
            None => {
                let server = self.server()?;
                square_picture(server.icon_url.clone(), &server.icon, "#3a6ea5", &server.name, 96., 40., 2.)
            }
        };
        let me = square_picture(self.me.avatar_url.clone(), &self.me.avatar, &self.me.color, self.me.name(), 96., 40., 2.);
        Some(
            div()
                .absolute()
                .top(px(72.))
                .right(px(8.))
                .bottom(px(30.))
                .w(px(108.))
                .flex()
                .flex_col()
                .justify_between()
                .child(frame(them, "msn-dp-them"))
                .child(frame(me, "msn-dp-me").cursor_pointer().on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, window, cx| this.open_settings(window, cx))))
                .into_any_element(),
        )
    }

    /// msnLastReceived: the line under the typing box.
    pub(in crate::shell) fn msn_last_received(&self) -> String {
        let list: &[Message] = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).map(|l| l.as_slice()).unwrap_or(&[]);
        for m in list.iter().rev() {
            if m.user_id.as_deref() == Some(self.me.id.as_str()) || m.created_at.is_empty() {
                continue;
            }
            let Ok(at) = chrono::DateTime::parse_from_rfc3339(&m.created_at) else { continue };
            let at = at.with_timezone(&chrono::Local);
            // toLocaleTimeString / toLocaleDateString: 17:19 and 11.12.2026 in Turkish, 5:19 PM and 12/11/2026 otherwise.
            let (time, date) = if crate::i18n::locale() == "tr" { (at.format("%H:%M").to_string(), at.format("%d.%m.%Y").to_string()) } else { (at.format("%-I:%M %p").to_string(), at.format("%-m/%-d/%Y").to_string()) };
            return format!("Last message received at {time} on {date}.");
        }
        "No messages received yet.".to_string()
    }

    /// MsnFormatToolbar: the strip over the typing box.
    pub(in crate::shell) fn msn_format_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let winks_open = POPOVER.load(Ordering::Relaxed) == 1;
        let button = |id: &'static str, icon: &'static str, label: Option<String>, tip: String, on: bool, active: bool| {
            let b = div()
                .id(id)
                .h(px(22.))
                .px(px(5.))
                .gap(px(3.))
                .flex()
                .flex_none()
                .items_center()
                .border_1()
                .rounded(px(2.))
                .font_family(FONT)
                .text_size(px(11.))
                .text_color(rgb(0x000000))
                .border_color(if active { rgb(LINE) } else { rgb(0xeaf1fb) })
                .when(active, |d| d.bg(rgb(0xcfdcf3)))
                .when(!on, |d| d.opacity(0.45))
                .when(on, |d| d.cursor_pointer().hover(|s| s.bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xe6eefb), 1.))).border_color(rgb(LINE))))
                .tooltip(ui::tooltip(tip))
                .child(div().text_size(px(13.)).child(icon));
            match label {
                Some(l) => b.child(l),
                None => b,
            }
        };
        let sep = || div().w(px(1.)).h(px(16.)).mx(px(3.)).bg(rgb(LINE));
        let chan = self.channel_id.is_some();
        let bar = div()
            .id("msn-format-bar")
            .h(px(26.))
            .px(px(4.))
            .gap(px(1.))
            .flex()
            .items_center()
            .overflow_x_hidden()
            .bg(linear_gradient(180., linear_color_stop(rgb(0xf7fafe), 0.), linear_color_stop(rgb(0xe2ecf9), 1.)))
            .border_1()
            .border_b_0()
            .border_color(rgb(LINE))
            .rounded_t(px(3.))
            .child(button("fmt-font", "A", None, "Change the font and color of your messages".into(), true, DIALOG.load(Ordering::Relaxed) == 3).on_click(cx.listener(|_, _, _, cx| {
                *DRAFT.lock().unwrap() = Some(font_now());
                DIALOG.store(3, Ordering::Relaxed);
                cx.notify();
            })))
            .child(button("fmt-fx", "✨", Some("Effects".into()), "Colours, highlights and effects for the selected text".into(), true, self.format_open).on_click(cx.listener(|this, _, _, cx| {
                this.format_open = !this.format_open;
                cx.notify();
            })))
            .child(button("fmt-smile", "☺", None, t("msn.emoticons"), true, false).on_click(cx.listener(|this, _, window, cx| this.toggle_composer_picker(window, cx))))
            .child(button("fmt-winks", "😉", Some(t("msn.wink")), t("msn.wink"), chan, winks_open).on_click(cx.listener(|_, _, _, cx| {
                let now = POPOVER.load(Ordering::Relaxed);
                POPOVER.store(if now == 1 { 0 } else { 1 }, Ordering::Relaxed);
                cx.notify();
            })))
            .child(sep())
            .child(button("fmt-voice", "🎤", Some(t("msn.voiceClip")), t("msn.voiceClip"), chan, false).on_click(cx.listener(|this, _, _, cx| this.start_recording(cx))))
            .child(button("fmt-ink", "✎", Some(t("msn.handwriting")), t("msn.handwriting"), chan, DIALOG.load(Ordering::Relaxed) == 5).on_click(cx.listener(|_, _, _, cx| {
                *PAD.lock().unwrap() = Pad { width: 1, ..Pad::default() };
                DIALOG.store(5, Ordering::Relaxed);
                cx.notify();
            })))
            .child(button("fmt-bg", "🖼", Some("Backgrounds".into()), "Backgrounds".into(), chan, DIALOG.load(Ordering::Relaxed) == 2).on_click(cx.listener(|_, _, _, cx| {
                DIALOG.store(2, Ordering::Relaxed);
                cx.notify();
            })))
            .child(sep())
            .child(button("fmt-games", "🎲", Some(t("games.title")), t("games.title"), chan, self.games_open).on_click(cx.listener(|this, _, _, cx| {
                this.games_open = !this.games_open;
                cx.notify();
            })))
            .child(button("fmt-nudge", "〰", Some(t("msn.nudge")), t("msn.nudge"), chan, false).on_click(cx.listener(|this, _, window, cx| this.retro_act(Act::Nudge, window, cx))));
        div()
            .relative()
            .flex_none()
            .child(bar)
            .when(winks_open, |d| d.child(gpui::deferred(self.msn_winks_menu(cx)).with_priority(6)))
            .into_any_element()
    }

    /// WinksMenu: every winkie, sent as a message carrying `{wink: id}`.
    fn msn_winks_menu(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let mut grid = div().flex().flex_wrap().gap(px(2.)).p(px(6.));
        for (id, name, emoji) in crate::shell::system_message::WINKS.iter() {
            let (id, name, emoji) = (*id, *name, *emoji);
            grid = grid.child(
                div()
                    .id(gpui::SharedString::from(format!("wink-{id}")))
                    .w(px(84.))
                    .h(px(46.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .rounded(px(2.))
                    .border_1()
                    .border_color(rgb(0xffffff))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xe6eefb)).border_color(rgb(LINE)))
                    .font_family(FONT)
                    .text_size(px(10.))
                    .text_color(rgb(0x0f3a82))
                    .child(div().text_size(px(18.)).child(emoji))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        POPOVER.store(0, Ordering::Relaxed);
                        this.msn_send_wink(id, name, emoji, cx);
                    })),
            );
        }
        div()
            .id("msn-winks-menu")
            .absolute()
            .bottom(px(27.))
            .left(px(60.))
            .w(px(300.))
            .max_h(px(260.))
            .overflow_y_scroll()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0x3f6fb5))
            .rounded(px(3.))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: gpui::point(px(1.), px(2.)), blur_radius: px(8.), spread_radius: px(0.) }])
            .child(grid)
    }

    fn msn_send_wink(&mut self, id: &'static str, name: &'static str, emoji: &'static str, cx: &mut Context<Self>) {
        let Some(channel) = self.channel_id.clone() else { return };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let text = format!("sent a winkie: {emoji} {name}");
            let result = cx.background_executor().spawn(async move { client.send_payload(&channel, &text, serde_json::json!({ "wink": id })) }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(message) => this.add_message(message, cx),
                    Err(err) => this.status = Some(format!("Not sent: {err}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Presence changed: a contact who just came online gets a sign-in toast (MsnSignInToasts).
    pub(in crate::shell) fn msn_presence(&mut self, now: &HashSet<String>, cx: &mut Context<Self>) {
        if crate::theme::retro_skin() != Some("msn") {
            return;
        }
        let mut guard = PRESENCE.lock().unwrap();
        let p = guard.get_or_insert_with(Presence::default);
        let at = Instant::now();
        let Some(seen) = p.seen.take() else {
            p.seen = Some(now.clone());
            for id in now {
                p.last_online.insert(id.clone(), at);
            }
            // Give presence a moment to settle before announcing anyone.
            p.settled = Some(at + Duration::from_secs(4));
            return;
        };
        let arrivals: Vec<String> = now.iter().filter(|id| !seen.contains(*id) && **id != self.me.id && p.last_online.get(*id).is_none_or(|t| at.duration_since(*t) > Duration::from_secs(60))).cloned().collect();
        p.seen = Some(now.clone());
        for id in now {
            p.last_online.insert(id.clone(), at);
        }
        if arrivals.is_empty() || p.settled.is_some_and(|s| at < s) {
            return;
        }
        let mut any = false;
        for id in arrivals {
            let Some(m) = self.member_anywhere(&id) else { continue };
            p.next += 1;
            let toast = Toast { id: p.next, user: id.clone(), name: m.name().to_string(), glyph: m.avatar.clone(), color: m.color.clone(), picture: m.avatar_url.clone(), at };
            p.toasts.push(toast);
            if p.toasts.len() > 3 {
                p.toasts.remove(0);
            }
            any = true;
        }
        drop(guard);
        if any {
            crate::sounds::msn("signin");
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(6100)).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
    }

    /// `.msn-toasts`: the little windows that slid up above the taskbar.
    pub(in crate::shell) fn msn_toasts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut guard = PRESENCE.lock().unwrap();
        let p = guard.as_mut()?;
        p.toasts.retain(|t| t.at.elapsed() < Duration::from_secs(6));
        if p.toasts.is_empty() {
            return None;
        }
        let mut col = div().absolute().right(px(12.)).bottom(px(12.)).flex().flex_col().gap(px(6.));
        for toast in &p.toasts {
            let (tid, user) = (toast.id, toast.user.clone());
            col = col.child(
                div()
                    .w(px(196.))
                    .border_1()
                    .border_color(rgb(0x3f6fb5))
                    .rounded_t(px(4.))
                    .overflow_hidden()
                    .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xc9dcf5), 1.)))
                    .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0.6, 0.6, 0.2, 0.4), offset: gpui::point(px(1.), px(2.)), blur_radius: px(8.), spread_radius: px(0.) }])
                    .font_family(FONT)
                    .child(
                        div()
                            .h(px(19.))
                            .pl(px(6.))
                            .pr(px(3.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .bg(linear_gradient(180., linear_color_stop(rgb(0x5c8fd6), 0.), linear_color_stop(rgb(0x1f58b3), 1.)))
                            .text_color(gpui::white())
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .child("Hoffle Messenger")
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!("toast-x-{tid}")))
                                    .size(px(15.))
                                    .rounded(px(2.))
                                    .border_1()
                                    .border_color(gpui::white())
                                    .bg(linear_gradient(180., linear_color_stop(rgb(0xe98a7a), 0.), linear_color_stop(rgb(0xc9412c), 1.)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .child("×")
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        if let Some(p) = PRESENCE.lock().unwrap().as_mut() {
                                            p.toasts.retain(|t| t.id != tid);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("toast-{tid}")))
                            .min_h(px(78.))
                            .p(px(8.))
                            .gap(px(8.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(12.))
                            .text_color(rgb(0x000000))
                            .child(div().border_1().border_color(rgb(0x8ea7d6)).child(square_picture(toast.picture.clone(), &toast.glyph, &toast.color, &toast.name, 42., 18., 2.)))
                            .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::BOLD).text_color(rgb(0x0f3a82)).child(toast.name.clone())).child("has just signed in."))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = PRESENCE.lock().unwrap().as_mut() {
                                    p.toasts.retain(|t| t.id != tid);
                                }
                                this.open_dm_with(user.clone(), cx);
                            })),
                    ),
            );
        }
        Some(col.into_any_element())
    }

    /// `.app-shell.nudging` (nudge-shake .8s): the window jumps about and settles.
    pub(in crate::shell) fn retro_shake(cx: &mut Context<Self>) {
        if crate::theme::retro_skin() != Some("msn") {
            return;
        }
        *SHAKE.lock().unwrap() = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            for _ in 0..52 {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Where the shake has the window right now.
    pub(in crate::shell) fn shake_offset() -> (f32, f32) {
        const KEYS: [(f32, f32); 11] = [(0., 0.), (-9., 4.), (8., -6.), (-7., -3.), (9., 5.), (-6., 6.), (7., -4.), (-8., 2.), (5., 5.), (-3., -2.), (0., 0.)];
        let Some(at) = *SHAKE.lock().unwrap() else { return (0., 0.) };
        let f = at.elapsed().as_secs_f32() / 0.8;
        if f >= 1. {
            return (0., 0.);
        }
        let i = (f * 10.) as usize;
        let k = f * 10. - i as f32;
        let (a, b) = (KEYS[i], KEYS[i + 1]);
        (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
    }

    /// Tools → Sounds: each Messenger event with a button to hear it.
    pub(in crate::shell) fn msn_sounds_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !SOUNDS_OPEN.load(Ordering::Relaxed) {
            return None;
        }
        const EVENTS: [(&str, &str, &str); 9] = [
            ("message", "Message received", "A contact sends you a message"),
            ("send", "Message sent", "You send a message"),
            ("signin", "Contact signs in", "A contact comes online"),
            ("nudge", "Nudge", "Someone nudges the conversation"),
            ("error", "Error", "Something could not be sent"),
            ("win-error", "Windows error", "The Windows error chord"),
            ("win-ding", "Ding", "The Windows ding"),
            ("win-tada", "Tada", "The Windows tada"),
            ("win-deafen", "Deafen", "You deafen yourself"),
        ];
        let mut list = div().flex().flex_col().gap(px(4.)).p(px(8.));
        for (id, label, hint) in EVENTS {
            let play = match id {
                "win-error" => "winerror",
                "win-ding" => "winding",
                "win-tada" => "wintada",
                "win-deafen" => "windeafen",
                other => other,
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().child(div().font_weight(FontWeight::BOLD).child(label)).child(div().text_size(px(10.)).text_color(rgb(0x666666)).child(hint)))
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("snd-{id}")))
                            .px(px(10.))
                            .h(px(21.))
                            .flex()
                            .items_center()
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgb(0x003c74))
                            .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xece9d8), 1.)))
                            .cursor_pointer()
                            .child("Play")
                            .on_click(move |_, _, _| crate::sounds::msn(play)),
                    ),
            );
        }
        Some(
            gpui::deferred(
                div()
                    .id("msn-sounds-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::hsla(0., 0., 0., 0.35))
                    .on_click(cx.listener(|_, _, _, cx| {
                        SOUNDS_OPEN.store(false, Ordering::Relaxed);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("msn-sounds")
                            .w(px(360.))
                            .border_1()
                            .border_color(rgb(0x0a246a))
                            .bg(rgb(0xece9d8))
                            .font_family(FONT)
                            .text_size(px(11.))
                            .text_color(rgb(0x000000))
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(div().h(px(26.)).px(px(8.)).flex().items_center().bg(linear_gradient(180., linear_color_stop(rgb(0x3a80e0), 0.), linear_color_stop(rgb(0x0a50c8), 1.))).text_color(gpui::white()).font_weight(FontWeight::BOLD).child("Sounds"))
                            .child(list)
                            .child(
                                div().p(px(8.)).flex().justify_end().child(
                                    div()
                                        .id("snd-ok")
                                        .w(px(75.))
                                        .h(px(23.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(rgb(0x003c74))
                                        .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xece9d8), 1.)))
                                        .cursor_pointer()
                                        .child("OK")
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            SOUNDS_OPEN.store(false, Ordering::Relaxed);
                                            cx.notify();
                                        })),
                                ),
                            ),
                    ),
            )
            .with_priority(9)
            .into_any_element(),
        )
    }
}

impl Shell {
    /// The contact list (msn.css `.member-panel`): "Online (1)" and "Not Online (2)" groups, each a 16px buddy icon and a name.
    pub(in crate::shell) fn msn_contacts(&self, online: &[&crate::model::Member], offline: &[&crate::model::Member], cx: &mut Context<Self>) -> AnyElement {
        let title = |text: String| {
            // The web shows "Online (1)" where the shared label says "Online — 1".
            let text = match text.rsplit_once(" — ") {
                Some((name, n)) => format!("{name} ({n})"),
                None => text,
            };
            div().flex_none().h(px(20.)).px(px(2.)).pt(px(3.)).flex().items_center().gap(px(6.)).font_weight(FontWeight::BOLD).text_size(px(12.)).text_color(rgb(0x1b4a92)).child(div().text_size(px(8.)).child("▼")).child(text)
        };
        let buddy = |on: bool| {
            let c = if on { rgb(0x3aa845) } else { rgb(0x9aa0a8) };
            div()
                .relative()
                .flex_none()
                .size(px(16.))
                .child(div().absolute().left(px(5.)).top(px(1.)).size(px(6.)).rounded_full().bg(c))
                .child(div().absolute().left(px(2.)).top(px(8.)).w(px(12.)).h(px(7.)).rounded_t(px(6.)).bg(c))
        };
        let row = |m: &crate::model::Member, on: bool, cx: &mut Context<Self>| {
            let spot = crate::shell::profile_card::spot();
            let (id, s2) = (m.id.clone(), spot.clone());
            let line = if m.id == self.me.id { t("members.hereNow") } else { m.status_text().unwrap_or_default() };
            div()
                .id(gpui::SharedString::from(format!("msn-contact-{}", m.id)))
                .child(crate::shell::profile_card::track(&spot))
                .h(px(18.))
                .pl(px(18.))
                .pr(px(4.))
                .gap(px(6.))
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0xe6eefb)))
                .font_family(FONT)
                .text_size(px(12.))
                .on_click(cx.listener(move |this, _, window, cx| this.open_profile(&id, s2.get(), window, cx)))
                .child(buddy(on))
                .child(div().truncate().text_color(if on { rgb(0x000000) } else { rgb(0x777777) }).child(m.name().to_string()))
                .when(!line.is_empty(), |d| d.child(div().truncate().text_color(rgb(0x777777)).child(line)))
        };
        let mut list = div().id("msn-contacts").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().child(title(crate::i18n::tv("members.online", &[("count", &online.len().to_string())])));
        for m in online {
            list = list.child(row(m, true, cx));
        }
        list = list.child(div().flex_none().h(px(8.))).child(title(crate::i18n::tv("members.offline", &[("count", &offline.len().to_string())])));
        for m in offline {
            list = list.child(row(m, false, cx));
        }
        div()
            .w(px(250.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .pt(px(8.))
            .px(px(10.))
            .border_l_1()
            .border_color(rgb(LINE))
            .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xdde6f7), 1.)))
            .child(list)
            .into_any_element()
    }

    /// Winamp's Media Library: a search box, then each member as a black well with a square picture.
    pub(in crate::shell) fn wa_members(&self, online: &[&crate::model::Member], offline: &[&crate::model::Member], cx: &mut Context<Self>) -> AnyElement {
        const INK: u32 = 0x00e800;
        let title = |text: String| div().flex_none().h(px(22.)).px(px(2.)).flex().items_center().gap(px(5.)).text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(INK)).child(div().text_size(px(8.)).child("▼")).child(text);
        let row = |m: &crate::model::Member, on: bool, cx: &mut Context<Self>| {
            let spot = crate::shell::profile_card::spot();
            let (id, s2) = (m.id.clone(), spot.clone());
            let line = if m.id == self.me.id { t("members.hereNow") } else { m.status_text().unwrap_or_else(|| t(if on { "presence.online" } else { "presence.offline" })) };
            let picture = m.picture().map(|p| self.client.absolute(p));
            div()
                .id(gpui::SharedString::from(format!("wa-member-{}", m.id)))
                .child(crate::shell::profile_card::track(&spot))
                .flex_none()
                .h(px(if on { 42. } else { 34. }))
                .mb(px(2.))
                .px(px(6.))
                .gap(px(8.))
                .flex()
                .items_center()
                .bg(gpui::black())
                .when(!on, |d| d.opacity(0.7))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x0a0a2e)))
                .on_click(cx.listener(move |this, _, window, cx| this.open_profile(&id, s2.get(), window, cx)))
                .child(square_picture(picture, &m.avatar, &m.color, m.name(), if on { 32. } else { 24. }, 14., 0.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().text_size(px(12.)).text_color(rgb(INK)).child(m.name().to_string()))
                        .when(on, |d| d.child(div().truncate().text_size(px(9.)).text_color(rgb(0xc8c8d8)).child(line))),
                )
        };
        let mut list = div().id("wa-members").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().child(title(crate::i18n::tv("members.online", &[("count", &online.len().to_string())])));
        for m in online {
            list = list.child(row(m, true, cx));
        }
        list = list.child(div().flex_none().h(px(8.))).child(title(crate::i18n::tv("members.offline", &[("count", &offline.len().to_string())])));
        for m in offline {
            list = list.child(row(m, false, cx));
        }
        div()
            .w(px(250.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .p(px(8.))
            .gap(px(6.))
            .bg(rgb(0x393948))
            .child(div().flex_none().h(px(22.)).px(px(8.)).flex().items_center().bg(gpui::black()).border_1().border_color(rgb(0x0a0a10)).text_size(px(12.)).text_color(rgb(0xc8c8d8)).child(t("members.search")))
            .child(div().flex_1().min_h_0().flex().flex_col().child(list))
            .into_any_element()
    }

    /// The history pane's background for this conversation (BackgroundPicker), behind the messages.
    pub(in crate::shell) fn msn_background(&self, w: f32, h: f32, window: &Window) -> Option<AnyElement> {
        let channel = self.channel_id.as_ref()?;
        let id = background_of(channel);
        let svg = background_svg(&id, w.round(), h.round())?;
        let image = svg_image(&format!("bg-{id}"), &svg, w.round(), h.round(), window.scale_factor())?;
        Some(gpui::img(gpui::ImageSource::Render(image)).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Fill).into_any_element())
    }

    /// The dialogs of the format toolbar and the File menu: Backgrounds, Font, Display Picture.
    pub(in crate::shell) fn msn_dialogs(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let close = |window: &mut Window, cx: &mut gpui::App| {
            let _ = window;
            DIALOG.store(0, Ordering::Relaxed);
            cx.refresh_windows();
        };
        match DIALOG.load(Ordering::Relaxed) {
            2 => Some(self.msn_background_dialog(window, cx, close)),
            3 => Some(self.msn_font_dialog(cx, close)),
            4 => Some(self.msn_picture_dialog(cx, close)),
            5 => Some(self.msn_ink_dialog(cx, close)),
            _ => None,
        }
    }

    fn msn_background_dialog(&self, window: &Window, cx: &mut Context<Self>, close: impl Fn(&mut Window, &mut gpui::App) + Clone + 'static) -> AnyElement {
        let channel = self.channel_id.clone().unwrap_or_default();
        let current = background_of(&channel);
        let scale = window.scale_factor();
        let mut grid = div().p(px(8.)).flex().flex_wrap().gap(px(6.));
        for (id, name) in BACKGROUND_LIST {
            let preview = match background_svg(id, 84., 52.).and_then(|svg| svg_image(&format!("pv-{id}"), &svg, 84., 52., scale)) {
                Some(image) => gpui::img(gpui::ImageSource::Render(image)).size_full().into_any_element(),
                None => div().size_full().bg(gpui::white()).into_any_element(),
            };
            let channel = channel.clone();
            grid = grid.child(
                div()
                    .id(gpui::SharedString::from(format!("bg-{id}")))
                    .w(px(104.))
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .border_1()
                    .border_color(if current == id { rgb(0x1c5ec6) } else { gpui::transparent_black().into() })
                    .when(current == id, |d| d.bg(rgb(0xdcebfc)))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xffffff)).border_color(rgb(0xb8d6fb)))
                    .child(div().w(px(86.)).h(px(54.)).border_1().border_color(rgb(0x7f9db9)).bg(gpui::white()).child(preview))
                    .child(name)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        set_background(&channel, id);
                        cx.notify();
                    })),
            );
        }
        let body = div().child(grid).child(div().p(px(8.)).flex().justify_end().child(xp_button("bg-close", "Close", true).on_click(move |_, window, cx| {
            DIALOG.store(0, Ordering::Relaxed);
            let _ = window;
            cx.refresh_windows();
        })));
        xp_dialog("msn-bg-dialog", "Backgrounds", 340., body.into_any_element(), close)
    }

    fn msn_font_dialog(&self, cx: &mut Context<Self>, close: impl Fn(&mut Window, &mut gpui::App) + Clone + 'static) -> AnyElement {
        let draft = DRAFT.lock().unwrap().clone().unwrap_or_default();
        let edit = |f: fn(&mut MsnFont)| {
            cx.listener(move |_, _, _, cx| {
                if let Some(d) = DRAFT.lock().unwrap().as_mut() {
                    f(d);
                }
                cx.notify();
            })
        };
        let item = |id: String, label: String, active: bool| {
            div().id(gpui::SharedString::from(id)).px(px(4.)).h(px(17.)).flex().items_center().cursor_pointer().when(active, |d| d.bg(rgb(0x316ac5)).text_color(gpui::white())).child(label)
        };
        let listbox = |id: &'static str, rows: Vec<AnyElement>| div().id(id).h(px(96.)).bg(gpui::white()).border_1().border_color(rgb(0x7f9db9)).overflow_y_scroll().children(rows);
        let mut fonts: Vec<AnyElement> = vec![item("ft-default".into(), "Tahoma".into(), draft.font.is_empty()).on_click(edit(|d| d.font.clear())).into_any_element()];
        for (id, name, _) in crate::markdown::TEXT_FONTS.iter() {
            let fid = *id;
            fonts.push(
                item(format!("ft-{id}"), name.to_string(), draft.font == *id)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(d) = DRAFT.lock().unwrap().as_mut() {
                            d.font = fid.to_string();
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let style = |label: &'static str, bold: bool, italic: bool| {
            item(format!("fs-{label}"), label.to_string(), draft.bold == bold && draft.italic == italic)
                .when(bold, |d| d.font_weight(FontWeight::BOLD))
                .when(italic, |d| d.italic())
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(d) = DRAFT.lock().unwrap().as_mut() {
                        d.bold = bold;
                        d.italic = italic;
                    }
                    cx.notify();
                }))
                .into_any_element()
        };
        let styles = vec![style("Regular", false, false), style("Italic", false, true), style("Bold", true, false), style("Bold Italic", true, true)];
        let sizes: Vec<AnyElement> = FONT_SIZES
            .iter()
            .map(|(label, tag)| {
                let tag = *tag;
                item(format!("sz-{label}"), label.to_string(), draft.size == tag)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(d) = DRAFT.lock().unwrap().as_mut() {
                            d.size = tag.to_string();
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let column = |label: &str, w: f32, shown: String, list: gpui::Stateful<gpui::Div>| {
            div().w(px(w)).flex().flex_col().gap(px(2.)).child(label.to_string()).child(div().h(px(21.)).px(px(4.)).flex().items_center().bg(gpui::white()).border_1().border_color(rgb(0x7f9db9)).child(shown)).child(list)
        };
        let style_name = match (draft.bold, draft.italic) {
            (true, true) => "Bold Italic",
            (true, false) => "Bold",
            (false, true) => "Italic",
            _ => "Regular",
        };
        let font_name = crate::markdown::TEXT_FONTS.iter().find(|f| f.0 == draft.font).map(|f| f.1).unwrap_or("Tahoma");
        let size_name = FONT_SIZES.iter().find(|s| s.1 == draft.size).map(|s| s.0).unwrap_or("10");
        let check = |id: &'static str, label: &str, on: bool, f: fn(&mut MsnFont)| {
            div().id(id).flex().items_center().gap(px(5.)).cursor_pointer().child(div().size(px(13.)).border_1().border_color(rgb(0x1c5ec6)).bg(gpui::white()).flex().items_center().justify_center().text_size(px(10.)).child(if on { "✔" } else { "" })).child(label.to_string()).on_click(edit(f))
        };
        let mut swatches = div().flex().flex_wrap().gap(px(3.)).child(
            div().id("fc-auto").size(px(16.)).border_1().border_color(if draft.color.is_empty() { rgb(0x000000) } else { rgb(0x7f9db9) }).bg(rgb(0x000000)).cursor_pointer().on_click(edit(|d| d.color.clear())),
        );
        for (name, hex) in FONT_COLORS {
            swatches = swatches.child(
                div()
                    .id(gpui::SharedString::from(format!("fc-{name}")))
                    .size(px(16.))
                    .border_1()
                    .border_color(if draft.color == name { rgb(0x000000) } else { rgb(0x7f9db9) })
                    .bg(rgb(hex))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(d) = DRAFT.lock().unwrap().as_mut() {
                            d.color = name.to_string();
                        }
                        cx.notify();
                    })),
            );
        }
        let sample_color = FONT_COLORS.iter().find(|c| c.0 == draft.color).map(|c| rgb(c.1)).unwrap_or(rgb(0x000000));
        let sample_size = match draft.size.as_str() {
            "tiny" => 8.4,
            "small" => 10.2,
            "big" => 15.6,
            "huge" => 21.,
            _ => 12.,
        };
        let sample_face = crate::markdown::TEXT_FONTS.iter().find(|f| f.0 == draft.font).map(|f| f.2).unwrap_or(FONT);
        let sample = div()
            .h(px(46.))
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::white())
            .border_1()
            .border_color(rgb(0x7f9db9))
            .font_family(sample_face)
            .text_size(px(sample_size))
            .text_color(sample_color)
            .when(draft.bold, |d| d.font_weight(FontWeight::BOLD))
            .when(draft.italic, |d| d.italic())
            .when(draft.underline, |d| d.underline())
            .when(draft.strike, |d| d.line_through())
            .child("AaBbYyZz");
        let body = div()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().gap(px(6.)).child(column("Font:", 130., font_name.to_string(), listbox("fl-fonts", fonts))).child(column("Font style:", 90., style_name.to_string(), listbox("fl-styles", styles))).child(column("Size:", 50., size_name.to_string(), listbox("fl-sizes", sizes))))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().flex_1().p(px(6.)).border_1().border_color(rgb(0xd0d0bf)).flex().flex_col().gap(px(4.)).child("Effects").child(check("fe-strike", "Strikeout", draft.strike, |d| d.strike = !d.strike)).child(check("fe-under", "Underline", draft.underline, |d| d.underline = !d.underline)).child("Color:").child(swatches))
                    .child(div().flex_1().p(px(6.)).border_1().border_color(rgb(0xd0d0bf)).flex().flex_col().gap(px(4.)).child("Sample").child(sample)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(xp_button("font-default", "Default", false).on_click(cx.listener(|_, _, _, cx| {
                        *DRAFT.lock().unwrap() = Some(MsnFont::default());
                        cx.notify();
                    })))
                    .child(div().flex_1())
                    .child(xp_button("font-ok", "OK", true).on_click(cx.listener(|_, _, _, cx| {
                        let d = DRAFT.lock().unwrap().clone().unwrap_or_default();
                        save_font(d);
                        DIALOG.store(0, Ordering::Relaxed);
                        cx.notify();
                    })))
                    .child(xp_button("font-cancel", "Cancel", false).on_click(cx.listener(|_, _, _, cx| {
                        DIALOG.store(0, Ordering::Relaxed);
                        cx.notify();
                    }))),
            );
        xp_dialog("msn-font-dialog", "Change My Message Font", 340., body.into_any_element(), close)
    }

    fn msn_picture_dialog(&self, cx: &mut Context<Self>, close: impl Fn(&mut Window, &mut gpui::App) + Clone + 'static) -> AnyElement {
        let chosen = PICTURE.load(Ordering::Relaxed);
        let pictures = stock_pictures();
        let mut grid = div().px(px(8.)).pb(px(8.)).flex().flex_wrap().gap(px(5.));
        for (i, (id, name, svg)) in pictures.iter().enumerate() {
            let image = svg_image(&format!("pic-{id}"), svg, 64., 64., 2.);
            grid = grid.child(
                div()
                    .id(gpui::SharedString::from(format!("pic-{id}")))
                    .size(px(68.))
                    .p(px(1.))
                    .border_2()
                    .border_color(if chosen == i { rgb(0x1c5ec6) } else { rgb(0xc3d1ea) })
                    .cursor_pointer()
                    .tooltip(ui::tooltip(name.clone()))
                    .children(image.map(|im| gpui::img(gpui::ImageSource::Render(im)).size_full()))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        PICTURE.store(i, Ordering::Relaxed);
                        cx.notify();
                    })),
            );
        }
        let svg = pictures.get(chosen).map(|p| p.2.clone());
        let body = div()
            .child(div().p(px(8.)).child("Select a display picture to show others who you are:"))
            .child(grid)
            .child(
                div()
                    .p(px(8.))
                    .flex()
                    .gap(px(6.))
                    .child(xp_button("pic-browse", "Browse…", false).on_click(cx.listener(|this, _, window, cx| {
                        DIALOG.store(0, Ordering::Relaxed);
                        this.open_settings(window, cx);
                    })))
                    .child(div().flex_1())
                    .child(xp_button("pic-ok", "OK", true).when(svg.is_none(), |d| d.opacity(0.5)).on_click(cx.listener(move |this, _, _, cx| {
                        let Some(svg) = svg.clone() else { return };
                        this.msn_set_picture(svg, cx);
                    })))
                    .child(xp_button("pic-cancel", "Cancel", false).on_click(cx.listener(|_, _, _, cx| {
                        DIALOG.store(0, Ordering::Relaxed);
                        cx.notify();
                    }))),
            );
        xp_dialog("msn-pic-dialog", "Display Picture", 360., body.into_any_element(), close)
    }


    /// HandwritingPad: draw with the mouse, then Attach adds it to your message as a picture.
    fn msn_ink_dialog(&self, cx: &mut Context<Self>, close: impl Fn(&mut Window, &mut gpui::App) + Clone + 'static) -> AnyElement {
        let (ink, width, eraser, any) = {
            let p = PAD.lock().unwrap();
            (p.ink, p.width, p.eraser, !p.strokes.is_empty())
        };
        let local = |pos: gpui::Point<gpui::Pixels>| {
            let (ox, oy) = *PAD_ORIGIN.lock().unwrap();
            (f32::from(pos.x) - ox, f32::from(pos.y) - oy)
        };
        let surface = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                *PAD_ORIGIN.lock().unwrap() = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                window.paint_quad(gpui::fill(bounds, gpui::white()));
                let (ox, oy) = (bounds.origin.x, bounds.origin.y);
                for (points, color, w) in PAD.lock().unwrap().strokes.iter() {
                    let mut path = gpui::PathBuilder::stroke(px(*w));
                    let mut it = points.iter();
                    let Some(first) = it.next() else { continue };
                    path.move_to(gpui::point(ox + px(first.0), oy + px(first.1)));
                    if points.len() == 1 {
                        path.line_to(gpui::point(ox + px(first.0 + 0.1), oy + px(first.1 + 0.1)));
                    }
                    for p in it {
                        path.line_to(gpui::point(ox + px(p.0), oy + px(p.1)));
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(*color));
                    }
                }
            },
        )
        .size_full();
        let pen = |at: (f32, f32), first: bool| {
            let mut p = PAD.lock().unwrap();
            let (color, w) = if p.eraser { (0xffffff, PEN_WIDTHS[p.width] * 4.) } else { (INKS[p.ink], PEN_WIDTHS[p.width]) };
            if first {
                p.strokes.push((vec![at], color, w));
                p.drawing = true;
            } else if p.drawing && let Some(s) = p.strokes.last_mut() {
                s.0.push(at);
            }
        };
        let canvas = div()
            .id("msn-ink-canvas")
            .w(px(480.))
            .h(px(200.))
            .border_1()
            .border_color(rgb(0x7f9db9))
            .cursor_crosshair()
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |_, e: &gpui::MouseDownEvent, _, cx| {
                pen(local(e.position), true);
                cx.notify();
            }))
            .on_mouse_move(cx.listener(move |_, e: &gpui::MouseMoveEvent, _, cx| {
                if PAD.lock().unwrap().drawing {
                    pen(local(e.position), false);
                    cx.notify();
                }
            }))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(|_, _, _, cx| {
                PAD.lock().unwrap().drawing = false;
                cx.notify();
            }))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(|_, _, _, cx| {
                PAD.lock().unwrap().drawing = false;
                cx.notify();
            }))
            .child(surface);
        let small = |id: String| div().id(gpui::SharedString::from(id)).cursor_pointer();
        let mut tools = div().p(px(8.)).flex().items_center().gap(px(5.));
        for (i, c) in INKS.iter().enumerate() {
            tools = tools.child(
                small(format!("ink-{i}"))
                    .size(px(18.))
                    .border_1()
                    .border_color(if !eraser && ink == i { rgb(0x000000) } else { rgb(0x7f9db9) })
                    .bg(rgb(*c))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let mut p = PAD.lock().unwrap();
                        p.ink = i;
                        p.eraser = false;
                        drop(p);
                        cx.notify();
                    })),
            );
        }
        tools = tools.child(div().w(px(1.)).h(px(16.)).mx(px(3.)).bg(rgb(LINE)));
        for (i, w) in PEN_WIDTHS.iter().enumerate() {
            tools = tools.child(
                small(format!("ink-w{i}"))
                    .size(px(20.))
                    .border_1()
                    .border_color(if width == i { rgb(0x1c5ec6) } else { rgb(0xc3d1ea) })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(w + 2.)).rounded_full().bg(rgb(0x000000)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        PAD.lock().unwrap().width = i;
                        cx.notify();
                    })),
            );
        }
        tools = tools
            .child(xp_button("ink-eraser", "Eraser", eraser).on_click(cx.listener(|_, _, _, cx| {
                let mut p = PAD.lock().unwrap();
                p.eraser = !p.eraser;
                drop(p);
                cx.notify();
            })))
            .child(xp_button("ink-clear", "Clear", false).on_click(cx.listener(|_, _, _, cx| {
                PAD.lock().unwrap().strokes.clear();
                cx.notify();
            })))
            .child(xp_button("ink-attach", "Attach", true).when(!any, |d| d.opacity(0.5)).on_click(cx.listener(|this, _, _, cx| this.msn_attach_ink(cx))));
        let body = div().p(px(8.)).child(canvas).child(tools);
        xp_dialog("msn-ink-dialog", "Handwriting", 520., body.into_any_element(), close)
    }

    /// finish: the strokes drawn to a white 480 by 200 PNG and attached to the message being typed.
    fn msn_attach_ink(&mut self, cx: &mut Context<Self>) {
        let strokes = PAD.lock().unwrap().strokes.clone();
        if strokes.is_empty() {
            return;
        }
        let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(480, 200) else { return };
        pixmap.fill(resvg::tiny_skia::Color::WHITE);
        for (points, color, w) in strokes {
            let mut pb = resvg::tiny_skia::PathBuilder::new();
            let Some(first) = points.first() else { continue };
            pb.move_to(first.0, first.1);
            if points.len() == 1 {
                pb.line_to(first.0 + 0.1, first.1 + 0.1);
            }
            for p in &points[1..] {
                pb.line_to(p.0, p.1);
            }
            let Some(path) = pb.finish() else { continue };
            let mut paint = resvg::tiny_skia::Paint::default();
            paint.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
            paint.anti_alias = true;
            let stroke = resvg::tiny_skia::Stroke { width: w, line_cap: resvg::tiny_skia::LineCap::Round, line_join: resvg::tiny_skia::LineJoin::Round, ..Default::default() };
            pixmap.stroke_path(&path, &paint, &stroke, resvg::tiny_skia::Transform::identity(), None);
        }
        let Ok(png) = pixmap.encode_png() else { return };
        let path = std::env::temp_dir().join(format!("handwriting-{}.png", chrono::Utc::now().timestamp_millis()));
        if std::fs::write(&path, png).is_ok() {
            DIALOG.store(0, Ordering::Relaxed);
            self.accept_paths(vec![path], cx);
        }
        cx.notify();
    }

    /// onPick: the stock picture drawn to a PNG, uploaded and set as your avatar.
    fn msn_set_picture(&mut self, svg: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        DIALOG.store(0, Ordering::Relaxed);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())?;
                    let mut pixmap = resvg::tiny_skia::Pixmap::new(256, 256).ok_or_else(|| anyhow::anyhow!("no canvas"))?;
                    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(256. / tree.size().width(), 256. / tree.size().height()), &mut pixmap.as_mut());
                    let png = pixmap.encode_png()?;
                    let key = client.upload_field("image", "picture.png", "image/png", &png)?;
                    client.settings_patch("/api/settings/profile", serde_json::json!({ "avatarKey": key }))
                })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(v) => {
                        if let Some(user) = v.get("user").and_then(|u| serde_json::from_value::<crate::model::User>(u.clone()).ok()) {
                            this.me = user;
                        }
                    }
                    Err(err) => this.status = Some(format!("Couldn't set that picture: {err}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// playWink: the winkie's Flash animation, played by the web's own Ruffle in a transparent view over
    /// the conversation. Without a web view its picture bursts across the window instead.
    pub(in crate::shell) fn retro_wink(id: &'static str, emoji: &'static str, cx: &mut Context<Self>) {
        *WINK.lock().unwrap() = Some((emoji, Instant::now()));
        *WINK_REQ.lock().unwrap() = Some(id);
        cx.spawn(async move |this, cx| {
            for _ in 0..400 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                let idle = WINK_VIEW.with(|v| v.borrow().is_none()) && WINK.lock().unwrap().is_none_or(|(_, at)| at.elapsed().as_secs_f32() > 2.4);
                if idle && WINK_REQ.lock().unwrap().is_none() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The wink in flight, drawn every frame: starts a requested one, moves its view, ends it.
    pub(in crate::shell) fn wink_overlay(&self, window: &Window) -> Option<AnyElement> {
        if let Some(id) = WINK_REQ.lock().unwrap().take() {
            WINK_VIEW.with(|v| *v.borrow_mut() = None);
            let ruffle = self.client.absolute("/hangout/ruffle/");
            let swf = self.client.absolute(&format!("/hangout/winks/{id}.swf"));
            if let Some(view) = crate::webview::wink_overlay(window, &ruffle, &swf, std::env::var_os("HOFFLE_DEV_MUTED").is_some()) {
                WINK_VIEW.with(|v| *v.borrow_mut() = Some((view, Instant::now())));
                *WINK.lock().unwrap() = None;
            }
        }
        let live = WINK_VIEW.with(|v| {
            let mut slot = v.borrow_mut();
            let Some((view, at)) = slot.as_mut() else { return false };
            let got = view.messages();
            if std::env::var_os("HOFFLE_DEV_MSN_WINK").is_some() { for m in &got { eprintln!("wink: {m}"); } }
            let over = got.iter().any(|m| m.starts_with("done")) || at.elapsed() > Duration::from_secs(20);
            if over {
                *slot = None;
                return false;
            }
            // `.chat-panel .messages`: beside the rail and sidebar, under the header, above the composer.
            let size = window.viewport_size();
            let (vw, vh) = (f32::from(size.width), f32::from(size.height));
            let msn = crate::theme::retro_skin() == Some("msn");
            let (x, y) = (300., if msn { 100. } else { 56. });
            view.set_frame(x, y, (vw - x - 250. - if msn { 118. } else { 0. }).max(100.), (vh - y - 90.).max(100.));
            true
        });
        if live {
            return None;
        }
        let (emoji, at) = (*WINK.lock().unwrap())?;
        let f = at.elapsed().as_secs_f32() / 2.4;
        if f >= 1. {
            return None;
        }
        let mut layer = div().absolute().top_0().left_0().size_full().overflow_hidden();
        for i in 0..14 {
            let phase = i as f32 / 14.;
            let x = 0.06 + 0.88 * ((i * 5 % 14) as f32 / 14.);
            let t = (f * 1.3 - phase * 0.3).clamp(0., 1.);
            let y = 1.05 - t * 1.15;
            let wobble = (t * 9. + phase * 6.).sin() * 24.;
            let opacity = if t < 0.1 { t / 0.1 } else if t > 0.75 { (1. - t) / 0.25 } else { 1. };
            layer = layer.child(div().absolute().left(gpui::relative(x)).top(gpui::relative(y)).ml(px(wobble)).text_size(px(46. + 22. * (1. - phase))).opacity(opacity.clamp(0., 1.)).child(emoji));
        }
        Some(gpui::deferred(layer).with_priority(8).into_any_element())
    }
}

