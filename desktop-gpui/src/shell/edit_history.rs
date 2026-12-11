//! EditHistoryDialog (components/edit-history.tsx): every version of an edited message, oldest
//! first, the current one last. Opened from the "(edited)" tag beside a message's time.

use gpui::{AnyElement, Context, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, rgba};
use serde_json::Value;

use super::Shell;
use crate::i18n::{Upper, t, tv};
use crate::theme::Theme;
use crate::ui;

/// One version: its text and when it was written.
#[derive(Clone)]
pub(super) struct Version {
    content: String,
    at: Option<String>,
}

pub(super) struct EditHistory {
    message_id: String,
    /// None while loading.
    versions: Option<Vec<Version>>,
    current: Option<Version>,
    error: Option<String>,
}

fn version(value: &Value) -> Version {
    Version {
        content: value.get("content").and_then(Value::as_str).unwrap_or_default().to_string(),
        at: value.get("at").and_then(Value::as_str).map(str::to_string),
    }
}

impl Shell {
    /// `setEditHistoryId(id)`: opens the dialog and asks for the message's edits.
    pub(super) fn open_edit_history(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.prompts.edit = Some(EditHistory { message_id: message_id.clone(), versions: None, current: None, error: None });
        let client = self.client.clone();
        let id = message_id.clone();
        cx.spawn(async move |this, cx| {
            let path = format!("/api/messages/{}/edits", urlencode(&id));
            let result = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
            this.update(cx, |this, cx| {
                // Another message (or none) may be open by now.
                if let Some(open) = this.prompts.edit.as_mut().filter(|e| e.message_id == message_id) {
                    match result {
                        Ok(data) => {
                            open.versions = Some(data.get("versions").and_then(Value::as_array).map(|a| a.iter().map(version).collect()).unwrap_or_default());
                            open.current = data.get("current").filter(|c| c.is_object()).map(version);
                        }
                        Err(error) => open.error = Some(if error.to_string().is_empty() { t("chat.editHistory.loadError") } else { error.to_string() }),
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `.edited-tag`: "(edited)" beside the time, a button that opens the history.
    pub(super) fn edited_tag(&self, message_id: &str, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let id = message_id.to_string();
        div()
            .id(SharedString::from(format!("edited-{message_id}")))
            .text_size(px(11.))
            .line_height(px(16.5))
            .text_color(Theme::muted())
            .cursor_pointer()
            .hover(|s| s.text_color(Theme::ink()).underline())
            .child(t("message.edited"))
            .on_click(cx.listener(move |this, _, _, cx| this.open_edit_history(id.clone(), cx)))
    }

    pub(super) fn render_edit_history(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.prompts.edit.as_ref()?;
        let muted: Hsla = Theme::muted().into();
        let ink: Hsla = Theme::ink().into();
        let line: Hsla = Theme::line().into();
        let lavender: Hsla = Theme::lavender().into();

        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px(px(18.))
            .py(px(14.))
            .border_b_1()
            .border_color(line)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::icon("history", 16., ink))
                    .child(div().text_size(px(15.)).line_height(px(22.5)).text_color(ink).child(t("chat.editHistory.title"))),
            )
            .child(
                div()
                    .id("eh-close")
                    .size(px(24.))
                    .p(px(4.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .child(ui::icon("x", 16., muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.prompts.edit = None;
                        cx.notify();
                    })),
            );

        let empty = |text: String| div().px(px(18.)).py(px(16.)).text_size(px(13.)).line_height(px(19.5)).text_color(muted).child(text);
        let when_label = |text: String, color: Hsla| -> AnyElement {
            // `.edit-history-when`: 11px, 700, uppercase, 0.04em.
            div().h(px(24.)).pt(px(1.5)).flex().items_center().child(ui::tracked(window, &text.upper(), 11., FontWeight::BOLD, 0.44, 16.5, 460.).text_color(color)).into_any_element()
        };
        let body = |text: &str| -> AnyElement {
            let shown = if text.is_empty() { t("chat.editHistory.noText") } else { text.to_string() };
            div().mt(px(4.)).text_size(px(14.)).line_height(px(20.3)).text_color(ink).child(shown).into_any_element()
        };

        let content: AnyElement = if let Some(error) = &open.error {
            empty(error.clone()).into_any_element()
        } else if let Some(versions) = &open.versions {
            let mut rows: Vec<AnyElement> = Vec::new();
            if versions.is_empty() {
                rows.push(empty(t("chat.editHistory.noHistory")).px(px(0.)).py(px(10.)).into_any_element());
            }
            let total = versions.len() + usize::from(open.current.is_some());
            let push = |label: String, color: Hsla, text: &str, at: &Option<String>, rows: &mut Vec<AnyElement>| {
                let last = rows.len() + 1 == total.max(1);
                let when = super::prompts::when(at.as_deref());
                rows.push(
                    div()
                        .flex_none()
                        .py(px(10.))
                        .when(!last, |d| d.border_b_1().border_color(line))
                        .flex()
                        .flex_col()
                        .child(when_label(format!("{label} · {when}"), color))
                        .child(body(text))
                        .into_any_element(),
                );
            };
            for (index, v) in versions.iter().enumerate() {
                let label = if index == 0 { t("chat.editHistory.original") } else { tv("chat.editHistory.editNum", &[("index", &index.to_string())]) };
                push(label, muted, &v.content, &v.at, &mut rows);
            }
            if let Some(current) = &open.current {
                push(t("chat.editHistory.now"), lavender, &current.content, &current.at, &mut rows);
            }
            div()
                .id("eh-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .px(px(18.))
                .pt(px(8.))
                .pb(px(18.))
                .children(rows)
                .into_any_element()
        } else {
            empty(t("common.loading")).into_any_element()
        };

        Some(
            super::prompts::backdrop("eh-backdrop", 0x0b0c11b8, cx, |this, cx| {
                this.prompts.edit = None;
                cx.notify();
            })
            .child(
                div()
                    .id("eh-card")
                    .w(px(520.))
                    .max_h(px(640.))
                    .flex()
                    .flex_col()
                    .rounded(px(16.))
                    .bg(Theme::panel())
                    .border_1()
                    .border_color(line)
                    .text_color(ink)
                    .overflow_hidden()
                    .shadow(vec![gpui::BoxShadow { color: rgba(0x00000080).into(), offset: gpui::point(px(0.), px(20.)), blur_radius: px(50.), spread_radius: px(0.) }])
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(header)
                    .child(content),
            )
            .into_any_element(),
        )
    }
}

pub(super) fn urlencode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}
