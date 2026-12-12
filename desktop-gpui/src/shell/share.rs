//! Sending your own camera and screen (use-voice.ts startCamera / startScreenShare /
//! stopScreenShare, screen-share-setup.tsx): the state behind the call buttons, the quality
//! popover that opens above the screen button, and what the hub is told (voice-state's
//! cameraStreamId / screenStreamId, which is how the room knows who streams).
//!
//! The pictures themselves are captured in capture.rs and published by voice.rs; your own tile on
//! the stage is the picture voice.rs sends back under your own identity.

use gpui::{AnyElement, Context, FontWeight, Hsla, Window, div, prelude::*, px};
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
    /// The sound of your screen share is on its way, and muted (the stream-audio button).
    pub has_audio: bool,
    pub audio_muted: bool,
    /// The camera effects popover, and its tab (0 blur, 1 backdrops, 2 FX).
    pub fx_open: bool,
    pub fx_tab: u8,
    /// The floating preview: closed for now, where it is, a drag in progress (mouse start, card
    /// start, moved), the viewers list and the speaker, hovered.
    pub pip_dismissed: bool,
    pub pip_pos: Option<(f32, f32)>,
    pip_drag: Option<((f32, f32), (f32, f32), bool)>,
    pip_viewers: bool,
    pip_muted: std::collections::HashSet<String>,
    /// The preview speaker's volume slider: each stream's volume (percent, default 100), whether the
    /// slider is showing, and where its track is.
    pip_volume: std::collections::HashMap<String, u32>,
    pip_vol_open: bool,
    pip_vol_spot: super::profile_card::Spot,
    pip_last: Option<(String, bool)>,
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
            has_audio: false,
            audio_muted: false,
            fx_open: false,
            fx_tab: 0,
            pip_dismissed: false,
            pip_pos: pip_saved(),
            pip_drag: None,
            pip_viewers: false,
            pip_muted: Default::default(),
            pip_volume: Default::default(),
            pip_vol_open: false,
            pip_vol_spot: super::profile_card::spot(),
            pip_last: None,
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
        self.has_audio = false;
        self.audio_muted = false;
        self.fx_open = false;
        self.pip_dismissed = false;
        self.pip_muted.clear();
        self.pip_volume.clear();
        self.pip_vol_open = false;
    }
}

/// huddle_screen_preview_pos: where the floating preview was left.
fn pip_saved() -> Option<(f32, f32)> {
    let saved: serde_json::Value = dirs::config_dir().and_then(|d| std::fs::read(d.join("Hoffle Lite").join("screen-preview-pos.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok())?;
    Some((saved["x"].as_f64()? as f32, saved["y"].as_f64()? as f32))
}

fn pip_save(pos: (f32, f32)) {
    if let Some(d) = dirs::config_dir() {
        let dir = d.join("Hoffle Lite");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("screen-preview-pos.json"), json!({ "x": pos.0, "y": pos.1 }).to_string());
    }
}

const PIP_W: f32 = 300.;
const PIP_H: f32 = 175.;

impl Shell {
    /// voice-stage.tsx videoLocked: in a stage room, a seat without the floor (the audience) cannot
    /// show a camera or a screen; the hub marks it `speakAllowed: false`.
    pub(super) fn video_locked(&self) -> bool {
        let Some(call) = self.call.as_ref() else { return false };
        let stage = self.channel_by_id(&call.channel_id).is_some_and(|c| c.kind == "stage");
        stage && self.rooms.get(&call.channel_id).and_then(|people| people.iter().find(|p| Some(&p.connection_id) == self.connection_id.as_ref())).is_some_and(|p| p.speak_allowed == Some(false))
    }

    /// Sent back to the audience: what they already send is stopped (use-voice's videoAllowedFrom effect).
    pub(super) fn enforce_video_lock(&mut self, cx: &mut Context<Self>) {
        let Some(call) = self.call.as_ref() else { return };
        let me = self.rooms.get(&call.channel_id).and_then(|people| people.iter().find(|p| Some(&p.connection_id) == self.connection_id.as_ref()));
        if me.is_some_and(|p| p.speak_allowed == Some(false)) && (self.share.camera || self.share.screen || self.share.camera_pending || self.share.screen_pending) {
            if self.share.screen || self.share.screen_pending {
                self.stop_screen(cx);
            }
            if self.share.camera || self.share.camera_pending {
                self.share.camera_pending = false;
                self.voice.send(VoiceCmd::Camera { on: false, device: None });
            }
        }
    }

    /// The stream-audio button: mutes the sound your screen share sends (toggleScreenAudio).
    pub(super) fn toggle_screen_audio(&mut self, cx: &mut Context<Self>) {
        if !self.share.has_audio {
            return;
        }
        self.share.audio_muted = !self.share.audio_muted;
        self.voice.send(VoiceCmd::ScreenAudioMuted(self.share.audio_muted));
        cx.notify();
    }

    /// {t: "watching"}: whose screen shares this app is receiving (tuned in), so their owners can
    /// count viewers.
    pub(super) fn send_watching(&mut self) {
        let mut screens: Vec<String> = self.tuned_screens.iter().filter_map(|id| id.split('|').nth(1).map(str::to_string)).collect();
        screens.sort();
        self.hub.send(json!({ "t": "watching", "screens": screens, "party": self.watch.party_sent.unwrap_or(false) }));
    }

    /// startCamera / stopCamera.
    pub(super) fn toggle_camera(&mut self, cx: &mut Context<Self>) {
        if self.call.is_none() {
            self.set_notice("Join a voice channel before turning your camera on.", cx);
            return;
        }
        if self.video_locked() && !self.share.camera {
            self.set_notice(t("voiceStage.cameraStageOnly"), cx);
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
        if self.video_locked() && !self.share.screen {
            self.set_notice(t("voiceStage.screenStageOnly"), cx);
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
        self.share.audio_muted = false;
        self.share.has_audio = false;
        self.voice.send(VoiceCmd::Screen { on: true, height: self.share.height, fps: self.share.fps, film: self.share.film, audio: super::settings::load_mic().screen_audio });
        cx.notify();
    }

    pub(super) fn stop_screen(&mut self, cx: &mut Context<Self>) {
        self.share.screen_pending = false;
        self.share.has_audio = false;
        self.voice.send(VoiceCmd::Screen { on: false, height: 0, fps: 0, film: false, audio: false });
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
        let audio_on = super::settings::load_mic().screen_audio;
        let audio_row = div()
            .id("ss-audio")
            .flex()
            .items_start()
            .gap(px(8.))
            .cursor_pointer()
            .child(check(audio_on))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child(t("voice.screenSetup.shareAudio")))
                    .child(div().text_size(px(10.)).line_height(px(12.5)).text_color(Theme::muted()).child(t("voice.screenSetup.shareAudioDesc"))),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                // The same switch as Settings → Voice & Video's "Share stream audio".
                this.change_mic_global(|m| m.screen_audio = !m.screen_audio, cx);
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
                        .child(film_row)
                        .child(audio_row),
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

// ---- camera effects (stage-bottom-bar.tsx's sparkles button and `.camera-bg-popover`) ---------------

impl Shell {
    /// The sparkles button on the camera button: the web's `.vctrl-btn-mini`, lit while an effect is on.
    pub(super) fn render_camera_fx_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = crate::fx::config().mode != crate::fx::Mode::None;
        let lavender: Hsla = Theme::lavender().into();
        div()
            .id("sb-camera-fx")
            .absolute()
            .top(px(-4.))
            .right(px(-4.))
            .size(px(20.))
            .rounded(px(8.))
            .bg(if on { lavender } else { Theme::paper().into() })
            .border_1()
            .border_color(if on { lavender } else { Theme::line().into() })
            .when(on, |d| d.shadow(vec![gpui::BoxShadow { color: lavender.opacity(0.4), offset: gpui::point(px(0.), px(0.)), blur_radius: px(8.), spread_radius: px(0.) }]))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.border_color(Theme::lavender()))
            .tooltip(ui::tooltip("Camera Virtual Backgrounds & Effects"))
            .child(ui::icon("sparkles", 11., if on { gpui::Hsla::from(Theme::on_accent()) } else { gpui::Hsla::from(Theme::muted()) }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.share.fx_open = !this.share.fx_open;
                cx.notify();
            }))
            .into_any_element()
    }

    /// The mic prefs saved from anywhere (change_mic needs Settings open).
    fn change_mic_global(&mut self, change: impl FnOnce(&mut super::settings::MicPrefs), cx: &mut Context<Self>) {
        if self.settings.is_some() {
            self.change_mic(change, cx);
        } else {
            let mut prefs = super::settings::load_mic();
            change(&mut prefs);
            super::settings::save_mic(&prefs);
            cx.notify();
        }
    }

    fn set_fx(&mut self, change: impl FnOnce(&mut crate::fx::Config), cx: &mut Context<Self>) {
        let mut cfg = crate::fx::config();
        change(&mut cfg);
        crate::fx::set_config(cfg);
        cx.notify();
    }

    /// The effects popover above the camera button: Bokeh Blur, Backdrops and FX, and the footer.
    pub(super) fn render_camera_fx(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.share.fx_open {
            return None;
        }
        use crate::fx::Mode;
        let cfg = crate::fx::config();
        let lavender: Hsla = Theme::lavender().into();
        let tab = self.share.fx_tab;
        let tab_button = |id: &'static str, glyph: &'static str, label: String, at: u8| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(5.))
                .rounded(px(8.))
                .border_1()
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(tab == at, |d| d.text_color(Theme::lavender()).bg(Theme::panel()).border_color(Theme::line()))
                .when(tab != at, |d| d.text_color(Theme::muted()).border_color(gpui::transparent_black()).hover(|s| s.bg(Theme::panel()).text_color(Theme::ink())))
                .child(glyph)
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.share.fx_tab = at;
                    cx.notify();
                }))
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.))
            .py(px(10.))
            .border_b_1()
            .border_color(Theme::line())
            .bg(Theme::panel())
            .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(t("voiceStage.cameraEffects")))
            .child(
                div()
                    .id("fx-close")
                    .size(px(30.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(gpui::rgba(0xffffff14)))
                    .child(ui::icon("x", 16., Theme::muted()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.share.fx_open = false;
                        cx.notify();
                    })),
            );
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(8.))
            .border_b_1()
            .border_color(Theme::line())
            .bg(Theme::paper())
            .child(tab_button("fx-tab-blur", "✨", t("voiceStage.bokehBlur"), 0))
            .child(tab_button("fx-tab-images", "🖼️", t("voiceStage.backdrops"), 1))
            .child(tab_button("fx-tab-fx", "🎨", t("voiceStage.fx"), 2));

        let body: AnyElement = match tab {
            0 => {
                let blurred = cfg.mode == Mode::Blur;
                let amount = cfg.blur;
                let preset = |id: &'static str, label: &'static str, value: u32, cx: &mut Context<Self>| {
                    let on = amount == value;
                    div()
                        .id(id)
                        .flex_1()
                        .flex()
                        .justify_center()
                        .py(px(4.))
                        .rounded(px(8.))
                        .border_1()
                        .text_size(px(10.))
                        .line_height(px(15.))
                        .cursor_pointer()
                        .when(on, |d| d.bg(lavender.opacity(0.2)).border_color(Theme::lavender()).text_color(Theme::lavender()).font_weight(FontWeight::BOLD))
                        .when(!on, |d| d.bg(Theme::paper()).border_color(Theme::line()).text_color(Theme::muted()).hover(|s| s.text_color(Theme::ink())))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| this.set_fx(|c| { c.blur = value; c.mode = Mode::Blur; }, cx)))
                };
                let slider = self.range(
                    "fx-blur-range",
                    (amount as f32 - 4.) / 28.,
                    312.,
                    std::rc::Rc::new(|this, share, cx| {
                        // min 4, max 32, step 2.
                        let value = 4 + ((share * 14.).round() as u32) * 2;
                        this.set_fx(|c| { c.blur = value; c.mode = Mode::Blur; }, cx);
                    }),
                    cx,
                );
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .id("fx-blur-toggle")
                            .w(px(334.))
                            .flex()
                            .justify_center()
                            .py(px(8.))
                            .px(px(12.))
                            .rounded(px(12.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .when(blurred, |d| d.bg(Theme::lavender()).text_color(Theme::on_accent()))
                            .when(!blurred, |d| d.bg(Theme::panel()).text_color(Theme::ink()).border_1().border_color(Theme::line()).hover(|s| s.border_color(Theme::lavender())))
                            .child(if blurred { "✓ Bokeh Blur Active" } else { "Enable Bokeh Blur" })
                            .on_click(cx.listener(|this, _, _, cx| this.set_fx(|c| c.mode = Mode::Blur, cx))),
                    )
                    .child(
                        div()
                            .p(px(10.))
                            .rounded(px(12.))
                            .bg(Theme::panel())
                            .border_1()
                            .border_color(Theme::line())
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child("Blur Strength"))
                                    .child(div().font_weight(FontWeight::BOLD).text_color(Theme::lavender()).child(format!("{amount}px"))),
                            )
                            .child(slider)
                            .child(
                                div()
                                    .pt(px(4.))
                                    .flex()
                                    .gap(px(6.))
                                    .child(preset("fx-b-8", "Subtle", 8, cx))
                                    .child(preset("fx-b-14", "Normal", 14, cx))
                                    .child(preset("fx-b-22", "Heavy", 22, cx))
                                    .child(preset("fx-b-30", "Deep", 30, cx)),
                            ),
                    )
                    .child(div().text_size(px(11.)).line_height(px(18.)).text_color(Theme::muted()).child("Client-side AI segmentation cleanly cuts around your person, leaving you sharp while beautifully blurring your room."))
                    .into_any_element()
            }
            1 => {
                let tile = |id: String, picture: Option<std::sync::Arc<gpui::RenderImage>>, caption: String, selected: bool, title: String| {
                    div()
                        .id(gpui::SharedString::from(id))
                        .group("camera-bg-tile")
                        .relative()
                        .w(px(163.))
                        .h(px(91.6875))
                        .rounded(px(10.))
                        .overflow_hidden()
                        .border_2()
                        .border_color(if selected { Theme::lavender() } else { Theme::line() })
                        .bg(Theme::panel())
                        .cursor_pointer()
                        .hover(|s| s.border_color(Theme::lavender()))
                        .tooltip(ui::tooltip(title))
                        .children(picture.map(|p| gpui::img(gpui::ImageSource::Render(p)).absolute().top_0().left_0().size_full().object_fit(gpui::ObjectFit::Cover)))
                        .child(
                            div()
                                .absolute()
                                .bottom(px(4.))
                                .left(px(6.))
                                .max_w(px(139.))
                                .px(px(4.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(gpui::rgba(0x000000_99))
                                .text_size(px(9.))
                                .line_height(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::white())
                                .truncate()
                                .child(caption),
                        )
                        .when(selected, |d| {
                            d.child(
                                div().absolute().top(px(4.)).left(px(6.)).size(px(16.)).rounded_full().bg(Theme::lavender()).flex().items_center().justify_center().text_size(px(10.)).font_weight(FontWeight::BOLD).text_color(Theme::on_accent()).child("✓"),
                            )
                        })
                };
                let upload = |cx: &mut Context<Self>| {
                    div()
                        .id("fx-upload-tile")
                        .w(px(163.))
                        .h(px(91.6875))
                        .rounded(px(10.))
                        .border_2()
                        .border_color(lavender.opacity(0.4))
                        .bg(Theme::panel())
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .hover(|s| s.bg(lavender.opacity(0.1)))
                        .tooltip(ui::tooltip("Upload custom image from your device"))
                        .child(div().text_size(px(18.)).child("📁"))
                        .child(div().text_size(px(10.)).line_height(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::lavender()).child(t("voiceStage.uploadImage")))
                        .on_click(cx.listener(|this, _, _, cx| this.pick_camera_backdrop(cx)))
                };
                let mut grid = div().flex().flex_wrap().gap(px(8.));
                grid = grid.child(upload(cx));
                for custom in crate::fx::customs() {
                    let id = custom.id.clone();
                    let selected = cfg.mode == Mode::Image && cfg.image == custom.id;
                    let del_id = custom.id.clone();
                    grid = grid.child(
                        tile(format!("fx-c-{}", custom.id), crate::fx::thumbnail(&custom.id), custom.name.clone(), selected, custom.name.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let id = id.clone();
                                this.set_fx(move |c| { c.mode = Mode::Image; c.image = id; }, cx);
                            }))
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!("fx-del-{}", custom.id)))
                                    .absolute()
                                    .top(px(4.))
                                    .right(px(4.))
                                    .size(px(20.))
                                    .rounded_full()
                                    .bg(gpui::rgba(0x000000b3))
                                    .border_1()
                                    .border_color(gpui::rgba(0xffffff33))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.))
                                    .text_color(Theme::coral())
                                    .opacity(0.)
                                    .group_hover("camera-bg-tile", |s| s.opacity(1.))
                                    .tooltip(ui::tooltip("Delete background"))
                                    .child("✕")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        crate::fx::delete_custom(&del_id);
                                        let gone = del_id.clone();
                                        // A deleted backdrop that was on falls back to the default one.
                                        this.set_fx(move |c| if c.image == gone { c.image = crate::fx::Config::default().image }, cx);
                                    })),
                            ),
                    );
                }
                for (id, name, emoji, description, _) in crate::fx::PRESETS {
                    let selected = cfg.mode == Mode::Image && cfg.image == id;
                    grid = grid.child(tile(format!("fx-p-{id}"), crate::fx::thumbnail(id), format!("{emoji} {name}"), selected, format!("{name} - {description}")).on_click(cx.listener(move |this, _, _, cx| this.set_fx(move |c| { c.mode = Mode::Image; c.image = id.to_string(); }, cx))));
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child("Virtual Backgrounds"))
                            .child(
                                div()
                                    .id("fx-upload-link")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::lavender())
                                    .cursor_pointer()
                                    .hover(|s| s.underline())
                                    .child("＋")
                                    .child("Upload Image")
                                    .on_click(cx.listener(|this, _, _, cx| this.pick_camera_backdrop(cx))),
                            ),
                    )
                    .child(grid)
                    .into_any_element()
            }
            _ => {
                let looks = [(Mode::Studio, "Studio Spotlight", "🎙️", "Warm"), (Mode::Cyberpunk, "Neon Cyberpunk", "🌆", "Cyber"), (Mode::Sunset, "Golden Sunset", "🌅", "Sunset"), (Mode::Matrix, "Digital Matrix", "🟩", "Matrix"), (Mode::Cosmos, "Deep Space", "🌌", "Cosmic")];
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .children(looks.into_iter().map(|(mode, name, emoji, badge)| {
                        let on = cfg.mode == mode;
                        div()
                            .id(gpui::SharedString::from(format!("fx-look-{}", mode.id())))
                            .w(px(334.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(12.))
                            .border_1()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .cursor_pointer()
                            .when(on, |d| d.bg(Theme::lavender()).border_color(Theme::lavender()).text_color(Theme::on_accent()).font_weight(FontWeight::MEDIUM))
                            .when(!on, |d| d.border_color(gpui::transparent_black()).text_color(Theme::ink()).hover(|s| s.bg(Theme::panel())))
                            .child(div().flex().items_center().gap(px(10.)).child(div().text_size(px(16.)).line_height(px(16.)).child(emoji)).child(div().font_weight(FontWeight::MEDIUM).child(name)))
                            .child(
                                div()
                                    .px(px(8.))
                                    .py(px(2.))
                                    .rounded(px(4.))
                                    .text_size(px(10.))
                                    .line_height(px(15.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .when(on, |d| d.bg(gpui::rgba(0xffffff33)).text_color(Theme::on_accent()))
                                    .when(!on, |d| d.bg(Theme::line()).text_color(Theme::muted()))
                                    .child(badge),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.set_fx(move |c| c.mode = mode, cx)))
                    }))
                    .into_any_element()
            }
        };
        let off = cfg.mode == Mode::None;
        let footer = div()
            .p(px(8.))
            .border_t_1()
            .border_color(Theme::line())
            .bg(Theme::panel())
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .id("fx-off")
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .when(off, |d| d.text_color(Theme::muted()))
                    .when(!off, |d| d.text_color(Theme::coral()).font_weight(FontWeight::SEMIBOLD).cursor_pointer().hover(|s| s.bg(Hsla::from(Theme::coral()).opacity(0.1))))
                    .child(format!("🚫 {}", t("voiceStage.turnOffEffects")))
                    .when(!off, |d| d.on_click(cx.listener(|this, _, _, cx| this.set_fx(|c| c.mode = Mode::None, cx)))),
            )
            .child(div().text_size(px(10.)).line_height(px(15.)).text_color(Theme::muted()).child(format!("Active: {}", cfg.mode.id())));
        Some(
            div()
                .id("camera-bg-popover")
                .occlude()
                .absolute()
                .bottom(px(56.))
                .left(px(22. - 180.))
                .w(px(360.))
                .max_h(px(480.))
                .flex()
                .flex_col()
                .rounded(px(16.))
                .overflow_hidden()
                .bg(Theme::paper())
                .border_1()
                .border_color(Theme::line())
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.38), offset: gpui::point(px(0.), px(20.)), blur_radius: px(48.), spread_radius: px(0.) }])
                .child(header)
                .child(tabs)
                .child(div().id("fx-body").p(px(12.)).max_h(px(320.)).overflow_y_scroll().child(body))
                .child(footer)
                .into_any_element(),
        )
    }

    /// handleBgUpload: a picture from disk becomes a backdrop and is switched on.
    fn pick_camera_backdrop(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let path = picked.await.ok().and_then(|r| r.ok()).flatten().and_then(|p| p.into_iter().next());
            let Some(path) = path else { return };
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let saved = cx.background_executor().spawn(async move { crate::fx::save_custom(&name, &path) }).await;
            this.update(cx, |this, cx| match saved {
                Some(item) => this.set_fx(move |c| { c.mode = crate::fx::Mode::Image; c.image = item.id; }, cx),
                None => this.set_notice("That picture could not be used as a background.", cx),
            })
            .ok();
        })
        .detach();
    }
}

// ---- the floating stream preview (floating-screen-preview.tsx, overlays.tsx FloatingStreamPreview) ----

impl Shell {
    /// useShellVoice's floatingStream: a tuned-in remote screen, else your own screen, else any
    /// remote camera, else your own camera. (key, name, screen, is you)
    fn floating_stream(&self) -> Option<((String, bool), String, bool, bool)> {
        let call = self.call.as_ref()?;
        let people = self.rooms.get(&call.channel_id)?;
        let me = self.connection_id.as_deref();
        let seat = |identity: &str| people.iter().find(|p| identity == format!("{}|{}", p.id, p.connection_id));
        let mut remote_cam = None;
        let mut own_screen = None;
        let mut own_cam = None;
        let mut keys: Vec<&(String, bool)> = self.videos.keys().collect();
        keys.sort();
        for key in keys {
            let Some(person) = seat(&key.0) else { continue };
            let mine = Some(person.connection_id.as_str()) == me;
            let name = person.name().to_string();
            match (mine, key.1) {
                (false, true) if self.tuned_screens.contains(&key.0) => return Some((key.clone(), name, true, false)),
                (true, true) => own_screen = Some((key.clone(), self.me.name().to_string(), true, true)),
                (false, false) if remote_cam.is_none() => remote_cam = Some((key.clone(), name, false, false)),
                (true, false) => own_cam = Some((key.clone(), self.me.name().to_string(), false, true)),
                _ => {}
            }
        }
        own_screen.or(remote_cam).or(own_cam)
    }

    /// `.floating-screen-preview`: 300x175 over the window while you are in a call and the room's
    /// stage is not open; drag it (the place is kept), click it to go to the room.
    pub(super) fn render_floating_preview(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let call_channel = self.call.as_ref()?.channel_id.clone();
        let (key, name, screen, mine) = self.floating_stream()?;
        // A new stream brings the preview back.
        if self.share.pip_last.as_ref() != Some(&key) {
            self.share.pip_last = Some(key.clone());
            self.share.pip_dismissed = false;
        }
        if self.share.pip_dismissed || self.stage.as_ref().is_some_and(|s| s.channel_id == call_channel) {
            return None;
        }
        let picture = self.videos.get(&key).cloned();
        let size = window.viewport_size();
        let (ww, wh) = (f32::from(size.width), f32::from(size.height));
        let clamp = move |x: f32, y: f32| (x.clamp(10., (ww - PIP_W - 10.).max(10.)), y.clamp(10., (wh - PIP_H - 10.).max(10.)));
        let (x, y) = match self.share.pip_pos {
            Some((x, y)) => (x.clamp(12., (ww - PIP_W - 12.).max(12.)), y.clamp(12., (wh - PIP_H - 12.).max(12.))),
            None => ((ww - PIP_W - 280.).max(12.), (wh - PIP_H - 80.).max(12.)),
        };
        let channel_name = self.channel_by_id(&call_channel).map(|c| c.name.to_string()).unwrap_or_else(|| t("chat.overlay.voiceRoomFallback"));
        let connection = key.0.split('|').nth(1).unwrap_or("").to_string();
        let people = self.rooms.get(&call_channel).cloned().unwrap_or_default();
        let viewers: Vec<String> = if !screen {
            Vec::new()
        } else {
            people
                .iter()
                .find(|p| p.connection_id == connection)
                .map(|p| p.screen_viewers.clone())
                .unwrap_or_default()
                .iter()
                .map(|c| people.iter().find(|p| &p.connection_id == c).map(|p| p.name().to_string()).unwrap_or_else(|| t("chat.overlay.viewerFallback")))
                .collect()
        };
        let stream_muted = self.share.pip_muted.contains(&key.0);
        let white: Hsla = gpui::white().into();
        let black = |a: f32| gpui::hsla(0., 0., 0., a);
        let dragging = self.share.pip_drag.is_some_and(|d| d.2);
        let action = |id: &'static str, glyph: &'static str, size: f32| {
            div().id(id).size(px(24.)).rounded(px(6.)).bg(white.opacity(0.15)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(white.opacity(0.3))).child(ui::icon(glyph, size, gpui::white()))
        };
        let go_to_room = {
            let channel = call_channel.clone();
            move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.share.pip_dismissed = false;
                this.open_stage(channel.clone(), window, cx);
            }
        };
        let (go_a, go_b, go_c) = (go_to_room.clone(), go_to_room.clone(), go_to_room.clone());
        let card = div()
            .id("floating-screen-preview")
            .occlude()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(PIP_W))
            .h(px(PIP_H))
            .rounded(px(14.))
            .overflow_hidden()
            .bg(gpui::black())
            .border_1()
            .border_color(if dragging { Theme::lavender().into() } else { white.opacity(0.14) })
            .shadow(vec![gpui::BoxShadow { color: black(0.65), offset: gpui::point(px(0.), px(18.)), blur_radius: px(45.), spread_radius: px(0.) }])
            .cursor_grab()
            .children(picture.map(|p| gpui::img(gpui::ImageSource::Render(p)).absolute().top_0().left_0().size_full().object_fit(gpui::ObjectFit::Contain)))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    this.share.pip_drag = Some(((f32::from(e.position.x), f32::from(e.position.y)), (x, y), false));
                    cx.notify();
                }),
            )
            // Header: back, the room, and who is watching.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(38.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(gpui::linear_gradient(180., gpui::linear_color_stop(black(0.8), 0.), gpui::linear_color_stop(black(0.), 1.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .min_w_0()
                            .child(action("pip-back", "arrow-left", 14.).size(px(22.)).tooltip(ui::tooltip(t("voice.floating.returnChannel"))).on_click(cx.listener(move |this, _, window, cx| go_a(this, window, cx))))
                            .child(div().min_w_0().truncate().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(channel_name)),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                div()
                                    .id("pip-viewers")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(6.))
                                    .bg(black(0.45))
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(white.opacity(0.92))
                                    .child(ui::icon("eye", 13., gpui::rgb(0x34d399)))
                                    .child(viewers.len().max(usize::from(!screen)).to_string())
                                    .tooltip(ui::tooltip(crate::i18n::tv("voice.floating.watchingTitle", &[("count", &viewers.len().to_string())])))
                                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                        this.share.pip_viewers = *hovered;
                                        cx.notify();
                                    })),
                            )
                            .when(self.share.pip_viewers && !viewers.is_empty(), |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .top(px(26.))
                                        .right_0()
                                        .w(px(192.))
                                        .p(px(8.))
                                        .rounded(px(8.))
                                        .bg(gpui::rgba(0x1e1f22f2))
                                        .border_1()
                                        .border_color(white.opacity(0.15))
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .text_size(px(11.))
                                        .line_height(px(16.5))
                                        .text_color(gpui::white())
                                        .child(
                                            div()
                                                .pb(px(4.))
                                                .border_b_1()
                                                .border_color(white.opacity(0.1))
                                                .flex()
                                                .justify_between()
                                                .font_weight(FontWeight::BOLD)
                                                .child(div().text_color(white.opacity(0.7)).child(t("voice.floating.viewers")))
                                                .child(div().text_color(gpui::rgb(0x34d399)).child(viewers.len().to_string())),
                                        )
                                        .children(viewers.iter().map(|v| {
                                            div().flex().items_center().gap(px(6.)).child(div().flex_none().size(px(6.)).rounded_full().bg(gpui::rgb(0x34d399))).child(div().truncate().child(v.clone()))
                                        })),
                                )
                            }),
                    ),
            )
            // Footer: whose it is, the speaker (not your own), expand, close.
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(42.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(gpui::linear_gradient(0., gpui::linear_color_stop(black(0.9), 0.), gpui::linear_color_stop(black(0.), 1.)))
                    .child(div().min_w_0().truncate().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::EXTRA_BOLD).italic().text_color(gpui::white()).child(name))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .when(!mine && screen, |d| {
                                let identity = key.0.clone();
                                let volume = self.share.pip_volume.get(&key.0).copied().unwrap_or(100);
                                let open = self.share.pip_vol_open;
                                let fill = volume as f32 / 200.;
                                let id_slider = identity.clone();
                                let spot = self.share.pip_vol_spot.clone();
                                let glyph = if stream_muted || volume == 0 { "volume-x" } else if volume < 50 { "volume-1" } else { "volume-2" };
                                let ink: Hsla = Theme::ink().into();
                                d.child(
                                    div()
                                        .relative()
                                        .child(
                                            action("pip-speaker", glyph, 13.)
                                                .when(stream_muted, |d| d.text_color(gpui::rgb(0xfb7185)))
                                                .tooltip(ui::tooltip(if stream_muted { t("voice.floating.unmuteAudio") } else { crate::i18n::tv("voice.floating.muteAudio", &[("volume", &volume.to_string())]) }))
                                                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                                    if *hovered && !this.share.pip_vol_open {
                                                        this.share.pip_vol_open = true;
                                                        cx.notify();
                                                    }
                                                }))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let now = !this.share.pip_muted.contains(&identity);
                                                    if now { this.share.pip_muted.insert(identity.clone()) } else { this.share.pip_muted.remove(&identity) };
                                                    this.voice.send(VoiceCmd::StreamMuted(identity.clone(), now));
                                                    cx.notify();
                                                })),
                                        )
                                        .when(open, |d| {
                                            d.child(
                                                div()
                                                    .id("pip-volume")
                                                    .occlude()
                                                    .absolute()
                                                    .bottom(px(32.))
                                                    .right_0()
                                                    .w(px(144.))
                                                    .p(px(10.))
                                                    .rounded(px(12.))
                                                    .bg(Theme::panel())
                                                    .border_1()
                                                    .border_color(Theme::line())
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(6.))
                                                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                                        if !*hovered {
                                                            this.share.pip_vol_open = false;
                                                            cx.notify();
                                                        }
                                                    }))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .justify_between()
                                                            .text_size(px(11.))
                                                            .line_height(px(16.5))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(ink)
                                                            .child(t("voice.floating.volume"))
                                                            .child(div().font_family(crate::theme::MONO_FONT).text_color(Theme::lavender()).child(if stream_muted { t("voice.floating.muted") } else { format!("{volume}%") })),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("pip-volume-track")
                                                            .relative()
                                                            .w_full()
                                                            .h(px(14.))
                                                            .cursor_pointer()
                                                            .child(div().absolute().left_0().right_0().top(px(4.)).h(px(6.)).rounded_full().bg(ink.opacity(0.14)))
                                                            .child(div().absolute().left_0().top(px(4.)).w(gpui::relative(fill)).h(px(6.)).rounded_full().bg(Theme::lavender()))
                                                            .child(super::profile_card::track(&spot))
                                                            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                                                let b = spot.get();
                                                                let share = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width)).clamp(0., 1.);
                                                                let v = (share * 200.).round() as u32;
                                                                this.share.pip_volume.insert(id_slider.clone(), v);
                                                                // Moving it unmutes, as the web does.
                                                                this.share.pip_muted.remove(&id_slider);
                                                                this.voice.send(VoiceCmd::StreamMuted(id_slider.clone(), false));
                                                                this.voice.send(VoiceCmd::StreamVolume(id_slider.clone(), v as f64 / 100.));
                                                                cx.notify();
                                                            })),
                                                    ),
                                            )
                                        }),
                                )
                            })
                            .child(action("pip-expand", "maximize-2", 13.).tooltip(ui::tooltip(t("voice.floating.expand"))).on_click(cx.listener(move |this, _, window, cx| go_b(this, window, cx))))
                            .child(
                                action("pip-close", "x", 14.).tooltip(ui::tooltip(t("voice.floating.close"))).on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.share.pip_dismissed = true;
                                    cx.notify();
                                })),
                            ),
                    ),
            );
        // While a button is pressed on the card: a clear layer over the window follows the mouse,
        // so a quick drag cannot leave the card behind. A press that never moved is a click.
        let layer = self.share.pip_drag.map(|(start, from, _)| {
            div()
                .id("pip-drag-layer")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .cursor_grabbing()
                .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                    let (dx, dy) = (f32::from(e.position.x) - start.0, f32::from(e.position.y) - start.1);
                    let moved = this.share.pip_drag.is_some_and(|d| d.2) || dx.hypot(dy) > 5.;
                    if moved {
                        this.share.pip_pos = Some(clamp(from.0 + dx, from.1 + dy));
                        this.share.pip_drag = Some((start, from, true));
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        let moved = this.share.pip_drag.take().is_some_and(|d| d.2);
                        if moved {
                            if let Some(pos) = this.share.pip_pos {
                                pip_save(pos);
                            }
                            cx.notify();
                        } else {
                            go_c(this, window, cx);
                        }
                    }),
                )
        });
        Some(div().absolute().top_0().left_0().size_full().child(card).children(layer).into_any_element())
    }
}
