//! Listen along (components/listen-along.tsx, lib/listen-along.ts): follow what a friend plays on
//! Spotify in your own Spotify app. The bar at the bottom left, the "listening to Spotify" card with
//! its Listen along button on a profile, the Jam line, and the chat cards for an invite and a Jam.
//! The profile's game card (liveActivity) lives here too: it sits in the same spot of the card.

use crate::i18n::{t, tv};
use gpui::{AnyElement, Context, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, rgb};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::Shell;
use crate::model::{Member, Message};
use crate::theme::{Theme, mix};
use crate::ui;

/// How often the host's song is read.
const TICK: Duration = Duration::from_secs(4);
/// Further apart than this, the listener is moved to the host's position (DRIFT_MS).
const DRIFT_MS: f64 = 4000.;
/// SPOTIFY_STALE_MS / ACTIVITY_STALE_MS.
const STALE_MS: f64 = 9. * 60_000.;
const MANUAL_STALE_MS: f64 = 12. * 60. * 60_000.;

#[derive(Default)]
pub(super) struct Listen {
    /// Who we follow: id and name.
    host: Option<(String, String)>,
    song: Option<Value>,
    notice: Option<String>,
    applied: Option<String>,
    paused_by_us: bool,
    idle_since: Option<Instant>,
    /// Bumped on every start and stop, so a running loop knows it is over.
    generation: u64,
    /// A profile's shared Jam, by user id, and when it was asked.
    jams: HashMap<String, (Option<String>, Instant)>,
    jam_asked: RefCell<HashMap<String, Instant>>,
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.)
}

fn strip_style(text: &str) -> String {
    crate::markdown::inline(text, "").text
}

/// liveSpotify(): the song, unless it was paused or nobody has confirmed it for a while.
pub(super) fn live_spotify(activity: Option<&Value>) -> Option<&Value> {
    let a = activity.filter(|a| a.is_object())?;
    if a.get("isPlaying").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    if a.get("updatedAt").and_then(Value::as_f64).is_some_and(|u| now_ms() - u > STALE_MS) {
        return None;
    }
    Some(a)
}

/// liveActivity(): a game or an editor, unless it has gone stale.
pub(super) fn live_activity(activity: Option<&Value>) -> Option<&Value> {
    let a = activity.filter(|a| a.is_object() && a.get("name").is_some())?;
    let limit = if a.get("manual").and_then(Value::as_bool) == Some(true) { MANUAL_STALE_MS } else { STALE_MS };
    let at = a.get("updatedAt").and_then(Value::as_f64).unwrap_or(0.);
    (now_ms() - at <= limit).then_some(a)
}

/// activityElapsed(): "for 2h 5m", or nothing under a minute.
fn activity_elapsed(activity: &Value) -> String {
    let started = activity.get("startedAt").and_then(Value::as_f64).unwrap_or(now_ms());
    let minutes = ((now_ms() - started) / 60_000.).floor().max(0.) as i64;
    if minutes < 1 {
        String::new()
    } else if minutes < 60 {
        tv("activity.elapsed.minutes", &[("minutes", &minutes.to_string())])
    } else {
        tv("activity.elapsed.hoursMinutes", &[("hours", &(minutes / 60).to_string()), ("minutes", &(minutes % 60).to_string())])
    }
}

/// What this computer's Spotify app is doing (null when it can't tell, or isn't running).
#[derive(Clone, Debug)]
struct Local {
    track_id: Option<String>,
    position_ms: Option<f64>,
    playing: bool,
}

/// The listen-along controls: only a well-formed track id and a position are ever sent. macOS asks
/// Spotify through osascript (the same calls as the desktop app); other systems can only open a song.
mod spotify {
    use super::Local;

    #[cfg(target_os = "macos")]
    fn osa(script: &str) -> Option<String> {
        // An osascript that talks to another app checks in with macOS as a copy of the app that
        // started it (a second Dock icon); without this variable it stays itself.
        let out = std::process::Command::new("osascript").env_remove("__CFBundleIdentifier").arg("-e").arg(script).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    pub fn can_control() -> bool {
        // HOFFLE_NO_SPOTIFY=1 leaves the Spotify app alone (tests; the bar then offers the song).
        cfg!(target_os = "macos") && std::env::var_os("HOFFLE_NO_SPOTIFY").is_none()
    }

    #[cfg(target_os = "macos")]
    pub fn state() -> Option<Local> {
        let script = "if application \"Spotify\" is running then\n tell application \"Spotify\"\n if player state is stopped then return \"\"\n return (player state as text) & \"|\" & (id of current track) & \"|\" & (player position as text)\n end tell\nend if\nreturn \"\"";
        let out = osa(script).filter(|s| !s.is_empty())?;
        let mut parts = out.split('|');
        let playing = parts.next()? == "playing";
        let track_id = parts.next().and_then(track_id_of);
        let position_ms = parts.next().and_then(|p| p.replace(',', ".").trim().parse::<f64>().ok()).map(|s| (s * 1000.).round());
        Some(Local { track_id, position_ms, playing })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn state() -> Option<Local> {
        None
    }

    /// spotifyTrackId(): "spotify:track:ID", an open.spotify.com track link, or the bare id.
    pub fn track_id_of(value: &str) -> Option<String> {
        let v = value.trim();
        let ok = |s: &str| s.len() == 22 && s.chars().all(|c| c.is_ascii_alphanumeric());
        for prefix in ["spotify:track:", "/com/spotify/track/"] {
            if let Some(rest) = v.strip_prefix(prefix) {
                return ok(rest).then(|| rest.to_string());
            }
        }
        if let Some(rest) = v.strip_prefix("https://open.spotify.com/") {
            let rest = rest.split(['?', '#']).next().unwrap_or("");
            let rest = if rest.starts_with("intl-") { rest.split_once('/').map(|x| x.1).unwrap_or("") } else { rest };
            if let Some(id) = rest.strip_prefix("track/") {
                return ok(id).then(|| id.to_string());
            }
            return None;
        }
        ok(v).then(|| v.to_string())
    }

    #[cfg(target_os = "macos")]
    pub fn play(id: &str, position_ms: f64) {
        if track_id_of(id).as_deref() != Some(id) {
            return;
        }
        osa(&format!("tell application \"Spotify\" to play track \"spotify:track:{id}\""));
        std::thread::sleep(std::time::Duration::from_millis(600));
        seek(position_ms);
    }

    #[cfg(target_os = "macos")]
    pub fn seek(position_ms: f64) {
        let secs = (position_ms.clamp(0., 86_400_000.) / 1000.).max(0.);
        osa(&format!("tell application \"Spotify\" to set player position to {secs:.1}"));
    }

    #[cfg(target_os = "macos")]
    pub fn pause() {
        osa("tell application \"Spotify\" to pause");
    }

    #[cfg(not(target_os = "macos"))]
    pub fn play(_id: &str, _position_ms: f64) {}
    #[cfg(not(target_os = "macos"))]
    pub fn seek(_position_ms: f64) {}
    #[cfg(not(target_os = "macos"))]
    pub fn pause() {}
}

/// expectedPositionMs(): where the host is now, from their last position and the time since.
fn expected_position(track: &Value, server_now: f64) -> f64 {
    let base = track.get("positionMs").and_then(Value::as_f64).unwrap_or(0.).max(0.);
    let at = track.get("positionAt").and_then(Value::as_f64).unwrap_or(0.);
    let elapsed = if track.get("isPlaying").and_then(Value::as_bool) == Some(false) || at == 0. { 0. } else { (server_now - at).max(0.) };
    let position = base + elapsed;
    let duration = track.get("durationMs").and_then(Value::as_f64).unwrap_or(0.);
    if duration > 0. { position.min(duration) } else { position }
}

enum Step {
    Play(String, f64),
    Seek(f64),
    Pause,
    Stop,
    None,
}

/// nextListenStep(): one step of following the host.
fn next_step(host: Option<&Value>, local: Option<&Local>, applied: &Option<String>, paused_by_us: bool, server_now: f64) -> Step {
    let track_id = host.and_then(|h| h.get("trackId")).and_then(Value::as_str).map(str::to_string);
    let playing = host.is_some_and(|h| h.get("isPlaying").and_then(Value::as_bool) != Some(false)) && track_id.is_some();
    if !playing {
        if let (Some(l), Some(a)) = (local, applied)
            && l.playing
            && l.track_id.as_ref() == Some(a)
        {
            return Step::Pause;
        }
        return Step::None;
    }
    let (host, track_id) = (host.unwrap(), track_id.unwrap());
    let position = expected_position(host, server_now);
    if let (Some(a), Some(l)) = (applied, local)
        && let Some(lt) = &l.track_id
        && lt != a
        && *lt != track_id
    {
        return Step::Stop;
    }
    if applied.as_ref() != Some(&track_id) {
        return Step::Play(track_id, position);
    }
    let Some(local) = local.filter(|l| l.track_id.as_ref() == Some(&track_id)) else { return Step::None };
    if !local.playing {
        return if paused_by_us { Step::Play(track_id, position) } else { Step::Stop };
    }
    if local.position_ms.is_some_and(|p| (p - position).abs() > DRIFT_MS) {
        return Step::Seek(position);
    }
    Step::None
}

struct TickResult {
    activity: Option<Value>,
    applied: Option<String>,
    paused_by_us: bool,
    stop: bool,
}

impl Shell {
    fn music_on(&self) -> bool {
        !self.disabled_command_modules().contains("music")
    }

    /// startListenAlong(): follow this person; the bar picks it up.
    pub(super) fn start_listen_along(&mut self, host_id: String, host_name: String, cx: &mut Context<Self>) {
        let l = &mut self.listen;
        l.generation += 1;
        let generation = l.generation;
        l.applied = None;
        l.paused_by_us = false;
        l.idle_since = None;
        l.notice = None;
        l.song = None;
        l.host = Some((host_id.clone(), host_name));
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let id = host_id.clone();
            let c = client.clone();
            let started = cx.background_executor().spawn(async move { c.settings_post("/api/listen", json!({ "hostId": id, "on": true })) }).await;
            if let Err(e) = started {
                this.update(cx, |this, cx| {
                    if this.listen.generation == generation {
                        this.listen.host = None;
                        let text = e.to_string();
                        this.listen.notice = Some(if text.is_empty() { t("listen.error") } else { text });
                        this.fade_notice(cx);
                    }
                    cx.notify();
                })
                .ok();
                return;
            }
            loop {
                let snapshot = this
                    .update(cx, |this, _| (this.listen.generation == generation).then(|| (this.listen.applied.clone(), this.listen.paused_by_us)))
                    .ok()
                    .flatten();
                let Some((applied, paused_by_us)) = snapshot else { return };
                let (c, id) = (client.clone(), host_id.clone());
                let result = cx.background_executor().spawn(async move { tick(&c, &id, applied, paused_by_us) }).await;
                let go = this
                    .update(cx, |this, cx| {
                        if this.listen.generation != generation {
                            return false;
                        }
                        match result {
                            Ok(r) => {
                                this.listen.song = r.activity.clone();
                                this.listen.applied = r.applied;
                                this.listen.paused_by_us = r.paused_by_us;
                                // Nothing played for 10 minutes: they've stopped, so do we.
                                if r.activity.is_none() {
                                    let since = *this.listen.idle_since.get_or_insert_with(Instant::now);
                                    if since.elapsed() > Duration::from_secs(600) {
                                        let name = this.listen.host.as_ref().map(|h| strip_style(&h.1)).unwrap_or_default();
                                        this.stop_listen_along(true, cx);
                                        this.listen.notice = Some(tv("listen.ended", &[("name", &name)]));
                                        this.fade_notice(cx);
                                        return false;
                                    }
                                } else {
                                    this.listen.idle_since = None;
                                }
                                if r.stop {
                                    this.stop_listen_along(true, cx);
                                    this.listen.notice = Some(t("listen.tookOver"));
                                    this.fade_notice(cx);
                                    cx.notify();
                                    return false;
                                }
                            }
                            Err(e) => {
                                this.stop_listen_along(true, cx);
                                let text = e.to_string();
                                this.listen.notice = Some(if text.is_empty() { t("listen.error") } else { text });
                                this.fade_notice(cx);
                                cx.notify();
                                return false;
                            }
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !go {
                    return;
                }
                cx.background_executor().timer(TICK).await;
            }
        })
        .detach();
        cx.notify();
    }

    /// Stop (the button, or the loop giving up): tells the host, forgets the song.
    pub(super) fn stop_listen_along(&mut self, silent: bool, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.listen.host.take() {
            let client = self.client.clone();
            cx.background_executor().spawn(async move { client.settings_post("/api/listen", json!({ "hostId": id, "on": false })) }).detach();
        }
        self.listen.generation += 1;
        self.listen.song = None;
        self.listen.applied = None;
        self.listen.paused_by_us = false;
        if !silent {
            self.listen.notice = None;
        }
        cx.notify();
    }

    /// Notices fade on their own after 6 seconds.
    fn fade_notice(&self, cx: &mut Context<Self>) {
        let generation = self.listen.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            this.update(cx, |this, cx| {
                if this.listen.host.is_none() && this.listen.generation == generation {
                    this.listen.notice = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// `.listen-bar`: fixed 16px from the left and 96px from the bottom.
    pub(super) fn render_listen_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let l = &self.listen;
        if !self.music_on() || (l.host.is_none() && l.notice.is_none()) {
            return None;
        }
        let control = spotify::can_control();
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let mint: Hsla = Theme::mint().into();
        let vw = f32::from(window.viewport_size().width);
        let small = |text: String| div().min_w_0().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(text);
        let mut text = div().flex_1().min_w_0().flex().flex_col().gap(px(2.));
        if let Some((_, host_name)) = &l.host {
            let name = strip_style(host_name);
            text = text.child(div().text_size(px(13.)).line_height(px(19.5)).font_weight(FontWeight::BOLD).child(tv("listen.with", &[("name", &name)])));
            let line = match &l.song {
                Some(song) if song.get("trackId").and_then(Value::as_str).is_some() => {
                    format!("{} · {}", song["song"].as_str().unwrap_or(""), song["artist"].as_str().unwrap_or(""))
                }
                Some(song) => tv("listen.noId", &[("song", song["song"].as_str().unwrap_or(""))]),
                None => tv("listen.paused", &[("name", &name)]),
            };
            text = text.child(small(line));
            if !control {
                text = text.child(small(t("listen.noControl")));
            }
        } else if let Some(notice) = &l.notice {
            text = text.child(small(notice.clone()));
        }
        let button = |id: &'static str, label: String| {
            div()
                .id(id)
                .flex_none()
                .px(px(12.))
                .py(px(5.))
                .rounded(px(8.))
                .bg(mix(ink, 0.08, Theme::paper()))
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
                .cursor_pointer()
                .child(label)
        };
        let open_track = (l.host.is_some() && !control)
            .then(|| l.song.as_ref().and_then(|s| s.get("trackId")).and_then(Value::as_str).map(|id| format!("https://open.spotify.com/track/{id}")))
            .flatten();
        Some(
            div()
                .id("listen-bar")
                .absolute()
                .left(px(16.))
                .bottom(px(96.))
                .max_w(px(420f32.min(vw - 32.)))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(14.))
                .bg(Theme::paper())
                .border_1()
                .border_color(mix(mint, 0.45, Theme::line()))
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.28), offset: gpui::point(px(0.), px(10.)), blur_radius: px(30.), spread_radius: px(0.) }])
                .flex()
                .items_center()
                .gap(px(10.))
                .text_color(ink)
                .text_size(px(13.))
                .child(ui::icon("headphones", 16., mint))
                .child(text)
                .children(open_track.map(|url| button("listen-open", t("listen.open")).on_click(move |_, _, cx| cx.open_url(&url))))
                .children(l.host.is_some().then(|| button("listen-stop", t("listen.stop")).on_click(cx.listener(|this, _, _, cx| this.stop_listen_along(false, cx)))))
                .into_any_element(),
        )
    }

    /// `.listen-along-button`: dark green on mint.
    fn listen_button(id: impl Into<SharedString>, icon: &'static str, label: String) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id.into())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(5.))
            .rounded(px(8.))
            .bg(Theme::mint())
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x0b2e17))
            .cursor_pointer()
            .child(ui::icon(icon, 14., rgb(0x0b2e17)))
            .child(label)
    }

    /// ListenCard and JamCard: the chat cards (`.listen-card`).
    pub(super) fn render_listen_card(&self, message: &Message, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let kind = message.kind.as_deref()?;
        let jam = kind == "jam";
        if kind != "listen" && !jam {
            return None;
        }
        let invite = message.payload.as_ref()?.get(if jam { "jam" } else { "listen" })?.clone();
        let host_id = invite["host"]["id"].as_str().unwrap_or("").to_string();
        let host_name = invite["host"]["name"].as_str().unwrap_or("").to_string();
        let is_host = host_id == self.me.id;
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let mint: Hsla = Theme::mint().into();
        let card_bg = mix(Theme::paper(), 0.9, mint);
        let art = div()
            .flex_none()
            .size(px(48.))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(mix(card_bg, 0.82, mint))
            .flex()
            .items_center()
            .justify_center()
            .child(match invite["albumArt"].as_str().filter(|a| !a.is_empty() && !jam) {
                Some(url) => gpui::img(self.client.absolute(url)).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
                None => ui::icon(if jam { "users" } else { "headphones" }, 20., mint).into_any_element(),
            });
        let host = strip_style(&host_name);
        let text = if jam {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(muted).child(tv("jam.card.title", &[("name", &host)])))
                .child(div().truncate().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).child(t("jam.card.what")))
        } else {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(muted).child(tv("listen.card.title", &[("name", &host)])))
                .child(div().truncate().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).child(invite["song"].as_str().unwrap_or("").to_string()))
                .child(div().truncate().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(invite["artist"].as_str().unwrap_or("").to_string()))
        };
        let action = if is_host {
            div().flex_none().text_size(px(11.)).line_height(px(16.5)).text_color(muted).child(t(if jam { "jam.card.host" } else { "listen.card.host" })).into_any_element()
        } else if jam {
            let url = invite["url"].as_str().unwrap_or("").to_string();
            Self::listen_button(format!("jam-join-{}", message.id), "users", t("jam.join")).on_click(move |_, _, cx| cx.open_url(&url)).into_any_element()
        } else {
            Self::listen_button(format!("listen-join-{}", message.id), "headphones", t("listen.button"))
                .on_click(cx.listener(move |this, _, _, cx| this.start_listen_along(host_id.clone(), host_name.clone(), cx)))
                .into_any_element()
        };
        Some(
            div()
                .mt(px(8.))
                .w(px(width.min(420.)))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(14.))
                .bg(card_bg)
                .border_1()
                .border_color(mix(Theme::line(), 0.6, mint))
                .text_color(ink)
                .flex()
                .items_center()
                .gap(px(12.))
                .child(art)
                .child(text)
                .child(action)
                .into_any_element(),
        )
    }

    /// ProfileJam: asked when a profile is drawn (again after 30 s), kept per person.
    fn ask_jam(&self, user: &str, cx: &mut Context<Self>) {
        {
            let mut asked = self.listen.jam_asked.borrow_mut();
            if asked.get(user).is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
                return;
            }
            asked.insert(user.to_string(), Instant::now());
        }
        let (client, id) = (self.client.clone(), user.to_string());
        cx.spawn(async move |this, cx| {
            let who = id.clone();
            let result = cx.background_executor().spawn(async move { client.settings_get(&format!("/api/listen?jamOf={}", url::form_urlencoded::byte_serialize(who.as_bytes()).collect::<String>())) }).await;
            if let Ok(value) = result {
                let url = value.pointer("/jam/url").and_then(Value::as_str).map(str::to_string);
                this.update(cx, |this, cx| {
                    this.listen.jams.insert(id, (url, Instant::now()));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// The profile card's Spotify, Jam and game blocks (user-profile-card.tsx), in that order.
    pub(super) fn render_profile_activity(&self, m: &Member, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let is_self = m.id == self.me.id;
        let music_on = self.music_on();
        let white: Hsla = gpui::white().into();
        let gray: Hsla = rgb(0x9ca3af).into();
        // `bg-green-950/40 border-green-500/30` over the card.
        let base: Hsla = rgb(0x232428).into();
        if let Some(song) = live_spotify(m.spotify_activity.as_ref()) {
            let art = div()
                .flex_none()
                .size(px(40.))
                .rounded(px(4.))
                .overflow_hidden()
                .bg(mix(rgb(0x14532d), 0.6, base))
                .flex()
                .items_center()
                .justify_center()
                .child(match song["albumArt"].as_str().filter(|a| !a.is_empty()) {
                    Some(url) => gpui::img(self.client.absolute(url)).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
                    None => ui::icon("music", 20., rgb(0x4ade80)).into_any_element(),
                });
            let body = div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .line_height(px(16.))
                .child(div().text_size(px(10.)).line_height(px(15.)).font_weight(FontWeight::BOLD).text_color(rgb(0x4ade80)).child(t("profile.spotifyListening")))
                .child(div().truncate().font_weight(FontWeight::SEMIBOLD).text_color(white).child(song["song"].as_str().unwrap_or("").to_string()))
                .child(div().truncate().text_color(gray).child(tv("profile.byArtist", &[("artist", song["artist"].as_str().unwrap_or(""))])));
            let url = song["url"].as_str().filter(|u| !u.is_empty()).map(str::to_string);
            let mut card = div()
                .id(SharedString::from(format!("profile-spotify-{}", m.id)))
                .my(px(4.))
                .p(px(10.))
                .rounded(px(8.))
                .bg(mix(rgb(0x052e16), 0.4, base))
                .border_1()
                .border_color(mix(rgb(0x22c55e), 0.3, base))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(art)
                .child(body);
            if let Some(url) = url {
                card = card.cursor_pointer().on_click(move |_, _, cx| cx.open_url(&url));
            }
            out.push(card.into_any_element());
            // Listen along: follow this song in your own Spotify (needs its track id).
            if !is_self && song.get("trackId").and_then(Value::as_str).is_some() && music_on {
                let (id, name) = (m.id.clone(), if m.display_name.is_empty() { m.username.clone() } else { m.display_name.clone() });
                out.push(
                    div()
                        .flex()
                        .mt(px(2.))
                        .mb(px(6.))
                        .child(Self::listen_button("profile-listen", "headphones", t("listen.button")).w_full().on_click(cx.listener(move |this, _, _, cx| {
                            this.start_listen_along(id.clone(), name.clone(), cx);
                            this.close_profile(cx);
                        })))
                        .into_any_element(),
                );
            }
        }
        if music_on {
            self.ask_jam(&m.id, cx);
            if let Some(url) = self.listen.jams.get(&m.id).and_then(|j| j.0.clone()) {
                let id = m.id.clone();
                out.push(if is_self {
                    div()
                        .flex()
                        .mt(px(2.))
                        .mb(px(6.))
                        .child(
                            Self::listen_button("profile-jam-end", "users", t("jam.end")).w_full()
                                .bg(mix(Theme::ink(), 0.1, Theme::paper()))
                                .text_color(Theme::ink())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let client = this.client.clone();
                                    let id = id.clone();
                                    cx.spawn(async move |this, cx| {
                                        let done = cx.background_executor().spawn(async move { client.settings_post("/api/listen", json!({ "action": "jam-end" })) }).await;
                                        if done.is_ok() {
                                            this.update(cx, |this, cx| {
                                                this.listen.jams.insert(id, (None, Instant::now()));
                                                cx.notify();
                                            })
                                            .ok();
                                        }
                                    })
                                    .detach();
                                })),
                        )
                        .into_any_element()
                } else {
                    div().flex().mt(px(2.)).mb(px(6.)).child(Self::listen_button("profile-jam-join", "users", t("jam.join")).w_full().on_click(move |_, _, cx| cx.open_url(&url))).into_any_element()
                });
            }
        }
        if let Some(activity) = live_activity(m.activity.as_ref()) {
            let kind = activity["kind"].as_str().unwrap_or("playing");
            let label = match kind {
                "playing" => t("profile.playing"),
                "coding" => t("profile.coding"),
                "streaming" => t("profile.streaming"),
                _ => t("profile.activeIn"),
            };
            let elapsed = activity_elapsed(activity);
            let details = [activity["details"].as_str().unwrap_or("").to_string(), elapsed].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            out.push(
                div()
                    .my(px(4.))
                    .p(px(10.))
                    .rounded(px(8.))
                    .bg(mix(rgb(0x1e1b4b), 0.4, base))
                    .border_1()
                    .border_color(mix(rgb(0x818cf8), 0.3, base))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(40.))
                            .rounded(px(4.))
                            .bg(mix(rgb(0x312e81), 0.6, base))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon("gamepad-2", 20., rgb(0xa5b4fc))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .child(div().text_size(px(10.)).line_height(px(15.)).font_weight(FontWeight::BOLD).text_color(rgb(0xa5b4fc)).child(label))
                            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).text_color(white).child(activity["name"].as_str().unwrap_or("").to_string()))
                            .when(!details.is_empty(), |d| d.child(div().truncate().text_color(gray).child(details))),
                    )
                    .into_any_element(),
            );
        }
        out
    }
}

/// One read-and-follow round, off the UI thread.
fn tick(client: &crate::api::Client, host_id: &str, applied: Option<String>, paused_by_us: bool) -> anyhow::Result<TickResult> {
    let data = client.settings_get(&format!("/api/listen?host={}", url::form_urlencoded::byte_serialize(host_id.as_bytes()).collect::<String>()))?;
    let activity = data.get("activity").filter(|a| a.is_object()).cloned();
    let offset = data.get("serverNow").and_then(Value::as_f64).unwrap_or_else(now_ms) - now_ms();
    let mut out = TickResult { activity: activity.clone(), applied, paused_by_us, stop: false };
    if !spotify::can_control() {
        return Ok(out);
    }
    let local = spotify::state();
    match next_step(activity.as_ref(), local.as_ref(), &out.applied, out.paused_by_us, now_ms() + offset) {
        Step::Play(id, pos) => {
            out.applied = Some(id.clone());
            out.paused_by_us = false;
            spotify::play(&id, pos);
        }
        Step::Seek(pos) => spotify::seek(pos),
        Step::Pause => {
            out.paused_by_us = true;
            spotify::pause();
        }
        Step::Stop => out.stop = true,
        Step::None => {}
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_ids() {
        assert_eq!(spotify::track_id_of("spotify:track:4uLU6hMCjMI75M1A2tKUQC").as_deref(), Some("4uLU6hMCjMI75M1A2tKUQC"));
        assert_eq!(spotify::track_id_of("https://open.spotify.com/intl-de/track/4uLU6hMCjMI75M1A2tKUQC?si=x").as_deref(), Some("4uLU6hMCjMI75M1A2tKUQC"));
        assert!(spotify::track_id_of("spotify:track:short").is_none());
    }

    #[test]
    fn steps() {
        let host = json!({ "trackId": "4uLU6hMCjMI75M1A2tKUQC", "positionMs": 1000, "positionAt": 5000, "isPlaying": true });
        assert!(matches!(next_step(Some(&host), None, &None, false, 6000.), Step::Play(_, p) if (p - 2000.).abs() < 1.));
        let local = Local { track_id: Some("4uLU6hMCjMI75M1A2tKUQC".into()), position_ms: Some(90_000.), playing: true };
        assert!(matches!(next_step(Some(&host), Some(&local), &Some("4uLU6hMCjMI75M1A2tKUQC".into()), false, 6000.), Step::Seek(_)));
        assert!(matches!(next_step(None, Some(&local), &Some("4uLU6hMCjMI75M1A2tKUQC".into()), false, 6000.), Step::Pause));
    }
}
