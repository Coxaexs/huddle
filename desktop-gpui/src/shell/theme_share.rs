//! ThemeShareCard (components/theme-share-card.tsx): a theme shared in a message (payload.themeShare,
//! or a `huddle-theme:v1:` code in the text) shows its name, author, base and colour swatches, with
//! Install & Apply and Share code. Preview (the mock chat modal) is not ported yet.

use base64::Engine;
use gpui::{AnyElement, Context, FontWeight, Hsla, MouseButton, SharedString, div, prelude::*, px, rgb, rgba, white};
use serde_json::{Map, Value, json};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::{Theme, ThemeDef, css_color, mix};
use crate::ui;

/// THEME_CODE_PREFIX in lib/themes.ts.
const CODE_PREFIX: &str = "huddle-theme:v1:";

/// The card's transient state: the theme whose preview is open, and the message whose button shows
/// "Applied" (the web's 3s `applied` flag).
#[derive(Default)]
pub(super) struct ThemeShareState {
    pub(super) preview: Option<Value>,
    pub(super) applied: Option<String>,
}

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
    let bytes = base64::engine::general_purpose::STANDARD.decode(code.as_bytes()).ok()?;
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
    fn apply_shared_theme(&mut self, message_id: String, theme: &Value, window: &mut gpui::Window, cx: &mut Context<Self>) {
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
        self.theme_share.applied = Some(message_id.clone());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
            this.update(cx, |this, cx| {
                if this.theme_share.applied.as_deref() == Some(message_id.as_str()) {
                    this.theme_share.applied = None;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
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

        let applied = self.theme_share.applied.as_deref() == Some(id.as_str());
        let apply_theme = theme.clone();
        let apply_id = id.clone();
        let apply = div()
            .id(SharedString::from(format!("theme-apply-{id}")))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(6.))
            .rounded(px(6.))
            .bg(if applied { Hsla::from(rgb(0x22c55e)) } else { lav })
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(white())
            .cursor_pointer()
            .hover(|s| s.opacity(0.9))
            .child(ui::icon(if applied { "check" } else { "download" }, 14., white()))
            .child(if applied { t("chat.themeCard.applied") } else { t("chat.themeCard.installApply") })
            .on_click(cx.listener(move |this, _, window, cx| this.apply_shared_theme(apply_id.clone(), &apply_theme, window, cx)));
        let preview_theme = theme.clone();
        let preview = div()
            .id(SharedString::from(format!("theme-preview-{id}")))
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
            .child(ui::icon("eye", 14., ink))
            .child(t("chat.themeCard.preview"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.theme_share.preview = Some(preview_theme.clone());
                cx.notify();
            }));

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

        let actions = div().flex().items_center().gap(px(8.)).flex_wrap().child(apply).child(preview).child(copy);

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

    /// ThemeShareCard's preview modal: a mock Hoffle window in the shared theme's colours.
    pub(super) fn render_theme_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = self.theme_share.preview.clone()?;
        let colors = theme["colors"].as_object().cloned().unwrap_or_default();
        let c = |key: &str, fallback: u32| -> Hsla { colors.get(key).and_then(Value::as_str).and_then(css_color).unwrap_or_else(|| Hsla::from(rgb(fallback))) };
        let paper = c("paper", 0x16131f);
        let panel = c("panel", 0x1a1628);
        let chat = c("chatBg", 0x1e1a2e);
        let accent = c("lavender", 0xa78bfa);
        let ink = c("ink", 0xe8e3f5);
        let muted = c("muted", 0x9d95bc);
        let line = colors.get("line").and_then(Value::as_str).and_then(css_color).unwrap_or(Hsla::from(white()).opacity(0.1));
        let corners = theme["corners"].as_f64().unwrap_or(16.) as f32;
        let name = theme["name"].as_str().unwrap_or_default().to_string();
        let base = theme["baseTheme"].as_str().unwrap_or("cozy").to_string();
        let backdrop = theme["backdrop"].as_str().unwrap_or("plain").to_string();
        let corner_value = theme["corners"].as_f64().unwrap_or(16.) as i64;
        let on_accent = Hsla::from(white());

        let close_header = cx.listener(|this, _, _, cx| {
            this.theme_share.preview = None;
            cx.notify();
        });
        let close_footer = cx.listener(|this, _, _, cx| {
            this.theme_share.preview = None;
            cx.notify();
        });
        let apply_theme = theme.clone();
        let apply_now = cx.listener(move |this, _, window, cx| {
            let t = apply_theme.clone();
            this.theme_share.preview = None;
            this.apply_shared_theme(String::new(), &t, window, cx);
        });

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(18.))
            .py(px(14.))
            .border_b_1()
            .border_color(line)
            .bg(panel)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::icon("sparkles", 18., accent))
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).text_color(ink).child(name.clone()))
                    .child(div().px(px(8.)).py(px(2.)).rounded(px(4.)).bg(white().opacity(0.1)).text_size(px(12.)).text_color(muted).child(base.clone())),
            )
            .child(
                div()
                    .id("theme-preview-close")
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(white().opacity(0.1)))
                    .child(ui::icon("x", 16., muted))
                    .on_click(close_header),
            );

        let rail = div()
            .w(px(50.))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(12.))
            .gap(px(10.))
            .bg(mix(gpui::black(), 0.8, paper))
            .border_r_1()
            .border_color(line)
            .child(div().size(px(32.)).rounded(px(10.)).bg(accent))
            .child(div().size(px(32.)).rounded(px(16.)).bg(panel).border_1().border_color(line))
            .child(div().size(px(32.)).rounded(px(16.)).bg(panel).border_1().border_color(line));

        let mut sidebar = div()
            .w(px(160.))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(8.))
            .py(px(10.))
            .bg(panel)
            .border_r_1()
            .border_color(line)
            .child(
                div()
                    .px(px(6.))
                    .pt(px(4.))
                    .pb(px(8.))
                    .mb(px(6.))
                    .border_b_1()
                    .border_color(line)
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ink)
                    .child(t("chat.themeCard.serverPreview")),
            );
        for (i, label) in [t("chat.themeCard.mockGeneral"), t("chat.themeCard.mockAnnouncements"), t("chat.themeCard.mockVoice")].into_iter().enumerate() {
            let row = div().px(px(8.)).py(px(5.)).rounded(px(6.)).text_size(px(11.));
            sidebar = sidebar.child(if i == 0 {
                row.bg(accent.opacity(0.2)).font_weight(FontWeight::SEMIBOLD).text_color(accent).child(label)
            } else {
                row.text_color(muted).child(label)
            });
        }

        let message = |avatar: Hsla, author: String, time: &str, text: String| -> gpui::Div {
            div()
                .flex()
                .gap(px(8.))
                .mb(px(10.))
                .child(div().size(px(28.)).rounded(px(14.)).bg(avatar).flex_none())
                .child(
                    div()
                        .text_size(px(11.))
                        .child(div().flex().items_center().gap(px(6.)).font_weight(FontWeight::BOLD).text_color(ink).child(author).child(div().text_size(px(9.)).font_weight(FontWeight::NORMAL).text_color(muted).child(time.to_string())))
                        .child(div().mt(px(2.)).line_height(px(15.)).text_color(ink).child(text)),
                )
        };
        let chat_pane = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .p(px(14.))
            .bg(chat)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(message(accent, "Ada Lovelace".into(), "12:34 PM", t_arg("chat.themeCard.mockMsg1", &name)))
                    .child(message(Hsla::from(rgb(0xf59e6e)), "Alan Turing".into(), "12:35 PM", t("chat.themeCard.mockMsg2"))),
            )
            .child(
                div()
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(corners))
                    .bg(panel)
                    .border_1()
                    .border_color(line)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.))
                    .text_color(muted)
                    .child(t("chat.themeCard.mockPlaceholder"))
                    .child(div().px(px(8.)).py(px(3.)).rounded(px(4.)).bg(accent).text_size(px(10.)).font_weight(FontWeight::BOLD).text_color(on_accent).child(t("common.send"))),
            );

        let mock = div().flex().h(px(280.)).bg(paper).overflow_hidden().child(rail).child(sidebar).child(chat_pane);

        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(18.))
            .py(px(12.))
            .border_t_1()
            .border_color(line)
            .bg(panel)
            .child(div().text_size(px(11.)).text_color(muted).child(tv("chat.themeCard.footerMeta", &[("corners", &corner_value.to_string()), ("backdrop", &backdrop)])))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("theme-preview-cancel")
                            .px(px(14.))
                            .py(px(7.))
                            .rounded(px(6.))
                            .bg(white().opacity(0.08))
                            .border_1()
                            .border_color(white().opacity(0.12))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink)
                            .cursor_pointer()
                            .child(t("common.close"))
                            .on_click(close_footer),
                    )
                    .child(
                        div()
                            .id("theme-preview-apply")
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .px(px(14.))
                            .py(px(7.))
                            .rounded(px(6.))
                            .bg(accent)
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(on_accent)
                            .cursor_pointer()
                            .child(ui::icon("download", 14., on_accent))
                            .child(t("chat.themeCard.applyThis"))
                            .on_click(apply_now),
                    ),
            );

        let modal = div()
            .w(px(680.))
            .max_w(px(900.))
            .rounded(px(corners))
            .bg(paper)
            .border_1()
            .border_color(line)
            .overflow_hidden()
            .flex()
            .flex_col()
            .shadow(ui::card_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(mock)
            .child(footer);

        Some(
            div()
                .id("theme-preview-backdrop")
                .absolute()
                .inset_0()
                .bg(rgba(0x0b0c11b8))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.theme_share.preview = None;
                    cx.notify();
                }))
                .child(modal)
                .into_any_element(),
        )
    }
}

/// t() with one `{name}` filled in (the web's mockMsg1 takes the theme's name).
fn t_arg(key: &str, name: &str) -> String {
    tv(key, &[("name", name)])
}
