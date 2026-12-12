//! The live now-playing card (components/now-playing.tsx): while a song plays in the room a chat card
//! shows its cover, title, who added it, a progress bar that ticks (click it to seek for everyone when
//! you are in that voice room), the times and, in the room, pause / skip and your own volume. Also the
//! lyrics card's per-song timing correction, kept on this computer like the web's `lyricsOffset:` keys.

use crate::i18n::{t, tv};
use crate::theme::Theme;
use crate::ui;
use gpui::{AnyElement, Context, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::Shell;
use super::profile_card::{Spot, spot, track};

#[derive(Default)]
pub(super) struct Np {
    /// Where each card's progress bar was drawn, for seeking.
    spots: RefCell<HashMap<String, Spot>>,
    /// Lyrics cards that show the whole song.
    pub(super) show_all: HashSet<String>,
    /// `lyricsOffset:<key>`: seconds the lyrics run ahead (+) or behind (-), loaded on first use.
    offsets: RefCell<Option<HashMap<String, f64>>>,
}

fn offsets_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("lyrics-offsets.json"))
}

impl Np {
    pub(super) fn spot(&self, id: &str) -> Spot {
        self.spots.borrow_mut().entry(id.to_string()).or_insert_with(spot).clone()
    }

    pub(super) fn offset(&self, key: &str) -> f64 {
        let mut all = self.offsets.borrow_mut();
        let map = all.get_or_insert_with(|| offsets_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
        map.get(key).copied().unwrap_or(0.)
    }

    /// nudge(): 0 resets, otherwise moves by `delta` (rounded to tenths); a zero offset is forgotten.
    pub(super) fn nudge(&self, key: &str, delta: f64) {
        let next = if delta == 0. { 0. } else { ((self.offset(key) + delta) * 10.).round() / 10. };
        let mut all = self.offsets.borrow_mut();
        let Some(map) = all.as_mut() else { return };
        if next == 0. {
            map.remove(key);
        } else {
            map.insert(key.to_string(), next);
        }
        if let Some(path) = offsets_path() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(path, serde_json::to_vec(map).unwrap_or_default());
        }
    }
}

/// formatDuration: m:ss (h:mm:ss over an hour).
fn duration(seconds: f64) -> String {
    let whole = seconds.max(0.).floor() as i64;
    let (h, m, s) = (whole / 3600, (whole % 3600) / 60, whole % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

impl Shell {
    /// The card while it is live; None when the room has moved on (the caller draws the idle card).
    pub(super) fn render_now_playing_live(&self, message: &crate::model::Message, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let payload = message.payload.as_ref()?;
        let room = payload.get("voiceChannelId").and_then(Value::as_str)?.to_string();
        let want = payload.get("trackId").and_then(Value::as_str).filter(|s| !s.is_empty());
        let state = self.room_player(&room)?;
        let track_info = state.track.clone()?;
        if want.is_some_and(|w| w != track_info.id) {
            return None;
        }
        let controllable = self.call.as_ref().is_some_and(|c| c.channel_id == room);
        let duration_s = track_info.duration.unwrap_or(0.);
        let duration_ms = duration_s * 1000.;
        let current = if duration_ms > 0. { state.position_ms.min(duration_ms) } else { state.position_ms };
        let progress = if duration_ms > 0. { (current / duration_ms).min(1.) as f32 } else { 0. };
        if !state.paused {
            self.music_tick(cx);
        }
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let ink: Hsla = Theme::ink().into();
        let room_name = self.channel_by_id(&room).map(|c| c.name.clone());
        let mut sub = String::new();
        if let Some(name) = room_name {
            sub.push_str(&tv("music.np.inRoom", &[("room", &name)]));
        }
        sub.push_str(&tv("music.np.addedBy", &[("name", &track_info.requested_by)]));
        if !state.queue.is_empty() {
            sub.push_str(&tv("music.np.inQueue", &[("count", &state.queue.len().to_string())]));
        }

        let cover: AnyElement = match track_info.thumbnail.clone() {
            Some(src) => gpui::img(self.client.absolute(&super::links::proxied(&src))).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => ui::icon("music-2", 22., Theme::on_accent()).into_any_element(),
        };
        let source_button = |id: String, icon: &'static str, tip: String| div().id(SharedString::from(id)).flex_none().cursor_pointer().text_color(muted).tooltip(ui::tooltip(tip)).child(ui::icon(icon, 15., muted));
        let mut head = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_none()
                    .size(px(56.))
                    .rounded(px(10.))
                    .overflow_hidden()
                    .when(track_info.thumbnail.is_none(), |d| d.bg(lavender).flex().items_center().justify_center())
                    .child(cover),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis().font_weight(FontWeight::BOLD).child(track_info.title.clone()))
                    .when(!track_info.artist.is_empty(), |d| d.child(div().text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0xaaaeba)).child(track_info.artist.clone())))
                    .child(div().mt(px(2.)).text_size(px(12.)).line_height(px(18.)).text_color(muted).child(sub)),
            );
        if let Some(url) = track_info.page_url.clone() {
            head = head.child(source_button(format!("np-src-{}", message.id), "external-link", t("music.np.openSource")).on_click(move |_, _, cx| cx.open_url(&url)));
        }
        let expand_room = room.clone();
        head = head.child(source_button(format!("np-expand-{}", message.id), "maximize-2", t("music.np.expandTitle")).on_click(cx.listener(move |this, _, _, cx| this.open_music_player(Some(expand_room.clone()), cx))));

        // The bar is the control: a click anywhere on it seeks for everyone in the room.
        let bar_spot = self.np.spot(&message.id);
        let (seek_room, seek_spot) = (room.clone(), bar_spot.clone());
        let seekable = controllable && duration_ms > 0.;
        let bar = div()
            .id(SharedString::from(format!("np-bar-{}", message.id)))
            .relative()
            .mt(px(12.))
            .h(px(if controllable { 10. } else { 8. }))
            .rounded_full()
            .bg(rgba(0xffffff1f))
            .child(track(&bar_spot))
            .child(
                div()
                    .relative()
                    .h_full()
                    .w(gpui::relative(progress))
                    .rounded_full()
                    .bg(lavender)
                    .when(controllable, |d| d.child(div().absolute().right(px(-6.)).top(px(-1.)).size(px(12.)).rounded_full().bg(gpui::white()).shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: gpui::point(px(0.), px(2.)), blur_radius: px(6.), spread_radius: px(0.) }]))),
            )
            .when(seekable, |d| {
                d.cursor_pointer().tooltip(ui::tooltip(t("music.np.seekTitle"))).on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, e: &gpui::MouseDownEvent, _, _| {
                        let b = seek_spot.get();
                        let share = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.) as f64;
                        this.hub.send(json!({ "t": "player", "channelId": seek_room, "action": { "name": "seek", "positionMs": (share * duration_ms).round() } }));
                    }),
                )
            });

        let mut card = div()
            .mt(px(8.))
            .max_w(px(520.))
            .p(px(14.))
            .rounded(px(16.))
            .bg(rgba(0xffffff0a))
            .border_1()
            .border_color(rgba(0xffffff1f))
            .flex()
            .flex_col()
            .child(head)
            .child(bar)
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .justify_between()
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .text_color(muted)
                    .child(duration(current / 1000.))
                    .child(duration(duration_s)),
            );

        if controllable {
            let button = |id: String, icon: &'static str| {
                div().id(SharedString::from(id)).flex_none().w(px(36.)).h(px(32.)).rounded(px(10.)).bg(rgba(0xffffff14)).flex().items_center().justify_center().cursor_pointer().child(ui::icon(icon, 16., ink))
            };
            let (toggle_room, skip_room) = (room.clone(), room.clone());
            let pref = self.voice_prefs.get("bot:music").copied().unwrap_or_default();
            let fill = pref.volume.min(100) as f32 / 100.;
            let volume_spot = self.np.spot(&format!("{}-vol", message.id));
            let vol_spot = volume_spot.clone();
            card = card.child(
                div()
                    .mt(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(button(format!("np-toggle-{}", message.id), if state.paused { "play" } else { "pause" }).on_click(cx.listener(move |this, _, _, _| {
                        this.hub.send(json!({ "t": "player", "channelId": toggle_room, "action": { "name": "toggle" } }));
                    })))
                    .child(button(format!("np-skip-{}", message.id), "skip-forward").on_click(cx.listener(move |this, _, _, _| {
                        this.hub.send(json!({ "t": "player", "channelId": skip_room, "action": { "name": "skip" } }));
                    })))
                    .child(
                        div()
                            .id(SharedString::from(format!("np-volume-{}", message.id)))
                            .ml_auto()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .tooltip(ui::tooltip(format!("{}{}", tv("music.np.personalVolumeTitle", &[("vol", &pref.volume.to_string())]), tv("music.np.roomVolumeSuffix", &[("vol", &state_volume(self, &room))]))))
                            .child(ui::icon("volume-2", 16., ink))
                            .child(
                                div()
                                    .relative()
                                    .w(px(100.))
                                    .h(px(16.))
                                    .cursor_pointer()
                                    .child(div().absolute().left_0().right_0().top(px(4.)).h(px(8.)).rounded_full().bg(rgb(0x2b2a33)).border_1().border_color(rgb(0x767680)))
                                    .child(div().absolute().left_0().top(px(4.)).w(px(8. + 84. * fill)).h(px(8.)).rounded_full().bg(lavender))
                                    .child(div().absolute().left(px(84. * fill)).top_0().size(px(16.)).rounded_full().bg(lavender))
                                    .child(track(&volume_spot))
                                    .on_mouse_down(
                                        gpui::MouseButton::Left,
                                        cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                            let b = vol_spot.get();
                                            let share = (f32::from(e.position.x - b.origin.x - px(8.)) / (f32::from(b.size.width) - 16.)).clamp(0., 1.);
                                            this.save_voice_pref("bot:music".into(), Some((share * 100.).round() as u32), None, cx);
                                        }),
                                    ),
                            ),
                    ),
            );
        }
        let _ = window;
        Some(card.into_any_element())
    }
}

/// The room's own volume, for the tooltip.
fn state_volume(shell: &Shell, room: &str) -> String {
    shell.players.get(room).and_then(|p| p.get("volume")).and_then(Value::as_f64).unwrap_or(100.).round().to_string()
}
