//! UpdateBanner (components/update-banner.tsx), for the native app. The web asks GET /api/version
//! which build the server runs and offers a reload when it differs from the build the page
//! started with (lib/app-update.ts serverHasNewBuild). This client has the same question: the first
//! answer is its baseline, a later different one shows "Hoffle güncellendi." and "Yenile".
//!
//! What "Yenile" can do here: the client is a compiled app, so a server deploy cannot change its code.
//! The button re-reads the servers and the baseline moves on. A real restart of the app is the
//! install step (tools/install-app.sh), which the owner runs.
//! The desktop-update branch of the web's banner has no equivalent: this app has no updater of its own.
//!
//! Like the web, it shows only while connected (the connection banner takes that spot otherwise)
//! and asks again every ten minutes and when the hub reconnects (the web's CHECK_EVERY_MS).

use std::time::Duration;

use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb, rgba};
use serde_json::Value;

use crate::i18n::t;
use crate::shell::Shell;

/// How often an open window asks whether the server was redeployed (the web's 10 minutes).
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub(crate) struct Update {
    /// The build the first answer named; a different one later means a deploy.
    baseline: Option<String>,
    /// The latest answer, which "Yenile" adopts as the new baseline.
    latest: Option<String>,
    /// A deploy was seen: offer the reload.
    pub(super) found: bool,
    dismissed: bool,
    started: bool,
    /// Whether the hub was connected at the last frame (a reconnect asks at once).
    was_connected: bool,
}

impl Shell {
    /// Once per frame: starts the ten-minute watch, and asks again when the hub comes back.
    pub(super) fn update_tick(&mut self, cx: &mut Context<Self>) {
        let rising = self.connected && !self.prompts.update.was_connected;
        self.prompts.update.was_connected = self.connected;
        if !self.prompts.update.started {
            self.prompts.update.started = true;
            let client = self.client.clone();
            cx.spawn(async move |this, cx| {
                loop {
                    let probe = client.clone();
                    let build = cx.background_executor().spawn(async move { client_build(&probe) }).await;
                    let (alive, found) = this
                        .update(cx, |this, cx| {
                            this.update_seen(build, cx);
                            (true, this.prompts.update.found)
                        })
                        .unwrap_or((false, false));
                    if !alive || found {
                        break;
                    }
                    cx.background_executor().timer(CHECK_EVERY).await;
                }
            })
            .detach();
        } else if rising && !self.prompts.update.found {
            let client = self.client.clone();
            cx.spawn(async move |this, cx| {
                let build = cx.background_executor().spawn(async move { client_build(&client) }).await;
                this.update(cx, |this, cx| this.update_seen(build, cx)).ok();
            })
            .detach();
        }
    }

    /// The answer to one question: the first build is the baseline, a different one is a deploy.
    fn update_seen(&mut self, build: Option<String>, cx: &mut Context<Self>) {
        let Some(build) = build else { return };
        let state = &mut self.prompts.update;
        state.latest = Some(build.clone());
        match &state.baseline {
            None => state.baseline = Some(build),
            Some(first) if *first != build && !state.found => {
                state.found = true;
                cx.notify();
            }
            _ => {}
        }
    }

    /// `.update-banner`: top centre, green, with Yenile and Sonra.
    pub(super) fn render_update_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.prompts.update;
        if !state.found || state.dismissed || !self.connected {
            return None;
        }
        let green = rgb(0x23a55a);
        let go = div()
            .id("update-go")
            .flex_none()
            .px(px(12.))
            .py(px(5.))
            .rounded(px(6.))
            .bg(green)
            .text_color(rgb(0xffffff))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                // Re-read the servers, and take this build as the one the window runs.
                this.load_servers(cx);
                let state = &mut this.prompts.update;
                state.found = false;
                state.baseline = state.latest.clone();
                cx.notify();
            }))
            .child(t("shell.update.reload"));
        let later = div()
            .id("update-later")
            .flex_none()
            .px(px(12.))
            .py(px(5.))
            .rounded(px(6.))
            .text_color(rgb(0xb5bac1))
            .cursor_pointer()
            .hover(|d| d.text_color(rgb(0xf2f3f5)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.prompts.update.dismissed = true;
                cx.notify();
            }))
            .child(t("shell.update.later"));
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
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .pl(px(14.))
                        .pr(px(6.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .bg(rgb(0x2b2d31))
                        .border_1()
                        .border_color(rgba(0x23a55a8c))
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.4), offset: gpui::point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.) }])
                        .text_color(rgb(0xf2f3f5))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(div().flex_none().size(px(8.)).rounded_full().bg(green))
                        .child(t("shell.update.web"))
                        .child(go)
                        .child(later),
                )
                .into_any_element(),
        )
    }
}

/// The build the server says it runs (GET /api/version), or None when it cannot be asked.
pub(crate) fn client_build(client: &crate::api::Client) -> Option<String> {
    let data: Value = client.get_value("/api/version").ok()?;
    data.get("build").and_then(Value::as_str).map(str::to_string)
}
