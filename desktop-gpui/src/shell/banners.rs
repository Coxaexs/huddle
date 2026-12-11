//! The two banners the web floats over a call and the page: ConnectionBanner
//! (components/connection-banner.tsx, live updates stopped) and SessionNotesBanner
//! (components/session-notes-banner.tsx, a call is keeping session notes).
//!
//! UpdateBanner and GuestBanner are not here: the web's update check is about a redeployed page
//! (this client ships as an app, updated by installing), and guests join through the web sign-in
//! page, which this app only wraps.

use std::time::{Duration, Instant};

use gpui::{AnimationExt, AnyElement, Context, FontWeight, Hsla, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::Theme;
use crate::ui;

/// How long a dropped connection is tolerated before the banner shows (the web's 2500 ms).
const WAIT_ONLINE: Duration = Duration::from_millis(2500);

#[derive(Default)]
pub(super) struct Net {
    /// Since when the hub has been away (or the network down); None while all is well.
    bad_since: Option<Instant>,
    /// navigator.onLine's stand-in: whether the server's name still resolves.
    offline: bool,
    probing: bool,
    /// Development: HOFFLE_DEV_PROMPT=net:offline|reconnecting shows that banner.
    pub dev: Option<String>,
}

impl Shell {
    /// The state behind the banner, kept up to date from `render`: starts the 2.5 s wait and, while
    /// the hub is away, a probe that tells "reconnecting" from "offline".
    fn net_tick(&mut self, cx: &mut Context<Self>) {
        let bad = !self.connected || self.prompts.net.offline;
        if !bad {
            self.prompts.net.bad_since = None;
            self.prompts.net.offline = false;
            return;
        }
        if self.prompts.net.bad_since.is_none() {
            self.prompts.net.bad_since = Some(Instant::now());
            // Nothing redraws by itself when the wait is over.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WAIT_ONLINE + Duration::from_millis(50)).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        if !self.prompts.net.probing && std::env::var_os("GPUI_SNAPSHOT").is_none() {
            self.prompts.net.probing = true;
            let base = self.client.absolute("");
            cx.spawn(async move |this, cx| {
                loop {
                    let base = base.clone();
                    let reachable = cx.background_executor().spawn(async move { resolves(&base) }).await;
                    let more = this
                        .update(cx, |this, cx| {
                            if this.prompts.net.offline == reachable {
                                this.prompts.net.offline = !reachable;
                                cx.notify();
                            }
                            // Once the hub is back there is nothing to watch.
                            let watching = !this.connected || this.prompts.net.offline;
                            if !watching {
                                this.prompts.net.probing = false;
                            }
                            watching
                        })
                        .unwrap_or(false);
                    if !more {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_secs(3)).await;
                }
            })
            .detach();
        }
    }

    /// `.connection-banner`: top centre, a pulsing amber dot and one line.
    pub(super) fn render_connection_banner(&self) -> Option<AnyElement> {
        let net = &self.prompts.net;
        let (offline, shown) = match net.dev.as_deref() {
            Some("offline") => (true, true),
            Some(_) => (false, true),
            // An offline machine shows it at once, a dropped socket after a moment.
            None => (net.offline, net.bad_since.is_some_and(|since| net.offline || since.elapsed() >= WAIT_ONLINE)),
        };
        if !shown {
            return None;
        }
        let amber = rgb(0xf0b232);
        Some(
            div()
                .absolute()
                .top(px(12.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .max_w(px(1148.))
                        .px(px(14.))
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .rounded(px(8.))
                        .bg(rgb(0x2b2d31))
                        .border_1()
                        .border_color(rgba(0xf0b23280))
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.4), offset: gpui::point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.) }])
                        .text_color(rgb(0xf2f3f5))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(FontWeight::MEDIUM)
                        // `connectionPulse`: down to 30% every 1.2 s.
                        .child(div().flex_none().size(px(8.)).rounded_full().bg(amber).with_animation(
                            "connection-dot",
                            gpui::Animation::new(Duration::from_millis(1200)).repeat(),
                            move |d, t| d.bg(crate::theme::mix(amber, 1. - 0.7 * (1. - (t * 2. - 1.).abs()), rgb(0x2b2d31))),
                        ))
                        .child(t(if offline { "shell.offline" } else { "shell.reconnecting" })),
                )
                .into_any_element(),
        )
    }

    /// Net bookkeeping on every frame, plus the session-notes lookups below.
    pub(super) fn banners_tick(&mut self, cx: &mut Context<Self>) {
        self.net_tick(cx);
    }

    /// The hub's `session-notes` event, and `sessionNotes` in `ready`.
    pub(super) fn set_session_notes(&mut self, channel_id: &str, state: Option<Value>) {
        match state.filter(|s| s.is_object()) {
            Some(state) => {
                self.prompts.notes.insert(channel_id.to_string(), state);
            }
            None => {
                self.prompts.notes.remove(channel_id);
            }
        }
    }

    pub(super) fn set_all_session_notes(&mut self, notes: Option<&Value>) {
        self.prompts.notes = notes.and_then(Value::as_object).map(|o| o.iter().filter(|(_, v)| v.is_object()).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    }

    /// Stop: posts the recap and tells the room the notes ended.
    fn stop_session_notes(&mut self, channel_id: String, post_channel: String, cx: &mut Context<Self>) {
        if self.prompts.notes_stopping {
            return;
        }
        self.prompts.notes_stopping = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/recap", json!({ "channelId": post_channel, "voiceChannelId": channel_id, "action": "stop" })) }).await;
            this.update(cx, |this, cx| {
                this.prompts.notes_stopping = false;
                this.status = Some(match result {
                    Ok(_) => t("chat.notes.stopped"),
                    Err(error) if !error.to_string().is_empty() => error.to_string(),
                    Err(_) => t("chat.notes.stopFailed"),
                }.into());
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `.session-notes-banner`, above the room's tiles while the room is open.
    pub(super) fn render_session_notes(&self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let stage = self.stage.as_ref()?;
        let notes = self.prompts.notes.get(&stage.channel_id)?;
        let started_by = notes.get("startedByName").and_then(Value::as_str).unwrap_or_default().to_string();
        let post = notes.get("postChannelId").and_then(Value::as_str).unwrap_or_default().to_string();
        let room = stage.channel_id.clone();
        let stopping = self.prompts.notes_stopping;
        let ink: Hsla = Theme::ink().into();
        let lavender: Hsla = Theme::lavender().into();
        // The stage's `{recording}` slot: under the header and, when sessions can be recorded, the
        // recording bar (42px), across the room's column (the stage chat takes 300px of the right).
        let top = 49. + if self.features_record { 42. } else { 0. };
        let width = self.chat_panel_width(window) - px(2.) - if stage.chat_open { px(300.) } else { px(0.) };
        let text = format!("{} · {}", t("chat.notes.active"), tv("chat.notes.startedBy", &[("name", &started_by)]));
        let bold = gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let lead = gpui::StyledText::new(text.clone()).with_highlights(vec![(0..t("chat.notes.active").len(), bold)]);
        Some(
            div()
                .absolute()
                .left(px(301.))
                .top(px(top))
                .w(width)
                .child(
                    div()
                        .w_full()
                        .px(px(10.))
                        .py(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(10.))
                        .bg(crate::theme::mix(lavender, 0.14, Theme::panel()))
                        .border_1()
                        .border_color(Theme::line())
                        .text_color(ink)
                        .text_size(px(12.5))
                        .line_height(px(18.75))
                        .child(ui::icon("scroll-text", 15., ink))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().w_full().overflow_hidden().child(lead)),
                        )
                        .child(
                            div()
                                .id("notes-stop")
                                .flex_none()
                                .px(px(10.))
                                .py(px(3.))
                                .rounded_full()
                                .bg(lavender)
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Theme::on_accent())
                                .when(stopping, |d| d.opacity(0.5))
                                .when(!stopping, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.stop_session_notes(room.clone(), post.clone(), cx))))
                                .child(if stopping { t("chat.notes.stopping") } else { t("chat.notes.stopAndRecap") }),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// Whether the host of the server's URL still resolves: the closest thing here to navigator.onLine.
fn resolves(base: &str) -> bool {
    use std::net::ToSocketAddrs;
    let Ok(url) = url::Url::parse(base) else { return true };
    let Some(host) = url.host_str() else { return true };
    (host, url.port_or_known_default().unwrap_or(443)).to_socket_addrs().map(|mut a| a.next().is_some()).unwrap_or(false)
}
