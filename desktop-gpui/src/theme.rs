//! Hoffle's default "Cozy" look, with the values the web app actually computes (app/globals.css,
//! lib/themes.ts), measured from the live page at 1180×760.

use gpui::{Hsla, Rgba, rgb, rgba};

pub const DISPLAY_FONT: &str = "Fraunces";
pub const MONO_FONT: &str = "JetBrains Mono";

pub struct Theme;

/// The colours a theme sets (lib/themes.ts ThemeColors) and the ones derived from them.
#[derive(Clone, Copy)]
pub struct Palette {
    pub ink: Rgba,
    pub muted: Rgba,
    pub quiet: Rgba,
    pub line: Rgba,
    pub divider: Rgba,
    pub paper: Rgba,
    pub panel: Rgba,
    pub chat_bg: Rgba,
    pub card: Rgba,
    pub lavender: Rgba,
    pub lavender_light: Rgba,
    pub lavender_soft: Rgba,
    pub lavender_muted: Rgba,
    pub send: Rgba,
    pub coral: Rgba,
    pub mint: Rgba,
    pub hover: Rgba,
    pub ink_faint: Rgba,
    pub field: Rgba,
    /// `--rail-bg`: behind the rail and around the panels (set per base theme in globals.css).
    pub rail_bg: Rgba,
    pub radius: f32,
}

/// Cozy, exactly as the web computes it.
const COZY: Palette = Palette {
    ink: Rgba { r: 232. / 255., g: 227. / 255., b: 245. / 255., a: 1. },
    muted: Rgba { r: 157. / 255., g: 149. / 255., b: 188. / 255., a: 1. },
    quiet: Rgba { r: 143. / 255., g: 137. / 255., b: 167. / 255., a: 1. },
    line: Rgba { r: 1., g: 1., b: 1., a: 0.07 },
    divider: Rgba { r: 1., g: 1., b: 1., a: 0.06 },
    paper: Rgba { r: 22. / 255., g: 19. / 255., b: 31. / 255., a: 1. },
    panel: Rgba { r: 26. / 255., g: 22. / 255., b: 40. / 255., a: 1. },
    chat_bg: Rgba { r: 30. / 255., g: 26. / 255., b: 46. / 255., a: 1. },
    card: Rgba { r: 37. / 255., g: 32. / 255., b: 64. / 255., a: 1. },
    lavender: Rgba { r: 167. / 255., g: 139. / 255., b: 250. / 255., a: 1. },
    lavender_light: Rgba { r: 196. / 255., g: 181. / 255., b: 253. / 255., a: 1. },
    lavender_soft: Rgba { r: 46. / 255., g: 39. / 255., b: 80. / 255., a: 1. },
    lavender_muted: Rgba { r: 61. / 255., g: 47. / 255., b: 107. / 255., a: 1. },
    send: Rgba { r: 124. / 255., g: 92. / 255., b: 191. / 255., a: 1. },
    coral: Rgba { r: 245. / 255., g: 158. / 255., b: 110. / 255., a: 1. },
    mint: Rgba { r: 74. / 255., g: 222. / 255., b: 128. / 255., a: 1. },
    hover: Rgba { r: 1., g: 1., b: 1., a: 0.043 },
    ink_faint: Rgba { r: 232. / 255., g: 227. / 255., b: 245. / 255., a: 0.07 },
    field: Rgba { r: 21. / 255., g: 18. / 255., b: 29. / 255., a: 1. },
    rail_bg: Rgba { r: 15. / 255., g: 13. / 255., b: 24. / 255., a: 1. },
    radius: 16.,
};

static PALETTE: std::sync::RwLock<Palette> = std::sync::RwLock::new(COZY);
static THEME_ID: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

fn p() -> Palette {
    *PALETTE.read().unwrap()
}

/// A built-in theme from lib/themes.ts (exported to resources/themes.json).
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub colors: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub corners: Option<f32>,
    #[serde(default)]
    pub base_theme: String,
}

pub fn builtin_themes() -> Vec<ThemeDef> {
    crate::assets::ASSETS.iter().find(|(p, _)| *p == "themes/builtin.json").and_then(|(_, b)| serde_json::from_slice(b).ok()).unwrap_or_default()
}

fn custom_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("custom-themes.json"))
}

/// Themes installed from Community (kept on this computer, like the web's stored themes).
pub fn custom_themes() -> Vec<ThemeDef> {
    custom_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_custom_theme(def: &ThemeDef) {
    let mut all = custom_themes();
    all.retain(|t| t.id != def.id);
    all.push(def.clone());
    if let Some(path) = custom_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, serde_json::to_vec(&all).unwrap_or_default());
    }
}

/// Built-in themes, then installed ones.
pub fn all_themes() -> Vec<ThemeDef> {
    let mut all = builtin_themes();
    all.extend(custom_themes());
    all
}

fn theme_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("theme"))
}

/// The theme picked on this computer (`huddle-theme`), Cozy until one is.
pub fn active_theme() -> String {
    let id = THEME_ID.read().unwrap().clone();
    if id.is_empty() { "cozy".into() } else { id }
}

/// The see-through panels of the backdrop themes (app/theme-css/matrix.css, star-wars.css), where
/// the rain or the starfield shows through. `area`: "chat", "side", "members" or "composer".
pub fn glass(area: &str) -> Option<Rgba> {
    let (r, g, b, a) = match (active_theme().as_str(), area) {
        ("matrix", "chat" | "side" | "members") => (0., 10., 4., 0.78),
        ("matrix", "composer") => (0., 12., 5., 0.92),
        ("star-wars", "chat") => (6., 9., 20., 0.6),
        ("star-wars", "side" | "members") => (5., 8., 18., 0.66),
        ("star-wars", "composer") => (8., 12., 26., 0.92),
        _ => return None,
    };
    Some(Rgba { r: r / 255., g: g / 255., b: b / 255., a })
}

/// The composer box's border colour and corner radius: the web's own for the backdrop themes,
/// Hoffle's lavender hairline and 16px corners otherwise.
pub fn composer_look() -> (Rgba, f32) {
    match active_theme().as_str() {
        "matrix" => (rgba(0x00ff664d), 4.),
        "star-wars" => (rgba(0x7fd8ff38), 16.),
        _ => (rgba(0xa78bfa24), 16.),
    }
}

/// The retro skin of the active theme ("winamp", "teamspeak" or "msn", which covers msn-dark too).
pub fn retro_skin() -> Option<&'static str> {
    match active_theme().as_str() {
        "winamp" => Some("winamp"),
        "teamspeak" => Some("teamspeak"),
        "msn" | "msn-dark" => Some("msn"),
        _ => None,
    }
}

/// The active theme's base (`data-theme`: cozy, light or legacy).
pub fn active_base() -> String {
    let id = active_theme();
    builtin_themes().into_iter().chain(custom_themes()).find(|t| t.id == id).map(|t| t.base_theme).unwrap_or_else(|| "cozy".into())
}

/// Applies the saved theme at start.
pub fn load_theme() {
    // HOFFLE_THEME=<id> (tests): that theme for this run, leaving the one saved on this computer alone.
    let id = std::env::var("HOFFLE_THEME")
        .ok()
        .or_else(|| theme_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|s| s.trim().to_string()))
        .unwrap_or_else(|| "cozy".into());
    if let Some(def) = all_themes().into_iter().find(|t| t.id == id) {
        set_theme(&def, false);
    }
}

/// Appearance → Customize: an accent of your own, corner roundness, and the rest kept for later
/// (kept on this computer like the web's appearance settings).
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Customize {
    pub accent: Option<String>,
    pub corners: Option<f32>,
    pub pride: String,
    pub spacing: String,
    pub backdrop: String,
}

fn customize_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("customize.json"))
}

pub fn load_customize() -> Customize {
    let mut c: Customize = customize_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if c.pride.is_empty() { c.pride = "off".into(); }
    if c.spacing.is_empty() { c.spacing = "cozy".into(); }
    if c.backdrop.is_empty() { c.backdrop = "plain".into(); }
    c
}

/// Saves the choices and puts them on the current theme.
pub fn set_customize(c: &Customize) {
    if let Some(path) = customize_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, serde_json::to_vec(c).unwrap_or_default());
    }
    let id = active_theme();
    if let Some(def) = all_themes().into_iter().find(|t| t.id == id) {
        set_theme(&def, false);
    }
}

/// Switches the whole palette to this theme (and remembers it when `save`).
pub fn set_theme(def: &ThemeDef, save: bool) {
    let custom = load_customize();
    let mut def = def.clone();
    if let Some(accent) = custom.accent.clone() {
        def.colors.insert("lavender".into(), accent.clone());
    }
    let mut palette = if def.id == "cozy" && custom.accent.is_none() { COZY } else { derive(&def) };
    // `--rail-bg` follows data-theme (the base theme): #ebe6de under light, #0f0d18 otherwise.
    // Themes with their own CSS (app/theme-css/*.css) set it themselves; a see-through one shows
    // the page behind (paper).
    palette.rail_bg = match def.id.as_str() {
        "cyberpunk" => gpui::rgb(0x050508),
        "dark-academia" => gpui::rgb(0x0b0f0c),
        "linen" => palette.paper,
        "matrix" => gpui::rgb(0x000602),
        "minecraft" => gpui::rgb(0x3b3b3b),
        "star-wars" => gpui::rgb(0x020309),
        "vampire" => gpui::rgb(0x070405),
        "zombie" => gpui::rgb(0x070906),
        "msn" => gpui::rgb(0x3163ad),
        "msn-dark" => gpui::rgb(0x0f0d18),
        _ => match def.base_theme.as_str() {
            "light" => gpui::rgb(0xebe6de),
            "legacy" => gpui::rgb(0x1e1f22),
            _ => gpui::rgb(0x0f0d18),
        },
    };
    // TeamSpeak 2: the channel tree, chat and player list are white wells (teamspeak.css).
    if def.id == "teamspeak" {
        palette.panel = gpui::rgb(0xffffff).into();
        palette.chat_bg = gpui::rgb(0xffffff).into();
    }
    if custom.accent.is_some() && def.id == "cozy" {
        // Cozy's derived accents follow a custom accent.
        let lav: Hsla = palette.lavender.into();
        palette.lavender_soft = mix(lav, 0.25, COZY.panel).into();
        palette.lavender_muted = mix(lav, 0.4, COZY.panel).into();
    }
    if let Some(r) = custom.corners {
        palette.radius = r;
    }
    // Settings → Custom CSS: what this app can take from it, the colour variables in `:root`.
    let client = load_client_css();
    if client.enabled {
        for (name, value) in root_vars(&client.css) {
            if name == "ui-corners" {
                if let Some(r) = value.trim_end_matches("px").trim().parse::<f32>().ok() {
                    palette.radius = r;
                }
                continue;
            }
            let Some(color) = css_color(&value) else { continue };
            let color: Rgba = color.into();
            match name.as_str() {
                "ink" => palette.ink = color,
                "muted" => palette.muted = color,
                "quiet" => palette.quiet = color,
                "line" => palette.line = color,
                "paper" => palette.paper = color,
                "panel" => palette.panel = color,
                "chat-bg" => palette.chat_bg = color,
                "card" => palette.card = color,
                "lavender" => palette.lavender = color,
                "lavender-soft" => palette.lavender_soft = color,
                "coral" => palette.coral = color,
                "mint" => palette.mint = color,
                _ => {}
            }
        }
    }
    *PALETTE.write().unwrap() = palette;
    *THEME_ID.write().unwrap() = def.id.clone();
    if save
        && let Some(path) = theme_path()
    {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, &def.id);
    }
}

/// A theme's palette: its own colours, the rest worked out the way they relate in Cozy.
fn derive(def: &ThemeDef) -> Palette {
    let get = |k: &str| def.colors.get(k).and_then(|v| css_color(v)).map(Rgba::from);
    let mut p = COZY;
    if let Some(c) = get("ink") { p.ink = c; }
    if let Some(c) = get("muted") { p.muted = c; }
    if let Some(c) = get("line") { p.line = c; }
    if let Some(c) = get("paper") { p.paper = c; }
    if let Some(c) = get("panel") { p.panel = c; }
    if let Some(c) = get("chatBg") { p.chat_bg = c; }
    if let Some(c) = get("lavender") { p.lavender = c; }
    if let Some(c) = get("lavenderSoft") { p.lavender_soft = c; }
    if let Some(c) = get("lavenderMuted") { p.lavender_muted = c; }
    if let Some(c) = get("coral") { p.coral = c; }
    if let Some(c) = get("mint") { p.mint = c; }
    let ink: Hsla = p.ink.into();
    p.quiet = mix(p.muted, 0.9, p.chat_bg).into();
    p.divider = ink.opacity(0.06).into();
    p.card = mix(p.panel, 0.5, p.lavender_soft).into();
    p.lavender_light = mix(p.lavender, 0.7, gpui::white()).into();
    p.send = mix(p.lavender, 0.75, gpui::black()).into();
    p.hover = ink.opacity(0.043).into();
    p.ink_faint = ink.opacity(0.07).into();
    p.field = mix(p.paper, 0.9, gpui::black()).into();
    p.radius = def.corners.unwrap_or(16.);
    p
}

#[allow(dead_code)]
impl Theme {
    /// Main text (232,227,245).
    pub fn ink() -> Rgba { p().ink }
    /// Secondary text (157,149,188): timestamps, labels, statuses.
    pub fn muted() -> Rgba { p().muted }
    /// Channel names at rest and the topic (143,137,167).
    pub fn quiet() -> Rgba { p().quiet }
    /// Hairlines (rgba 255,255,255,0.07).
    pub fn line() -> Rgba { p().line }
    /// Dividers in the rail (0.06).
    pub fn divider() -> Rgba { p().divider }
    /// Body behind the app.
    pub fn paper() -> Rgba { p().paper }
    /// Behind the rail, around the sidebar and the conversation.
    pub fn rail_bg() -> Rgba { p().rail_bg }
    /// Rail, sidebar and members panel (26,22,40).
    pub fn panel() -> Rgba { p().panel }
    /// The conversation card (30,26,46).
    pub fn chat_bg() -> Rgba { p().chat_bg }
    /// Raised cards: the user footer, the composer, the member search (37,32,64).
    pub fn card() -> Rgba { p().card }
    /// Accent (167,139,250).
    pub fn lavender() -> Rgba { p().lavender }
    /// Light accent text: bot tags (196,181,253).
    pub fn lavender_light() -> Rgba { p().lavender_light }
    /// Selected rows, active header buttons, the brand mark (46,39,80).
    pub fn lavender_soft() -> Rgba { p().lavender_soft }
    pub fn lavender_muted() -> Rgba { p().lavender_muted }
    /// The voice-message / send button (124,92,191).
    pub fn send() -> Rgba { p().send }
    /// `--on-accent`: readableOn(lavender), white or #15121f, whichever reads better on the accent.
    pub fn on_accent() -> Rgba {
        let c = Self::lavender();
        let channel = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let lum = 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let on_white = 1.05 / (lum + 0.05);
        let on_dark = (lum + 0.05) / (0.0065 + 0.05);
        if on_white >= on_dark { rgb(0xffffff) } else { rgb(0x15121f) }
    }
    pub fn coral() -> Rgba { p().coral }
    pub fn mint() -> Rgba { p().mint }
    /// Presence: online in the footer (59,165,93), idle (250,204,21), dnd/away (250,168,26).
    pub fn online() -> Rgba { rgb(0x3ba55d) }
    pub fn idle() -> Rgba { rgb(0xfacc15) }
    pub fn away() -> Rgba { rgb(0xfaa81a) }
    /// The rail's "someone is talking here" badge (35,165,90).
    pub fn voice_badge() -> Rgba { rgb(0x23a55a) }
    /// Unread / mention counters (242,63,67).
    pub fn badge() -> Rgba { rgb(0xf23f43) }
    /// "LIVE" pill (218,241,232 on 43,149,111).
    pub fn live_bg() -> Rgba { rgb(0xdaf1e8) }
    pub fn live_fg() -> Rgba { rgb(0x2b956f) }
    /// "Join" pill in Simple mode.
    pub fn join_bg() -> Rgba { rgba(0x4ade8033) }
    pub fn join_fg() -> Rgba { rgb(0x71df9d) }
    /// A row under the pointer.
    pub fn hover() -> Rgba { p().hover }
    /// Ink at 7%: the rail's add/explore buttons.
    pub fn ink_faint() -> Rgba { p().ink_faint }
    /// Text fields that are not cards (sign-in).
    pub fn field() -> Rgba { p().field }
    pub fn radius() -> f32 { p().radius }
}

/// A CSS colour from the API ("#a78bfa", "#abc") as a gpui colour.
pub fn css_color(value: &str) -> Option<Hsla> {
    let hex = value.trim().strip_prefix('#')?;
    let full = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        8 => hex[..6].to_string(),
        _ => return None,
    };
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some(rgb(n).into())
}

/// The web's avatar text colour: dark on light backgrounds, light on dark ones.
pub fn on_color(bg: Hsla) -> Hsla {
    if bg.l > 0.62 { rgb(0x48424a).into() } else { Theme::ink().into() }
}

/// CSS `color-mix(in srgb, a p, b)`: premultiplied, so mixing with `transparent` fades.
pub fn mix(a: impl Into<Hsla>, p: f32, b: impl Into<Hsla>) -> Hsla {
    let (a, b) = (gpui::Rgba::from(a.into()), gpui::Rgba::from(b.into()));
    let q = 1. - p;
    let alpha = a.a * p + b.a * q;
    if alpha <= 0. {
        return gpui::hsla(0., 0., 0., 0.);
    }
    let ch = |x: f32, y: f32| (x * a.a * p + y * b.a * q) / alpha;
    gpui::Rgba { r: ch(a.r, b.r), g: ch(a.g, b.g), b: ch(a.b, b.b), a: alpha }.into()
}

/// Settings → Custom CSS (setClientUiCss): the CSS and whether it is on, kept on this computer.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ClientCss {
    pub css: String,
    pub enabled: bool,
}

fn client_css_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("client-ui-css.json"))
}

pub fn load_client_css() -> ClientCss {
    client_css_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Saves it and applies it at once, as the web does on every change.
pub fn set_client_css(css: &str, enabled: bool) {
    if let Some(path) = client_css_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, serde_json::to_vec(&ClientCss { css: css.to_string(), enabled }).unwrap_or_default());
    }
    let id = active_theme();
    if let Some(def) = all_themes().into_iter().find(|t| t.id == id) {
        set_theme(&def, false);
    }
}

/// `--name: value` pairs inside `:root { … }` blocks, comments and `!important` dropped.
pub fn root_vars(css: &str) -> Vec<(String, String)> {
    let mut clean = String::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        clean.push_str(&rest[..start]);
        rest = rest[start + 2..].split_once("*/").map(|(_, r)| r).unwrap_or("");
    }
    clean.push_str(rest);
    let mut out = Vec::new();
    let mut text = clean.as_str();
    while let Some(open) = text.find('{') {
        let selector = text[..open].trim();
        let Some(close) = text[open..].find('}') else { break };
        let body = &text[open + 1..open + close];
        if selector.split(',').any(|s| s.trim() == ":root") {
            for decl in body.split(';') {
                if let Some((name, value)) = decl.split_once(':') {
                    let name = name.trim();
                    if let Some(var) = name.strip_prefix("--") {
                        out.push((var.to_string(), value.replace("!important", "").trim().to_string()));
                    }
                }
            }
        }
        text = &text[open + close + 1..];
    }
    out
}


/// Eco Mode (lib/eco-mode.ts, `huddle-eco-mode`): no 3D dice, fewer heavy effects. Kept on this
/// computer like the web keeps it per browser.
static ECO: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();

fn eco_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("eco-mode"))
}

pub fn eco() -> bool {
    ECO.get_or_init(|| std::sync::atomic::AtomicBool::new(eco_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|s| s.trim() == "1")))
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_eco(on: bool) {
    eco();
    if let Some(flag) = ECO.get() {
        flag.store(on, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(path) = eco_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        if on {
            let _ = std::fs::write(path, "1");
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The face of the UI text: the theme's --font-ui (app/theme-css/*.css), Instrument Sans in Cozy.
pub fn ui_font() -> &'static str {
    match active_theme().as_str() {
        "matrix" => "JetBrains Mono",
        "star-wars" => "News Cycle",
        "cyberpunk" => "Rajdhani",
        "minecraft" => "Pixelify Sans",
        "dark-academia" => "EB Garamond",
        // --ts-font / --msn-font: Tahoma (Segoe UI is not on a Mac).
        "teamspeak" | "msn" | "msn-dark" => "Tahoma",
        _ => "Instrument Sans",
    }
}

/// The text rules of the theme CSS (app/theme-css/*.css, app/theme-flavors.css) for the labels (section
/// names, group titles, the members heading) and the channel name: the uppercase, the face and the
/// colour. Not drawn: letter-spacing (gpui has none) and glows.
#[derive(Clone, Copy)]
pub struct TextRules {
    pub label_upper: bool,
    pub label_font: Option<&'static str>,
    pub label_color: Option<Rgba>,
    pub title_upper: bool,
    pub title_font: Option<&'static str>,
    pub title_color: Option<Rgba>,
}

pub fn text_rules() -> TextRules {
    let plain = TextRules { label_upper: false, label_font: None, label_color: None, title_upper: false, title_font: None, title_color: None };
    match active_theme().as_str() {
        "matrix" => TextRules { label_upper: true, label_font: Some("JetBrains Mono"), label_color: Some(rgb(0x3fd477)), title_font: Some("Share Tech Mono"), title_color: Some(rgb(0xb9ffd0)), ..plain },
        "star-wars" => TextRules {
            label_upper: true,
            label_font: Some("Share Tech Mono"),
            label_color: Some(rgb(0x4bd5ee)),
            title_upper: true,
            title_font: Some("News Cycle"),
            title_color: Some(rgb(0xffe81f)),
        },
        "cyberpunk" => TextRules {
            label_upper: true,
            label_font: Some("Share Tech Mono"),
            label_color: Some(rgb(0x00f0ff)),
            title_upper: true,
            title_font: Some("Rajdhani"),
            title_color: Some(rgb(0xfcee0a)),
        },
        "zombie" => TextRules { label_upper: true, label_font: Some("Special Elite"), label_color: Some(rgb(0xb8c79c)), title_font: Some("Creepster"), title_color: Some(rgb(0x9ad53b)), ..plain },
        "vampire" => TextRules { label_color: Some(rgb(0xe0566b)), title_font: Some("Pirata One"), title_color: Some(rgb(0xf3e7e7)), ..plain },
        "dark-academia" => TextRules { label_color: Some(rgb(0xb8975a)), title_font: Some("Cormorant Garamond"), title_color: Some(rgb(0xf1e3c2)), ..plain },
        "minecraft" => TextRules { label_color: Some(rgb(0xe0e0e0)), title_font: Some("Pixelify Sans"), title_color: Some(rgb(0xffff55)), ..plain },
        _ => plain,
    }
}

/// `.channel-heading > span` (the topic): label rules in matrix, cyberpunk and star-wars, white in minecraft.
pub fn topic_rules() -> (bool, Option<&'static str>, Option<Rgba>) {
    match active_theme().as_str() {
        "matrix" | "star-wars" | "cyberpunk" => {
            let r = text_rules();
            (r.label_upper, r.label_font, r.label_color)
        }
        "minecraft" => (false, None, Some(rgb(0xffffff))),
        _ => (false, None, None),
    }
}

/// A label with the theme's rules applied; plain text in other themes.
pub fn label(text: String) -> gpui::Div {
    use gpui::prelude::*;
    let rules = text_rules();
    let text = if rules.label_upper { crate::i18n::Upper::upper(&text) } else { text };
    gpui::div()
        .when_some(rules.label_font, |d, f| d.font_family(f))
        .when_some(rules.label_color, |d, c| d.text_color(c))
        .child(text)
}

/// The channel name with the theme's rules applied; plain text in other themes.
pub fn title(text: String) -> gpui::Div {
    use gpui::prelude::*;
    let rules = text_rules();
    let text = if rules.title_upper { crate::i18n::Upper::upper(&text) } else { text };
    gpui::div()
        .when_some(rules.title_font, |d, f| d.font_family(f).font_weight(gpui::FontWeight::BOLD))
        .when_some(rules.title_color, |d, c| d.text_color(c))
        .child(text)
}

/// `.space-header h1` / `.channel-heading strong` size in themes that set one (theme-css/*.css);
/// `server` picks the h1. 
pub fn title_size(server: bool) -> Option<f32> {
    match (active_theme().as_str(), server) {
        ("star-wars", true) => Some(17.),
        ("cyberpunk", true) => Some(22.),
        ("vampire", true) => Some(27.),
        ("vampire", false) => Some(30.),
        ("zombie", true) => Some(25.),
        ("zombie", false) => Some(28.),
        ("dark-academia", true) => Some(26.),
        ("dark-academia", false) => Some(28.),
        ("minecraft", true) => Some(21.),
        _ => None,
    }
}

/// Dress a header element (the server name or the channel name) in the theme's title rules:
/// uppercase, face, colour, size, weight, and minecraft's hard drop shadow (the text drawn twice).
/// Sets the text itself so truncation still works on `d`.
pub fn style_title(d: gpui::Div, text: String, server: bool) -> gpui::Div {
    use gpui::prelude::*;
    let rules = text_rules();
    let theme = active_theme();
    let text = if rules.title_upper { crate::i18n::Upper::upper(&text) } else { text };
    // matrix.css `.channel-heading strong::after`: a terminal caret.
    let text = if theme == "matrix" && !server { format!("{text}_") } else { text };
    let weight = match theme.as_str() {
        "star-wars" | "cyberpunk" => Some(gpui::FontWeight::BOLD),
        "minecraft" | "dark-academia" => Some(gpui::FontWeight::SEMIBOLD),
        "zombie" | "vampire" | "matrix" => Some(gpui::FontWeight::NORMAL),
        _ => None,
    };
    let d = d
        .when_some(rules.title_font, |d, f| d.font_family(f))
        .when_some(weight, |d, w| d.font_weight(w))
        .when(theme == "dark-academia", |d| d.italic())
        .when_some(rules.title_color, |d, c| d.text_color(c))
        .when_some(title_size(server), |d, s| d.text_size(gpui::px(s)).line_height(gpui::px((s * 1.2).ceil())));
    if theme == "minecraft" {
        // text-shadow: 2px 2px 0 #3f3f15
        return d.relative().child(gpui::div().absolute().top(gpui::px(2.)).left(gpui::px(2.)).text_color(rgb(0x3f3f15)).child(text.clone())).child(gpui::div().child(text));
    }
    d.child(text)
}

/// The zombie theme's hazard tape under the channel header: 5px of yellow and black stripes at -45deg
/// (10px bands along the stripe axis), clipped to the header's width.
pub fn hazard_tape() -> gpui::Div {
    use gpui::prelude::*;
    static IMG: std::sync::OnceLock<std::sync::Arc<gpui::Image>> = std::sync::OnceLock::new();
    let img = IMG.get_or_init(|| {
        let w = 2400.;
        let mut stripes = String::new();
        let mut x = -10.;
        while x < w {
            stripes.push_str(&format!(r##"<path fill="#111111" d="M{x} 5 L{} 0 L{} 0 L{} 5Z"/>"##, x + 5., x + 5. + 14.142, x + 14.142));
            x += 28.284;
        }
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="5" viewBox="0 0 {w} 5"><rect width="{w}" height="5" fill="#1cc2e3"/>{stripes}</svg>"##);
        std::sync::Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Svg, svg.into_bytes()))
    });
    gpui::div().absolute().left_0().right_0().bottom_0().h(gpui::px(5.)).overflow_hidden().child(gpui::img(img.clone()).w(gpui::px(2400.)).h(gpui::px(5.)))
}

/// A panel's background in the theme's own look: the see-through glass, a gradient, or (minecraft)
/// the web's 16px block textures tiled. `area`: "rail", "side", "members" or "chat".
pub fn panel_bg<D: gpui::Styled + gpui::ParentElement>(d: D, area: &str, fallback: Rgba) -> D {
    use gpui::prelude::*;
    let mut d = d;
    if let Some(c) = glass(area) {
        return d.bg(c);
    }
    let grad = |a: u32, b: u32| gpui::linear_gradient(180., gpui::linear_color_stop(rgb(a), 0.), gpui::linear_color_stop(rgb(b), 1.));
    match (active_theme().as_str(), area) {
        ("vampire", "rail" | "side" | "members") => d.bg(grad(0x0c0708, 0x160a0d)),
        ("zombie", "rail" | "side" | "members") => d.bg(grad(0x080a07, 0x121a0c)),
        ("dark-academia", "rail" | "side" | "members") => d.bg(grad(0x141c15, 0x111712)),
        ("sunset", "rail") => d.bg(grad(0x120d22, 0x2c1830)),
        ("sunset", "side" | "members") => d.bg(grad(0x1d1634, 0x2d1d3a)),
        ("sunset", "chat") => d.bg(grad(0x221a3b, 0x33203c)),
        ("minecraft", _) => {
            let (tile, alpha, scale, w, h) = match area {
                "rail" => ("cobble", 0.42, 2, 64., 1600.),
                "side" | "members" => ("planks", 0.25, 2, 260., 1600.),
                _ => ("deepslate", 0.5, 1, 2400., 1500.),
            };
            d = d.bg(fallback);
            d.child(mc_tiles(&[tile], alpha, scale, w, h))
        }
        _ => d.bg(fallback),
    }
}

/// minecraft: the header, the side of a grass block (grass over dirt, shaded towards the bottom).
pub fn mc_header(w: f32) -> gpui::Div {
    mc_tiles(&["dirt", "grass"], 0., 2, w, 48.)
}

/// Layers of `resources/images/mc-<name>.png` tiled at 48px (texels 3px, drawn nearest) over a `w` x `h`
/// logical area, darkened by `alpha` black. `scale` is the pixel density the picture is made at.
fn mc_tiles(layers: &[&str], alpha: f32, scale: u32, w: f32, h: f32) -> gpui::Div {
    use gpui::prelude::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<gpui::Image>>>> = OnceLock::new();
    let key = format!("{layers:?}-{scale}-{w}-{h}");
    let img = CACHE.get_or_init(Default::default).lock().unwrap().get(&key).cloned().unwrap_or_else(|| {
        let (pw, ph) = ((w as u32) * scale, (h as u32) * scale);
        let mut out = image::RgbaImage::new(pw, ph);
        let texel = 3 * scale;
        for (n, name) in layers.iter().enumerate() {
            let path = format!("images/mc-{name}.png");
            let Some((_, bytes)) = crate::assets::ASSETS.iter().find(|(p, _)| *p == path) else { continue };
            let Ok(tile) = image::load_from_memory(bytes) else { continue };
            let tile = tile.to_rgba8();
            for y in 0..ph {
                // The grass is one row of tiles along the top; the others fill the area.
                if n > 0 && y >= 16 * texel {
                    break;
                }
                for x in 0..pw {
                    let src = tile.get_pixel((x / texel) % 16, (y / texel) % 16);
                    let a = src[3] as f32 / 255.;
                    let dst = out.get_pixel_mut(x, y);
                    for c in 0..3 {
                        dst[c] = (src[c] as f32 * a + dst[c] as f32 * (1. - a)) as u8;
                    }
                    dst[3] = 255;
                }
            }
        }
        let mut png = Vec::new();
        let _ = image::DynamicImage::ImageRgba8(out).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        let img = Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png));
        CACHE.get_or_init(Default::default).lock().unwrap().insert(key, img.clone());
        img
    });
    gpui::div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .child(gpui::img(img).w(gpui::px(w)).h(gpui::px(h)).object_fit(gpui::ObjectFit::Fill))
        .when(alpha > 0., |d| d.child(gpui::div().absolute().top_0().left_0().size_full().bg(gpui::hsla(0., 0., 0., alpha))))
        .when(layers.len() > 1, |d| d.child(gpui::div().absolute().top_0().left_0().size_full().bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.), 0.3), gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.35), 1.)))))
}

/// The open channel's row where the theme's CSS gives it more than the accent pill: (gradient from the
/// left, edge colour, edge width, text colour, corner radius, italic).
pub fn selected_row() -> Option<(gpui::Background, Rgba, f32, Option<Rgba>, f32, bool)> {
    let g = |c1: Rgba, a1: f32, c2: Rgba, a2: f32| {
        let mix_a = |c: Rgba, a: f32| Rgba { a, ..c };
        gpui::linear_gradient(90., gpui::linear_color_stop(mix_a(c1, a1), 0.), gpui::linear_color_stop(mix_a(c2, a2), 1.))
    };
    match active_theme().as_str() {
        "vampire" => Some((g(rgb(0xc8102e), 0.3, rgb(0xc8102e), 0.05), rgb(0xc8102e), 2., Some(rgb(0xffffff)), 12., false)),
        "zombie" => Some((g(rgb(0x9ad53b), 0.24, rgb(0x9ad53b), 0.03), rgb(0x9ad53b), 3., Some(rgb(0xf0f7e4)), 12., false)),
        "sunset" => Some((g(rgb(0xffa25e), 0.22, rgb(0xff5e62), 0.08), rgb(0xffa25e), 2., None, 12., false)),
        "dark-academia" => Some((g(rgb(0x9b3030), 0.28, rgb(0x9b3030), 0.06), rgb(0x9b3030), 3., None, 12., true)),
        "matrix" => Some((gpui::Background::from(Rgba { a: 0.14, ..rgb(0x00ff66) }), rgb(0x00ff66), 2., Some(rgb(0xd8ffe4)), 2., false)),
        _ => None,
    }
}

/// dark-academia: the header's 3px double rule in gilt (two hairlines, a gap between).
pub fn gilt_rule() -> gpui::Div {
    use gpui::prelude::*;
    let gilt = gpui::hsla(40. / 360., 0.5, 0.58, 0.38);
    gpui::div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(gpui::px(3.))
        .child(gpui::div().absolute().left_0().right_0().top_0().h(gpui::px(1.)).bg(gilt))
        .child(gpui::div().absolute().left_0().right_0().bottom_0().h(gpui::px(1.)).bg(gilt))
}
