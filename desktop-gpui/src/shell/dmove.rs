//! components/discord-move-dialog.tsx: shown once a server was copied over from Discord. It makes
//! one big invite and hands over the announcement to paste into Discord.

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, FontWeight, Hsla, div, prelude::*, px, rgb, rgba};
use serde_json::json;

use super::Shell;
use crate::i18n::{t, tv};
use crate::ui;

pub(super) struct DMove {
    server_name: String,
    categories: i64,
    channels: i64,
    roles: i64,
    private: Vec<String>,
    skipped: i64,
    link: Option<String>,
    error: String,
    copied: Option<Instant>,
}

impl Shell {
    /// showDiscordMove(): opens the dialog and makes the invite.
    pub(super) fn show_discord_move(&mut self, server_id: String, server_name: String, imported: &serde_json::Value, cx: &mut Context<Self>) {
        let private = imported["privateChannels"].as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(|n| format!("#{n}"))).collect()).unwrap_or_default();
        self.extras.dmove = Some(DMove {
            server_name,
            categories: imported["categories"].as_i64().unwrap_or(0),
            channels: imported["channels"].as_i64().unwrap_or(0),
            roles: imported["roles"].as_i64().unwrap_or(0),
            private,
            skipped: imported["skipped"].as_i64().unwrap_or(0),
            link: None,
            error: String::new(),
            copied: None,
        });
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/invites", json!({ "serverId": server_id, "maxUses": 1000 })) }).await;
            this.update(cx, |this, cx| {
                if let Some(d) = this.extras.dmove.as_mut() {
                    match result {
                        Ok(v) => match v["invite"]["code"].as_str() {
                            Some(code) => d.link = Some(format!("https://hoffle.online/i/{}", code.trim().to_uppercase())),
                            None => d.error = t("discordMove.inviteFailed").to_string(),
                        },
                        Err(e) => d.error = if e.to_string().is_empty() { t("discordMove.inviteFailed").to_string() } else { e.to_string() },
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_dmove(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.extras.dmove.as_ref()?;
        let muted: Hsla = rgb(0xa19bb6).into();
        let message = d.link.as_ref().map(|link| tv("discordMove.message", &[("link", link.as_str())]).to_string());
        let copied = d.copied.is_some_and(|c| c.elapsed() < Duration::from_millis(1800));
        let note = |text: String, lock: bool| {
            div().flex().items_start().gap(px(6.)).text_size(px(12.5)).line_height(px(17.5)).text_color(Theme_muted()).children(lock.then(|| div().mt(px(2.)).flex_none().child(ui::icon("lock", 13., Theme_muted())))).child(div().flex_1().child(text))
        };
        let mut card = div()
            .id("dmove-card")
            .w(px(520.))
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .rounded(px(16.))
            .bg(rgb(0x1e1b2e))
            .border_1()
            .border_color(rgba(0xffffff1a))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.45), offset: gpui::point(px(0.), px(20.)), blur_radius: px(40.), spread_radius: px(0.) }])
            .text_color(rgb(0xe8e3f5))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.))
                            .min_w_0()
                            .child(div().mt(px(2.)).flex_none().child(ui::icon("party-popper", 18., crate::theme::Theme::lavender())))
                            .child(
                                div()
                                    .min_w_0()
                                    .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(rgb(0xffffff)).child(tv("discordMove.title", &[("server", d.server_name.as_str())])))
                                    .child(div().mt(px(2.)).text_size(px(12.)).line_height(px(18.)).text_color(muted).child(tv("discordMove.summary", &[("categories", &d.categories.to_string()), ("channels", &d.channels.to_string()), ("roles", &d.roles.to_string())]))),
                            ),
                    )
                    .child(
                        div()
                            .id("dmove-x")
                            .p(px(4.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgba(0xffffff14)))
                            .child(ui::icon("x", 16., rgb(0x8b83a7)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.extras.dmove = None;
                                cx.notify();
                            })),
                    ),
            );
        if !d.private.is_empty() {
            card = card.child(note(tv("discordMove.private", &[("channels", &d.private.join(", "))]).to_string(), true));
        }
        if d.skipped > 0 {
            card = card.child(note(tv("discordMove.skipped", &[("count", &d.skipped.to_string())]).to_string(), false));
        }
        card = card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).text_color(crate::theme::Theme::ink()).child(t("discordMove.tellThem")))
                .child(div().text_size(px(12.)).text_color(Theme_muted()).child(t("discordMove.tellThemHint"))),
        );
        card = if let Some(message) = message.clone() {
            card.child(div().w_full().px(px(12.)).py(px(8.)).rounded(px(10.)).bg(rgba(0x00000040)).border_1().border_color(rgba(0xffffff14)).text_size(px(13.)).line_height(px(19.)).text_color(rgb(0xffffff)).child(message))
        } else if !d.error.is_empty() {
            card.child(div().px(px(12.)).py(px(10.)).rounded(px(10.)).bg(rgba(0xef6b581a)).text_color(rgb(0xef6b58)).text_size(px(13.)).line_height(px(18.2)).child(d.error.clone()))
        } else {
            card.child(div().py(px(16.)).flex().justify_center().child(ui::icon("loader-2", 16., Theme_muted())))
        };
        let ready = message.is_some();
        let copy = div()
            .id("dmove-copy")
            .h(px(33.5))
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .bg(crate::theme::Theme::lavender())
            .when(!ready, |d| d.opacity(0.5))
            .text_color(rgb(0x15121f))
            .text_size(px(13.))
            .line_height(px(19.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(ui::icon(if copied { "check" } else { "copy" }, 14., rgb(0x15121f)))
            .child(if copied { t("common.copied") } else { t("discordMove.copy") })
            .when(ready, |d| {
                d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(link) = this.extras.dmove.as_ref().and_then(|d| d.link.clone()) {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(tv("discordMove.message", &[("link", link.as_str())]).to_string()));
                        if let Some(d) = this.extras.dmove.as_mut() {
                            d.copied = Some(Instant::now());
                        }
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(Duration::from_millis(1850)).await;
                            this.update(cx, |_, cx| cx.notify()).ok();
                        })
                        .detach();
                    }
                }))
            });
        let done = div()
            .id("dmove-done")
            .h(px(35.5))
            .px(px(14.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .border_1()
            .border_color(rgba(0xffffff1a))
            .text_size(px(13.))
            .line_height(px(19.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(0xb8b0cf))
            .cursor_pointer()
            .hover(|s| s.bg(rgba(0xffffff0f)))
            .child(t("discordMove.done"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.extras.dmove = None;
                cx.notify();
            }));
        card = card.child(div().flex().justify_end().items_center().gap(px(10.)).child(done).child(copy));
        Some(
            super::prompts::backdrop("dmove-backdrop", 0x000000bf, cx, |this, cx| {
                this.extras.dmove = None;
                cx.notify();
            })
            .child(card)
            .into_any_element(),
        )
    }
}

#[allow(non_snake_case)]
fn Theme_muted() -> Hsla {
    crate::theme::Theme::muted().into()
}
