//! 2nd Screen (components/second-screen/second-screen-launcher.tsx): the header's monitor button opens
//! a dialog to put the call's screen share, the chat, the battlemap or the D&D companion on another
//! device or window: open the screen page, send a layout to it, follow the channel you are in, and a
//! pairing link with its QR code for a phone or TV.

use std::sync::Arc;

use gpui::{AnyElement, Context, FontWeight, Hsla, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::{MONO_FONT, Theme};
use crate::ui;

#[derive(Default)]
pub(super) struct SecondScreen {
    /// The saved SecondScreenState (layout, primary, secondary, followActive, channelId, voiceChannelId).
    state: Value,
    pair_url: String,
    qr: Option<Arc<gpui::RenderImage>>,
    busy: bool,
    copied: bool,
    note: String,
}

impl Shell {
    /// openModal(): the dialog, its saved state, and a pairing link when there is none yet.
    pub(super) fn open_second_screen(&mut self, cx: &mut Context<Self>) {
        let first = self.second_screen.is_none();
        let s = self.second_screen.get_or_insert_with(SecondScreen::default);
        s.note.clear();
        let need_link = s.pair_url.is_empty();
        if first {
            let client = self.client.clone();
            cx.spawn(async move |this, cx| {
                let reply = cx.background_executor().spawn(async move { client.get_value("/api/second-screen") }).await;
                this.update(cx, |this, cx| {
                    if let (Ok(reply), Some(s)) = (reply, this.second_screen.as_mut()) {
                        s.state = reply["state"].clone();
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        if need_link {
            self.second_screen_pair("pair", cx);
        }
        self.second_screen_open = true;
        cx.notify();
    }

    fn second_screen_pair(&mut self, action: &'static str, cx: &mut Context<Self>) {
        let Some(s) = self.second_screen.as_mut() else { return };
        s.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/second-screen", json!({ "action": action })) }).await;
            this.update(cx, |this, cx| {
                let Some(s) = this.second_screen.as_mut() else { return };
                s.busy = false;
                match reply {
                    Ok(reply) if action == "revoke-pair" => {
                        let _ = reply;
                        s.pair_url.clear();
                        s.qr = None;
                        s.note = t("s2.launcher.pairRevoked");
                    }
                    Ok(reply) => {
                        s.pair_url = reply["url"].as_str().unwrap_or("").to_string();
                        s.qr = None;
                    }
                    Err(e) => crate::trace(format!("second screen {action}: {e:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// pushPatch(): saved on the server (the screen page follows it), noted when it says so.
    fn second_screen_patch(&mut self, patch: Value, note: Option<String>, cx: &mut Context<Self>) {
        let Some(s) = self.second_screen.as_mut() else { return };
        if let (Some(state), Some(patch)) = (s.state.as_object_mut(), patch.as_object()) {
            for (k, v) in patch {
                state.insert(k.clone(), v.clone());
            }
        } else if s.state.is_null() {
            s.state = patch.clone();
        }
        cx.notify();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/second-screen", json!({ "action": "update", "patch": patch })) }).await;
            this.update(cx, |this, cx| {
                let Some(s) = this.second_screen.as_mut() else { return };
                if let Ok(reply) = reply {
                    if !reply["state"].is_null() {
                        s.state = reply["state"].clone();
                    }
                    if let Some(note) = note {
                        s.note = note;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The channel and the call to put on the other screen.
    fn second_screen_targets(&self) -> (Option<String>, Option<String>) {
        let voice = self.stage.as_ref().map(|s| s.channel_id.clone()).or_else(|| self.call.as_ref().map(|c| c.channel_id.clone()));
        (self.channel_id.clone(), voice)
    }

    fn second_screen_cast(&mut self, layout: &str, primary: &str, secondary: &str, label: String, cx: &mut Context<Self>) {
        let (channel, voice) = self.second_screen_targets();
        let mut patch = json!({ "layout": layout, "primary": primary, "secondary": secondary });
        if let Some(c) = channel {
            patch["channelId"] = json!(c);
        }
        if let Some(v) = voice {
            patch["voiceChannelId"] = json!(v);
        }
        self.second_screen_patch(patch, Some(tv("s2.launcher.sentNote", &[("label", &label)])), cx);
    }

    /// The auto-follow (followActive): while it is on, the screen follows the channel and call here.
    pub(super) fn second_screen_follow(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.second_screen.as_ref() else { return };
        if !s.state["followActive"].as_bool().unwrap_or(false) {
            return;
        }
        let (channel, voice) = self.second_screen_targets();
        let mut patch = json!({});
        if let Some(c) = channel.filter(|c| s.state["channelId"].as_str() != Some(c)) {
            patch["channelId"] = json!(c);
        }
        if let Some(v) = voice.filter(|v| s.state["voiceChannelId"].as_str() != Some(v)) {
            patch["voiceChannelId"] = json!(v);
        }
        if patch.as_object().is_some_and(|p| !p.is_empty()) {
            self.second_screen_patch(patch, None, cx);
        }
    }

    pub(super) fn render_second_screen(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.second_screen_open {
            return None;
        }
        let scale = window.scale_factor();
        let s = self.second_screen.as_mut()?;
        if s.qr.is_none() && !s.pair_url.is_empty() {
            s.qr = super::invite::qr_picture_ecc(&s.pair_url, 120., scale, qrcodegen::QrCodeEcc::Medium);
        }
        let s = self.second_screen.as_ref()?;
        let ink: Hsla = Theme::ink().into();
        let lavender: Hsla = Theme::lavender().into();
        let vh = f32::from(window.viewport_size().height);
        let vw = f32::from(window.viewport_size().width);
        let state = &s.state;
        let layout = state["layout"].as_str().unwrap_or("single");
        let primary = state["primary"].as_str().unwrap_or("");
        let secondary = state["secondary"].as_str().unwrap_or("");
        let follow = state["followActive"].as_bool().unwrap_or(false);
        let channel_name = self.channel().map(|c| c.name.clone()).or_else(|| self.channel_id.as_ref().and_then(|c| self.dm(c)).map(|d| d.user.name().to_string())).unwrap_or_default();
        let voice_name = self.second_screen_targets().1.and_then(|v| self.channel_by_id(&v).map(|c| c.name.clone()));
        let has_battlemap = self.battlemap.view.is_some();
        let has_share = self.rooms.values().flatten().any(|p| p.screen_stream_id.is_some());

        let pill = |id: &'static str, glyph: &'static str, size: f32, label: String, active: bool, enabled: bool| {
            div()
                .id(id)
                .flex_none()
                .flex()
                .items_center()
                .gap(px(5.))
                .h(px(30.))
                .px(px(10.))
                .rounded_full()
                .border_1()
                .border_color(if active { lavender } else { rgba(0xffffff1a).into() })
                .bg(if active { lavender } else { rgba(0xffffff0a).into() })
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { gpui::white() } else { Hsla::from(rgba(0xf3f4f6cc)) })
                .whitespace_nowrap()
                .when(!enabled, |d| d.opacity(0.5))
                .when(enabled, |d| d.cursor_pointer())
                .when(enabled && !active, |d| d.hover(|st| st.bg(rgba(0xffffff1c)).text_color(gpui::white())))
                .child(ui::icon(glyph, size, if active { gpui::white() } else { Hsla::from(rgba(0xf3f4f6cc)) }))
                .child(label)
        };
        let inner_w = vw.min(600.).min(vw - 24.) - 2. - 40.;
        let cols = ((inner_w + 8.) / 158.).floor().max(1.);
        let cell = (inner_w - 8. * (cols - 1.)) / cols;
        let preset = |id: &'static str, glyph: &'static str, label: String, active: bool| {
            div()
                .id(id)
                .w(px(cell))
                .min_h(px(44.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(10.))
                .border_1()
                .border_color(if active { lavender } else { Theme::line().into() })
                .bg(if active { rgba(0x8b5cf638) } else { rgba(0xffffff0a) })
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .cursor_pointer()
                .when(!active, |d| d.hover(move |st| st.border_color(lavender).bg(rgba(0x8b5cf61f))))
                .child(ui::icon(glyph, 15., ink))
                .child(div().min_w_0().child(label))
        };
        let presets: [(&'static str, &'static str, String, bool, &'static str, &'static str, &'static str, String); 6] = [
            ("s2-p-share", "monitor", format!("{}{}", t("s2.launcher.screenshare"), if has_share { t("s2.launcher.liveSuffix") } else { String::new() }), layout == "single" && primary == "screenshare", "single", "screenshare", "chat", t("s2.launcher.screenshare")),
            ("s2-p-chat", "hash", format!("#{}", if channel_name.is_empty() { t("s2.launcher.chatFallback") } else { channel_name.clone() }), layout == "single" && primary == "chat", "single", "chat", "screenshare", t("s2.launcher.channelChat")),
            ("s2-p-sharechat", "columns-2", t("s2.launcher.streamPlusChat"), layout == "split-h" && primary == "screenshare" && secondary == "chat", "split-h", "screenshare", "chat", t("s2.launcher.screenshareChat")),
            ("s2-p-map", "map", format!("{}{}", t("s2.launcher.dndBattlemap"), if has_battlemap { t("s2.launcher.activeSuffix") } else { String::new() }), layout == "single" && primary == "battlemap", "single", "battlemap", "chat", t("s2.launcher.battlemap")),
            ("s2-p-mapchat", "columns-2", t("s2.launcher.mapPlusChat"), layout == "split-h" && primary == "battlemap" && secondary == "chat", "split-h", "battlemap", "chat", t("s2.launcher.battlemapPlusChat")),
            ("s2-p-dnd", "sparkles", t("s2.launcher.dndCompanion"), layout == "single" && primary == "dnd-companion", "single", "dnd-companion", "chat", t("s2.launcher.dndCompanion")),
        ];
        let screen_url = self.client.absolute("/screen");
        let pair_url = s.pair_url.clone();
        let busy = s.busy;

        let dialog = div()
            .id("s2-dialog")
            .w(px(vw.min(600.).min(vw - 24.)))
            .max_h(px(vh * 0.86))
            .overflow_y_scroll()
            .rounded(px(16.))
            .border_1()
            .border_color(Theme::line())
            .bg(Theme::panel())
            .text_color(ink)
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.55), offset: gpui::point(px(0.), px(24.)), blur_radius: px(60.), spread_radius: px(0.) }])
            .on_click(|_, _, cx| cx.stop_propagation())
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(div().flex().items_center().gap(px(8.)).child(ui::icon("monitor", 18., lavender)).child(div().text_size(px(17.)).font_weight(FontWeight::BOLD).child(t("s2.brand"))))
                    .child(
                        div()
                            .id("s2-close")
                            .p(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .tooltip(ui::tooltip(t("s2.launcher.closeAria")))
                            .child(ui::icon("x", 18., ink))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.second_screen_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(div().text_size(px(13.)).line_height(px(18.85)).opacity(0.78).child(t("s2.launcher.intro")))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(pill("s2-open", "external-link", 14., t("s2.launcher.openWindow"), true, true).h(px(38.)).px(px(14.)).rounded(px(10.)).text_size(px(13.)).on_click({
                        let url = screen_url.clone();
                        cx.listener(move |this, _, _, cx| {
                            let (channel, voice) = this.second_screen_targets();
                            let mut patch = json!({});
                            if let Some(c) = channel {
                                patch["channelId"] = json!(c);
                            }
                            if let Some(v) = voice {
                                patch["voiceChannelId"] = json!(v);
                            }
                            this.second_screen_patch(patch, None, cx);
                            cx.open_url(&url);
                        })
                    }))
                    .child(pill("s2-copy", "copy", 14., t(if s.copied { "s2.launcher.copiedUrl" } else { "s2.launcher.copyUrl" }), false, true).h(px(38.)).px(px(12.)).rounded(px(10.)).text_size(px(13.)).on_click({
                        let url = screen_url.clone();
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                            this.second_screen_copied(cx);
                        })
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).opacity(0.75).child(crate::i18n::Upper::upper(&t("s2.launcher.sendTo"))))
                    .child(div().flex().flex_wrap().gap(px(8.)).children(presets.into_iter().map(|(id, glyph, label, active, layout, primary, secondary, note)| {
                        preset(id, glyph, label, active).on_click(cx.listener(move |this, _, _, cx| this.second_screen_cast(layout, primary, secondary, note.clone(), cx)))
                    })))
                    .when(!s.note.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(rgb(0x34d399)).child(s.note.clone()))),
            )
            // followActive
            .child(
                div()
                    .id("s2-follow")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(10.))
                    .bg(rgba(0xffffff0a))
                    .border_1()
                    .border_color(rgba(0xffffff14))
                    .text_size(px(13.))
                    .cursor_pointer()
                    .child(div().flex_1().min_w_0().child(tv("s2.launcher.followActive", &[
                        ("channel", &if channel_name.is_empty() { t("s2.launcher.none") } else { channel_name.clone() }),
                        ("voice", &voice_name.clone().unwrap_or_else(|| t("s2.launcher.none"))),
                    ])))
                    .child(super::server_settings::checkbox(follow, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.second_screen_patch(json!({ "followActive": !follow }), None, cx))),
            )
            // Pairing: the QR code and the link it holds.
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.))
                    .p(px(12.))
                    .rounded(px(12.))
                    .bg(rgba(0xffffff08))
                    .border_1()
                    .border_color(rgba(0xffffff14))
                    .child(
                        div()
                            .flex_none()
                            .size(px(136.))
                            .p(px(8.))
                            .rounded(px(10.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|d| match s.qr.clone() {
                                Some(qr) => d.bg(gpui::white()).child(gpui::img(gpui::ImageSource::Render(qr)).size(px(120.))),
                                None => d.bg(rgba(0xffffff14)).child(div().opacity(0.6).child(ui::icon("qr-code", 32., gpui::white()))),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(div().text_size(px(13.)).font_weight(FontWeight::BOLD).child(t("s2.launcher.pairHeading")))
                            .child(div().text_size(px(12.)).line_height(px(16.8)).opacity(0.72).child(t("s2.launcher.pairDesc")))
                            .when(!pair_url.is_empty(), |d| {
                                d.child(
                                    div()
                                        .w_full()
                                        .px(px(8.))
                                        .py(px(6.))
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(rgba(0xffffff1f))
                                        .bg(rgba(0x00000040))
                                        .font_family(MONO_FONT)
                                        .text_size(px(12.))
                                        .truncate()
                                        .child(pair_url.clone()),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.))
                                    .child(pill("s2-pair-copy", "copy", 12., t("s2.launcher.copyPairLink"), false, !pair_url.is_empty()).on_click({
                                        let url = pair_url.clone();
                                        cx.listener(move |this, _, _, cx| {
                                            if !url.is_empty() {
                                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                                                this.second_screen_copied(cx);
                                            }
                                        })
                                    }))
                                    .child(pill("s2-pair-rotate", "refresh-cw", 12., t(if pair_url.is_empty() { "s2.launcher.createLink" } else { "s2.launcher.rotate" }), false, !busy).on_click(cx.listener(move |this, _, _, cx| {
                                        if !busy {
                                            this.second_screen_pair("rotate-pair", cx);
                                        }
                                    })))
                                    .when(!pair_url.is_empty(), |d| {
                                        d.child(pill("s2-pair-revoke", "shield-off", 12., t("s2.launcher.revoke"), false, !busy).on_click(cx.listener(move |this, _, _, cx| {
                                            if !busy {
                                                this.second_screen_pair("revoke-pair", cx);
                                            }
                                        })))
                                    }),
                            ),
                    ),
            );
        Some(
            div()
                .id("s2-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::hsla(0., 0., 0., 0.56))
                .occlude()
                // closedby="any": a click outside closes it.
                .on_click(cx.listener(|this, _, _, cx| {
                    this.second_screen_open = false;
                    cx.notify();
                }))
                .child(dialog)
                .into_any_element(),
        )
    }

    fn second_screen_copied(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.second_screen.as_mut() {
            s.copied = true;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1800)).await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.second_screen.as_mut() {
                    s.copied = false;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

