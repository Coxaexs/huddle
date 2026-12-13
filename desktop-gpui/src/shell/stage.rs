//! The voice room view (app/components/voice-stage.tsx, voice-stage/*): the header's view switcher
//! and chat button, avatar tiles, the bottom control bar, the room's own chat
//! (components/voice-chat-panel.tsx); and in the sidebar the joined room's card and the
//! "voice connected" bar (components/chat/mini-voice-bar.tsx).

use gpui::{
    AnimationExt as _, AnyElement, Context, Entity, FontWeight, Hsla, SharedString, Subscription, Window, div, prelude::*, px, rgb, rgba,
};

use super::{CallState, Shell};
use crate::i18n::{t, tc, tv};
use crate::model::VoiceParticipant;
use crate::textarea::{AreaEvent, TextArea};
use crate::theme::Theme;
use crate::ui;

/// The room being looked at, and its chat box.
pub(super) struct Stage {
    pub channel_id: String,
    pub chat_open: bool,
    pub view: &'static str,
    /// The video tile shown large (identity, screen), with the others in a strip under it.
    pub focused: Option<(String, bool)>,
    /// Videos switched off to save data (Hide), by (identity, screen).
    pub hidden: std::collections::HashSet<(String, bool)>,
    /// Theater: the focused share gets the whole stage, no strip under it (`huddle-share-theater`).
    pub theater: bool,
    /// Fullscreen (`.voice-focus-main.window-full`): the focused picture over the whole window.
    pub full: bool,
    composer: Entity<TextArea>,
    _sub: Subscription,
}

impl Shell {
    /// openVoiceChannel: show the room, and join it unless already there.
    pub(super) fn open_stage(&mut self, channel_id: String, window: &mut Window, cx: &mut Context<Self>) {
        // HOFFLE_DEV_STAGE_ONLY=1 (tests on a copy without voice): the stage without joining.
        if self.call.as_ref().is_none_or(|c| c.channel_id != channel_id) && std::env::var_os("HOFFLE_DEV_STAGE_ONLY").is_none() {
            self.join_voice(channel_id.clone(), cx);
        }
        if self.stage.as_ref().is_some_and(|s| s.channel_id == channel_id) {
            cx.notify();
            return;
        }
        let name = self.channel_by_id(&channel_id).map(|c| c.name.clone()).unwrap_or_default();
        let composer = cx.new(|cx| {
            TextArea::new(tv("voice.chat.placeholder", &[("channel", &name.to_string())]), cx).text(14., 21.).max_lines(6).placeholder_color(rgb(0x5a5275))
        });
        let id = channel_id.clone();
        let sub = cx.subscribe_in(&composer, window, move |this, composer, event, _window, cx| match event {
            AreaEvent::Submit => {
                let text = composer.read(cx).value();
                if text.trim().is_empty() {
                    return;
                }
                composer.update(cx, |c, cx| c.clear(cx));
                let (client, channel) = (this.client.clone(), id.clone());
                cx.spawn(async move |this, cx| {
                    let sent = cx.background_executor().spawn(async move { client.send(&channel, text.trim(), None) }).await;
                    this.update(cx, |this, cx| {
                        if let Err(e) = sent {
                            this.set_notice(e.to_string(), cx);
                        }
                    })
                    .ok();
                })
                .detach();
            }
            AreaEvent::Escape => {
                if let Some(stage) = this.stage.as_mut() {
                    stage.chat_open = false;
                    cx.notify();
                }
            }
            AreaEvent::Changed => {}
            _ => {}
        });
        if !self.messages.contains_key(&channel_id) {
            self.fetch_messages(channel_id.clone(), None, cx);
        }
        self.stage = Some(Stage { channel_id, chat_open: true, view: "grid", focused: None, hidden: Default::default(), theater: theater_saved(), full: false, composer, _sub: sub });
        cx.notify();
    }

    pub(super) fn close_stage(&mut self) {
        self.stage = None;
    }

    /// The stage's header controls: grid / table / map, and the chat toggle.
    pub(super) fn render_stage_controls(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let stage = self.stage.as_ref()?;
        let mut switcher = div().flex().items_center().p(px(3.)).rounded(px(12.)).bg(Theme::paper());
        for view in ["grid", "table", "map"] {
            let active = stage.view == view;
            switcher = switcher.child(
                div()
                    .id(SharedString::from(format!("view-{view}")))
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(9.))
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .font_weight(FontWeight::BOLD)
                    .cursor_pointer()
                    .when(active, |d| d.bg(Theme::card()).text_color(Theme::lavender()))
                    .when(!active, |d| d.text_color(Theme::quiet()).hover(|s| s.text_color(Theme::ink())))
                    .child(t(&format!("header.view.{view}")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // stage-topbar.tsx: map brings the battlemap up when it is not showing.
                        if view == "map" && !this.battlemap.shown {
                            this.toggle_battlemap();
                        }
                        if let Some(stage) = this.stage.as_mut() {
                            stage.view = view;
                            cx.notify();
                        }
                    })),
            );
        }
        let chat_open = stage.chat_open;
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mr(px(4.))
                .flex_none()
                // Simple hides the grid / table / map switcher.
                .when(!self.simple(), |d| d.child(switcher))
                .child(
                    div()
                        .id("stage-chat")
                        .size(px(30.))
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(chat_open, |d| d.bg(Hsla::from(rgb(0xb59dfb)).opacity(0.33)))
                        .hover(|s| s.bg(Theme::hover()))
                        .tooltip(ui::tooltip(if chat_open { t("header.hideChat") } else { t("header.showChat") }))
                        .child(ui::icon("message-circle", 16., Theme::ink()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(stage) = this.stage.as_mut() {
                                stage.chat_open = !stage.chat_open;
                                cx.notify();
                            }
                        })),
                )
                .child(div().w(px(1.)).h(px(20.)).ml(px(2.)).bg(Theme::line()).opacity(0.6))
                .into_any_element(),
        )
    }

    /// Under the header: the tiles and the control bar, and the room's chat on the right.
    pub(super) fn render_stage_body(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let stage = self.stage.as_ref()?;
        let people: Vec<VoiceParticipant> = self.rooms.get(&stage.channel_id).cloned().unwrap_or_default();
        let card_width = f32::from(self.chat_panel_width(window)) - 2.;
        let chat_width = if stage.chat_open { (card_width * 0.3).clamp(300., 440.) } else { 0. };
        let stage_width = card_width - chat_width;
        // Less the control bar: 126px in Full, 77px for Simple's big buttons.
        let call_pos = if self.simple() { "bottom".to_string() } else { self.layout_text("callBar", "bottom") };
        let call_pos = call_pos.as_str();
        let call_side = call_pos == "left" || call_pos == "right";
        let bar_height = if self.simple() { 77. } else if call_side { 0. } else { 126. };
        let body_height = f32::from(window.viewport_size().height) - 10. - 1. - 73. - bar_height;

        // `.voice-grid`: one tile up to 720 wide, two side by side, else as many 220px+ columns as fit.
        let inner = stage_width - 40. - if call_side { 78. } else { 0. };
        let gap = 16.;
        // voice-stage.tsx videoTiles: each remote camera and screen share is a tile of its own, before
        // the people (in the order they sit).
        let mut videos: Vec<(String, bool, String)> = Vec::new();
        for person in &people {
            let identity = format!("{}|{}", person.id, person.connection_id);
            // videoAllowedFrom: a stage audience seat has no floor, so its video is dropped here.
            if person.speak_allowed == Some(false) {
                continue;
            }
            for screen in [false, true] {
                // A screen share is a tile from the moment it is offered (to tune in to).
                if self.videos.contains_key(&(identity.clone(), screen)) || (screen && self.offered_screens.contains(&identity)) {
                    let me = self.connection_id.as_deref() == Some(person.connection_id.as_str());
                    let who = if me { crate::i18n::t("voiceStage.you") } else { person.name().to_string() };
                    videos.push((identity.clone(), screen, format!("{who} · {}", if screen { "screen" } else { "camera" })));
                }
            }
        }
        // The room's watch party is a tile too, after the cameras and shares (voice-stage.tsx videoTiles).
        let watch_on = self.watch_on_stage();
        let n = (people.len() + videos.len() + usize::from(watch_on)).max(1);
        let (cols, tile_w) = match n {
            1 => (1, inner.clamp(280., 720.)),
            2 => (2, ((inner - gap) / 2.).max(220.)),
            _ => {
                let cols = (((inner + gap) / (220. + gap)).floor() as usize).max(1).min(n);
                (cols, (inner - gap * (cols as f32 - 1.)) / cols as f32)
            }
        };
        let tile_h = tile_w * 10. / 16.;
        let rows = n.div_ceil(cols);
        let grid_h = rows as f32 * tile_h + gap * (rows as f32 - 1.);
        let mut grid = div().flex().flex_col().gap(px(gap)).items_center();
        let mut all: Vec<AnyElement> = videos.iter().map(|(identity, screen, label)| self.render_video_tile(identity, *screen, label, tile_w, tile_h, window.scale_factor(), cx)).collect();
        if watch_on {
            all.push(self.render_watch_tile(tile_w, tile_h));
        }
        all.extend(people.iter().map(|p| self.render_tile(p, tile_w, tile_h, window, cx)));
        let mut tiles_iter = all.into_iter().peekable();
        while tiles_iter.peek().is_some() {
            let row: Vec<_> = tiles_iter.by_ref().take(cols).collect();
            grid = grid.child(div().flex().gap(px(gap)).children(row));
        }
        // A focused video: large, with every tile in the film strip under it.
        let focused = stage.focused.clone().filter(|key| self.videos.contains_key(key) || (key.0 == super::watch::WATCH_KEY && watch_on));
        if let Some(key) = focused {
            let bar = if self.simple() {
                div().flex_none().w(px(stage_width)).flex().justify_center().child(self.render_simple_call_buttons(true, window, cx)).into_any_element()
            } else {
                div().flex_none().w(px(stage_width)).flex().flex_col().children(self.render_widget_area("call", window, cx)).when(call_pos == "bottom" || call_pos == "top", |d| if call_pos == "top" { d.flex_col_reverse().child(self.render_stage_bar(stage_width, cx)) } else { d.child(self.render_stage_bar(stage_width, cx)) }).into_any_element()
            };
            let height = f32::from(window.viewport_size().height) - 10. - 1. - 73. - if self.simple() { 77. } else { 126. } - 40.;
            let focus = self.render_focus(&key, &videos, &people, inner, height, cx);
            let overlay = (call_side && !self.simple()).then(|| self.render_stage_bar(stage_width, cx));
            let (bar_top, bar_bottom) = if call_pos == "top" { (Some(bar), None) } else { (None, Some(bar)) };
            let left = div().relative().w(px(stage_width)).h_full().flex().flex_col().children(self.render_recording(window, cx)).children(bar_top).children(self.render_important_banner(&stage.channel_id, cx)).child(div().flex_1().min_h_0().p(px(20.)).pl(px(if call_pos == "left" { 78. } else { 20. })).pr(px(if call_pos == "right" { 78. } else { 20. })).child(focus)).children(self.render_soundboard(stage_width, window, cx)).children(bar_bottom).children(overlay);
            let mut split = div().flex_1().min_h_0().flex().child(left);
            if stage.chat_open {
                split = split.child(self.render_voice_chat(stage, chat_width, cx));
            }
            return Some(split.into_any_element());
        }
        // Room Activities: a running one takes the stage over; the picker sits across its top at 68%
        // of the stage's height (280 to 760).
        let stage_total = f32::from(window.viewport_size().height) - 10. - 1. - 73.;
        let takeover = self.activity_takeover();
        let picker = if takeover { None } else { self.render_activities(Some((stage_total * 0.68).clamp(280., 760.))) };
        let tiles = if takeover {
            // The people fold away behind a pill above the call buttons (`.activity-people-pill`).
            let people_open = self.activities.people_open;
            let vh = f32::from(window.viewport_size().height);
            let count = people.len();
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .children(self.render_activities(None))
                .when(people_open, |d| {
                    d.child(
                        div()
                            .id("takeover-people")
                            .flex_none()
                            .max_h(px(190f32.min(vh * 0.3)))
                            .overflow_y_scroll()
                            .px(px(12.))
                            .py(px(8.))
                            .border_t_1()
                            .border_color(Theme::line())
                            .bg(Theme::panel())
                            .child(div().flex().justify_center().child(grid)),
                    )
                })
                .child(
                    div().flex_none().flex().justify_center().child(
                        div()
                            .id("people-pill")
                            .mt(px(6.))
                            .mb(px(2.))
                            .h(px(28.))
                            .px(px(12.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgba(0xfff4e11f))
                            .bg(rgb(0x1a1917))
                            .hover(|s| s.bg(rgb(0x23211e)))
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xe6e0d4))
                            .cursor_pointer()
                            .tooltip(ui::tooltip(if people_open { "Hide people" } else { "Show people in the call" }))
                            .child(ui::icon(if people_open { "chevron-down" } else { "chevron-up" }, 14., rgb(0xe6e0d4)))
                            .child(ui::icon("users", 15., rgb(0xe6e0d4)))
                            .child(count.to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.activities.people_open = !this.activities.people_open;
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element()
        } else if stage.view == "table" {
            self.render_table_view(&people, stage_width, window)
        } else {
            div()
                .id("stage-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(20.))
                .child(div().pt(px(((body_height - 40. - grid_h) / 2.).max(0.))).pl(px(if call_pos == "left" { 78. } else { 0. })).pr(px(if call_pos == "right" { 78. } else { 0. })).child(grid))
                .into_any_element()
        };

        // Simple: the five big labelled buttons, 520px wide in the middle at the bottom.
        let bar = if self.simple() {
            div().flex_none().w(px(stage_width)).flex().justify_center().child(self.render_simple_call_buttons(true, window, cx)).into_any_element()
        } else {
            div().flex_none().w(px(stage_width)).flex().flex_col().children(self.render_widget_area("call", window, cx)).when(call_pos == "bottom" || call_pos == "top", |d| if call_pos == "top" { d.flex_col_reverse().child(self.render_stage_bar(stage_width, cx)) } else { d.child(self.render_stage_bar(stage_width, cx)) }).into_any_element()
        };
        // The Living Room covers the stage above the call bar (`.living-room`, inset 0, under the bar).
        let overlay = (call_side && !self.simple()).then(|| self.render_stage_bar(stage_width, cx));
        let (bar_top, bar_bottom) = if call_pos == "top" { (Some(bar), None) } else { (None, Some(bar)) };
        let living = self.render_living_room();
        let in_room = living.is_some();
        let left = div()
            .relative()
            .w(px(stage_width))
            .h_full()
            .flex()
            .flex_col()
            .children(self.render_recording(window, cx))
            .children(bar_top)
            .when(!in_room, |d| d.children(self.render_whisper_banner(cx)).children(self.render_important_banner(&stage.channel_id, cx)).children(self.render_battlemap(stage_total)).children(picker).child(tiles))
            .children(living)
            .children(self.render_soundboard(stage_width, window, cx))
            .children(bar_bottom)
            .children(overlay)
            // DiceOverlay, LiveCaptionsOverlay, QaBanner and QaPanel, over the stage.
            .children(self.dice_area())
            .children(self.render_captions(stage_width))
            .children(self.render_qa_banner())
            .children(self.render_qa_panel(cx));
        let mut split = div().flex_1().min_h_0().flex().child(left);
        if stage.chat_open {
            split = split.child(self.render_voice_chat(stage, chat_width, cx));
        }
        Some(split.into_any_element())
    }

    /// `figure.stage-tile.video-tile`: the picture contained on black inside a 2px edge, and the
    /// "Name · camera" caption with its live dot.
    fn render_video_tile(&self, identity: &str, screen: bool, label: &str, w: f32, h: f32, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        let picture = self.videos.get(&(identity.to_string(), screen)).cloned();
        let key = (identity.to_string(), screen);
        // `.stream-tunein`: a screen share not yet tuned in to asks first.
        let mine = self.connection_id.as_deref().is_some_and(|c| identity.ends_with(&format!("|{c}")));
        let tune_in = screen && !mine && !self.tuned_screens.contains(identity) && !identity.is_empty();
        if tune_in {
            let name = label.trim_end_matches(" · screen").to_string();
            let who = identity.to_string();
            return div()
                .id(SharedString::from(format!("video-{identity}-{screen}")))
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(h))
                .rounded(px(16.))
                .bg(rgb(0xccc8d8))
                .border_2()
                .border_color(gpui::transparent_black())
                .child(
                    div()
                        .relative()
                        .size_full()
                        .rounded(px(14.))
                        .overflow_hidden()
                        .bg(gpui::black())
                        .cursor_pointer()
                        // `.stream-tunein-blank`: a dark glow and the red monitor.
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .opacity(0.8)
                                .children(
                                    crate::cssbg::picture("radial-gradient(circle at 50% 40%, #2b2d31, #111214)", w - 4., h - 4., 0., scale)
                                        .map(|bg| gpui::img(gpui::ImageSource::Render(bg)).absolute().top_0().left_0().w(px(w - 4.)).h(px(h - 4.))),
                                )
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(ui::icon("monitor", 40., rgb(0xed4245))),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .p(px(16.))
                                .bg(gpui::hsla(0., 0., 0., 0.3))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(14.))
                                .child(div().max_w(px(w * 0.9)).text_center().text_size(px(16.)).line_height(px(20.8)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(format!("Do you want to see {name}'s screen share?")))
                                .child(div().px(px(28.)).py(px(8.)).rounded_full().bg(gpui::white()).text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::EXTRA_BOLD).text_color(gpui::black()).child("Go Ahead")),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(12.))
                                .bottom(px(10.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .max_w(px(w - 4. - 24.))
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xfecdd3))
                                .child(div().flex_none().size(px(8.)).rounded_full().bg(rgb(0xf43f5e)))
                                .child(div().min_w_0().truncate().child(label.to_string())),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tuned_screens.insert(who.clone());
                    this.send_watching();
                    this.voice.send(crate::voice::VoiceCmd::Watch(who.clone(), true));
                    cx.notify();
                }))
                .into_any_element();
        }
        let hidden = self.stage.as_ref().is_some_and(|s| s.hidden.contains(&key));
        let hide_key = key.clone();
        div()
            .id(SharedString::from(format!("video-{identity}-{screen}")))
            .group("video-tile")
            .when(!hidden, |d| d.cursor_pointer().tooltip(ui::tooltip("Click to focus")))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(stage) = this.stage.as_mut() {
                    if !stage.hidden.contains(&key) {
                        stage.focused = Some(key.clone());
                    }
                    cx.notify();
                }
            }))
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .rounded(px(16.))
            .bg(rgb(0xccc8d8))
            .border_2()
            .border_color(gpui::transparent_black())
            .shadow(vec![
                gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: gpui::point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.) },
                gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: gpui::point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.) },
            ])
            .child(
                div()
                    .size_full()
                    .rounded(px(14.))
                    .overflow_hidden()
                    .bg(gpui::black())
                    .when(!hidden, |d| d.children(picture.map(|p| gpui::img(gpui::ImageSource::Render(p)).size_full().object_fit(gpui::ObjectFit::Contain))))
                    // `.video-hidden-placeholder`: what is there once it is hidden.
                    .when(hidden, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(crate::theme::mix(Theme::panel(), 0.92, gpui::black()))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(4.))
                                .text_size(px(13.))
                                .line_height(px(19.5))
                                .text_color(Theme::muted())
                                .child(ui::icon("eye-off", 22., Theme::muted()))
                                .child(if screen { "Screen share hidden" } else { "Camera hidden" })
                                .child(div().text_size(px(11.)).line_height(px(16.5)).opacity(0.8).child("Not using your data")),
                        )
                    }),
            )
            // `.video-hide-btn`: top right, on hover (always while hidden).
            .when(!mine, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("hide-{identity}-{screen}")))
                        .absolute()
                        .top(px(8.))
                        .right(px(8.))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded_full()
                        .bg(gpui::hsla(0., 0., 0., 0.55))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(11.))
                        .line_height(px(16.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .cursor_pointer()
                        .opacity(if hidden { 1. } else { 0. })
                        .group_hover("video-tile", |s| s.opacity(1.))
                        .tooltip(ui::tooltip(if hidden { format!("Show this {} again", if screen { "screen share" } else { "camera" }) } else { format!("Stop receiving this {} (saves data)", if screen { "screen share" } else { "camera" }) }))
                        .child(ui::icon(if hidden { "eye" } else { "eye-off" }, 14., gpui::white()))
                        .child(if hidden { "Show" } else { "Hide" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.hide_video(hide_key.clone(), !hidden, cx);
                        })),
                )
            })
            .child(
                div().absolute().left(px(10.)).bottom(px(10.)).child(
                    div()
                        .px(px(10.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(gpui::hsla(0., 0., 0., 0.5))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(
                            div().size(px(8.)).rounded_full().bg(rgb(0xf59e6e)).shadow(vec![gpui::BoxShadow {
                                color: Hsla::from(rgb(0xf59e6e)).opacity(0.3),
                                offset: gpui::point(px(0.), px(0.)),
                                blur_radius: px(0.),
                                spread_radius: px(3.),
                            }]),
                        )
                        .child(div().opacity(0.9).child(label.to_string())),
                ),
            )
            .into_any_element()
    }

    /// `.voice-focus`: the focused picture on black (click it to go back to the grid), the bar
    /// with LIVE, whose it is, who is watching and full screen while the mouse is on it, the
    /// streamer's name at the bottom left, and the film strip of every tile under it.
    fn render_focus(&self, key: &(String, bool), videos: &[(String, bool, String)], people: &[VoiceParticipant], width: f32, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let white: Hsla = gpui::white().into();
        let red = rgb(0xed4245);
        let theater = self.stage.as_ref().is_some_and(|s| s.theater);
        let main_h = if theater { height } else { height - 100. - 12. };
        let is_watch = key.0 == super::watch::WATCH_KEY;
        let main = self.focus_main(key, people, width, main_h, false, cx);
        // `.voice-filmstrip`: 135x88 tiles, 10px apart.
        let mut strip = div().flex_none().mt(px(12.)).px(px(2.)).py(px(6.)).flex().gap(px(10.));
        for (identity, screen, _) in videos {
            let k = (identity.clone(), *screen);
            let active = &k == key;
            let who = people.iter().find(|p| identity.ends_with(&format!("|{}", p.connection_id))).map(|p| p.name().to_string()).unwrap_or_default();
            let picture = self.videos.get(&k).cloned();
            strip = strip.child(
                div()
                    .id(SharedString::from(format!("film-{identity}-{screen}")))
                    .relative()
                    .flex_none()
                    .w(px(135.))
                    .h(px(88.))
                    .rounded(px(10.))
                    .bg(rgb(0x1a1628))
                    .border_2()
                    .border_color(if active { Theme::lavender().into() } else { Hsla::from(rgba(0xffffff12)) })
                    .when(active, |d| d.shadow(vec![gpui::BoxShadow { color: Hsla::from(Theme::lavender()).opacity(0.25), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(3.) }]))
                    .overflow_hidden()
                    .cursor_pointer()
                    .child(div().size_full().bg(gpui::black()).children(picture.map(|p| gpui::img(gpui::ImageSource::Render(p)).size_full().object_fit(gpui::ObjectFit::Cover))))
                    .child(div().absolute().top(px(6.)).right(px(6.)).px(px(5.)).py(px(1.)).rounded(px(3.)).bg(red).text_size(px(9.)).line_height(px(13.5)).font_weight(FontWeight::BLACK).text_color(gpui::white()).child(String::from("LIVE")))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .px(px(6.))
                            .py(px(4.))
                            .bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.), 0.), gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.88), 1.)))
                            .flex()
                            .justify_center()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(11.))
                            .line_height(px(16.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui::white())
                            .child(ui::icon("monitor", 11., gpui::white()))
                            .child(div().truncate().child(who)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(stage) = this.stage.as_mut() {
                            stage.focused = Some(k.clone());
                            cx.notify();
                        }
                    })),
            );
        }
        // The watch party's own tile in the strip: a compact copy with no second player.
        if self.watch_on_stage() {
            let title = self.watch_title();
            let count = self.watch.rooms.get(&self.stage.as_ref().map(|s| s.channel_id.clone()).unwrap_or_default()).map(|w| w["viewers"].as_array().map_or(0, |v| v.len())).unwrap_or(0);
            strip = strip.child(
                div()
                    .id("film-watch")
                    .relative()
                    .flex_none()
                    .w(px(135.))
                    .h(px(88.))
                    .rounded(px(10.))
                    .bg(rgb(0x1a1628))
                    .border_2()
                    .border_color(if is_watch { Theme::lavender().into() } else { Hsla::from(rgba(0xffffff12)) })
                    .when(is_watch, |d| d.shadow(vec![gpui::BoxShadow { color: Hsla::from(Theme::lavender()).opacity(0.25), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(3.) }]))
                    .overflow_hidden()
                    .cursor_pointer()
                    .child(div().size_full().bg(gpui::black()).flex().items_center().justify_center().child(ui::icon("film", 22., white.opacity(0.5))))
                    .child(div().absolute().top(px(6.)).right(px(6.)).px(px(5.)).py(px(1.)).rounded(px(3.)).bg(red).text_size(px(9.)).line_height(px(13.5)).font_weight(FontWeight::BLACK).text_color(gpui::white()).child(String::from("LIVE")))
                    .child(div().absolute().top(px(6.)).left(px(6.)).px(px(5.)).py(px(1.)).rounded_full().bg(gpui::hsla(0., 0., 0., 0.55)).flex().items_center().gap(px(3.)).text_size(px(10.)).text_color(gpui::white()).child(ui::icon("eye", 10., gpui::white())).child(count.to_string()))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .px(px(6.))
                            .py(px(4.))
                            .bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.), 0.), gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.88), 1.)))
                            .flex()
                            .justify_center()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(11.))
                            .line_height(px(16.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui::white())
                            .child(ui::icon("monitor", 11., gpui::white()))
                            .child(div().truncate().child(title)),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(stage) = this.stage.as_mut() {
                            stage.focused = Some((super::watch::WATCH_KEY.to_string(), false));
                            cx.notify();
                        }
                    })),
            );
        }
        for person in people {
            let me = self.connection_id.as_deref() == Some(person.connection_id.as_str());
            let elapsed = ((self.hub_now() - person.joined_at) / 1000.).max(0.) as u64;
            strip = strip.child(
                div()
                    .flex_none()
                    .w(px(135.))
                    .h(px(88.))
                    .rounded(px(10.))
                    .bg(rgb(0x1a1628))
                    .border_2()
                    .border_color(rgba(0xffffff12))
                    .px(px(8.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().mt(px(-2.5)).child(ui::avatar_with(self.picture(&person.avatar_url), &person.avatar, &person.color, person.name(), 44., 16., FontWeight::NORMAL, Theme::ink().into())))
                    .child(div().mt(px(6.)).max_w_full().truncate().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(if me { crate::i18n::t("voiceStage.you").to_string() } else { person.name().to_string() }))
                    .child(div().mt(px(6.)).text_size(px(11.)).line_height(px(16.5)).text_color(Theme::ink()).opacity(0.8).child(super::sidebar::duration(elapsed))),
            );
        }
        div().w(px(width)).flex().flex_col().child(main).when(!theater, |d| d.child(strip)).into_any_element()
    }

    /// The focused tile's picture, its bar and its name: in the stage, or over the whole window (full).
    pub(super) fn focus_main(&self, key: &(String, bool), people: &[VoiceParticipant], width: f32, main_h: f32, full: bool, cx: &mut Context<Self>) -> AnyElement {
        if key.0 == super::watch::WATCH_KEY {
            return self.render_watch_focus(width, main_h, full);
        }
        let picture = self.videos.get(key).cloned();
        let connection = key.0.split('|').nth(1).unwrap_or("");
        let person = people.iter().find(|p| p.connection_id == connection);
        let name = person.map(|p| p.name().to_string()).unwrap_or_default();
        let white: Hsla = gpui::white().into();
        let red = rgb(0xed4245);
        let small_button = |id: &'static str, glyph: &'static str| {
            div()
                .id(id)
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .bg(white.opacity(0.15))
                .child(ui::icon(glyph, 15., gpui::white()))
        };
        // The connection pill (`Activity` and the round trip, green / amber / rose) opens the connection card.
        let ping = crate::voice::PING_MS.load(std::sync::atomic::Ordering::Relaxed);
        let loss = crate::voice::LOSS_X10.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.;
        let quality: Hsla = if ping > 250 || loss > 10. { rgb(0xfb7185).into() } else if ping > 100 || loss > 3. { rgb(0xfbbf24).into() } else { rgb(0x34d399).into() };
        let conn_open = self.extras.conn.open && self.extras.conn.below;
        let latency_pill = div()
            .relative()
            .child(
                div()
                    .id("focus-latency")
                    .px(px(10.))
                    .py(px(4.))
                    .rounded_full()
                    .bg(gpui::hsla(0., 0., 0., if conn_open { 0.75 } else { 0.5 }))
                    .border_1()
                    .border_color(white.opacity(0.1))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .font_family(crate::theme::MONO_FONT)
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(gpui::white())
                    .cursor_pointer()
                    .tooltip(ui::tooltip("Stream Connection & Latency"))
                    .child(ui::icon("activity", 13., quality))
                    .child(if ping > 0 { format!("{ping}ms") } else { "\u{2014}".to_string() })
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.extras.conn.below = true;
                        this.conn_modal_toggle(cx);
                    })),
            )
            .children(self.render_conn_modal(true, cx));
        // Stop receiving this video (a remote camera or screen share).
        let mine = self.connection_id.as_deref().is_some_and(|c| key.0.ends_with(&format!("|{c}")));
        let hide_key = key.clone();
        let hide_button = (!mine).then(|| {
            small_button("focus-hide", "eye-off").tooltip(ui::tooltip("Stop receiving this video (saves data)")).cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.hide_video(hide_key.clone(), true, cx);
            }))
        });
        let theater_on = self.stage.as_ref().is_some_and(|s| s.theater);
        let theater_button = (!full).then(|| {
            small_button("focus-theater", "users")
                .when(theater_on, |d| d.bg(white.opacity(0.34)))
                .tooltip(ui::tooltip(if theater_on { "Show people" } else { "Hide people" }))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_theater(cx);
                }))
        });
        let full_button = small_button("focus-full", if full { "minimize-2" } else { "maximize-2" }).cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.toggle_stage_full(cx);
        }));
        let main = div()
            .id("voice-focus-main")
            .group("voice-focus-main")
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(main_h))
            .rounded(px(14.))
            .bg(gpui::black())
            .border_1()
            .border_color(rgba(0xffffff12))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.45), offset: gpui::point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.) }])
            .overflow_hidden()
            .cursor_pointer()
            .tooltip(ui::tooltip("Click to return to the grid"))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(stage) = this.stage.as_mut() {
                    if !stage.full {
                        stage.focused = None;
                    }
                    cx.notify();
                }
            }))
            .children(picture.map(|p| gpui::img(gpui::ImageSource::Render(p)).size_full().object_fit(gpui::ObjectFit::Contain)))
            .child(
                div()
                    .absolute()
                    .top(px(11.))
                    .right(px(15.))
                    .opacity(0.)
                    .group_hover("voice-focus-main", |s| s.opacity(1.))
                    .px(px(12.))
                    .py(px(6.))
                    .rounded_full()
                    .bg(gpui::hsla(0., 0., 0., 0.65))
                    .border_1()
                    .border_color(white.opacity(0.1))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui::white())
                    .child(div().px(px(6.)).py(px(2.)).rounded(px(4.)).bg(red).text_size(px(10.)).line_height(px(10.)).font_weight(FontWeight::BLACK).child(String::from("LIVE")))
                    .child(div().max_w(px(200.)).truncate().child(tv("voiceStage.screenShare", &[("name", &(name).to_string())])))
                    .child(small_button("focus-viewers", "users"))
                    .child(latency_pill)
                    .children(hide_button)
                    .children(theater_button)
                    .child(full_button),
            )
            .child(
                div()
                    .absolute()
                    .left(px(16.))
                    .bottom(px(11.))
                    .opacity(0.)
                    .group_hover("voice-focus-main", |s| s.opacity(1.))
                    .px(px(14.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .bg(gpui::hsla(0., 0., 0., 0.78))
                    .border_1()
                    .border_color(white.opacity(0.12))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .line_height(px(19.5))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(gpui::white())
                    .child(ui::icon("monitor", 14., white.opacity(0.9)))
                    .child(name.clone()),
            )
            .into_any_element();
        main
    }

    /// `.voice-table-scene`: everyone seated evenly round a table (stage-body.tsx, viewMode "table").
    fn render_table_view(&self, people: &[VoiceParticipant], stage_width: f32, window: &Window) -> AnyElement {
        let vh = f32::from(window.viewport_size().height);
        let vw = f32::from(window.viewport_size().width);
        let size = 460f32.min(vw * 0.8).min(vh * 0.58);
        let _ = stage_width;
        let lavender: Hsla = Theme::lavender().into();
        let muted: Hsla = Theme::muted().into();
        let mut wrapper = div()
            .relative()
            .flex_none()
            .size(px(size))
            .child(
                // `.voice-table-ring`: 20px in, dashed; the surface 44% of it in the middle.
                div()
                    .absolute()
                    .top(px(20.))
                    .left(px(20.))
                    .size(px(size - 40.))
                    .rounded_full()
                    .border_2()
                    .border_dashed()
                    .border_color(lavender.opacity(0.16))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .relative()
                            .size(px((size - 44.) * 0.44))
                            .rounded_full()
                            // radial-gradient(circle, var(--surface-2) 0%, var(--panel) 85%)
                            .child({
                                let css = |c: gpui::Rgba| format!("rgba({}, {}, {}, {})", (c.r * 255.).round(), (c.g * 255.).round(), (c.b * 255.).round(), c.a);
                                ui::css_background(ui::css_static(format!("radial-gradient(circle, {} 0%, {} 85%)", css(Theme::card()), css(Theme::panel()))), (size - 44.) * 0.22)
                            })
                            .border_2()
                            .border_color(lavender.opacity(0.22))
                            .shadow(vec![gpui::BoxShadow { color: lavender.opacity(0.1), offset: gpui::point(px(0.), px(0.)), blur_radius: px(30.), spread_radius: px(0.) }]),
                    ),
            );
        let count = people.len().max(1) as f32;
        for (i, p) in people.iter().enumerate() {
            let identity = format!("{}|{}", p.id, p.connection_id);
            let speaking = self.call.as_ref().is_some_and(|c| c.speaking.contains(&identity));
            let me = self.connection_id.as_deref() == Some(p.connection_id.as_str());
            let angle = (i as f32 / count) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let (cx_, cy_) = (size * (0.5 + angle.cos() * 0.42), size * (0.5 + angle.sin() * 0.42));
            let elapsed = ((self.hub_now() - p.joined_at) / 1000.).max(0.) as u64;
            let avatar_size = if speaking { 58. * 1.06 } else { 58. };
            let seat = div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .size(px(avatar_size))
                        .rounded_full()
                        .border(px(2.5))
                        .border_color(if speaking { gpui::rgb(0x4ade80).into() } else { Hsla::transparent_black() })
                        .shadow(if speaking {
                            vec![gpui::BoxShadow { color: gpui::hsla(142. / 360., 0.69, 0.58, 0.5), offset: gpui::point(px(0.), px(0.)), blur_radius: px(16.), spread_radius: px(0.) }]
                        } else {
                            vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.4), offset: gpui::point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(0.) }]
                        })
                        .overflow_hidden()
                        .child(ui::avatar_with(self.picture(&p.avatar_url), &p.avatar, &p.color, p.name(), avatar_size - 5., 16., FontWeight::EXTRA_BOLD, gpui::white().into())),
                )
                .child(
                    div()
                        .max_w(px(100.))
                        .px(px(8.))
                        .py(px(2.))
                        .rounded_full()
                        .bg(Hsla::from(Theme::paper()).opacity(0.85))
                        .border_1()
                        .border_color(Theme::line())
                        .text_size(px(11.))
                        .line_height(px(16.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(Theme::ink())
                        .truncate()
                        .child(if me { crate::i18n::t("voiceStage.you").to_string() } else { p.name().to_string() }),
                )
                .child(div().text_size(px(10.)).line_height(px(15.)).text_color(muted).opacity(0.8).child(super::sidebar::duration(elapsed)))
                .when(speaking, |d| d.child(div().text_size(px(10.)).font_weight(FontWeight::BOLD).text_color(lavender).child("speaking")));
            // translate(-50%, -50%) round the seat's spot: placed by its centre.
            wrapper = wrapper.child(div().absolute().left(px(cx_ - 60.)).top(px(cy_ - 60.)).w(px(120.)).h(px(120.)).flex().items_center().justify_center().child(seat));
        }
        div()
            .id("stage-body")
            .flex_1()
            .min_h_0()
            .p(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .overflow_hidden()
            .child(ui::tracked(window, &crate::i18n::Upper::upper(&crate::i18n::t("voiceStage.voiceTable")), 11., FontWeight::EXTRA_BOLD, 11. * 0.14, 16.5, 400.).mb(px(44.)).text_color(muted))
            .child(wrapper)
            .child(
                div()
                    .mt(px(44.))
                    .max_w(px(420.))
                    .text_center()
                    .text_size(px(12.))
                    .text_color(muted)
                    .child("Everyone at the table hears each other equally. Move away to create distance."),
            )
            .into_any_element()
    }

    fn render_tile(&self, person: &VoiceParticipant, w: f32, h: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let identity = format!("{}|{}", person.id, person.connection_id);
        let speaking = self.call.as_ref().is_some_and(|c| c.speaking.contains(&identity));
        let me = self.connection_id.as_deref() == Some(person.connection_id.as_str());
        let elapsed = ((self.hub_now() - person.joined_at) / 1000.).max(0.) as u64;
        let face = ui::avatar_with(self.picture(&person.avatar_url), &person.avatar, &person.color, person.name(), 88., 34., FontWeight::BOLD, rgb(0x1c1c22).into());
        let name = if me { crate::i18n::t("voiceStage.you").to_string() } else { person.name().to_string() };
        let style = if me { None } else { self.name_style(&person.id) };
        // The ear: hold to whisper to this person (whisper.rs).
        let ear = (!me && !person.bot && self.call.is_some()).then(|| self.whisper_ear(&person.connection_id, cx));
        let whispers_me = self.whispered_by(&person.connection_id);
        let tile = div()
            .id(SharedString::from(format!("tile-{}", person.connection_id)))
            .relative()
            .w(px(w))
            .h(px(h))
            .rounded(px(16.))
            .bg(Theme::card())
            .border_1()
            .border_color(if speaking { rgb(0x23a55a).into() } else { Hsla::from(rgba(0xffffff12)) })
            .shadow(vec![
                gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: gpui::point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.) },
                gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: gpui::point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.) },
            ])
            .flex()
            .items_center()
            .justify_center()
            // The soft accent glow behind the avatar.
            .children(
                crate::cssbg::picture("radial-gradient(70% 80% at 50% 42%, rgba(167, 139, 250, 0.16), transparent 70%)", w - 2., h - 2., 15., window.scale_factor())
                    .map(|glow| gpui::img(gpui::ImageSource::Render(glow)).absolute().top_0().left_0().w(px(w - 2.)).h(px(h - 2.))),
            )
            .child(face)
            .child(
                // `figcaption`: 10px in from the tile's bottom-left corner.
                div().absolute().left(px(10.)).right(px(10.)).bottom(px(10.)).flex().justify_start().child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(Hsla::from(rgb(0x1a1628)).opacity(0.85))
                        .border_1()
                        .border_color(rgba(0xffffff12))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Theme::ink())
                        .child(crate::names::styled_name(&name, style.as_ref(), 13., FontWeight::SEMIBOLD, Theme::ink().into(), window, cx))
                        .when(person.muted || person.deafened, |d| {
                            d.child(ui::icon(if person.deafened { "headphone-off" } else { "mic-off" }, 12., Theme::badge()))
                        })
                        .child(div().text_size(px(11.)).line_height(px(16.5)).opacity(0.8).child(super::sidebar::duration(elapsed)))
                        .when(whispers_me, |d| d.child(div().flex().items_center().gap(px(4.)).child(ui::icon("ear", 13., Theme::ink())).child("Whispering to you")))
                        .children(ear),
                ),
            );
        if speaking {
            // speakingPulse: a green ring breathing between 2px and 5px every 1.4s.
            tile.with_animation(
                SharedString::from(format!("pulse-{}", person.connection_id)),
                gpui::Animation::new(std::time::Duration::from_millis(1400)).repeat(),
                |d, t| {
                    let k = 1. - (2. * t - 1.).abs();
                    d.shadow(vec![
                        gpui::BoxShadow { color: Hsla::from(rgb(0x23a55a)).opacity(0.6 + 0.3 * k), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2. + 3. * k) },
                        gpui::BoxShadow { color: Hsla::from(rgb(0x23a55a)).opacity(0.4 + 0.3 * k), offset: gpui::point(px(0.), px(0.)), blur_radius: px(12. + 12. * k), spread_radius: px(0.) },
                    ])
                },
            )
            .into_any_element()
        } else {
            tile.into_any_element()
        }
    }

    /// `.voice-ctrls-centered`: the control buttons in a floating card, wrapping onto two rows.
    /// `.voice-important-banner`: who is speaking important (you: with Finish).
    fn render_important_banner(&self, room: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let people = self.rooms.get(room)?;
        let speaking: Vec<&VoiceParticipant> = people.iter().filter(|p| p.important && !p.muted && !p.server_muted).collect();
        if speaking.is_empty() {
            return None;
        }
        let me_on = speaking.iter().any(|p| Some(&p.connection_id) == self.connection_id.as_ref());
        let names = speaking.iter().map(|p| if Some(&p.connection_id) == self.connection_id.as_ref() { crate::i18n::t("voiceStage.you").to_string() } else { p.name().to_string() }).collect::<Vec<_>>().join(", ");
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(18.))
                .py(px(10.))
                .bg(Theme::lavender_soft())
                .text_color(Theme::lavender())
                .text_size(px(12.))
                .line_height(px(18.))
                .child(ui::icon("megaphone", 16., Theme::lavender()))
                .child(format!("{names} · speaking important"))
                .when(me_on, |d| {
                    d.child(
                        div()
                            .id("important-finish")
                            .ml_auto()
                            .font_weight(gpui::FontWeight::BOLD)
                            .underline()
                            .cursor_pointer()
                            .child(String::from("Finish"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.hub.send(serde_json::json!({ "t": "voice-state", "important": false }));
                                cx.notify();
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_stage_bar(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        // Customize → Düzen: the bar along a side is a column of smaller buttons.
        let side = matches!(self.layout_text("callBar", "bottom").as_str(), "left" | "right");
        let (btn, btn_r) = if side { (38., 12.) } else { (44., 14.) };
        let button = |id: &'static str, name: &'static str| {
            div()
                .id(id)
                .relative()
                .size(px(btn))
                .flex_none()
                .rounded(px(btn_r))
                .bg(Theme::card())
                .border_1()
                .border_color(Hsla::from(Theme::lavender()).opacity(0.12))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(Theme::lavender_soft()))
                .child(ui::icon(name, if matches!(name, "external-link" | "maximize-2") { 17. } else { 18. }, Theme::ink()))
        };
        let off = |d: gpui::Stateful<gpui::Div>| d.bg(rgba(0xf8717126)).border_color(rgba(0xf871714d));
        let divider = || if side { div().flex_none().w(px(22.)).h(px(1.)).my(px(3.)) } else { div().flex_none().w(px(1.)).h(px(24.)).mx(px(4.)) }.bg(Hsla::from(Theme::lavender()).opacity(0.15));
        let muted = self.muted;
        let deafened = self.deafened;
        // Your own seat, as the hub echoes it back.
        let own = self.call.as_ref().and_then(|c| self.rooms.get(&c.channel_id)).and_then(|people| people.iter().find(|p| Some(&p.connection_id) == self.connection_id.as_ref())).cloned();
        // Customize → Düğmeler: every button with its id; the order, the hidden ones and the dividers
        // with nothing beside them follow the account's layout.
        let mut items: Vec<(&'static str, AnyElement)> = Vec::new();
        items.push(("table", button("sb-settings", "sliders-horizontal").into_any_element()));
        // The Living Room: a shared 3D room (shown while the module is on, or while you are in it).
        if self.living_room_button() {
            let on = self.living_room.open;
            items.push((
                "living",
                button("sb-seat", "armchair")
                    .when(on, |d| d.bg(Theme::lavender_muted()).border_color(Hsla::from(Theme::lavender()).opacity(0.35)))
                    .tooltip(ui::tooltip("Living Room: hang out in a shared 3D room, voices come from where people sit"))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_living_room(cx)))
                    .into_any_element(),
            ));
        }
        // Speak Important: listeners hear you louder and see the banner (not while muted).
        items.push(("important", {
            let can = !muted && !deafened && !self.forced_mutes.contains(&self.me.id);
            let on = own.as_ref().is_some_and(|p| p.important);
            button("sb-important", "megaphone")
                .when(on, |d| d.bg(Theme::lavender_muted()).border_color(Hsla::from(Theme::lavender()).opacity(0.35)))
                .when(!can, |d| d.opacity(0.5))
                .tooltip(ui::tooltip(t("voiceStage.speakImportant")))
                .when(can, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.hub.send(serde_json::json!({ "t": "voice-state", "important": !on }));
                        cx.notify();
                    }))
                })
                .into_any_element()
        }));
        // Priority Speaker, for those allowed it: everyone else is quieter while you talk.
        if own.as_ref().is_some_and(|p| p.priority_allowed) {
            let on = own.as_ref().is_some_and(|p| p.priority_speaker);
            items.push((
                "priority",
                button("sb-priority", "crown")
                    .when(on, |d| d.bg(Theme::lavender_muted()).border_color(Hsla::from(Theme::lavender()).opacity(0.35)))
                    .tooltip(ui::tooltip(t(if on { "priority.on" } else { "priority.toggle" })))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.hub.send(serde_json::json!({ "t": "voice-state", "prioritySpeaker": !on }));
                        cx.notify();
                    }))
                    .into_any_element(),
            ));
        }
        items.push(("sep1", divider().into_any_element()));
        items.push((
            "mute",
            button("sb-mic", if muted { "mic-off" } else { "mic" }).when(muted, off).on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))).into_any_element(),
        ));
        items.push((
            "deafen",
            button("sb-deafen", if deafened { "headphone-off" } else { "headphones" }).when(deafened, off).on_click(cx.listener(|this, _, _, cx| this.toggle_deafen(cx))).into_any_element(),
        ));
        items.push((
            "camera",
            {
                let locked = self.video_locked();
                let cam = self.share.camera;
                let blocked = locked && !cam;
                let tip = if cam { "voiceStage.turnCameraOff" } else if locked { "voiceStage.cameraStageOnly" } else { "voiceStage.turnCameraOn" };
                div()
                    .relative()
                    .child(
                        button("sb-camera", if cam { "video-off" } else { "video" })
                            .when(blocked, |d| d.opacity(0.5).cursor_default())
                            .tooltip(ui::tooltip(t(tip)))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_camera(cx))),
                    )
                    .child(self.render_camera_fx_button(cx))
                    .children(self.render_camera_fx(cx))
                    .into_any_element()
            },
        ));
        // The screen: stops a share, else the quality popover opens above it.
        items.push((
            "screen",
            {
                let locked = self.video_locked();
                let sharing = self.share.screen;
                let blocked = locked && !sharing;
                let tip = if sharing { "voiceStage.stopSharingScreen" } else if locked { "voiceStage.screenStageOnly" } else { "voiceStage.startScreenShare" };
                let muted = self.share.audio_muted;
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .child(
                        button("sb-screen", "monitor")
                            .when(blocked, |d| d.opacity(0.5).cursor_default())
                            .tooltip(ui::tooltip(t(tip)))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_screen(true, cx))),
                    )
                    // While you stream, its sound can be muted right here in the dock.
                    .when(sharing, |d| {
                        d.child(
                            div().ml(px(4.)).child(
                                button("sb-stream-audio", if muted { "volume-x" } else { "volume-2" })
                                    .when(muted, |d| d.bg(rgba(0xf59e0b1a)))
                                    .tooltip(ui::tooltip(t(if muted { "voiceStage.unmuteStreamAudio" } else { "voiceStage.muteStreamAudio" })))
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_screen_audio(cx))),
                            ),
                        )
                    })
                    .children(self.render_share_setup(cx))
                    .into_any_element()
            },
        ));
        items.push(("sep2", divider().into_any_element()));
        // Focus the first stream, or back to the grid.
        items.push(("focus", {
            let focused = self.stage.as_ref().and_then(|s| s.focused.clone()).filter(|k| self.videos.contains_key(k));
            button("sb-grid", "layout-grid")
                .tooltip(ui::tooltip(t(if focused.is_some() { "voiceStage.showGrid" } else { "voiceStage.focusStream" })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let first = this.videos.keys().next().cloned();
                    if let Some(stage) = this.stage.as_mut() {
                        stage.focused = if focused.is_some() { None } else { first };
                    }
                    cx.notify();
                }))
                .into_any_element()
        }));
        items.push((
            "activities",
            button("sb-games", "gamepad-2").tooltip(ui::tooltip(t("voiceStage.activities"))).on_click(cx.listener(|this, _, _, cx| this.toggle_activities(cx))).into_any_element(),
        ));
        items.push((
            "more",
            div()
                .relative()
                .child(button("sb-more", "more-horizontal").when(self.soundboard.more, |d| d.bg(Theme::lavender_soft())).on_click(cx.listener(|this, _, _, cx| this.toggle_stage_more(cx))))
                .children(self.render_stage_more(cx))
                .into_any_element(),
        ));
        items.push(("sep3", divider().into_any_element()));
        items.push((
            "leave",
            div()
                .id("sb-leave")
                .flex_none()
                .w(px(if side { 38. } else { 56. }))
                .h(px(btn))
                .rounded(px(btn_r))
                .bg(rgb(0xd93a3a))
                .border_1()
                .border_color(rgb(0xd93a3a))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0xef4444)))
                .tooltip(ui::tooltip(t("voiceStage.disconnect")))
                .child(ui::icon("phone-off", 18., gpui::white()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.leave_voice(cx);
                }))
                .into_any_element(),
        ));
        items.push(("sep4", divider().into_any_element()));
        items.push((
            "popout",
            button("sb-popout", "external-link")
                .tooltip(ui::tooltip(t("voiceStage.popout")))
                // chat-main.tsx onPopout: leave the stage, the floating preview takes over.
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_stage();
                    this.share.pip_dismissed = false;
                    cx.notify();
                }))
                .into_any_element(),
        ));
        items.push((
            "fullscreen",
            {
                let full = self.full_screen;
                button("sb-fullscreen", if full { "minimize-2" } else { "maximize-2" })
                    .tooltip(ui::tooltip(t(if full { "voiceStage.exitFullScreen" } else { "voiceStage.fullScreen" })))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.toggle_fullscreen();
                        this.full_screen = !this.full_screen;
                        cx.notify();
                    }))
            }
            .into_any_element(),
        ));
        let (order, hidden) = self.layout_toolbar("call");
        // A divider with nothing on one side of it (or another divider) is left out too.
        let is_sep = |id: &str| id.starts_with("sep");
        let mut idle: Vec<&str> = Vec::new();
        let (mut seen_button, mut pending): (bool, Option<&str>) = (false, None);
        for id in order.iter().filter(|i| !hidden.contains(*i)) {
            if is_sep(id) {
                if !seen_button || pending.is_some() { idle.push(id) } else { pending = Some(id) }
            } else {
                seen_button = true;
                pending = None;
            }
        }
        if let Some(id) = pending {
            idle.push(id);
        }
        let rank = |id: &str| order.iter().position(|o| o == id).unwrap_or(usize::MAX);
        items.retain(|(id, _)| !hidden.contains(*id) && !idle.contains(id));
        items.sort_by_key(|(id, _)| rank(id));
        // `.voice-ctrls-centered` is a centred flex-wrap row (gap 6, 20px each side): items go on until
        // the next one would not fit, then the bar wraps.
        let widths = |id: &str| if is_sep(id) { 9. } else if id == "leave" && !side { 56. } else { btn };
        let capacity = width - 24. - 40.;
        let mut rows: Vec<Vec<AnyElement>> = vec![Vec::new()];
        let mut used = 0.;
        for (id, el) in items {
            let w = widths(id);
            let first = rows.last().is_some_and(|r| r.is_empty());
            if !side && !first && used + 6. + w > capacity {
                rows.push(Vec::new());
                used = 0.;
            }
            used += if rows.last().is_some_and(|r| r.is_empty()) { w } else { w + 6. };
            rows.last_mut().unwrap().push(el);
        }
        let make_row = |row: Vec<AnyElement>, wrap: bool| div().flex().when(side && wrap, |d| d.flex_col()).items_center().gap(px(if side { 4. } else { 6. })).children(row);
        if side {
            // `.voice-ctrls-centered` down a side: a column centred on that edge, over the stage.
            let right = self.layout_text("callBar", "bottom") == "right";
            let all: Vec<AnyElement> = rows.into_iter().flatten().collect();
            return div()
                .absolute()
                .top_0()
                .bottom_0()
                .when(right, |d| d.right(px(12.)))
                .when(!right, |d| d.left(px(12.)))
                .flex()
                .items_center()
                .child(
                    div()
                        .py(px(8.))
                        .px(px(6.))
                        .rounded(px(20.))
                        .bg(Hsla::from(rgb(0x1a1628)).opacity(0.92))
                        .border_1()
                        .border_color(rgba(0xffffff12))
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.28), offset: gpui::point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(0.) }])
                        .child(make_row(all, true)),
                )
                .into_any_element();
        }
        let mut panel = div()
            .w_full()
            .px(px(10.))
            .py(px(8.))
            .rounded(px(20.))
            .bg(Hsla::from(rgb(0x1a1628)).opacity(0.92))
            .border_1()
            .border_color(rgba(0xffffff12))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.28), offset: gpui::point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(0.) }])
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.));
        for row in rows {
            panel = panel.child(make_row(row, false));
        }
        div().flex_none().w(px(width)).px(px(12.)).pb(px(14.)).child(panel).into_any_element()
    }

    /// VoiceChatPanel: the room's messages (system lines centred), and a box to write in.
    fn render_voice_chat(&self, stage: &Stage, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.channel_by_id(&stage.channel_id).map(|c| c.name.clone()).unwrap_or_default();
        let muted: Hsla = Theme::muted().into();
        let messages = self.messages.get(&stage.channel_id).cloned().unwrap_or_default();
        let mut scroll = div().id("voice-chat-scroll").flex_1().min_h_0().overflow_y_scroll().pt(px(12.)).pb(px(8.)).flex().flex_col();
        if messages.is_empty() && !self.loading.contains(&stage.channel_id) {
            scroll = scroll.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .px(px(24.))
                    .py(px(40.))
                    .text_size(px(13.))
                    .text_color(muted)
                    .child(ui::icon("message-circle", 32., muted))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(tv("voice.chat.welcome", &[("channel", &(name).to_string())])))
                    .child(div().text_center().child(t("voice.chat.welcomeHint"))),
            );
        }
        let mut previous: Option<&crate::model::Message> = None;
        let mut previous_day = String::new();
        let mut after_system = false;
        for message in &messages {
            let at = crate::model::parse_time(&message.created_at).map(|t| t.with_timezone(&chrono::Local));
            let day = at.map(|t| t.format("%Y-%m-%d").to_string()).unwrap_or_else(|| previous_day.clone());
            if let Some(at) = at
                && day != previous_day
            {
                // Margins collapse on the web: after a system line (6px under it) the day's 14px is 8 more.
                let top = if after_system { 8. } else { 14. };
                scroll = scroll.child(
                    div()
                        .mt(px(top))
                        .mb(px(6.))
                        .mx(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child(div().flex_1().h(px(1.)).bg(Theme::line()))
                        .child(day_label(&at))
                        .child(div().flex_1().h(px(1.)).bg(Theme::line())),
                );
            }
            let stamp = at.map(|t| crate::model::client_time(&t.to_rfc3339())).unwrap_or_default();
            if message.kind.as_deref().is_some_and(|k| k.starts_with("system-")) {
                let shown = message.user_id.as_ref().and_then(|id| self.member_anywhere(id)).map(|m| m.display_name_or_name()).unwrap_or_else(|| message.author.clone());
                let rest = message.text.strip_prefix(message.author.as_str()).map(str::to_string).unwrap_or_else(|| format!(" {}", message.text));
                scroll = scroll.child(
                    div()
                        .mb(px(6.))
                        .mx(px(12.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(muted)
                        .child(ui::icon("sparkles", 13., Theme::lavender()))
                        .child(div().flex().child(div().font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child(shown)).child(rest))
                        .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(rgb(0x5a5275)).child(stamp)),
                );
                previous = None;
                previous_day = day;
                after_system = true;
                continue;
            }
            let grouped = previous.is_some_and(|p| {
                p.user_id == message.user_id
                    && p.author == message.author
                    && day == previous_day
                    && crate::model::parse_time(&p.created_at).zip(crate::model::parse_time(&message.created_at)).is_some_and(|(a, b)| (b - a).num_seconds() < 7 * 60)
            });
            let author = message.user_id.as_ref().and_then(|id| self.member_anywhere(id));
            let face = if grouped {
                div().w(px(36.)).flex_none().into_any_element()
            } else {
                let picture = author.and_then(|a| a.picture()).map(|p| self.client.absolute(p));
                ui::avatar(picture, &author.map(|a| a.avatar.clone()).unwrap_or(message.avatar.clone()), &author.map(|a| a.color.clone()).unwrap_or(message.color.clone()), &message.author, 36.)
            };
            let mut content = div().flex_1().min_w_0().flex().flex_col();
            if !grouped {
                content = content.child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .child(div().text_size(px(14.)).line_height(px(18.2)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(author.map(|a| a.display_name_or_name()).unwrap_or(message.author.clone())))
                        .when(message.bot, |d| {
                            d.child(div().px(px(4.)).rounded(px(4.)).bg(Theme::lavender()).text_color(gpui::white()).text_size(px(10.)).font_weight(FontWeight::BOLD).child("BOT"))
                        })
                        .child(div().text_size(px(11.)).text_color(muted).child(stamp)),
                );
            }
            if !message.text.is_empty() {
                content = content.child(div().text_size(px(14.)).line_height(px(19.6)).text_color(Theme::ink()).child(message.text.clone()));
            }
            scroll = scroll.child(
                div()
                    .id(SharedString::from(format!("vc-{}", message.id)))
                    .mt(px(if grouped { 0. } else { 8. }))
                    .px(px(16.))
                    .pt(px(if grouped { 1. } else { 6. }))
                    .pb(px(2.))
                    .flex()
                    .gap(px(12.))
                    .hover(|s| s.bg(Hsla::from(Theme::ink()).opacity(0.04)))
                    .child(face)
                    .child(content),
            );
            previous = Some(message);
            previous_day = day;
            after_system = false;
        }
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(Theme::panel())
            .border_l_1()
            .border_color(Theme::line())
            .child(
                div()
                    .h(px(48.))
                    .flex_none()
                    .pl(px(16.))
                    .pr(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .border_b_1()
                    .border_color(Theme::line())
                    .child(ui::icon("message-circle", 18., Theme::ink()))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(15.)).line_height(px(22.5)).font_weight(FontWeight::BOLD).child(name))
                    .child(
                        div()
                            .id("voice-chat-close")
                            .size(px(30.))
                            .rounded(px(8.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::line()))
                            .child(ui::icon("x", 18., muted))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(stage) = this.stage.as_mut() {
                                    stage.chat_open = false;
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(scroll)
            .child(
                div().flex_none().px(px(12.)).pb(px(12.)).child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(6.))
                        .pl(px(6.))
                        .pr(px(10.))
                        .py(px(6.))
                        .rounded(px(10.))
                        .bg(rgb(0x262234))
                        .shadow(vec![gpui::BoxShadow { color: Hsla::from(Theme::lavender()).opacity(0.45), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(1.) }])
                        .child(
                            div()
                                .id("voice-chat-attach")
                                .size(px(32.))
                                .flex_none()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(ui::icon("plus", 20., muted)),
                        )
                        .child(div().flex_1().min_w_0().py(px(6.)).child(stage.composer.clone())),
                ),
            )
    }

    /// MiniVoiceBar: the joined room, its connection, and quick controls (above the user card).
    pub(super) fn render_mini_voice_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let call = self.call.as_ref()?;
        // A DM call is named after the other person (a group, after its name).
        let name = self.channel_by_id(&call.channel_id).map(|c| c.name.clone()).or_else(|| self.dm(&call.channel_id).map(|d| d.group.as_ref().map(|g| g.name.clone()).unwrap_or_else(|| d.user.name().to_string()))).unwrap_or_default();
        let status = match call.state {
            CallState::Connected => match call.region.as_deref() {
                Some(region) => tv("voiceStage.connectedRegion", &[("region", if region == "de" { "Germany" } else { "Netherlands" })]),
                None => t("voiceStage.connected"),
            },
            CallState::Joining => "connecting…".into(),
            CallState::Reconnecting => "reconnecting…".into(),
        };
        let green = rgb(0x4ade80);
        let small = |id: &'static str, icon: &'static str| {
            div()
                .id(id)
                .size(px(32.))
                .rounded(px(9.))
                .bg(Hsla::from(Theme::ink()).opacity(0.04))
                .border_1()
                .border_color(rgba(0xffffff12))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(Theme::hover()))
                .child(ui::icon(icon, 14., Theme::ink()))
        };
        let room = call.channel_id.clone();
        // Simple: no signal button or small actions; the big buttons below unless the stage is open.
        let simple = self.simple();
        let stage_open = self.stage.as_ref().is_some_and(|s| s.channel_id == call.channel_id);
        Some(
            div()
                .flex_none()
                .ml(px(8.))
                .mr(px(9.))
                .mb(px(8.))
                .pt(px(10.))
                .px(px(10.))
                .pb(px(8.))
                .rounded(px(14.))
                .bg(Theme::card())
                .border_1()
                .border_color(rgba(0xffffff12))
                .flex()
                .flex_col()
                .gap(px(if simple { 2. } else { 6. }))
                .relative()
                .children(self.render_conn_modal(false, cx))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when(!simple, |d| d.child(
                            div()
                                .id("mini-signal")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.extras.conn.below = false;
                                    this.conn_modal_toggle(cx)
                                }))
                                .size(px(28.))
                                .flex_none()
                                .rounded(px(6.))
                                .bg(rgba(0x23a55a1f))
                                .border_1()
                                .border_color(rgba(0x23a55a40))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(ui::icon("radio", 16., rgb(0x23a55a))),
                        ))
                        .child(
                            div()
                                .id("mini-voice-info")
                                .flex_1()
                                .min_w_0()
                                .cursor_pointer()
                                .child(div().truncate().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).child(name))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .text_size(px(11.5))
                                        .line_height(px(13.8))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(green)
                                        .child(
                                            div().size(px(7.)).flex_none().rounded_full().bg(green).with_animation(
                                                "mini-voice-dot",
                                                gpui::Animation::new(std::time::Duration::from_secs(2)).repeat(),
                                                |d, t| d.opacity(0.5 + 0.5 * (1. - (2. * t - 1.).abs())),
                                            ),
                                        )
                                        // 152px beside the dot, cut with "…" like the web's.
                                        .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(ui::fit(window, &status, FontWeight::MEDIUM, 11.5, px(if simple { 188. } else { 147. })))),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| this.open_stage(room.clone(), window, cx))),
                        ),
                )
                .when(simple && !stage_open, |d| d.child(self.render_simple_call_buttons(false, window, cx)))
                .when(!simple, |d| d.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(small("mv-sound", "volume-2"))
                        .child(small("mv-screen", "monitor").on_click(cx.listener(|this, _, _, cx| this.toggle_screen(false, cx))))
                        .child(small("mv-camera", if self.share.camera { "video-off" } else { "video" }).on_click(cx.listener(|this, _, _, cx| this.toggle_camera(cx))))
                        .child(
                            div()
                                .id("mv-leave")
                                .size(px(32.))
                                .rounded(px(9.))
                                .bg(Hsla::from(Theme::coral()).opacity(0.1))
                                .border_1()
                                .border_color(Hsla::from(Theme::coral()).opacity(0.45))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(ui::icon("phone-off", 14., Theme::coral()))
                                .on_click(cx.listener(|this, _, _, cx| this.leave_voice(cx))),
                        ),
                ))
                .into_any_element(),
        )
    }

    /// "· 2 in call" under a room's name in the stage header.
    pub(super) fn stage_subtitle(&self) -> Option<String> {
        let stage = self.stage.as_ref()?;
        let n = self.rooms.get(&stage.channel_id).map_or(0, Vec::len) as i64;
        Some(format!("· {}", tc("header.inCall", n, &[])))
    }
}

/// `Intl.DateTimeFormat(undefined, { day: "numeric", month: "long", year: "numeric" })`.
fn day_label(at: &chrono::DateTime<chrono::Local>) -> String {
    let (loc, pattern) = match crate::i18n::locale().split('-').next().unwrap_or("en") {
        "tr" => (chrono::Locale::tr_TR, "%-d %B %Y"),
        "de" => (chrono::Locale::de_DE, "%-d. %B %Y"),
        "fr" => (chrono::Locale::fr_FR, "%-d %B %Y"),
        "es" => (chrono::Locale::es_ES, "%-d de %B de %Y"),
        "pt" => (chrono::Locale::pt_BR, "%-d de %B de %Y"),
        "nl" => (chrono::Locale::nl_NL, "%-d %B %Y"),
        _ => (chrono::Locale::en_US, "%B %-d, %Y"),
    };
    at.format_localized(pattern, loc).to_string()
}

/// Where the theater choice is kept (the web keeps `huddle-share-theater` per browser).
fn theater_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("share-theater"))
}

fn theater_saved() -> bool {
    theater_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|s| s.trim() == "on")
}

impl Shell {
    /// toggleTheater: the focused share gets the whole stage, no people strip under it.
    pub(super) fn toggle_theater(&mut self, cx: &mut Context<Self>) {
        let Some(stage) = self.stage.as_mut() else { return };
        stage.theater = !stage.theater;
        if let Some(path) = theater_path() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(path, if stage.theater { "on" } else { "off" });
        }
        cx.notify();
    }

    /// toggleFullscreen: the focused picture over the whole window, and back.
    pub(super) fn toggle_stage_full(&mut self, cx: &mut Context<Self>) {
        if let Some(stage) = self.stage.as_mut() {
            stage.full = !stage.full;
            cx.notify();
        }
    }

    /// Esc leaves fullscreen first, then the focused view (voice-stage.tsx). True when it did.
    pub(super) fn stage_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(stage) = self.stage.as_mut() else { return false };
        if stage.full {
            stage.full = false;
        } else if stage.focused.is_some() && self.call.is_some() {
            stage.focused = None;
        } else {
            return false;
        }
        cx.notify();
        true
    }

    /// hideTile: stop receiving a remote camera or screen share (saves data), or take it again.
    pub(super) fn hide_video(&mut self, key: (String, bool), hidden: bool, cx: &mut Context<Self>) {
        let Some(stage) = self.stage.as_mut() else { return };
        if hidden {
            stage.hidden.insert(key.clone());
            // A hidden video has nothing to fill the big view with.
            if stage.focused.as_ref() == Some(&key) {
                stage.focused = None;
            }
            stage.full = false;
        } else {
            stage.hidden.remove(&key);
        }
        // Only a screen share can be switched off at the source; a camera is dropped from view.
        if key.1 {
            self.voice.send(crate::voice::VoiceCmd::Watch(key.0.clone(), !hidden));
        }
        cx.notify();
    }

    /// The focused picture over the whole window (`.voice-focus-main.window-full`).
    pub(super) fn render_stage_full(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let stage = self.stage.as_ref().filter(|s| s.full)?;
        let key = stage.focused.clone()?;
        let watch_on = self.watch_on_stage();
        if !(self.videos.contains_key(&key) || (key.0 == super::watch::WATCH_KEY && watch_on)) {
            return None;
        }
        let people: Vec<VoiceParticipant> = self.rooms.get(&stage.channel_id).cloned().unwrap_or_default();
        let size = window.viewport_size();
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        Some(div().id("stage-full").absolute().top_0().left_0().size_full().bg(gpui::black()).occlude().child(self.focus_main(&key, &people, w, h, true, cx)).into_any_element())
    }
}
