//! ThemeShareCard (components/theme-share-card.tsx): a theme shared in a message (payload.themeShare,
//! or a `huddle-theme:v1:` code in the text) shows its name, author, base and colour swatches, with
//! Install & Apply and Share code. Preview (the mock chat modal) is not ported yet.

use base64::Engine;
use gpui::{AnyElement, Context, FontWeight, Hsla, SharedString, div, prelude::*, px, white};
use serde_json::{Map, Value, json};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::{Theme, ThemeDef, css_color, mix};
use crate::ui;

/// THEME_CODE_PREFIX in lib/themes.ts.
const CODE_PREFIX: &str = "huddle-theme:v1:";

/// The colour keys a shared theme may carry (importThemeCode's allowedKeys).
const COLOR_KEYS: [&str; 11] = ["ink", "muted", "line", "paper", "panel", "chatBg", "lavender", "lavenderSoft", "lavenderMuted", "coral", "mint"];

/// The swatch row, in the web's order, with the title key for each swatch.
const SWATCHES: [(&str, &str); 8] = [
    ("paper", "chat.themeCard.bg"),
    ("panel", "chat.themeCard.panels"),
    ("chatBg", "chat.themeCard.chat"),
    ("lavender", "chat.themeCard.primaryAccent"),
    ("lavenderSoft", "chat.themeCard.secondaryAccent"),
    ("coral", "chat.themeCard.alert"),
    ("mint", "chat.themeCard.positive"),
    ("ink", "chat.themeCard.text"),
];

/// SAFE_THEME_COLOR: hex, or rgb()/hsl() with plain numbers, so nothing loads from elsewhere.
fn safe_color(value: &str) -> bool {
    let v = value.trim();
    if let Some(hex) = v.strip_prefix('#') {
        return (3..=8).contains(&hex.len()) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    let lower = v.to_ascii_lowercase();
    for prefix in ["rgba(", "rgb(", "hsla(", "hsl("] {
        if let Some(inner) = lower.strip_prefix(prefix).and_then(|s| s.strip_suffix(')')) {
            return !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit() || ".,%/".contains(c) || c.is_whitespace());
        }
    }
    false
}

/// importThemeCode's checks on a theme object (from a payload or a decoded code), so the card and
/// Apply only ever see plain values.
fn normalize(data: &Value) -> Option<Value> {
    let obj = data.as_object()?;
    let name: String = obj.get("name").and_then(Value::as_str).filter(|n| !n.is_empty())?.chars().take(60).collect();
    let base = match obj.get("baseTheme").and_then(Value::as_str) {
        Some(b @ ("cozy" | "legacy" | "light")) => b,
        _ => "cozy",
    };
    let mut colors = Map::new();
    if let Some(src) = obj.get("colors").and_then(Value::as_object) {
        for key in COLOR_KEYS {
            if let Some(v) = src.get(key).and_then(Value::as_str).filter(|v| safe_color(v)) {
                colors.insert(key.into(), json!(v.trim()));
            }
        }
    }
    let corners = obj.get("corners").and_then(Value::as_f64).map(|c| c.clamp(4., 28.)).unwrap_or(16.);
    let backdrop = match obj.get("backdrop").and_then(Value::as_str) {
        Some(b @ ("plain" | "aurora" | "dots" | "grid" | "stars")) => b,
        _ => "plain",
    };
    let description: String = obj.get("description").and_then(Value::as_str).unwrap_or("").chars().take(240).collect();
    let custom_css: String = obj.get("customCss").and_then(Value::as_str).unwrap_or("").chars().take(30000).collect();
    let id = obj.get("id").and_then(Value::as_str).filter(|i| !i.is_empty()).map(String::from).unwrap_or_else(|| format!("theme_{name}"));
    let author = obj.get("author").and_then(Value::as_object).map(|a| {
        json!({
            "displayName": a.get("displayName").and_then(Value::as_str).unwrap_or("User"),
            "username": a.get("username").and_then(Value::as_str).unwrap_or("user"),
        })
    });
    Some(json!({
        "id": id,
        "name": name,
        "description": description,
        "baseTheme": base,
        "colors": colors,
        "corners": corners,
        "backdrop": backdrop,
        "customCss": custom_css,
        "author": author,
    }))
}

/// The shared theme in a message: payload.themeShare first, then a code in the text.
fn shared_theme(message: &crate::model::Message) -> Option<Value> {
    if let Some(share) = message.payload.as_ref().and_then(|p| p.get("themeShare")).filter(|s| s.is_object()) {
        return normalize(share);
    }
    let start = message.text.find(CODE_PREFIX)? + CODE_PREFIX.len();
    let code: String = message.text[start..].chars().take_while(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(*c)).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(code.trim_end_matches('=').as_bytes()).ok()?;
    normalize(&serde_json::from_slice::<Value>(&bytes).ok()?)
}

/// exportThemeCode(): the theme's fields as `huddle-theme:v1:` + base64 of its JSON.
fn export_code(theme: &Value) -> String {
    let body = json!({
        "id": theme["id"],
        "name": theme["name"],
        "description": theme["description"],
        "baseTheme": theme["baseTheme"],
        "colors": theme["colors"],
        "corners": theme["corners"],
        "backdrop": theme["backdrop"],
        "customCss": theme["customCss"],
        "author": theme["author"],
    });
    format!("{CODE_PREFIX}{}", base64::engine::general_purpose::STANDARD.encode(body.to_string().as_bytes()))
}

impl Shell {
    /// Installs the shared theme on this computer and applies it (saveCustomTheme + applyThemeToDocument).
    fn apply_shared_theme(&mut self, theme: &Value, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let colors = theme["colors"]
            .as_object()
            .map(|m| m.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect())
            .unwrap_or_default();
        let def = ThemeDef {
            id: theme["id"].as_str().unwrap_or_default().to_string(),
            name: theme["name"].as_str().unwrap_or_default().to_string(),
            description: theme["description"].as_str().unwrap_or_default().to_string(),
            colors,
            corners: theme["corners"].as_f64().map(|c| c as f32),
            base_theme: theme["baseTheme"].as_str().unwrap_or("cozy").to_string(),
        };
        crate::theme::save_custom_theme(&def);
        self.apply_theme(def.id.clone(), window, cx);
        self.set_notice(t("chat.themeCard.applied"), cx);
    }

    /// The theme card under a message, or nothing when the message shares no theme.
    pub(super) fn render_theme_share(&self, message: &crate::model::Message, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = shared_theme(message)?;
        let lav: Hsla = Theme::lavender().into();
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let card_bg = mix(gpui::black(), 0.85, Theme::panel());
        let line: Hsla = Theme::line().into();
        let corners = theme["corners"].as_f64().unwrap_or(16.) as f32;
        let colors = theme["colors"].as_object().cloned().unwrap_or_default();
        let author = &theme["author"];
        let author_name = author["displayName"].as_str().map(String::from).unwrap_or_else(|| t("chat.themeCard.defaultAuthor"));
        let handle = author["username"].as_str().map(|u| format!("@{u}"));
        let base_label = match theme["baseTheme"].as_str() {
            Some("light") => t("chat.themeCard.light"),
            Some("legacy") => t("chat.themeCard.legacy"),
            _ => t("chat.themeCard.cozy"),
        };
        let has_css = theme["customCss"].as_str().is_some_and(|c| !c.is_empty());
        let description = theme["description"].as_str().unwrap_or_default().to_string();
        let id = message.id.clone();
        let card_w = width.min(480.);

        let icon_box = div()
            .size(px(34.))
            .rounded(px(8.))
            .bg(lav.opacity(0.15))
            .border_1()
            .border_color(lav.opacity(0.3))
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .child(ui::icon("palette", 18., lav));

        let mut author_line = div().flex().items_center().gap(px(4.)).text_size(px(11.)).text_color(muted).mt(px(2.)).child(tv("chat.themeCard.by", &[("name", &author_name)]));
        if let Some(handle) = handle {
            author_line = author_line.child(div().opacity(0.8).child(handle));
        }

        let mut badges = div().flex().items_center().gap(px(6.)).flex_none().child(
            div()
                .px(px(8.))
                .py(px(2.))
                .rounded(px(999.))
                .bg(white().opacity(0.08))
                .border_1()
                .border_color(white().opacity(0.1))
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .child(base_label),
        );
        if has_css {
            badges = badges.child(
                div()
                    .id(SharedString::from(format!("theme-css-{id}")))
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .bg(lav.opacity(0.2))
                    .border_1()
                    .border_color(lav.opacity(0.35))
                    .text_size(px(10.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(Theme::lavender_light())
                    .tooltip(ui::tooltip(t("chat.themeCard.cssTitle")))
                    .child("CSS ⚡"),
            );
        }

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .mb(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(icon_box)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).text_color(ink).line_height(px(17.)).child(theme["name"].as_str().unwrap_or_default().to_string()))
                            .child(author_line),
                    ),
            )
            .child(badges);

        let mut palette = div()
            .id(SharedString::from(format!("theme-palette-{id}")))
            .flex()
            .items_center()
            .gap(px(6.))
            .mb(px(12.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(8.))
            .bg(gpui::black().opacity(0.2))
            .border_1()
            .border_color(white().opacity(0.05))
            .tooltip(ui::tooltip(t("chat.themeCard.paletteTitle")));
        for (key, title) in SWATCHES {
            let Some(value) = colors.get(key).and_then(Value::as_str) else { continue };
            let Some(color) = css_color(value) else { continue };
            palette = palette.child(
                div()
                    .id(SharedString::from(format!("theme-swatch-{id}-{key}")))
                    .size(px(22.))
                    .rounded(px(6.))
                    .bg(color)
                    .border_1()
                    .border_color(white().opacity(0.18))
                    .tooltip(ui::tooltip(tv(title, &[("color", value)]))),
            );
        }

        let apply_theme = theme.clone();
        let apply = div()
            .id(SharedString::from(format!("theme-apply-{id}")))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(6.))
            .rounded(px(6.))
            .bg(lav)
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(white())
            .cursor_pointer()
            .hover(|s| s.opacity(0.9))
            .child(ui::icon("download", 14., white()))
            .child(t("chat.themeCard.installApply"))
            .on_click(cx.listener(move |this, _, window, cx| this.apply_shared_theme(&apply_theme, window, cx)));

        let share_theme = theme.clone();
        let copy = div()
            .id(SharedString::from(format!("theme-copy-{id}")))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(6.))
            .rounded(px(6.))
            .bg(white().opacity(0.08))
            .border_1()
            .border_color(white().opacity(0.12))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .cursor_pointer()
            .hover(|s| s.bg(white().opacity(0.14)))
            .tooltip(ui::tooltip(t("chat.themeCard.copyTitle")))
            .child(ui::icon("copy", 14., ink))
            .child(t("chat.themeCard.shareCode"))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(export_code(&share_theme)));
                this.set_notice(t("chat.themeCard.copiedCode"), cx);
            }));

        let actions = div().flex().items_center().gap(px(8.)).flex_wrap().child(apply).child(copy);

        let mut card = div()
            .mt(px(6.))
            .mb(px(6.))
            .p(px(14.))
            .px(px(16.))
            .w(px(card_w))
            .rounded(px(corners))
            .bg(card_bg)
            .border_1()
            .border_color(line)
            .shadow(ui::card_shadow())
            .hover(move |s| s.border_color(lav.opacity(0.45)))
            .child(header);
        if !description.is_empty() {
            card = card.child(div().text_size(px(12.)).line_height(px(17.)).text_color(muted).mb(px(10.)).child(description));
        }
        Some(card.child(palette).child(actions).into_any_element())
    }
}
