//! Small pieces every view uses, sized and coloured like the web app's.

use gpui::{
    AnyElement, App, BoxShadow, Hsla, IntoElement, ObjectFit, Rgba, SharedString, Window, div, hsla,
    img, point, prelude::*, px, svg,
};

use crate::theme::{Theme, css_color, on_color};

/// A Lucide icon from resources/icons, drawn in `color`.
pub fn icon(name: &str, size: f32, color: impl Into<Hsla>) -> gpui::Svg {
    svg().path(SharedString::from(format!("icons/{name}.svg"))).size(px(size)).flex_none().text_color(color.into())
}

/// The web's card shadow: `0 6px 20px rgba(0,0,0,.42), 0 2px 6px rgba(0,0,0,.3)`.
pub fn card_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow { color: hsla(0., 0., 0., 0.42), offset: point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(0.) },
        BoxShadow { color: hsla(0., 0., 0., 0.30), offset: point(px(0.), px(2.)), blur_radius: px(6.), spread_radius: px(0.) },
    ]
}

/// A round avatar: picture when there is one, otherwise the emoji or letter on the account colour
/// (`.avatar-base`: weight 800, text at about 36% of the size).
/// A picture cut to its centre square (every frame of a GIF), so a round avatar stays round: gpui's
/// `ObjectFit::Cover` paints the whole scaled picture and rounds its corners instead of clipping.
pub fn square(url: String) -> gpui::ImageSource {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;
    thread_local! {
        static SQUARES: RefCell<HashMap<String, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    gpui::ImageSource::Custom(Arc::new(move |window, cx| {
        if let Some(done) = SQUARES.with(|s| s.borrow().get(&url).cloned()) {
            return Some(Ok(done));
        }
        let full = match window.use_asset::<gpui::ImgResourceLoader>(&gpui::Resource::Uri(url.clone().into()), cx)? {
            Ok(full) => full,
            Err(e) => return Some(Err(e)),
        };
        let size = full.size(0);
        let (w, h) = (size.width.0 as u32, size.height.0 as u32);
        let side = w.min(h);
        let result = if side == 0 || w == h {
            full
        } else {
            let (x, y) = ((w - side) / 2, (h - side) / 2);
            let frames: Vec<image::Frame> = (0..full.frame_count())
                .filter_map(|i| {
                    let bytes = full.as_bytes(i)?;
                    let buffer = image::RgbaImage::from_raw(w, h, bytes.to_vec())?;
                    let cut = image::imageops::crop_imm(&buffer, x, y, side, side).to_image();
                    Some(image::Frame::from_parts(cut, 0, 0, full.delay(i)))
                })
                .collect();
            if frames.is_empty() { full } else { Arc::new(gpui::RenderImage::new(frames)) }
        };
        SQUARES.with(|s| s.borrow_mut().insert(url.clone(), result.clone()));
        Some(Ok(result))
    }))
}

/// An avatar whose letter is set in its own size, weight and colour (the profile card's 68px one
/// keeps the 16px regular letter in the card's text colour).
/// A picture (URL or file) cut to the `aspect` (width / height) around its centre, so `object-fit:
/// cover` in a rounded box stays inside its corners.
pub fn cover(resource: gpui::Resource, aspect: f32) -> gpui::ImageSource {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;
    thread_local! {
        static CUTS: RefCell<HashMap<String, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    let key = format!("{resource:?}|{aspect:.4}");
    gpui::ImageSource::Custom(Arc::new(move |window, cx| {
        if let Some(done) = CUTS.with(|s| s.borrow().get(&key).cloned()) {
            return Some(Ok(done));
        }
        let full = match window.use_asset::<gpui::ImgResourceLoader>(&resource, cx)? {
            Ok(full) => full,
            Err(e) => return Some(Err(e)),
        };
        let size = full.size(0);
        let (w, h) = (size.width.0 as u32, size.height.0 as u32);
        let (cw, ch) = if (w as f32 / h.max(1) as f32) > aspect {
            (((h as f32) * aspect).round() as u32, h)
        } else {
            (w, ((w as f32) / aspect).round() as u32)
        };
        let result = if cw == 0 || ch == 0 || (cw == w && ch == h) {
            full
        } else {
            let (x, y) = ((w - cw) / 2, (h - ch) / 2);
            let frames: Vec<image::Frame> = (0..full.frame_count())
                .filter_map(|i| {
                    let buffer = image::RgbaImage::from_raw(w, h, full.as_bytes(i)?.to_vec())?;
                    Some(image::Frame::from_parts(image::imageops::crop_imm(&buffer, x, y, cw, ch).to_image(), 0, 0, full.delay(i)))
                })
                .collect();
            if frames.is_empty() { full } else { Arc::new(gpui::RenderImage::new(frames)) }
        };
        CUTS.with(|s| s.borrow_mut().insert(key.clone(), result.clone()));
        Some(Ok(result))
    }))
}

/// A picture's own size once it has loaded (the view redraws when it has).
pub fn image_size(resource: &gpui::Resource, window: &mut gpui::Window, cx: &mut gpui::App) -> Option<(f32, f32)> {
    let image = window.use_asset::<gpui::ImgResourceLoader>(resource, cx)?.ok()?;
    let size = image.size(0);
    Some((size.width.0 as f32, size.height.0 as f32))
}

pub fn avatar_with(picture: Option<String>, glyph: &str, color: &str, name: &str, size: f32, font: f32, weight: gpui::FontWeight, text: Hsla) -> AnyElement {
    match picture.filter(|p| !p.is_empty()) {
        Some(url) => avatar(Some(url), glyph, color, name, size),
        None => {
            let bg: Hsla = css_color(color).unwrap_or(Theme::lavender_soft().into());
            let face = if glyph.trim().is_empty() { name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() } else { glyph.to_string() };
            div()
                .size(px(size))
                .flex_none()
                .rounded_full()
                .bg(bg)
                .text_color(text)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(font))
                .line_height(px(font))
                .font_weight(weight)
                .child(face)
                .into_any_element()
        }
    }
}

pub fn avatar(picture: Option<String>, glyph: &str, color: &str, name: &str, size: f32) -> AnyElement {
    match picture.filter(|p| !p.is_empty()) {
        Some(url) => {
            let (glyph, color, name) = (glyph.to_string(), color.to_string(), name.to_string());
            // In a sized box: lists measure rows once, so the size must hold before the picture loads.
            div()
                .size(px(size))
                .flex_none()
                .child(
                    img(square(url))
                        .size(px(size))
                        .rounded_full()
                        .object_fit(ObjectFit::Cover)
                        .with_fallback(move || letter_avatar(&glyph, &color, &name, size)),
                )
                .into_any_element()
        }
        None => letter_avatar(glyph, color, name, size),
    }
}

/// An offline member's avatar: the web greys these out (`filter: grayscale(1)`).
pub fn grey_avatar(picture: Option<String>, glyph: &str, color: &str, name: &str, size: f32) -> AnyElement {
    match picture.filter(|p| !p.is_empty()) {
        Some(url) => img(square(url)).size(px(size)).flex_none().rounded_full().object_fit(ObjectFit::Cover).grayscale(true).into_any_element(),
        None => grey_letter_avatar(glyph, color, name, size),
    }
}

/// CSS `filter: grayscale(1)` on a letter avatar: colour and letter both turned to their luminance.
fn grey_letter_avatar(glyph: &str, color: &str, name: &str, size: f32) -> AnyElement {
    let bg: Hsla = css_color(color).unwrap_or(Theme::lavender_soft().into());
    let grey = |c: Hsla| {
        let rgb = c.to_rgb();
        // The filter's matrix (sRGB weights as CSS defines grayscale()).
        let l = 0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b;
        Hsla::from(gpui::Rgba { r: l, g: l, b: l, a: rgb.a })
    };
    let face = if glyph.trim().is_empty() { name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() } else { glyph.to_string() };
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(grey(bg))
        .text_color(grey(on_color(bg)))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px((size * 0.38).round()))
        .line_height(px((size * 0.38).round()))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .child(face)
        .into_any_element()
}

pub fn letter_avatar(glyph: &str, color: &str, name: &str, size: f32) -> AnyElement {
    let bg: Hsla = css_color(color).unwrap_or(Theme::lavender_soft().into());
    let face = if glyph.trim().is_empty() {
        name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()
    } else {
        glyph.to_string()
    };
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(bg)
        .text_color(on_color(bg))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px((size * 0.38).round()))
        .line_height(px((size * 0.38).round()))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .child(face)
        .into_any_element()
}

/// Presence dot with the ring that cuts it out of the avatar. The members panel and the user card
/// use Discord's colours (`.presence-dot`); the rail's DM dots use brighter ones (`.rail-dm-online-dot`).
pub fn presence_dot(status: &str, size: f32, ring: Rgba) -> impl IntoElement {
    let color = match status {
        "online" => Theme::online(),
        "idle" => Theme::away(),
        "dnd" => gpui::rgb(0xed4245),
        _ => Theme::muted(),
    };
    dot(color, size, ring)
}

pub fn rail_presence_dot(status: &str, size: f32, ring: Rgba) -> impl IntoElement {
    let color = match status {
        "online" => Theme::mint(),
        "idle" => Theme::idle(),
        "dnd" => gpui::rgb(0xf87171),
        _ => Theme::muted(),
    };
    dot(color, size, ring)
}

fn dot(color: Rgba, size: f32, ring: Rgba) -> impl IntoElement {
    div().size(px(size)).rounded_full().bg(color).border_2().border_color(ring)
}

/// The red counter on rail items (`.rail-badge`).
pub fn rail_badge(count: u32) -> impl IntoElement {
    div()
        .min_w(px(18.))
        .h(px(18.))
        .px(px(4.))
        .rounded(px(9.))
        .bg(Theme::badge())
        .border_2()
        .border_color(Theme::panel())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.))
        .line_height(px(11.))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_color(gpui::white())
        .child(if count > 99 { "99+".to_string() } else { count.to_string() })
}

pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
}

struct Tooltip(SharedString);

impl gpui::Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(px(8.))
            .bg(Theme::paper())
            .border_1()
            .border_color(Theme::line())
            .text_color(Theme::ink())
            .text_size(px(12.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(self.0.clone())
    }
}

/// One line of text cut to `max_width` with "…", measured in the face it is drawn in (gpui's own
/// truncation measures the regular weight, so bold text overshoots and loses its ellipsis).
pub fn fit(window: &Window, text: &str, weight: gpui::FontWeight, size: f32, max_width: gpui::Pixels) -> String {
    fit_in(window, crate::theme::ui_font(), text, weight, size, max_width)
}

/// fit() in another family (the Fraunces channel name).
pub fn fit_in(window: &Window, family: &'static str, text: &str, weight: gpui::FontWeight, size: f32, max_width: gpui::Pixels) -> String {
    let mut face = gpui::font(family);
    face.weight = weight;
    let width = |s: &str| {
        let run = gpui::TextRun { len: s.len(), font: face.clone(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        window.text_system().shape_line(gpui::SharedString::from(s.to_string()), px(size), &[run], None).width
    };
    if width(text) <= max_width {
        return text.to_string();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let candidate = format!("{}…", text[..chars[mid - 1].0 + chars[mid - 1].1.len_utf8()].trim_end());
        if width(&candidate) <= max_width { lo = mid } else { hi = mid - 1 }
    }
    if lo == 0 { "…".into() } else { format!("{}…", text[..chars[lo - 1].0 + chars[lo - 1].1.len_utf8()].trim_end()) }
}

/// Width of one line of text in another family.
pub fn text_width_in(window: &Window, family: &'static str, text: &str, weight: gpui::FontWeight, size: f32) -> gpui::Pixels {
    let mut face = gpui::font(family);
    face.weight = weight;
    let run = gpui::TextRun { len: text.len(), font: face, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(gpui::SharedString::from(text.to_string()), px(size), &[run], None).width
}

/// Width of one line of UI text.
pub fn text_width(window: &Window, text: &str, weight: gpui::FontWeight, size: f32) -> gpui::Pixels {
    let mut face = gpui::font(crate::theme::ui_font());
    face.weight = weight;
    let run = gpui::TextRun { len: text.len(), font: face, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(gpui::SharedString::from(text.to_string()), px(size), &[run], None).width
}

/// CSS flex-shrink for items with `flex: 0 1 auto`: when the natural widths overflow `available`, each
/// gives up space in proportion to its natural width, never below its minimum (then the rest share
/// what remains), which is how Chrome sizes a crowded header row.
pub fn css_shrink(natural: &[gpui::Pixels], least: &[gpui::Pixels], available: gpui::Pixels) -> Vec<gpui::Pixels> {
    let mut widths = natural.to_vec();
    let mut frozen = vec![false; natural.len()];
    for _ in 0..natural.len() + 1 {
        let total: f32 = widths.iter().map(|w| f32::from(*w)).sum();
        let overflow = total - f32::from(available);
        if overflow <= 0.5 {
            break;
        }
        let weight: f32 = natural.iter().zip(&frozen).filter(|(_, f)| !**f).map(|(n, _)| f32::from(*n)).sum();
        if weight <= 0. {
            break;
        }
        let mut clamped = false;
        for i in 0..natural.len() {
            if frozen[i] {
                continue;
            }
            let want = f32::from(widths[i]) - overflow * f32::from(natural[i]) / weight;
            if want < f32::from(least[i]) {
                widths[i] = least[i];
                frozen[i] = true;
                clamped = true;
            } else {
                widths[i] = px(want);
            }
        }
        if !clamped {
            break;
        }
    }
    widths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_in_proportion() {
        let w = css_shrink(&[px(100.), px(300.)], &[px(0.), px(0.)], px(300.));
        assert!((f32::from(w[0]) - 75.).abs() < 0.01 && (f32::from(w[1]) - 225.).abs() < 0.01);
    }

    #[test]
    fn respects_minimums() {
        let w = css_shrink(&[px(100.), px(300.)], &[px(90.), px(0.)], px(300.));
        assert!((f32::from(w[0]) - 90.).abs() < 0.01 && (f32::from(w[1]) - 210.).abs() < 0.01);
    }
}

/// OutlineEmoji (app/components/outline-emoji.tsx): common reaction emoji drawn as coloured Lucide
/// outlines (Tailwind's 400 shades), anything else as the emoji itself.
pub fn outline_emoji(emoji: &str, size: f32) -> AnyElement {
    let clean = emoji.trim().to_lowercase();
    let clean = clean.trim_matches(':');
    let (name, color): (&str, u32) = match clean {
        "👍" | "+1" | "thumbsup" | "like" => ("thumbs-up", 0x34d399),
        "👎" | "-1" | "thumbsdown" | "dislike" => ("thumbs-down", 0xfb7185),
        "❤️" | "💖" | "💕" | "heart" | "love" => ("heart", 0xfb7185),
        "😂" | "🤣" | "joy" | "laugh" | "lol" => ("smile", 0xfbbf24),
        "🔥" | "fire" | "lit" => ("flame", 0xfb923c),
        "🎉" | "tada" | "party" | "celebrate" => ("party-popper", 0xc084fc),
        "😮" | "😲" | "open_mouth" | "wow" => ("sparkles", 0x38bdf8),
        "⭐" | "🌟" | "star" => ("star", 0xfacc15),
        "👀" | "eyes" | "look" => ("eye", 0x22d3ee),
        "🚀" | "rocket" => ("rocket", 0x818cf8),
        "💡" | "bulb" | "idea" => ("lightbulb", 0xfcd34d),
        "⚡" | "zap" | "lightning" => ("zap", 0xfacc15),
        "☕" | "coffee" => ("coffee", 0xf59e0b),
        "🎮" | "gamepad" | "game" => ("gamepad-2", 0xa78bfa),
        "💬" | "speech_balloon" | "chat" => ("message-square", 0x60a5fa),
        "🍕" | "pizza" => ("pizza", 0xfbbf24),
        "🌮" | "taco" => ("utensils", 0xfbbf24),
        "😢" | "sob" | "cry" | "sad" => ("frown", 0x60a5fa),
        "✅" | "check" | "white_check_mark" => ("check", 0x34d399),
        "❌" | "x" | "cross" => ("x", 0xfb7185),
        _ => return div().text_size(px(size)).line_height(px(size + 2.)).child(emoji.to_string()).into_any_element(),
    };
    icon(name, size, gpui::rgb(color)).into_any_element()
}

/// `[data-streamer-hide]` while Streamer Mode is on: the web blurs it 7px and lets nothing reach it.
/// gpui cannot blur, so a soft smudge of the same size covers it and takes the mouse.
pub fn streamer_hide(element: impl IntoElement, on: bool) -> AnyElement {
    if !on {
        return element.into_any_element();
    }
    let smudge: Hsla = crate::theme::Theme::ink().into();
    div()
        .relative()
        .child(div().opacity(0.).child(element))
        .child(
            div()
                .id("streamer-hide")
                .absolute()
                .top(px(3.))
                .bottom(px(3.))
                .left(px(4.))
                .right(px(4.))
                .rounded(px(8.))
                .bg(smudge.opacity(0.16))
                .shadow(vec![gpui::BoxShadow { color: smudge.opacity(0.16), offset: gpui::point(px(0.), px(0.)), blur_radius: px(7.), spread_radius: px(2.) }])
                .occlude(),
        )
        .into_any_element()
}

/// A CSS background (gradients, via `cssbg`) painted at whatever size its parent ends up, as an
/// absolute layer: for backgrounds gpui cannot draw itself (radial gradients).
pub fn css_background(css: &'static str, radius: f32) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            if let Some(picture) = crate::cssbg::picture(css, w.round(), h.round(), radius, window.scale_factor()) {
                let _ = window.paint_image(bounds, gpui::Corners::all(px(radius)), picture, 0, false);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A CSS string made at run time, kept for the life of the app (each distinct one once), for
/// `css_background`, which wants `'static`.
pub fn css_static(css: String) -> &'static str {
    static SEEN: std::sync::Mutex<Option<std::collections::HashSet<&'static str>>> = std::sync::Mutex::new(None);
    let mut seen = SEEN.lock().unwrap();
    let set = seen.get_or_insert_with(Default::default);
    if let Some(hit) = set.get(css.as_str()) {
        return hit;
    }
    let leaked: &'static str = Box::leak(css.into_boxed_str());
    set.insert(leaked);
    leaked
}

/// A disabled button at the web's `opacity: .5`. CSS fades the button as one layer; GPUI fades each
/// paint, so the label would be drawn half-faded over the half-faded fill and come out too light.
/// Both colours are pre-mixed with what lies under the button instead.
pub fn faded<E: Styled>(el: E, fill: impl Into<Hsla>, label: impl Into<Hsla>, under: impl Into<Hsla>) -> E {
    let under = under.into();
    el.bg(crate::theme::mix(fill, 0.5, under)).text_color(crate::theme::mix(label, 0.5, under))
}

/// Text set with CSS `letter-spacing` (gpui has none): wrapped at word breaks within `max_width` as
/// the spaced text would be.
pub fn tracked(window: &Window, text: &str, size: f32, weight: gpui::FontWeight, spacing: f32, line_height: f32, max_width: f32) -> gpui::Div {
    let width = |s: &str| f32::from(text_width(window, s, weight, size)) + spacing * s.chars().count() as f32;
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if width(&format!("{line} {word}")) <= max_width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    // Each line drawn as one run: laying letters out one by one rounds every glyph box up and spreads
    // them far wider than the 0.06em; the spacing only decides where lines break.
    let mut column = div().flex().flex_col();
    for line in lines {
        column = column.child(div().h(gpui::px(line_height)).whitespace_nowrap().child(line));
    }
    column.text_size(gpui::px(size)).line_height(gpui::px(line_height)).font_weight(weight)
}
