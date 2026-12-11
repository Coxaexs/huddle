//! Sending your own camera and screen (use-voice.ts startCamera / startScreenShare /
//! stopScreenShare, screen-share-setup.tsx): the state behind the call buttons, the quality
//! popover that opens above the screen button, and what the hub is told (voice-state's
//! cameraStreamId / screenStreamId, which is how the room knows who streams).
//!
//! The pictures themselves are captured in capture.rs and published by voice.rs; your own tile on
//! the stage is the picture voice.rs sends back under your own identity.

use gpui::{AnyElement, Context, FontWeight, Hsla, div, prelude::*, px};
use serde_json::json;

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::Theme;
use crate::ui;
use crate::voice::VoiceCmd;

/// Resolutions and frame rates on offer (screen-quality.ts).
const HEIGHTS: [u32; 4] = [480, 720, 900, 1080];
const RATES: [u32; 4] = [15, 24, 30, 60];

pub(super) struct ShareState {
    pub camera: bool,
    pub screen: bool,
    /// The quality popover above the screen button.
    pub setup: bool,
    pub height: u32,
    pub fps: u32,
    pub film: bool,
    /// Asked for and not on yet (the picker, the camera's permission).
    camera_pending: bool,
    screen_pending: bool,
    serial: u64,
}

impl Default for ShareState {
    fn default() -> Self {
        let saved: serde_json::Value = path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let pick = |key: &str, options: &[u32], default: u32| saved[key].as_u64().map(|v| v as u32).filter(|v| options.contains(v)).unwrap_or(default);
        Self {
            camera: false,
            screen: false,
            setup: false,
            height: pick("height", &HEIGHTS, 1080),
            fps: pick("fps", &RATES, 30),
            film: saved["film"].as_bool().unwrap_or(false),
            camera_pending: false,
            screen_pending: false,
            serial: 0,
        }
    }
}

/// The quality is kept on this computer, as the web keeps it in localStorage.
fn path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("screen-share.json"))
}

impl ShareState {
    fn save(&self) {
        if let Some(p) = path() {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
            let _ = std::fs::write(p, json!({ "height": self.height, "fps": self.fps, "film": self.film }).to_string());
        }
    }

    /// Out of the call: nothing is sent any more.
    pub fn reset(&mut self) {
        self.camera = false;
        self.screen = false;
        self.setup = false;
        self.camera_pending = false;
        self.screen_pending = false;
    }
}

impl Shell {
    /// startCamera / stopCamera.
    pub(super) fn toggle_camera(&mut self, cx: &mut Context<Self>) {
        if self.call.is_none() {
            self.set_notice("Join a voice channel before turning your camera on.", cx);
            return;
        }
        if self.share.camera || self.share.camera_pending {
            self.share.camera_pending = false;
            self.voice.send(VoiceCmd::Camera { on: false, device: None });
        } else {
            self.share.camera_pending = true;
            self.voice.send(VoiceCmd::Camera { on: true, device: crate::voice::load_prefs().camera });
        }
        cx.notify();
    }

    /// The screen button: stops a share, else opens the quality popover (the DM call's button
    /// starts at the saved quality at once, as `startScreenShare()` with no arguments does).
    pub(super) fn toggle_screen(&mut self, ask: bool, cx: &mut Context<Self>) {
        if self.call.is_none() {
            self.set_notice("Join a voice channel before sharing your screen.", cx);
            return;
        }
        if self.share.screen || self.share.screen_pending {
            self.stop_screen(cx);
        } else if ask {
            self.share.setup = !self.share.setup;
            cx.notify();
        } else {
            self.start_screen(cx);
        }
    }

    pub(super) fn start_screen(&mut self, cx: &mut Context<Self>) {
        self.share.setup = false;
        self.share.screen_pending = true;
        self.voice.send(VoiceCmd::Screen { on: true, height: self.share.height, fps: self.share.fps, film: self.share.film });
        cx.notify();
    }

    pub(super) fn stop_screen(&mut self, cx: &mut Context<Self>) {
        self.share.screen_pending = false;
        self.voice.send(VoiceCmd::Screen { on: false, height: 0, fps: 0, film: false });
        cx.notify();
    }

    /// voice.rs says your camera or screen went on (published) or off (stopped, or ended by
    /// itself: the picker was dismissed, the shared window closed).
    pub(super) fn on_sharing(&mut self, screen: bool, on: bool, cx: &mut Context<Self>) {
        let (flag, pending) = if screen { (&mut self.share.screen, &mut self.share.screen_pending) } else { (&mut self.share.camera, &mut self.share.camera_pending) };
        let was = *flag;
        *flag = on;
        *pending = false;
        if was != on {
            crate::sounds::play(match (screen, on) {
                (false, true) => "cameraOn",
                (false, false) => "cameraOff",
                (true, true) => "shareStart",
                (true, false) => "shareStop",
            });
            // announceVideo(): the room learns which of your streams is the camera and the screen.
            self.share.serial += 1;
            let serial = self.share.serial;
            let mut state = serde_json::Map::new();
            state.insert("t".into(), "voice-state".into());
            state.insert(if screen { "screenStreamId" } else { "cameraStreamId" }.into(), if on { json!(format!("hoffle-{}-{serial}", if screen { "screen" } else { "camera" })) } else { json!(null) });
            self.hub.send(serde_json::Value::Object(state));
        }
        cx.notify();
    }

    /// `ScreenShareSetup`: resolution, frame rate, film mode and the start button, above the
    /// screen button.
    pub(super) fn render_share_setup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.share.setup || self.share.screen {
            return None;
        }
        let (height, fps, film) = (self.share.height, self.share.fps, self.share.film);
        let chip = |id: String, label: String, selected: bool| {
            div()
                .id(gpui::SharedString::from(id))
                .flex_1()
                .flex()
                .justify_center()
                .py(px(6.))
                .px(px(8.))
                .rounded(px(8.))
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(selected, |d| d.bg(Theme::lavender()).text_color(gpui::white()))
                .when(!selected, |d| d.bg(Hsla::from(Theme::line()).opacity(0.5)).text_color(Theme::ink()).hover(|s| s.bg(Theme::line())))
                .child(label)
        };
        let label = |text: String| div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::muted()).child(text);
        let heights = div().flex().gap(px(6.)).children(HEIGHTS.iter().map(|&h| {
            chip(format!("ss-h-{h}"), format!("{h}p"), h == height).on_click(cx.listener(move |this, _, _, cx| {
                this.share.height = h;
                this.share.save();
                cx.notify();
            }))
        }));
        let rates = div().flex().gap(px(6.)).children(RATES.iter().map(|&r| {
            chip(format!("ss-f-{r}"), tv("voice.screenSetup.fps", &[("fps", &r.to_string())]), r == fps).on_click(cx.listener(move |this, _, _, cx| {
                this.share.fps = r;
                this.share.save();
                cx.notify();
            }))
        }));
        let check = |on: bool| {
            div()
                .flex_none()
                .mt(px(2.))
                .size(px(13.))
                .rounded(px(3.))
                .border_1()
                .border_color(if on { Theme::lavender() } else { Theme::muted() })
                .when(on, |d| d.bg(Theme::lavender()).flex().items_center().justify_center().child(ui::icon("check", 10., gpui::white())))
        };
        let film_row = div()
            .id("ss-film")
            .flex()
            .items_start()
            .gap(px(8.))
            .cursor_pointer()
            .child(check(film))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child(t("voice.screenSetup.filmMode")))
                    .child(div().text_size(px(10.)).line_height(px(12.5)).text_color(Theme::muted()).child(t("voice.screenSetup.filmModeDesc"))),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.share.film = !this.share.film;
                // Films are shot at 24: switching film mode on picks it for you.
                if this.share.film && this.share.fps != 24 {
                    this.share.fps = 24;
                }
                this.share.save();
                cx.notify();
            }));
        Some(
            div()
                .id("screen-share-setup")
                .occlude()
                .absolute()
                .bottom(px(56.))
                .left(px(22. - 150.))
                .w(px(300.))
                .p(px(14.))
                .rounded(px(16.))
                .bg(Theme::panel())
                .border_1()
                .border_color(Theme::line())
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: gpui::point(px(0.), px(25.)), blur_radius: px(50.), spread_radius: px(-12.) }])
                .flex()
                .flex_col()
                .gap(px(12.))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.share.setup = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(Theme::ink())
                                .child(ui::icon("monitor", 14., Theme::lavender()))
                                .child(t("voice.screenSetup.title")),
                        )
                        .child(
                            div()
                                .id("ss-close")
                                .p(px(4.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .child(ui::icon("x", 14., Theme::muted()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.share.setup = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(div().flex().flex_col().gap(px(6.)).child(label(crate::i18n::Upper::upper(&t("voice.screenSetup.resolution")))).child(heights))
                .child(div().flex().flex_col().gap(px(6.)).child(label(crate::i18n::Upper::upper(&t("voice.screenSetup.frameRate")))).child(rates))
                .child(
                    div()
                        .p(px(10.))
                        .rounded(px(12.))
                        .bg(Hsla::from(Theme::line()).opacity(0.3))
                        .border_1()
                        .border_color(Theme::line())
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(film_row),
                )
                .child(
                    div()
                        .id("ss-start")
                        .w_full()
                        .py(px(8.))
                        .px(px(12.))
                        .rounded(px(12.))
                        .bg(Theme::lavender())
                        .hover(|s| s.bg(Hsla::from(Theme::lavender()).opacity(0.9)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::white())
                        .child(ui::icon("monitor", 14., gpui::white()))
                        .child(t("voice.screenSetup.start"))
                        .on_click(cx.listener(|this, _, _, cx| this.start_screen(cx))),
                )
                .into_any_element(),
        )
    }
}
