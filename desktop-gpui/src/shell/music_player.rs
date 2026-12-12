//! The room's music, out of the chat: MiniMusicBar (components/mini-music-bar.tsx) in the sidebar
//! while your voice room's bot plays, and the full-screen MusicPlayer (components/music-player.tsx,
//! music-player.css): where it plays, the views (Lyrics, Up next, Search, Playlists, DJ), the song
//! with its cover, progress, controls and your own volume, and the chosen view beside it.

use crate::i18n::tv;
use crate::i18n::t;
use crate::i18n::Upper;
use std::cell::Cell;

use gpui::{AnimationExt as _, AnyElement, Context, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, rgb};
use serde_json::{Value, json};

use super::Shell;
use crate::theme::{DISPLAY_FONT, MONO_FONT, Theme};
use crate::ui;

/// One song in a room's player (lib/protocol.ts Track), as far as these views read it.
#[derive(Clone, Default)]
pub(super) struct Song {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) thumbnail: Option<String>,
    pub(super) duration: Option<f64>,
    pub(super) requested_by: String,
    pub(super) playlist: Option<String>,
    pub(super) page_url: Option<String>,
}

impl Song {
    fn from(v: &Value) -> Option<Song> {
        let o = v.as_object()?;
        let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        Some(Song {
            id: s("id"),
            title: s("title"),
            artist: s("artist"),
            thumbnail: o.get("thumbnail").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string),
            duration: o.get("duration").and_then(Value::as_f64),
            requested_by: s("requestedBy"),
            playlist: o.get("playlist").and_then(|p| p.get("name")).and_then(Value::as_str).map(str::to_string),
            page_url: o.get("pageUrl").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string),
        })
    }
}

/// PlayerState, read: the song, what is up next, paused, where it is.
pub(super) struct Room {
    pub(super) track: Option<Song>,
    pub(super) queue: Vec<Song>,
    pub(super) paused: bool,
    pub(super) position_ms: f64,
    pub(super) loop_mode: String,
}

/// LyricsData: timed lines (or plain text) for the playing song.
struct Lyrics {
    track: String,
    /// (start in s, text, the words when the song is timed word by word)
    lines: Vec<(f64, String, Option<Vec<Word>>)>,
    plain: String,
}

/// TimedWord (lib/musicbot.ts): when a word starts and ends (s), the word, and when each of its
/// letters is reached (ms from its start).
#[derive(Clone)]
struct Word {
    start: Option<f64>,
    end: Option<f64>,
    text: String,
    letters: Vec<f64>,
}

/// wordFill(): how much of a word is sung `ms` after it starts, letter by letter when known.
fn word_fill(w: &Word, ms: f64) -> f64 {
    let (Some(start), Some(end)) = (w.start, w.end) else { return if ms >= 0. { 1. } else { 0. } };
    if ms <= 0. {
        return 0.;
    }
    let length = ((end - start) * 1000.).max(1.);
    if ms >= length {
        return 1.;
    }
    if w.letters.is_empty() {
        return ms / length;
    }
    let done = w.letters.iter().take_while(|l| **l <= ms).count();
    if done >= w.letters.len() {
        return 1.;
    }
    let from = if done > 0 { w.letters[done - 1] } else { 0. };
    let to = (from + 1.).max(w.letters[done]);
    (done as f64 + (ms - from) / (to - from)) / w.letters.len() as f64
}

pub(super) struct MusicPlayer {
    room: Option<String>,
    tab: &'static str,
    note: Option<(String, std::time::Instant)>,
    busy: bool,
    lyrics: Option<Lyrics>,
    lyrics_loading: Option<String>,
    finding: bool,
    lyrics_error: Option<String>,
    lyrics_scroll: gpui::ScrollHandle,
    last_line: Cell<Option<usize>>,
    lyrics_asked: std::cell::RefCell<Option<String>>,
    volume_spot: super::profile_card::Spot,
    search: gpui::Entity<crate::input::TextInput>,
    results: Option<Vec<Found>>,
    searched: String,
    searching: bool,
    search_error: Option<String>,
    /// "next" or "queue" by url, once added.
    added: std::collections::HashMap<String, &'static str>,
    /// AlbumResult: albums found by name, above the songs.
    albums: Vec<Album>,
    /// The queue as just reordered (song ids) and the queue it was made from (queueSignature).
    pending_order: Option<(Vec<String>, String)>,
    /// The song to move and the ones that were after it (Target), while a move waits to be sent.
    move_target: Option<(String, Vec<String>)>,
    move_flight: bool,
    /// The song whose handle has the keyboard (arrow keys move it).
    pub(super) grip: Option<String>,
    /// A song being dragged and where it would land (the id it lands before, None = the end).
    drag_drop: Option<(String, Option<String>)>,
    _search_sub: gpui::Subscription,
    playlists: Option<Vec<Playlist>>,
    playlists_error: Option<String>,
    playlists_loading: bool,
    open_list: Option<String>,
    pub(super) sheet: Option<Sheet>,
    dj: Option<Value>,
    dj_error: Option<String>,
    dj_busy: bool,
    dj_mode: &'static str,
    dj_vibe: &'static str,
    dj_style: &'static str,
    dj_style_open: bool,
    dj_polled: Cell<Option<std::time::Instant>>,
    settings: Option<Value>,
    settings_asked: Cell<bool>,
}

const DJ_MODES: [(&str, &str, &str); 2] = [("real", "Real DJ", "Picks the order and remixes as it goes"), ("auto", "Auto DJ", "Mixes your queue in order")];
const VIBES: [(&str, &str); 3] = [("chill", "Chill"), ("club", "Club"), ("hype", "Hype")];
const MIX_STYLES: [(&str, &str); 10] = [("auto", "DJ's choice"), ("blend", "Blend"), ("fade", "Fade"), ("echo", "Echo out"), ("filter", "Filter sweep"), ("brake", "Brake"), ("spinback", "Spinback"), ("cut", "Cut"), ("drum_bridge", "Drum bridge"), ("mashup", "Mashup")];
const MOVES: [(&str, &str); 5] = [("drop", "Drop"), ("acapella", "Acapella"), ("beatbreak", "Beat break"), ("stutter", "Stutter"), ("echo", "Echo")];

/// RoomPlaylist.
#[derive(Clone)]
struct Playlist {
    name: String,
    count: i64,
    cover: Option<String>,
    description: Option<String>,
    auto: bool,
    can_edit: bool,
    /// (title, duration text, thumbnail)
    tracks: Vec<(String, String, Option<String>)>,
}

/// AlbumResult (lib/albums.ts): an album a search found.
#[derive(Clone)]
struct Album {
    title: String,
    artist: String,
    cover: Option<String>,
    year: Option<i64>,
    tracks: Option<i64>,
    url: String,
}

/// A queue row being dragged by its handle (the drag ghost is a copy of the row).
#[derive(Clone)]
struct DraggedSong {
    id: String,
    title: String,
    artist: String,
    width: f32,
}

impl gpui::Render for DraggedSong {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let ink: Hsla = Theme::ink().into();
        div()
            .w(px(self.width))
            .h(px(60.))
            .px(px(12.))
            .rounded(px(12.))
            .bg(Theme::paper())
            .border_1()
            .border_color(Hsla::from(Theme::lavender()).opacity(0.6))
            .shadow(ui::card_shadow())
            .flex()
            .items_center()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(self.title.clone()))
                    .child(div().text_size(px(12.)).line_height(px(18.)).text_color(Theme::muted()).child(self.artist.clone())),
            )
    }
}

/// SongResult: a search hit.
#[derive(Clone)]
struct Found {
    title: String,
    artist: String,
    duration: Option<f64>,
    thumbnail: Option<String>,
    url: String,
    words: bool,
}

/// isSongLink: a YouTube or Spotify page.
fn is_song_link(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && u.host_str().is_some_and(|h| {
                let h = h.trim_start_matches("www.").trim_start_matches("m.").trim_start_matches("music.");
                h == "youtube.com" || h == "youtu.be" || u.host_str() == Some("open.spotify.com")
            })
    })
}

/// songQuery(): what the bot finds a track by, its page or its name.
/// queueSignature: ids joined into one comparable string.
fn queue_signature(queue: &[Song]) -> String {
    queue.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join("\n")
}

/// applyOrder: songs still queued take the order they were given, new ones stay at the end.
fn apply_order(queue: &[Song], order: &[String]) -> Vec<Song> {
    let mut left: Vec<Option<&Song>> = queue.iter().map(Some).collect();
    let mut out = Vec::new();
    for id in order {
        if let Some(slot) = left.iter_mut().find(|s| s.is_some_and(|s| s.id == *id)) {
            out.push(slot.take().unwrap().clone());
        }
    }
    out.extend(left.into_iter().flatten().cloned());
    out
}

/// moveBefore: the ids with `id` taken out and put just before `before` (the end when None or unknown).
fn move_before(ids: &[String], id: &str, before: Option<&str>) -> Vec<String> {
    if !ids.iter().any(|i| i == id) {
        return ids.to_vec();
    }
    let mut rest: Vec<String> = ids.iter().filter(|i| *i != id).cloned().collect();
    let at = before.and_then(|b| rest.iter().position(|i| i == b)).unwrap_or(rest.len());
    rest.insert(at, id.to_string());
    rest
}

/// followers: the ids that follow `id`, in order.
fn followers(ids: &[String], id: &str) -> Vec<String> {
    ids.iter().position(|i| i == id).map(|at| ids[at + 1..].to_vec()).unwrap_or_default()
}

/// planMove: (from, to) for taking `id` to just before the first of `successors` still queued
/// (the end when none is); None when it left the queue or would not change place.
fn plan_move(queue: &[String], id: &str, successors: &[String]) -> Option<(usize, usize)> {
    let from = queue.iter().position(|i| i == id)?;
    let rest: Vec<&String> = queue.iter().filter(|i| *i != id).collect();
    let before = successors.iter().find(|o| *o != id && rest.contains(o));
    let to = before.and_then(|b| rest.iter().position(|i| *i == b)).unwrap_or(rest.len());
    (to != from).then_some((from, to))
}

/// Over its own row a dragged song keeps its place: it lands before whatever follows it.
fn ids_after(_dragged: &str, _own: &str, next: &Option<String>) -> Option<String> {
    next.clone()
}

fn song_query(t: &Song) -> String {
    match t.page_url.as_deref().filter(|u| is_song_link(u)) {
        Some(u) => u.to_string(),
        None => format!("{} {}", t.artist, t.title).trim().to_string(),
    }
}

/// PlaylistSheet: "Add to playlist" (a song) or "New playlist" (none), over the whole player.
pub(super) struct Sheet {
    /// (title, query)
    song: Option<(String, String)>,
    name: gpui::Entity<crate::input::TextInput>,
    /// The playlist being added to, or "" while making a new one.
    saving: Option<String>,
    problem: Option<String>,
    _sub: gpui::Subscription,
}

/// clock(): m:ss, or h:mm:ss; "–:––" when unknown.
fn clock(seconds: Option<f64>) -> String {
    let Some(s) = seconds.filter(|s| s.is_finite()) else { return "–:––".into() };
    let whole = s.max(0.).floor() as i64;
    let (h, m, r) = (whole / 3600, (whole % 3600) / 60, whole % 60);
    if h > 0 { format!("{h}:{m:02}:{r:02}") } else { format!("{m}:{r:02}") }
}

const TABS: [(&str, &str, &str); 5] = [("lyrics", "Lyrics", "mic-vocal"), ("queue", "Up next", "list-music"), ("search", "Search", "search"), ("playlists", "Playlists", "library"), ("dj", "DJ", "disc-3")];

impl MusicPlayer {
    /// Typing in the search bar: Space is a space there, not play / pause.
    pub(super) fn typing(&self, window: &Window, cx: &gpui::App) -> bool {
        gpui::Focusable::focus_handle(&self.search, cx).is_focused(window) || self.sheet.as_ref().is_some_and(|s| gpui::Focusable::focus_handle(&s.name, cx).is_focused(window))
    }

    pub(super) fn dev_sheet(&self) -> bool {
        std::env::var_os("HOFFLE_DEV_PLAYER_SHEET").is_some() && self.sheet.is_none() && self.playlists.is_some()
    }

    pub(super) fn dev_search(&mut self, q: &str, cx: &mut gpui::App) {
        self.search.update(cx, |i, cx| i.set_text(q.to_string(), cx));
    }

    pub(super) fn dev_tab(&mut self, tab: &str) {
        self.tab = TABS.iter().find(|t| t.0 == tab).map(|t| t.0).unwrap_or("lyrics");
        // HOFFLE_DEV_PLAYER_ALBUMS=1: made-up search results with albums (only to look at).
        if self.tab == "search" && std::env::var_os("HOFFLE_DEV_PLAYER_ALBUMS").is_some() {
            self.albums = vec![
                Album { title: "Hurry Up, We're Dreaming".into(), artist: "M83".into(), cover: None, year: Some(2011), tracks: Some(22), url: "deezer:album:1".into() },
                Album { title: "Saturdays = Youth".into(), artist: "M83".into(), cover: None, year: None, tracks: None, url: "deezer:album:2".into() },
            ];
            self.results = Some(vec![Found { title: "Midnight City".into(), artist: "M83".into(), duration: Some(243.), thumbnail: None, url: "u1".into(), words: true }]);
            self.searched = "m83".into();
            self.added.insert("deezer:album:2".into(), "queue");
        }
    }
}

impl Shell {
    /// heard() + playbackPosition(): a room's player as it sounds now.
    pub(super) fn room_player(&self, room: &str) -> Option<Room> {
        let v = self.players.get(room)?;
        let track = v.get("track").and_then(Song::from);
        let paused = v.get("paused").and_then(Value::as_bool).unwrap_or(false);
        let at = v.get("positionMs").and_then(Value::as_f64).unwrap_or(0.);
        let updated = v.get("updatedAt").and_then(Value::as_f64).unwrap_or(0.);
        let mut position_ms = if track.is_none() { 0. } else if paused { at } else { at + (self.hub_now() - updated).max(0.) };
        if let Some(d) = track.as_ref().and_then(|t| t.duration) {
            position_ms = position_ms.min(d * 1000.);
        }
        Some(Room {
            track,
            queue: v.get("queue").and_then(Value::as_array).map(|a| a.iter().filter_map(Song::from).collect()).unwrap_or_default(),
            paused,
            position_ms,
            loop_mode: v.get("loop").and_then(Value::as_str).unwrap_or("off").to_string(),
        })
    }

    /// Re-render four times a second while a song moves on screen (the web's 250ms clock).
    pub(super) fn music_tick(&self, cx: &mut Context<Self>) {
        if self.music_tick.get() {
            return;
        }
        self.music_tick.set(true);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
            this.update(cx, |this, cx| {
                this.music_tick.set(false);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn open_music_player(&mut self, room: Option<String>, cx: &mut Context<Self>) {
        let room = room.or_else(|| self.call.as_ref().map(|c| c.channel_id.clone())).or_else(|| {
            self.server().and_then(|s| s.channels.iter().find(|c| c.kind == "voice" && self.players.get(&c.id).is_some_and(|p| !p["track"].is_null())).map(|c| c.id.clone()))
        });
        let search = cx.new(|cx| {
            crate::input::TextInput::new(t("music.player.searchPlaceholder"), cx).look(crate::input::Look { size: 15., line_height: 20., height: 20., color: Theme::ink().into(), placeholder: Theme::muted().into() })
        });
        let search_sub = cx.subscribe(&search, |this, _, event, cx| match event {
            crate::input::InputEvent::Submit => this.player_search(cx),
            crate::input::InputEvent::Escape => this.close_music_player(cx),
            _ => cx.notify(),
        });
        self.music_player = Some(MusicPlayer {
            room,
            tab: "lyrics",
            note: None,
            busy: false,
            lyrics: None,
            lyrics_loading: None,
            finding: false,
            lyrics_error: None,
            lyrics_scroll: gpui::ScrollHandle::new(),
            last_line: Cell::new(None),
            lyrics_asked: std::cell::RefCell::new(None),
            volume_spot: super::profile_card::spot(),
            search,
            results: None,
            searched: String::new(),
            searching: false,
            search_error: None,
            added: Default::default(),
            albums: Vec::new(),
            pending_order: None,
            move_target: None,
            move_flight: false,
            grip: None,
            drag_drop: None,
            _search_sub: search_sub,
            playlists: None,
            playlists_error: None,
            playlists_loading: false,
            open_list: None,
            sheet: None,
            dj: None,
            dj_error: None,
            dj_busy: false,
            dj_mode: "real",
            dj_vibe: "club",
            dj_style: "auto",
            dj_style_open: false,
            dj_polled: Cell::new(None),
            settings: None,
            settings_asked: Cell::new(false),
        });
        // Fetched as soon as the player opens, as the web does (the bot can take a few seconds).
        self.load_playlists(cx);
        cx.notify();
    }

    pub(super) fn close_music_player(&mut self, cx: &mut Context<Self>) {
        self.music_player = None;
        cx.notify();
    }

    fn music_in_room(&self) -> bool {
        let Some(p) = self.music_player.as_ref() else { return false };
        p.room.is_some() && p.room.as_deref() == self.call.as_ref().map(|c| c.channel_id.as_str())
    }

    /// command(): a silent music command in the room; you must be in it.
    fn player_command(&mut self, text: String, announce: bool, cx: &mut Context<Self>) {
        self.player_command_mark(text, announce, None, cx);
    }

    /// player_command, and on success marks a search result (url, how) as added.
    fn player_command_mark(&mut self, text: String, announce: bool, mark: Option<(String, &'static str)>, cx: &mut Context<Self>) {
        let in_room = self.music_in_room();
        let Some(p) = self.music_player.as_mut() else { return };
        let Some(room) = p.room.clone() else { return };
        if !in_room {
            let name = self.channel_by_id(&room).map(|c| c.name.clone()).unwrap_or_else(|| "the voice room".into());
            self.music_note(format!("Join {name} to control its music."), cx);
            return;
        }
        p.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_command(&text, &room, None, true) }).await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.music_player.as_mut() {
                    p.busy = false;
                }
                if let (Ok(_), Some((url, how))) = (&result, mark) {
                    if let Some(p) = this.music_player.as_mut() {
                        p.added.insert(url, how);
                    }
                }
                match result {
                    Ok(v) if announce => {
                        if let Some(text) = v.get("text").and_then(Value::as_str) {
                            this.music_note(text.to_string(), cx);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => this.music_note(if e.to_string().is_empty() { "That did not work.".into() } else { e.to_string() }, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `.mp-note`: a line at the bottom for five seconds.
    fn music_note(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(p) = self.music_player.as_mut() else { return };
        let at = std::time::Instant::now();
        p.note = Some((text, at));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(5)).await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.music_player.as_mut()
                    && p.note.as_ref().is_some_and(|(_, t)| *t == at)
                {
                    p.note = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The hub's seek, for everyone in the room.
    fn player_seek(&mut self, ms: f64, cx: &mut Context<Self>) {
        if !self.music_in_room() {
            return;
        }
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return };
        let duration = self.room_player(&room).and_then(|r| r.track).and_then(|t| t.duration).map(|d| d * 1000.);
        let ms = duration.map(|d| ms.min(d - 500.)).unwrap_or(ms).max(0.).round();
        self.hub.send(json!({ "t": "player", "channelId": room, "action": { "name": "seek", "positionMs": ms } }));
        cx.notify();
    }

    pub(super) fn player_toggle(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return };
        let Some(state) = self.room_player(&room) else { return };
        if state.track.is_some() && self.music_in_room() {
            self.player_command(if state.paused { "/resume" } else { "/pause" }.into(), false, cx);
        }
    }

    pub(super) fn player_search_pub(&mut self, cx: &mut Context<Self>) {
        self.player_search(cx);
    }

    fn load_playlists(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.music_player.as_mut() else { return };
        let Some(room) = p.room.clone() else { return };
        p.playlists_loading = true;
        p.playlists_error = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_playlists(&room) }).await;
            this.update(cx, |this, cx| {
                let Some(p) = this.music_player.as_mut() else { return };
                p.playlists_loading = false;
                match result {
                    Ok(v) => {
                        let s = |o: &Value, k: &str| o.get(k).and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string);
                        p.playlists = Some(
                            v.get("playlists")
                                .and_then(Value::as_array)
                                .map(|a| {
                                    a.iter()
                                        .map(|l| Playlist {
                                            name: s(l, "name").unwrap_or_default(),
                                            count: l.get("count").and_then(Value::as_i64).unwrap_or(0),
                                            cover: s(l, "cover"),
                                            description: s(l, "description"),
                                            auto: l.get("auto").and_then(Value::as_bool).unwrap_or(false),
                                            can_edit: l.get("canEdit").and_then(Value::as_bool).unwrap_or(false),
                                            tracks: l
                                                .get("tracks")
                                                .and_then(Value::as_array)
                                                .map(|t| t.iter().map(|t| (s(t, "title").unwrap_or_default(), s(t, "duration").unwrap_or_default(), s(t, "thumbnail"))).collect())
                                                .unwrap_or_default(),
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        );
                        // Development: HOFFLE_DEV_PLAYER_LIST=1 opens the first playlist.
                        if std::env::var_os("HOFFLE_DEV_PLAYER_LIST").is_some() && p.open_list.is_none() {
                            p.open_list = p.playlists.as_ref().and_then(|l| l.first()).map(|l| l.name.clone());
                        }
                    }
                    Err(e) => p.playlists_error = Some(if e.to_string().is_empty() { "Could not load the playlists.".into() } else { e.to_string() }),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn dev_open_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let room = self.music_player.as_ref().and_then(|p| p.room.clone()).unwrap_or_default();
        let song = self.room_player(&room).and_then(|r| r.track).map(|t| (t.title.clone(), song_query(&t)));
        self.open_sheet(song, window, cx);
    }

    /// openSheet(): Add to playlist for `song` (title, query), or New playlist.
    fn open_sheet(&mut self, song: Option<(String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        let has_lists = self.music_player.as_ref().and_then(|p| p.playlists.as_ref()).is_some_and(|l| l.iter().any(|l| l.can_edit));
        let placeholder = if has_lists && song.is_some() { t("music.player.orNewPlaylist") } else { t("music.player.playlistName") };
        let name = cx.new(|cx| crate::input::TextInput::new(placeholder, cx).look(crate::input::Look { size: 15., line_height: 20., height: 20., color: Theme::ink().into(), placeholder: Theme::muted().into() }));
        let sub = cx.subscribe(&name, |this, _, event, cx| match event {
            crate::input::InputEvent::Submit => this.sheet_create(cx),
            crate::input::InputEvent::Escape => {
                if let Some(p) = this.music_player.as_mut() {
                    p.sheet = None;
                }
                cx.notify();
            }
            _ => {
                let over = this.music_player.as_ref().and_then(|p| p.sheet.as_ref()).map(|s| s.name.clone());
                if let Some(input) = over {
                    let text = input.read(cx).text();
                    if text.chars().count() > 50 {
                        let cut: String = text.chars().take(50).collect();
                        input.update(cx, |i, cx| i.set_text(cut, cx));
                    }
                }
                cx.notify();
            }
        });
        // The web focuses the sheet, not its field.
        let _ = window;
        if let Some(p) = self.music_player.as_mut() {
            p.sheet = Some(Sheet { song, name, saving: None, problem: None, _sub: sub });
        }
        cx.notify();
    }

    /// send(): POST /api/music/playlists with a change; the answer's playlists replace ours.
    fn sheet_send(&mut self, label: String, steps: Vec<Value>, cx: &mut Context<Self>) {
        let Some(p) = self.music_player.as_mut() else { return };
        let Some(room) = p.room.clone() else { return };
        let Some(sheet) = p.sheet.as_mut() else { return };
        if sheet.saving.is_some() {
            return;
        }
        sheet.saving = Some(label);
        sheet.problem = None;
        let song = sheet.song.is_some();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut last = Value::Null;
                    let mut created: Option<String> = None;
                    for mut step in steps {
                        step["voiceChannelId"] = json!(room);
                        // Adding after making it: to the name the server answered with.
                        if step["action"] == "add_song" && let Some(name) = &created {
                            step["name"] = json!(name);
                        }
                        let made = step["action"] == "create";
                        let wanted = step["name"].as_str().unwrap_or_default().to_string();
                        last = client.music_playlist_play(step)?;
                        if made {
                            created = Some(last.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or(wanted));
                        }
                    }
                    anyhow::Ok((last, created))
                })
                .await;
            this.update(cx, |this, cx| {
                let Some(p) = this.music_player.as_mut() else { return };
                match result {
                    Ok((last, created)) => {
                        if let Some(lists) = last.get("playlists").filter(|v| v.is_array()) {
                            let _ = lists;
                            this.load_playlists(cx);
                        }
                        let Some(p) = this.music_player.as_mut() else { return };
                        let added_to = p.sheet.as_ref().and_then(|s| s.saving.clone()).filter(|l| !l.is_empty());
                        p.sheet = None;
                        let message = last.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| match (&added_to, &created) {
                            (Some(list), _) => format!("Added to {list}."),
                            (None, Some(c)) if song => format!("Added to {c}."),
                            (None, Some(c)) => format!("Created {c}."),
                            _ => "Done.".into(),
                        });
                        if let (Some(c), false) = (&created, song) {
                            p.open_list = Some(c.clone());
                            p.tab = "playlists";
                        }
                        this.music_note(message, cx);
                    }
                    Err(e) => {
                        if let Some(sheet) = p.sheet.as_mut() {
                            sheet.saving = None;
                            sheet.problem = Some(if e.to_string().is_empty() { "That did not work.".into() } else { e.to_string() });
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn sheet_create(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = self.music_player.as_ref().and_then(|p| p.sheet.as_ref()) else { return };
        let wanted = sheet.name.read(cx).text().trim().to_string();
        if wanted.is_empty() {
            return;
        }
        let mut steps = vec![json!({ "action": "create", "name": wanted })];
        if let Some((_, query)) = &sheet.song {
            steps.push(json!({ "action": "add_song", "name": wanted, "query": query }));
        }
        self.sheet_send(String::new(), steps, cx);
    }

    /// The sheet over the player: your playlists to add to, and a name to make a new one.
    fn render_sheet(&self, p: &MusicPlayer, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sheet = p.sheet.as_ref()?;
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let on_accent: Hsla = rgb(0x15121f).into();
        let paper: Hsla = Theme::paper().into();
        let mine: Vec<Playlist> = p.playlists.as_ref().map(|l| l.iter().filter(|l| l.can_edit).cloned().collect()).unwrap_or_default();
        let w = 420f32.min(f32::from(window.viewport_size().width) - 32.);
        let mut card = div()
            .id("mp-sheet")
            .w(px(w))
            .max_h(px(560f32.min(f32::from(window.viewport_size().height) - 32.)))
            .p(px(16.))
            .rounded(px(16.))
            .border_1()
            .border_color(Theme::line())
            .bg(Theme::panel())
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.42), offset: gpui::point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(0.) }])
            .flex()
            .flex_col()
            .gap(px(12.))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(if sheet.song.is_some() { t("music.player.addToPlaylist") } else { t("music.player.newPlaylist") }))
                            .children(sheet.song.as_ref().map(|(title, _)| div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(ui::fit(window, title, FontWeight::NORMAL, 12., px(w - 32. - 40.))))),
                    )
                    .child(div().id("mp-sheet-close").flex_none().size(px(32.)).rounded_full().flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(ink.opacity(0.1))).child(ui::icon("x", 16., ink)).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.music_player.as_mut() {
                            p.sheet = None;
                        }
                        cx.notify();
                    }))),
            );
        if sheet.song.is_some() {
            if let Some(err) = &p.playlists_error {
                card = card.child(div().px(px(8.)).text_size(px(13.)).text_color(Theme::coral()).child(err.clone()));
            } else if p.playlists.is_none() {
                card = card.child(div().text_size(px(13.)).text_color(muted).child(t("music.player.loadingPlaylists")));
            } else if mine.is_empty() {
                card = card.child(div().text_size(px(13.)).text_color(muted).child(t("music.player.makeOneHere")));
            } else {
                let mut list = div().id("mp-sheet-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(2.));
                for (n, l) in mine.iter().enumerate() {
                    let name = l.name.clone();
                    let busy = sheet.saving.is_some();
                    let spinning = sheet.saving.as_deref() == Some(l.name.as_str());
                    let thumb: AnyElement = match &l.cover {
                        Some(src) => div().size(px(44.)).flex_none().rounded(px(8.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().object_fit(gpui::ObjectFit::Cover)).into_any_element(),
                        None => div().size(px(44.)).flex_none().rounded(px(8.)).bg(rgb(0x252040)).flex().items_center().justify_center().child(ui::icon("music-2", 16., muted)).into_any_element(),
                    };
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("mp-sheet-{n}")))
                            .flex_none()
                            .h(px(60.))
                            .px(px(10.))
                            .rounded(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .hover(move |s| s.bg(ink.opacity(0.06)))
                            .child(thumb)
                            .child(div().flex_1().min_w_0().flex().flex_col().child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, &l.name, FontWeight::SEMIBOLD, 14., px(w - 32. - 20. - 56. - 28.)))).child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(format!("{} {}", l.count, if l.count == 1 { "song" } else { "songs" }))))
                            .when(spinning, |d| d.child(ui::icon("loader-2", 16., muted)))
                            .when(!busy, |d| {
                                d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                    let query = this.music_player.as_ref().and_then(|p| p.sheet.as_ref()).and_then(|s| s.song.as_ref()).map(|s| s.1.clone()).unwrap_or_default();
                                    this.sheet_send(name.clone(), vec![json!({ "action": "add_song", "name": name, "query": query })], cx);
                                }))
                            }),
                    );
                }
                card = card.child(list);
            }
        }
        let can = !sheet.name.read(cx).text().trim().is_empty() && sheet.saving.is_none();
        card = card.child(
            div()
                .flex_none()
                .mb(px(12.))
                .h(px(46.))
                .pl(px(16.))
                .pr(px(6.))
                .rounded_full()
                .border_1()
                .border_color(Theme::line())
                .bg(paper.opacity(0.72))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().flex_1().min_w_0().child(sheet.name.clone()))
                .child(
                    div()
                        .id("mp-sheet-create")
                        .h(px(34.))
                        .px(px(16.))
                        .rounded_full()
                        .bg(lavender)
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(on_accent)
                        .when(!can, |d| d.opacity(0.42))
                        .when(can, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.sheet_create(cx))))
                        .child(if sheet.saving.as_deref() == Some("") { ui::icon("loader-2", 16., on_accent).into_any_element() } else { t("dev.createBtn").into_any_element() }),
                ),
        );
        if let Some(problem) = &sheet.problem {
            card = card.child(div().px(px(8.)).text_size(px(13.)).text_color(Theme::coral()).child(problem.clone()));
        }
        Some(
            div()
                .id("mp-sheet-scrim")
                .absolute()
                .inset_0()
                .p(px(16.))
                .bg(paper.opacity(0.55))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.music_player.as_mut() {
                        p.sheet = None;
                    }
                    cx.notify();
                }))
                .child(card)
                .into_any_element(),
        )
    }

    /// The booth's state, every 3s while the DJ view is open.
    fn poll_dj(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_club(&room) }).await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.music_player.as_mut() {
                    match result {
                        Ok(v) => {
                            p.dj = Some(v);
                            p.dj_error = None;
                        }
                        Err(e) => p.dj_error = Some(if e.to_string().is_empty() { "The DJ booth did not answer.".into() } else { e.to_string() }),
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// /settings, read (works from outside the room): AutoMix, Smart Autoplay, the radios.
    fn load_room_settings(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_command("/settings", &room, None, true) }).await;
            this.update(cx, |this, cx| {
                if let (Ok(v), Some(p)) = (result, this.music_player.as_mut())
                    && let Some(state) = v.get("state").filter(|s| s.is_object())
                {
                    p.settings = Some(state.clone());
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// change(): a settings command; its answer's state replaces ours.
    fn change_room_setting(&mut self, text: String, cx: &mut Context<Self>) {
        if !self.music_in_room() {
            return;
        }
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_command(&text, &room, None, true) }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(v) => {
                        if let (Some(state), Some(p)) = (v.get("state").filter(|s| s.is_object()), this.music_player.as_mut()) {
                            p.settings = Some(state.clone());
                        }
                    }
                    Err(e) => this.music_note(e.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// booth(): a DJ booth control, in the room only.
    fn booth(&mut self, body: Value, cx: &mut Context<Self>) {
        if !self.music_in_room() {
            return self.music_note("Join the room to DJ.".into(), cx);
        }
        let Some(p) = self.music_player.as_mut() else { return };
        let Some(room) = p.room.clone() else { return };
        p.dj_busy = true;
        let mut body = body;
        body["voiceChannelId"] = json!(room);
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_club_post(body) }).await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.music_player.as_mut() {
                    p.dj_busy = false;
                }
                match result {
                    Ok(v) => {
                        let notice = v.get("notice").and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string);
                        if let Some(p) = this.music_player.as_mut() {
                            p.dj = Some(v);
                        }
                        if let Some(n) = notice {
                            this.music_note(n, cx);
                        }
                    }
                    Err(e) => this.music_note(if e.to_string().is_empty() { "The DJ booth did not answer.".into() } else { e.to_string() }, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// openBooth(): the bot's full DJ booth, in the browser.
    fn open_booth(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.musicwatch_link(&room, "dj") }).await;
            this.update(cx, |this, cx| match result.ok().and_then(|v| v.get("url").and_then(Value::as_str).map(str::to_string)) {
                Some(url) => cx.open_url(&url),
                None => this.music_note("The DJ booth did not open.".into(), cx),
            })
            .ok();
        })
        .detach();
    }

    /// playPlaylist(): play or queue it in the room, from a song if given.
    fn play_playlist(&mut self, name: String, mode: &'static str, start: usize, start_title: Option<String>, cx: &mut Context<Self>) {
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return };
        if !self.music_in_room() {
            let rn = self.channel_by_id(&room).map(|c| c.name.clone()).unwrap_or_else(|| "the voice room".into());
            return self.music_note(format!("Join {rn} to play music there."), cx);
        }
        let body = json!({ "voiceChannelId": room, "name": name, "mode": mode, "start": start, "startTitle": start_title });
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_playlist_play(body) }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(v) => {
                        this.music_note(v.get("message").and_then(Value::as_str).unwrap_or("Done.").to_string(), cx);
                        if mode == "play"
                            && let Some(p) = this.music_player.as_mut()
                        {
                            p.tab = "lyrics";
                        }
                    }
                    Err(e) => this.music_note(if e.to_string().is_empty() { "That playlist did not start.".into() } else { e.to_string() }, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// submit(): GET /api/music/search for what was typed.
    fn player_search(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.music_player.as_mut() else { return };
        let text = p.search.read(cx).text().trim().to_string();
        if text.is_empty() || p.searching {
            return;
        }
        p.searching = true;
        p.search_error = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            // Albums come alongside the songs; either may fail without hiding the other.
            let (q, q2, c2) = (text.clone(), text.clone(), client.clone());
            let songs = cx.background_executor().spawn(async move { client.music_search(&q) });
            let albums = cx.background_executor().spawn(async move { c2.music_albums(&q2) });
            let (songs, albums) = (songs.await, albums.await);
            this.update(cx, |this, cx| {
                let Some(p) = this.music_player.as_mut() else { return };
                p.searching = false;
                let found: Vec<Album> = albums
                    .as_ref()
                    .ok()
                    .and_then(|v| v.get("results").and_then(Value::as_array))
                    .map(|a| {
                        a.iter()
                            .filter_map(|r| {
                                Some(Album {
                                    title: r.get("title").and_then(Value::as_str).unwrap_or("Unknown album").to_string(),
                                    artist: r.get("artist").and_then(Value::as_str).unwrap_or_default().to_string(),
                                    cover: r.get("cover").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string),
                                    year: r.get("year").and_then(Value::as_i64).filter(|y| *y != 0),
                                    tracks: r.get("tracks").and_then(Value::as_i64).filter(|y| *y != 0),
                                    url: r.get("url")?.as_str()?.to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                match songs {
                    Err(e) if found.is_empty() => p.search_error = Some(if e.to_string().is_empty() { "Search failed.".into() } else { e.to_string() }),
                    songs => {
                        p.results = Some(
                            songs
                                .ok()
                                .and_then(|v| v.get("results").and_then(Value::as_array).cloned())
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|r| {
                                            Some(Found {
                                                title: r.get("title")?.as_str()?.to_string(),
                                                artist: r.get("artist").and_then(Value::as_str).unwrap_or_default().to_string(),
                                                duration: r.get("duration").and_then(Value::as_f64),
                                                thumbnail: r.get("thumbnail").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string),
                                                url: r.get("url")?.as_str()?.to_string(),
                                                words: r.get("words").and_then(Value::as_bool).unwrap_or(false),
                                            })
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        );
                        p.albums = found;
                        p.searched = text;
                        p.added.clear();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// AlbumResults add(): /album (the end of the queue) or /albumnext (right after the song on).
    fn player_album(&mut self, url: String, how: &'static str, cx: &mut Context<Self>) {
        if !self.music_in_room() || self.music_player.as_ref().is_none_or(|p| p.busy) {
            return;
        }
        let command = if how == "next" { "/albumnext" } else { "/album" };
        self.player_command_mark(format!("{command} {url}"), true, Some((url.clone(), how)), cx);
    }

    // ---- Up next: reordering (components/queue-reorder.tsx, lib/queue-order.ts) ----

    /// The queue as shown: the room's, in the order just asked for while that is still fresh.
    fn shown_queue(&self, p: &MusicPlayer, queue: &[Song]) -> Vec<Song> {
        let signature = queue_signature(queue);
        match &p.pending_order {
            Some((order, base)) if p.move_flight || *base == signature || p.move_target.is_some() => apply_order(queue, order),
            _ => queue.to_vec(),
        }
    }

    /// commit(): shows the new order at once and sends it. False when nothing changes place.
    fn queue_commit(&mut self, id: &str, before: Option<&str>, cx: &mut Context<Self>) -> bool {
        let Some(room) = self.music_player.as_ref().and_then(|p| p.room.clone()) else { return false };
        let queue = self.room_player(&room).map(|r| r.queue).unwrap_or_default();
        let Some(p) = self.music_player.as_ref() else { return false };
        let shown: Vec<String> = self.shown_queue(p, &queue).iter().map(|s| s.id.clone()).collect();
        let order = move_before(&shown, id, before);
        if order == shown {
            return false;
        }
        let base = queue_signature(&queue);
        let Some(p) = self.music_player.as_mut() else { return false };
        let base = p.pending_order.take().map(|(_, b)| b).unwrap_or(base);
        p.move_target = Some((id.to_string(), followers(&order, id)));
        p.pending_order = Some((order, base));
        if !p.move_flight {
            self.send_moves(room, cx);
        }
        cx.notify();
        true
    }

    /// send(): moves one at a time, each worked out from the queue the last one left.
    fn send_moves(&mut self, room: String, cx: &mut Context<Self>) {
        let Some(p) = self.music_player.as_mut() else { return };
        p.move_flight = true;
        cx.spawn(async move |this, cx| {
            let mut known: Option<Vec<String>> = None;
            let mut ok = true;
            loop {
                let step = this
                    .update(cx, |this, _| {
                        let target = this.music_player.as_mut().and_then(|p| p.move_target.take())?;
                        let ids = known.clone().unwrap_or_else(|| this.room_player(&room).map(|r| r.queue.iter().map(|s| s.id.clone()).collect()).unwrap_or_default());
                        Some((target, ids))
                    })
                    .ok()
                    .flatten();
                let Some(((id, successors), ids)) = step else { break };
                let Some((from, to)) = plan_move(&ids, &id, &successors) else { continue };
                let (client, room2) = (this.update(cx, |this, _| this.client.clone()).ok(), room.clone());
                let Some(client) = client else { break };
                let text = format!("/move {} {}", from + 1, to + 1);
                match cx.background_executor().spawn(async move { client.music_command(&text, &room2, None, true) }).await {
                    Ok(v) => {
                        if let Some(a) = v.get("state").and_then(|s| s.get("queue")).and_then(Value::as_array) {
                            known = Some(a.iter().filter_map(|t| t.get("id").and_then(Value::as_str).map(str::to_string)).collect());
                        }
                    }
                    Err(e) => {
                        ok = false;
                        let msg = if e.to_string().is_empty() { "That did not work.".to_string() } else { e.to_string() };
                        this.update(cx, |this, cx| this.music_note(msg, cx)).ok();
                        break;
                    }
                }
            }
            let at = std::time::Instant::now();
            this.update(cx, |this, cx| {
                if let Some(p) = this.music_player.as_mut() {
                    p.move_flight = false;
                    p.move_target = None;
                    if !ok {
                        p.pending_order = None;
                    } else if let (Some(ids), Some((order, _))) = (known, p.pending_order.as_mut()) {
                        *order = ids;
                    }
                }
                cx.notify();
                let _ = at;
            })
            .ok();
            // SETTLE_MS: the optimistic order goes if the room's state never answers.
            cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.music_player.as_mut()
                    && !p.move_flight
                {
                    p.pending_order = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Arrow keys, Home and End on a handle with the keyboard; true when the key was taken.
    pub(super) fn player_grip_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.music_player.as_ref().filter(|p| p.tab == "queue") else { return false };
        let Some(id) = p.grip.clone() else { return false };
        let Some(room) = p.room.clone() else { return false };
        if !matches!(key, "up" | "down" | "home" | "end") || !self.music_in_room() {
            return false;
        }
        let queue = self.room_player(&room).map(|r| r.queue).unwrap_or_default();
        let ids: Vec<String> = self.shown_queue(self.music_player.as_ref().unwrap(), &queue).iter().map(|s| s.id.clone()).collect();
        let Some(index) = ids.iter().position(|i| *i == id) else { return false };
        let last = ids.len() - 1;
        let to = match key {
            "up" => index.saturating_sub(1),
            "down" => (index + 1).min(last),
            "home" => 0,
            _ => last,
        };
        if to == index {
            return true;
        }
        let rest: Vec<&String> = ids.iter().filter(|i| **i != id).collect();
        let before = rest.get(to).map(|s| s.to_string());
        if self.queue_commit(&id, before.as_deref(), cx) {
            let order = move_before(&ids, &id, before.as_deref());
            let title = queue.iter().find(|s| s.id == id).map(|s| s.title.clone()).unwrap_or_default();
            let position = order.iter().position(|i| *i == id).unwrap_or(0) + 1;
            self.music_note(tv("music.player.movedAnnounce", &[("title", &title), ("position", &position.to_string()), ("total", &order.len().to_string())]), cx);
        }
        true
    }

    /// add(): /playnext (or /play when nothing plays) or /play to the end; marks it added.
    fn player_add(&mut self, url: String, how: &'static str, playing: bool, cx: &mut Context<Self>) {
        if !self.music_in_room() {
            return;
        }
        let command = if how == "next" && playing { "/playnext" } else { "/play" };
        if let Some(p) = self.music_player.as_mut() {
            p.added.insert(url.clone(), how);
        }
        self.player_command(format!("{command} {url}"), true, cx);
    }

    /// GET /api/music/lyrics: the saved lyrics, or (`find`) a search for them.
    fn load_player_lyrics(&mut self, find: bool, cx: &mut Context<Self>) {
        let Some(p) = self.music_player.as_mut() else { return };
        let Some(room) = p.room.clone() else { return };
        let key = format!("{room}:{}", self.players.get(&room).and_then(|v| v["track"]["id"].as_str()).unwrap_or_default());
        p.lyrics_loading = Some(key.clone());
        p.finding = find;
        p.lyrics_error = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.music_lyrics(&room, find) }).await;
            this.update(cx, |this, cx| {
                let Some(p) = this.music_player.as_mut() else { return };
                p.finding = false;
                match result {
                    Ok(body) => {
                        if body.get("unavailable").and_then(Value::as_bool).unwrap_or(false) {
                            p.lyrics_error = Some("The lyrics site didn't answer just now. Try again in a moment.".into());
                        } else {
                            let words_of = |n: usize| -> Option<Vec<Word>> {
                                let list: Vec<Word> = body.get("words")?.get(n)?.as_array()?.iter().filter_map(|w| {
                                    Some(Word {
                                        start: w.get(0).and_then(Value::as_f64),
                                        end: w.get(1).and_then(Value::as_f64),
                                        text: w.get(2)?.as_str()?.to_string(),
                                        letters: w.get(3).and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_f64).collect()).unwrap_or_default(),
                                    })
                                }).collect();
                                (!list.is_empty()).then_some(list)
                            };
                            // Timed words also correct the line's own start (lrclib often times another version).
                            let lines: Vec<(f64, String, Option<Vec<Word>>)> = body
                                .get("lines")
                                .and_then(Value::as_array)
                                .map(|a| {
                                    a.iter()
                                        .enumerate()
                                        .filter_map(|(n, l)| {
                                            let words = words_of(n);
                                            let at = words.as_ref().and_then(|w| w.iter().find_map(|w| w.start)).or_else(|| l.get(0)?.as_f64())?;
                                            Some((at, l.get(1)?.as_str()?.to_string(), words))
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            let plain = body.get("lyrics").and_then(Value::as_str).unwrap_or_default().to_string();
                            p.lyrics = Some(Lyrics { track: key, lines, plain });
                            p.last_line.set(None);
                        }
                    }
                    Err(e) => p.lyrics_error = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// MiniMusicBar: above the voice card while your room's bot plays.
    pub(super) fn render_mini_music_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let room = self.call.as_ref()?.channel_id.clone();
        let state = self.room_player(&room)?;
        let track = state.track.as_ref()?;
        if !state.paused {
            self.music_tick(cx);
        }
        let muted: Hsla = Theme::muted().into();
        let duration = track.duration.unwrap_or(0.) * 1000.;
        let progress = if duration > 0. { (state.position_ms / duration).min(1.) as f32 } else { 0. };
        let label = format!("{}{} · Synced", if track.title.is_empty() { "Unknown Track" } else { &track.title }, if track.artist.is_empty() { String::new() } else { format!(" - {}", track.artist) });
        let button = |id: &'static str, icon: &'static str| {
            div().id(id).size(px(16.)).p(px(2.)).cursor_pointer().text_color(muted).hover(|s| s.text_color(gpui::white())).child(ui::icon(icon, 12., muted))
        };
        let spot = self.music_bar_spot.clone();
        let pulse = gpui::Animation::new(std::time::Duration::from_secs(2)).repeat();
        Some(
            div()
                .flex_none()
                .mx(px(8.))
                .mb(px(8.))
                .p(px(10.))
                .rounded(px(12.))
                .border_1()
                .border_color(Theme::line())
                .bg(rgb(0x252040))
                .flex()
                .flex_col()
                .child(
                    div()
                        .mb(px(6.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(px(11.))
                        .line_height(px(16.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Theme::ink())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .min_w_0()
                                .flex_1()
                                // animate-pulse: down to half strength and back every 2s.
                                .child(div().flex_none().child(ui::icon("music-2", 14., Theme::lavender())).with_animation("mini-music-pulse", pulse, |d, t| d.opacity(1. - 0.5 * (1. - (t * std::f32::consts::TAU).cos()) / 2.)))
                                // 201px inside, less the 14px note, its gap, the three 16px buttons and their gaps.
                                .child(div().min_w_0().child(ui::fit(window, &label, FontWeight::SEMIBOLD, 11., px(113.)))),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(button("mini-expand", "maximize-2").tooltip(ui::tooltip(String::from("Full-screen player").to_string())).on_click(cx.listener(|this, _, _, cx| this.open_music_player(None, cx))))
                                .child(button("mini-toggle", if state.paused { "play" } else { "pause" }).tooltip(ui::tooltip(if state.paused { "Play" } else { "Pause" }.to_string())).on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(room) = this.call.as_ref().map(|c| c.channel_id.clone()) {
                                        this.hub.send(json!({ "t": "player", "channelId": room, "action": { "name": "toggle" } }));
                                    }
                                })))
                                .child(button("mini-skip", "skip-forward").tooltip(ui::tooltip(String::from("Skip track").to_string())).on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(room) = this.call.as_ref().map(|c| c.channel_id.clone()) {
                                        this.hub.send(json!({ "t": "player", "channelId": room, "action": { "name": "skip" } }));
                                    }
                                }))),
                        ),
                )
                .child(
                    div()
                        .id("mini-progress")
                        .relative()
                        .h(px(4.))
                        .rounded_full()
                        .bg(Theme::line())
                        .overflow_hidden()
                        .cursor_pointer()
                        .child(super::profile_card::track(&spot))
                        .child(div().h_full().w(gpui::relative(progress)).rounded_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(rgb(0x7c5cbf), 0.), gpui::linear_color_stop(rgb(0xc4b5fd), 1.))))
                        .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                            let b = spot.get();
                            let Some(room) = this.call.as_ref().map(|c| c.channel_id.clone()) else { return };
                            let share = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.) as f64;
                            this.hub.send(json!({ "t": "player", "channelId": room, "action": { "name": "seek", "positionMs": (share * duration).round() } }));
                        })),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_music_player(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.music_player.as_ref()?;
        let size = window.viewport_size();
        let (vw, vh) = (f32::from(size.width), f32::from(size.height));
        self.music_window_width.set(size.width);
        let scale = window.scale_factor();
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let paper: Hsla = Theme::paper().into();
        let line: Hsla = Theme::line().into();
        let on_accent: Hsla = rgb(0x15121f).into();
        let room_name = p.room.as_ref().and_then(|r| self.channel_by_id(r)).map(|c| c.name.clone());
        let state = p.room.as_ref().and_then(|r| self.room_player(r));
        let track = state.as_ref().and_then(|s| s.track.clone());
        let paused = state.as_ref().is_none_or(|s| s.paused);
        let in_room = self.music_in_room();
        let controls = in_room && track.is_some();
        if track.is_some() && !paused {
            self.music_tick(cx);
        }

        // `.mp-top`: close, where it plays, the views.
        let pad_x = (vw * 0.03).clamp(14., 40.);
        let mut tabs = div().ml_auto().flex_none().flex().gap(px(4.)).p(px(4.)).rounded_full().border_1().border_color(line).bg(Hsla::from(Theme::panel()).opacity(0.72));
        for (id, _, icon) in TABS {
            let label = t(&format!("music.tab.{id}"));
            let active = p.tab == id;
            let color = if active { on_accent } else { muted };
            let count = (id == "queue").then(|| state.as_ref().map(|s| s.queue.len()).unwrap_or(0)).filter(|n| *n > 0);
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("mp-tab-{id}")))
                    .h(px(30.))
                    .px(px(14.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .cursor_pointer()
                    .when(active, |d| d.bg(lavender))
                    .when(!active, |d| d.hover(|s| s.text_color(Theme::ink())))
                    .child(ui::icon(icon, 15., color))
                    .child(label)
                    .when_some(count, |d, n| d.child(div().min_w(px(6.)).px(px(5.)).rounded_full().bg(color.opacity(0.18)).text_size(px(11.)).line_height(px(16.)).flex().justify_center().child(n.to_string())))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(p) = this.music_player.as_mut() {
                            p.tab = id;
                            if id == "search" {
                                window.focus(&gpui::Focusable::focus_handle(&p.search, cx));
                            }
                            cx.notify();
                        }
                    })),
            );
        }
        let icon_btn = |id: SharedString, icon: &'static str, size: f32, icon_size: f32, color: Hsla| {
            div().id(id).flex_none().size(px(size)).rounded_full().flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(ink.opacity(0.1))).child(ui::icon(icon, icon_size, color))
        };
        let top = div()
            .h(px(68.))
            .px(px(pad_x))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(icon_btn("mp-close".into(), "chevron-down", 40., 22., ink).tooltip(ui::tooltip(t("music.player.closeTitle").to_string())).on_click(cx.listener(|this, _, _, cx| this.close_music_player(cx))))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(muted).child(t(if track.is_some() { if paused { "music.player.pausedIn" } else { "music.player.playingIn" } } else { "music.player.musicIn" }).upper()))
                    .child(div().truncate().font_family(DISPLAY_FONT).text_size(px(16.)).line_height(px(19.2)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(room_name.clone().unwrap_or_else(|| t("music.player.noVoiceRoom")))),
            )
            .child(tabs);

        // `.mp-body`: the song (a 260–400px column) and the view.
        let body_x = (vw * 0.04).clamp(14., 56.);
        let gap = (vw * 0.04).clamp(20., 56.);
        let body_bottom = (vh * 0.03).clamp(14., 32.);
        let left_w = 400f32.min(((vw - 2. * body_x - gap) / 2.).max(260.));
        let art = (vh * 0.46).min(left_w);
        let duration_ms = track.as_ref().and_then(|t| t.duration).unwrap_or(0.) * 1000.;
        let position_ms = state.as_ref().map(|s| s.position_ms).unwrap_or(0.);
        let progress = if duration_ms > 0. { (position_ms / duration_ms).min(1.) as f32 } else { 0. };

        let cover: AnyElement = match track.as_ref().and_then(|t| t.thumbnail.clone()) {
            Some(src) => gpui::img(self.client.absolute(&super::links::proxied(&src))).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => ui::icon("music-2", 56., muted).into_any_element(),
        };
        let mut now = div()
            .w(px(left_w))
            .flex_none()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(16.))
            .child(
                div().flex().justify_center().child(
                div()
                    .size(px(art))
                    .rounded(px(18.))
                    .overflow_hidden()
                    .bg(Hsla::from(rgb(0x252040)).opacity(0.85))
                    .shadow(vec![
                        gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.55), offset: gpui::point(px(0.), px(20.)), blur_radius: px(50.), spread_radius: px(0.) },
                        gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.4), offset: gpui::point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(0.) },
                    ])
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(cover),
                ),
            );
        let title_size = (vw * 0.024).clamp(20., 30.);
        let mut meta = div()
            .flex()
            .flex_col()
            .child(div().font_family(DISPLAY_FONT).text_size(px(title_size)).line_height(px(title_size * 1.15)).font_weight(FontWeight::BOLD).text_color(ink).line_clamp(2).child(track.as_ref().map(|t| t.title.clone()).unwrap_or_else(|| t("music.nothingPlaying"))))
            .child(div().mt(px(4.)).text_size(px(15.)).line_height(px(22.5)).text_color(muted).child(match (&track, &room_name) {
                (Some(t), _) => if t.artist.is_empty() { crate::i18n::t("music.player.unknownArtist") } else { t.artist.clone() },
                (None, Some(name)) => tv("music.player.emptyRoomHint", &[("room", &(name).to_string())]),
                (None, None) => t("music.player.joinRoomHint"),
            }));
        if let Some(t) = track.as_ref().filter(|t| !t.requested_by.is_empty()) {
            meta = meta.child(div().mt(px(4.)).text_size(px(12.)).line_height(px(18.)).text_color(rgb(0x8f89a7)).child(format!("{}{}", tv("music.player.addedBy", &[("name", &t.requested_by)]), t.playlist.as_ref().map(|p| tv("music.player.fromPlaylist", &[("name", &(p).to_string())])).unwrap_or_default())));
        }
        if track.is_some() {
            meta = meta.child(
                div().mt(px(10.)).flex().child(
                    div()
                        .id("mp-add-song")
                        .h(px(29.))
                        .px(px(12.))
                        .rounded_full()
                        .border_1()
                        .border_color(line)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .cursor_pointer()
                        .child(ui::icon("circle-plus", 14., ink))
                        .child(t("music.player.addToPlaylist"))
                        .on_click({
                            let song = track.as_ref().map(|t| (t.title.clone(), song_query(t)));
                            cx.listener(move |this, _, window, cx| this.open_sheet(song.clone(), window, cx))
                        }),
                ),
            );
        }
        now = now.child(meta);
        if let Some(t) = track.as_ref() {
            let spot = self.music_progress_spot.clone();
            now = now.child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("mp-progress")
                            .relative()
                            .h(px(6.))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(ink.opacity(0.14))
                            .when(controls, |d| d.cursor_pointer())
                            .child(super::profile_card::track(&spot))
                            .child(div().h_full().w(gpui::relative(progress)).rounded_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(rgb(0x7c5cbf), 0.), gpui::linear_color_stop(rgb(0xc4b5fd), 1.))))
                            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                let b = spot.get();
                                let share = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.) as f64;
                                this.player_seek(share * duration_ms, cx);
                            })),
                    )
                    .child(
                        div()
                            .mt(px(6.))
                            .flex()
                            .justify_between()
                            .font_family(MONO_FONT)
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(muted)
                            .child(clock(Some(position_ms / 1000.)))
                            .child(clock(t.duration)),
                    ),
            );
        }
        let busy = p.busy;
        let loop_mode = state.as_ref().map(|s| s.loop_mode.clone()).unwrap_or_else(|| "off".into());
        let has_queue = state.as_ref().is_some_and(|s| !s.queue.is_empty());
        let ctl = |id: &'static str, icon: &'static str, enabled: bool, color: Hsla| {
            icon_btn(id.into(), icon, 40., 19., color).when(!enabled, |d| d.opacity(0.42).cursor_default())
        };
        let next_loop = match loop_mode.as_str() { "off" => "queue", "queue" => "track", _ => "off" };
        let loop_label = match loop_mode.as_str() { "track" => "Repeating this song", "queue" => "Repeating the queue", _ => "Repeat is off" };
        let enabled = controls && !busy;
        now = now.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .child(ctl("mp-loop", if loop_mode == "track" { "repeat-1" } else { "repeat" }, enabled, if loop_mode != "off" { lavender } else { ink }).tooltip(ui::tooltip(loop_label.to_string())).when(enabled, |d| d.on_click(cx.listener(move |this, _, _, cx| this.player_command(format!("/loop {next_loop}"), false, cx)))))
                .child(ctl("mp-replay", "rotate-ccw", enabled, ink).tooltip(ui::tooltip(t("music.player.replay").to_string())).when(enabled, |d| d.on_click(cx.listener(|this, _, _, cx| this.player_command("/replay".into(), false, cx)))))
                .child(
                    div()
                        .id("mp-play")
                        .size(px(62.))
                        .rounded_full()
                        .bg(lavender)
                        .shadow(vec![
                            gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.42), offset: gpui::point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(0.) },
                            gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: gpui::point(px(0.), px(2.)), blur_radius: px(6.), spread_radius: px(0.) },
                        ])
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ui::icon(if paused { "play" } else { "pause" }, 26., on_accent))
                        .tooltip(ui::tooltip(t(if paused { "music.player.playTitle" } else { "music.player.pauseTitle" })))
                        .when(!enabled, |d| d.opacity(0.42))
                        .when(enabled, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.player_toggle(cx)))),
                )
                .child(ctl("mp-skip", "skip-forward", enabled, ink).tooltip(ui::tooltip(t("music.card.skipBtn").to_string())).when(enabled, |d| d.on_click(cx.listener(|this, _, _, cx| this.player_command("/skip".into(), false, cx)))))
                .child({
                    let ok = in_room && !busy && has_queue;
                    ctl("mp-shuffle", "shuffle", ok, ink).tooltip(ui::tooltip(t("music.player.shuffleNext").to_string())).when(ok, |d| d.on_click(cx.listener(|this, _, _, cx| this.player_command("/shuffle".into(), true, cx))))
                }),
        );
        if in_room {
            // `.mp-volume`: your own volume for the bot (Chrome's range with the lavender accent).
            let pref = self.voice_prefs.get("bot:music").copied().unwrap_or_default();
            let fill = pref.volume.min(100) as f32 / 100.;
            let spot = p.volume_spot.clone();
            now = now.child(
                div()
                    .id("mp-volume-row")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .tooltip(ui::tooltip(t("study.volumeTitle").to_string()))
                    .child(ui::icon("volume-2", 16., muted))
                    .child(
                        div()
                            .id("mp-volume")
                            .relative()
                            .w(px(160.))
                            .h(px(16.))
                            .cursor_pointer()
                            .child(div().absolute().left_0().right_0().top(px(4.)).h(px(8.)).rounded_full().bg(rgb(0x2b2a33)).border_1().border_color(rgb(0x767680)))
                            .child(div().absolute().left_0().top(px(4.)).w(px(8. + 144. * fill)).h(px(8.)).rounded_full().bg(lavender))
                            .child(div().absolute().left(px(144. * fill)).top_0().size(px(16.)).rounded_full().bg(lavender))
                            .child(super::profile_card::track(&spot))
                            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                let b = spot.get();
                                let share = (f32::from(e.position.x - b.origin.x - px(8.)) / (f32::from(b.size.width) - 16.)).clamp(0., 1.);
                                this.save_voice_pref("bot:music".into(), Some((share * 100.).round() as u32), None, cx);
                            })),
                    ),
            );
        } else if let (Some(room), Some(name)) = (p.room.clone(), room_name.clone()) {
            now = now.child(
                div().flex().justify_center().child(
                    div()
                        .id("mp-join")
                        .px(px(18.))
                        .py(px(10.))
                        .rounded_full()
                        .border_1()
                        .border_color(lavender)
                        .bg(lavender.opacity(0.14))
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .cursor_pointer()
                        .child(tv("music.player.joinToControl", &[("room", &(name).to_string())]))
                        .on_click(cx.listener(move |this, _, _, cx| this.join_voice(room.clone(), cx))),
                ),
            );
        }

        let pane_inner: AnyElement = match p.tab {
            "lyrics" => self.render_player_lyrics(p, track.as_ref(), position_ms, controls, vh, window, cx),
            "queue" => self.render_player_queue(state.as_ref(), in_room, vw - 2. * body_x - gap - left_w, window, cx),
            "search" => self.render_player_search(p, in_room, track.is_some(), vw - 2. * body_x - gap - left_w, window, cx),
            "playlists" => self.render_player_playlists(p, in_room, vw - 2. * body_x - gap - left_w, window, cx),
            "dj" => self.render_player_dj(p, in_room, vw - 2. * body_x - gap - left_w, window, cx),
            other => {
                let (icon, title) = match other {
                    _ => ("disc-3", "DJ booth"),
                };
                let base = self.client.base().to_string();
                empty_state(icon, title.to_string(), Some(format!("{title} is not in this app yet. It works in the web player.")), Some(("mp-open-web", "Open the web player".to_string(), Box::new(move |_, _, cx: &mut gpui::App| cx.open_url(&base)))), None::<Click>, cx)
            }
        };
        let pane = div()
            .flex_1()
            .min_w_0()
            .rounded(px(22.))
            .border_1()
            .border_color(line)
            .bg(Hsla::from(Theme::panel()).opacity(0.58))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(pane_inner);
        let body = div()
            .flex_1()
            .min_h_0()
            .pt(px(4.))
            .px(px(body_x))
            .pb(px(body_bottom))
            .flex()
            .gap(px(gap))
            .child(now)
            .child(pane);

        let backdrop = crate::cssbg::picture(
            "radial-gradient(circle at 15% 20%, rgba(167, 139, 250, 0.22), transparent 55%), radial-gradient(circle at 85% 90%, rgba(124, 92, 191, 0.18), transparent 50%)",
            vw,
            vh,
            0.,
            scale,
        );
        let mut root = div()
            .id("music-player")
            .absolute()
            .inset_0()
            .bg(paper)
            .overflow_hidden()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .children(backdrop.map(|b| gpui::img(gpui::ImageSource::Render(b)).absolute().top_0().left_0().w(px(vw)).h(px(vh))))
            // `.mp-backdrop::after`: the paper over it, 45% → 70% (at 55%) → whole.
            .child(div().absolute().top_0().left_0().w(px(vw)).h(px(vh * 0.55)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(paper.opacity(0.45), 0.), gpui::linear_color_stop(paper.opacity(0.7), 1.))))
            .child(div().absolute().left_0().top(px(vh * 0.55)).w(px(vw)).h(px(vh * 0.45)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(paper.opacity(0.7), 0.), gpui::linear_color_stop(paper, 1.))))
            .child(div().absolute().inset_0().flex().flex_col().child(top).child(body));
        if let Some(sheet) = self.render_sheet(p, window, cx) {
            root = root.child(sheet);
        }
        if let Some((note, _)) = &p.note {
            root = root.child(
                div().absolute().left_0().right_0().bottom(px(24.)).flex().justify_center().child(
                    div()
                        .max_w(px(520f32.min(vw * 0.9)))
                        .px(px(18.))
                        .py(px(10.))
                        .rounded_full()
                        .border_1()
                        .border_color(line)
                        .bg(Theme::panel())
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.42), offset: gpui::point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(0.) }])
                        .text_size(px(13.))
                        .text_color(ink)
                        .child(note.clone()),
                ),
            );
        }
        Some(root.into_any_element())
    }

    /// SearchPane: the search bar, then the songs with Play / Next, add to the end, and + playlist.
    fn render_player_search(&self, p: &MusicPlayer, in_room: bool, playing: bool, pane_w: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let on_accent: Hsla = rgb(0x15121f).into();
        let paper: Hsla = Theme::paper().into();
        let can = !p.search.read(cx).text().trim().is_empty() && !p.searching;
        let bar = div()
            .flex_none()
            .mb(px(12.))
            .h(px(46.))
            .pl(px(16.))
            .pr(px(6.))
            .rounded_full()
            .border_1()
            .border_color(Theme::line())
            .bg(paper.opacity(0.72))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(ui::icon("search", 18., muted))
            .child(div().flex_1().min_w_0().child(p.search.clone()))
            .child(
                div()
                    .id("mp-search-go")
                    .h(px(34.))
                    .px(px(16.))
                    .rounded_full()
                    .bg(lavender)
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(on_accent)
                    .when(!can, |d| d.opacity(0.42))
                    .when(can, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.player_search(cx))))
                    .child(if p.searching { ui::icon("loader-2", 16., on_accent).into_any_element() } else { t("settings.appearance.searchBtn").into_any_element() }),
            );
        let mut wrap = div().id("mp-search").flex_1().min_h_0().overflow_y_scroll().p(px(16.)).flex().flex_col().child(bar);
        if !in_room {
            wrap = wrap.child(div().mx(px(16.)).mt(px(14.)).px(px(12.)).py(px(8.)).rounded(px(10.)).bg(Hsla::from(Theme::coral()).opacity(0.14)).text_size(px(13.)).line_height(px(18.2)).text_color(ink).child(t("music.player.joinOrAddHint")));
        }
        if let Some(err) = &p.search_error {
            wrap = wrap.child(div().px(px(8.)).my(px(13.)).text_size(px(13.)).text_color(Theme::coral()).child(err.clone()));
        }
        match &p.results {
            None if p.search_error.is_none() => {
                wrap = wrap.child(empty_state("search", t("music.player.findSomething"), Some(t("music.player.findSomethingText")), None, None::<Click>, cx));
            }
            Some(results) if results.is_empty() && p.albums.is_empty() && p.search_error.is_none() => {
                wrap = wrap.child(empty_state("search", tv("music.player.nothingFoundFor", &[("query", &p.searched)]), Some(t("music.player.tryOtherWords")), None, None::<Click>, cx));
            }
            Some(results) => {
                if !p.albums.is_empty() {
                    wrap = wrap.child(self.render_albums(p, in_room, playing, pane_w, window, cx));
                }
                let mut list = div().flex_none().flex().flex_col().gap(px(2.));
                for (n, r) in results.iter().enumerate() {
                    let thumb: AnyElement = match &r.thumbnail {
                        Some(src) => div().size(px(44.)).flex_none().rounded(px(8.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().rounded(px(8.)).object_fit(gpui::ObjectFit::Cover)).into_any_element(),
                        None => div().size(px(44.)).flex_none().rounded(px(8.)).bg(rgb(0x252040)).flex().items_center().justify_center().child(ui::icon("music-2", 16., muted)).into_any_element(),
                    };
                    // gpui draws no ellipsis of its own: the text is cut to the room `.mp-row-text` has.
                    let row_w = pane_w - 2. - 32.;
                    let actions = match p.added.get(&r.url) {
                        Some(how) => f32::from(ui::text_width(window, &if *how == "next" { t("music.player.playsNext") } else { t("music.player.added") }, FontWeight::SEMIBOLD, 12.)) + 12.,
                        None => 12. + 14. + 6. + f32::from(ui::text_width(window, &if playing { t("music.player.nextBtn") } else { t("beatbox.play") }, FontWeight::SEMIBOLD, 12.)) + 12. + if playing { 38. } else { 0. } + 6.,
                    };
                    let time_w = r.duration.map(|d| clock(Some(d)).chars().count() as f32 * 7.2).unwrap_or(0.);
                    let text_w = row_w - 6. - actions - 6. - 32. - 10. - 44. - 12. - 12. - time_w - 10.;
                    let title_w = text_w - if r.words { 27. } else { 0. };
                    let mut title = div().flex().items_center().min_w_0().child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, &r.title, FontWeight::SEMIBOLD, 14., px(title_w))));
                    if r.words {
                        title = title.child(div().flex_none().ml(px(7.)).size(px(20.)).rounded_full().bg(lavender.opacity(0.16)).flex().items_center().justify_center().child(ui::icon("mic-vocal", 13., lavender)));
                    }
                    let mut row = div()
                        .id(SharedString::from(format!("mp-found-{n}")))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .rounded(px(12.))
                        .hover(move |s| s.bg(ink.opacity(0.06)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(60.))
                                .px(px(10.))
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .child(thumb)
                                .child(div().flex_1().min_w_0().flex().flex_col().child(title).child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(ui::fit(window, &r.artist, FontWeight::NORMAL, 12., px(text_w)))))
                                .child(div().flex_none().font_family(MONO_FONT).text_size(px(12.)).line_height(px(16.)).text_color(muted).child(r.duration.map(|d| clock(Some(d))).unwrap_or_default())),
                        );
                    if let Some(how) = p.added.get(&r.url) {
                        row = row.child(div().pr(px(12.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::mint()).child(if *how == "next" { t("music.player.playsNext") } else { t("music.player.added") }));
                    } else {
                        let (u1, u2) = (r.url.clone(), r.url.clone());
                        row = row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .pr(px(6.))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("mp-found-play-{n}")))
                                        .h(px(29.))
                                        .px(px(12.))
                                        .rounded_full()
                                        .bg(lavender)
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(on_accent)
                                        .tooltip(ui::tooltip(t(if playing { "music.player.playAfterCurrent" } else { "music.player.playThisNow" })))
                                        .child(ui::icon("play", 14., on_accent))
                                        .child(if playing { t("music.player.nextBtn") } else { t("beatbox.play") })
                                        .when(!in_room, |d| d.opacity(0.42))
                                        .when(in_room, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.player_add(u1.clone(), "next", playing, cx)))),
                                )
                                .when(playing, |d| {
                                    d.child(
                                        div()
                                            .id(SharedString::from(format!("mp-found-queue-{n}")))
                                            .size(px(32.))
                                            .rounded_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .tooltip(ui::tooltip(t("music.player.addEndQueueTitle").to_string()))
                                            .child(ui::icon("list-plus", 16., ink))
                                            .when(!in_room, |d| d.opacity(0.42))
                                            .when(in_room, |d| d.cursor_pointer().hover(move |s| s.bg(ink.opacity(0.1))).on_click(cx.listener(move |this, _, _, cx| this.player_add(u2.clone(), "queue", playing, cx)))),
                                    )
                                }),
                        );
                    }
                    row = row.child(
                        div()
                            .id(SharedString::from(format!("mp-found-save-{n}")))
                            .flex_none()
                            .size(px(32.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(ink.opacity(0.1)))
                            .tooltip(ui::tooltip(t("music.player.addToPlaylist").to_string()))
                            .child(ui::icon("circle-plus", 16., ink))
                            .on_click({
                                let song = (r.title.clone(), r.url.clone());
                                cx.listener(move |this, _, window, cx| this.open_sheet(Some(song.clone()), window, cx))
                            }),
                    );
                    list = list.child(row);
                }
                wrap = wrap.child(list);
            }
            _ => {}
        }
        wrap.into_any_element()
    }

    /// AlbumResults (components/music-albums.tsx): albums found by name above the songs. "Add album"
    /// queues all of it in album order (/album); the play button puts it right after the song on.
    fn render_albums(&self, p: &MusicPlayer, in_room: bool, playing: bool, pane_w: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let on_accent: Hsla = rgb(0x15121f).into();
        let enabled = in_room && !p.busy;
        let mut list = div().flex_none().flex().flex_col().gap(px(2.));
        for (n, a) in p.albums.iter().enumerate() {
            let details = [a.year.map(|y| y.to_string()).unwrap_or_default(), a.tracks.map(|c| tv("music.player.albumSongs", &[("count", &c.to_string())])).unwrap_or_default()].into_iter().filter(|d| !d.is_empty()).collect::<Vec<_>>().join(" · ");
            let sub = [a.artist.clone(), details].into_iter().filter(|d| !d.is_empty()).collect::<Vec<_>>().join(" · ");
            let cover: AnyElement = match &a.cover {
                Some(src) => div().size(px(44.)).flex_none().rounded(px(6.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().rounded(px(6.)).object_fit(gpui::ObjectFit::Cover)).into_any_element(),
                None => div().size(px(44.)).flex_none().rounded(px(6.)).bg(rgb(0x252040)).flex().items_center().justify_center().child(ui::icon("disc-3", 18., muted)).into_any_element(),
            };
            let row_w = pane_w - 2. - 32.;
            let add_w = f32::from(ui::text_width(window, &t("music.player.addAlbum"), FontWeight::SEMIBOLD, 12.));
            let actions = match p.added.get(&a.url) {
                Some(how) => f32::from(ui::text_width(window, &if *how == "next" { t("music.player.albumPlaysNext") } else { t("music.player.albumAdded") }, FontWeight::SEMIBOLD, 12.)) + 12.,
                None => 12. + 12. + 14. + 6. + add_w + 12. + if playing { 38. } else { 0. } + 6.,
            };
            let text_w = row_w - 6 as f32 - actions - 10. - 44. - 12. - 12. - 10.;
            let mut row = div()
                .id(SharedString::from(format!("mp-album-{n}")))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(12.))
                .hover(move |s| s.bg(ink.opacity(0.06)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(60.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(cover)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, &a.title, FontWeight::SEMIBOLD, 14., px(text_w))))
                                .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(ui::fit(window, &sub, FontWeight::NORMAL, 12., px(text_w)))),
                        ),
                );
            if let Some(how) = p.added.get(&a.url) {
                row = row.child(div().pr(px(12.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::mint()).child(if *how == "next" { t("music.player.albumPlaysNext") } else { t("music.player.albumAdded") }));
            } else {
                let (u1, u2) = (a.url.clone(), a.url.clone());
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .pr(px(6.))
                        .child(
                            div()
                                .id(SharedString::from(format!("mp-album-add-{n}")))
                                .h(px(29.))
                                .px(px(12.))
                                .rounded_full()
                                .bg(lavender)
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(on_accent)
                                .tooltip(ui::tooltip(t("music.player.addAlbumTitle")))
                                .child(ui::icon("list-plus", 14., on_accent))
                                .child(t("music.player.addAlbum"))
                                .when(!enabled, |d| d.opacity(0.42))
                                .when(enabled, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.player_album(u1.clone(), "queue", cx)))),
                        )
                        .when(playing, |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("mp-album-next-{n}")))
                                    .size(px(32.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .tooltip(ui::tooltip(t("music.player.albumNextTitle")))
                                    .child(ui::icon("play", 16., ink))
                                    .when(!enabled, |d| d.opacity(0.42))
                                    .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(ink.opacity(0.1))).on_click(cx.listener(move |this, _, _, cx| this.player_album(u2.clone(), "next", cx)))),
                            )
                        }),
                );
            }
            list = list.child(row);
        }
        div()
            .flex_none()
            .mb(px(14.))
            .flex()
            .flex_col()
            .child(div().mt(px(4.)).mx(px(8.)).mb(px(6.)).text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(muted).child(t("music.player.albums").upper()))
            .child(list)
            .into_any_element()
    }

    /// PlaylistsPane: the room's playlists as cards; one opened shows its songs with Play / queue.
    fn render_player_playlists(&self, p: &MusicPlayer, in_room: bool, pane_w: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let on_accent: Hsla = rgb(0x15121f).into();
        if p.room.is_none() {
            return empty_state("library", t("music.player.noVoiceRoom"), Some(t("music.player.playlistsBelong")), None, None::<Click>, cx);
        }
        if let Some(err) = &p.playlists_error {
            return empty_state_with("library", t("music.player.couldNotLoadPlaylists"), Some(err.clone()), Some(("mp-pl-retry", t("music.player.tryAgain"), Box::new(|_, _, _| {}))), Some(cx.listener(|this, _, _, cx| this.load_playlists(cx))), None);
        }
        let Some(lists) = &p.playlists else {
            return empty_state("loader-2", t("music.player.loadingPlaylists"), None, None, None::<Click>, cx);
        };
        if lists.is_empty() {
            return empty_state("library", t("music.player.noPlaylistsYet"), Some(t("music.player.makeFirstPlaylist")), Some(("mp-pl-new", t("music.player.newPlaylist"), Box::new(|_, _, _| {}))), Some(cx.listener(|this, _, window, cx| this.open_sheet(None, window, cx))), cx);
        }
        let inner = pane_w - 2. - 32.;
        let thumb = |src: &Option<String>, size: f32, radius: f32| -> AnyElement {
            match src {
                Some(src) => div().size(px(size)).flex_none().rounded(px(radius)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().rounded(px(radius)).object_fit(gpui::ObjectFit::Cover)).into_any_element(),
                None => div().size(px(size)).flex_none().rounded(px(radius)).bg(rgb(0x252040)).flex().items_center().justify_center().child(ui::icon("music-2", 16., muted)).into_any_element(),
            }
        };
        let songs = |n: i64| if n == 1 { t("music.player.songSingle") } else { tv("music.player.songPlural", &[("count", &n.to_string())]) };
        if let Some(chosen) = p.open_list.as_ref().and_then(|name| lists.iter().find(|l| &l.name == name)) {
            let can = in_room && chosen.count > 0;
            let (n1, n2) = (chosen.name.clone(), chosen.name.clone());
            let actions_w = 16. + 15. + 6. + f32::from(ui::text_width(window, &t("beatbox.play"), FontWeight::SEMIBOLD, 13.)) + 16. + 6. + 40. + if chosen.can_edit { 46. } else { 0. } + 6.;
            let head_text_w = inner - 8. - 40. - 12. - 64. - 12. - 12. - actions_w;
            let mut wrap = div()
                .id("mp-playlist")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(16.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .px(px(4.))
                        .pb(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(div().id("mp-pl-back").size(px(40.)).flex_none().rounded_full().flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(ink.opacity(0.1))).tooltip(ui::tooltip(t("music.player.allPlaylists").to_string())).child(ui::icon("arrow-left", 18., ink)).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = this.music_player.as_mut() {
                                p.open_list = None;
                                cx.notify();
                            }
                        })))
                        .child(thumb(&chosen.cover, 64., 10.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, &chosen.name, FontWeight::SEMIBOLD, 14., px(head_text_w))))
                                .child(div().whitespace_nowrap().overflow_hidden().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(ui::fit(window, &format!("{}{}", songs(chosen.count), chosen.description.as_ref().map(|d| format!(" · {d}")).unwrap_or_default()), FontWeight::NORMAL, 12., px(head_text_w)))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .pr(px(6.))
                                .child(
                                    div()
                                        .id("mp-pl-play")
                                        .h(px(32.))
                                        .px(px(16.))
                                        .rounded_full()
                                        .bg(lavender)
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(on_accent)
                                        .child(ui::icon("play", 15., on_accent))
                                        .child(t("music.card.playBtn"))
                                        .when(!can, |d| d.opacity(0.42))
                                        .when(can, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.play_playlist(n1.clone(), "play", 0, None, cx)))),
                                )
                                .child(
                                    div()
                                        .id("mp-pl-queue")
                                        .size(px(40.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .tooltip(ui::tooltip(t("lp.queueAddAria").to_string()))
                                        .child(ui::icon("list-plus", 18., ink))
                                        .when(!can, |d| d.opacity(0.42))
                                        .when(can, |d| d.cursor_pointer().hover(move |s| s.bg(ink.opacity(0.1))).on_click(cx.listener(move |this, _, _, cx| this.play_playlist(n2.clone(), "queue", 0, None, cx)))),
                                )
                                .when(chosen.can_edit, |d| {
                                    d.child(
                                        div()
                                            .id("mp-pl-find")
                                            .size(px(40.))
                                            .rounded_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(ink.opacity(0.1)))
                                            .tooltip(ui::tooltip(t("music.player.findSongsToAdd").to_string()))
                                            .child(ui::icon("search", 18., ink))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if let Some(p) = this.music_player.as_mut() {
                                                    p.tab = "search";
                                                    window.focus(&gpui::Focusable::focus_handle(&p.search, cx));
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                }),
                        ),
                );
            if !in_room {
                wrap = wrap.child(div().flex_none().mx(px(16.)).mt(px(14.)).px(px(12.)).py(px(8.)).rounded(px(10.)).bg(Hsla::from(Theme::coral()).opacity(0.14)).text_size(px(13.)).text_color(ink).child(t("music.player.joinToPlayPlaylist")));
            }
            if chosen.count == 0 {
                wrap = wrap.child(empty_state("music-2", t("music.player.nothingInHere"), chosen.can_edit.then(|| t("music.player.searchAndAddHint")), None, None::<Click>, cx));
            }
            let mut list = div().flex_none().flex().flex_col().gap(px(2.));
            for (n, (title, duration, cover)) in chosen.tracks.iter().enumerate() {
                let name = chosen.name.clone();
                let start_title = title.clone();
                let time_w = duration.chars().count() as f32 * 7.2;
                let text_w = inner - 10. - 22. - 12. - 44. - 12. - 12. - time_w - 10.;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("mp-pl-row-{n}")))
                        .flex_none()
                        .h(px(60.))
                        .px(px(10.))
                        .rounded(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .hover(move |s| s.bg(ink.opacity(0.06)))
                        .when(in_room, |d| d.cursor_pointer().tooltip(ui::tooltip(t("music.player.playFromSongTitle").to_string())).on_click(cx.listener(move |this, _, _, cx| this.play_playlist(name.clone(), "play", n, Some(start_title.clone()), cx))))
                        .child(div().w(px(22.)).flex_none().flex().justify_end().font_family(MONO_FONT).text_size(px(12.)).line_height(px(16.)).text_color(muted).child((n + 1).to_string()))
                        .child(thumb(cover, 44., 8.))
                        .child(div().flex_1().min_w_0().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, title, FontWeight::SEMIBOLD, 14., px(text_w))))
                        .child(div().flex_none().font_family(MONO_FONT).text_size(px(12.)).line_height(px(16.)).text_color(muted).child(duration.clone())),
                );
            }
            return wrap.child(list).into_any_element();
        }
        // `.mp-grid`: auto-fill columns of at least 150px, 14px apart.
        let cols = ((inner + 14.) / (150. + 14.)).floor().max(1.) as usize;
        let card_w = ((inner - 14. * (cols as f32 - 1.)) / cols as f32 - 0.05).floor();
        let mut grid = div().flex_none().flex().flex_wrap().gap(px(14.));
        for (n, list) in lists.iter().enumerate() {
            let name = list.name.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("mp-card-{n}")))
                    .w(px(card_w))
                    .p(px(10.))
                    .rounded(px(14.))
                    .bg(ink.opacity(0.05))
                    .hover(move |s| s.bg(ink.opacity(0.1)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(match &list.cover {
                        Some(src) => div().flex_none().size(px(card_w - 20.)).rounded(px(10.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().rounded(px(10.)).object_fit(gpui::ObjectFit::Cover)).into_any_element(),
                        None => div().size(px(card_w - 20.)).rounded(px(10.)).bg(rgb(0x252040)).flex().items_center().justify_center().child(ui::icon("music-2", 28., muted)).into_any_element(),
                    })
                    .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(ink).child(ui::fit(window, &list.name, FontWeight::BOLD, 14., px(card_w - 20.))))
                    .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(format!("{}{}", songs(list.count), if list.auto { " · made for you" } else { "" })))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.music_player.as_mut() {
                            p.open_list = Some(name.clone());
                            cx.notify();
                        }
                    })),
            );
        }
        div()
            .id("mp-playlists")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(16.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .pt(px(4.))
                    .px(px(8.))
                    .pb(px(10.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_family(DISPLAY_FONT).text_size(px(18.)).line_height(px(23.)).font_weight(FontWeight::BOLD).text_color(ink).child(t("music.player.playlists")))
                    .child(
                        div()
                            .id("mp-pl-new-small")
                            .h(px(27.))
                            .px(px(12.))
                            .rounded_full()
                            .bg(lavender)
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(on_accent)
                            .cursor_pointer()
                            .child(ui::icon("plus", 14., on_accent))
                            .child(t("music.player.newPlaylist"))
                            .on_click(cx.listener(|this, _, window, cx| this.open_sheet(None, window, cx))),
                    ),
            )
            .child(grid)
            .into_any_element()
    }

    /// DjPane: start a set (Real or Auto DJ, a vibe) or, on air, the decks, the next transition,
    /// moves, who picks and the vibe, the crate; then AutoMix, Smart Autoplay and the mood radios.
    fn render_player_dj(&self, p: &MusicPlayer, in_room: bool, pane_w: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let on_accent: Hsla = rgb(0x15121f).into();
        let line: Hsla = Theme::line().into();
        if p.room.is_none() {
            return empty_state("disc-3", t("music.djNoRoom"), Some(t("music.djNoRoomText")), None, None::<Click>, cx);
        }
        // Follow the booth every 3s while this view is open, and read the room's settings once.
        if p.dj_polled.get().is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(3)) {
            p.dj_polled.set(Some(std::time::Instant::now()));
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| this.poll_dj(cx)).ok();
                cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        if !p.settings_asked.replace(true) {
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| this.load_room_settings(cx)).ok();
            })
            .detach();
        }
        let locked = !in_room || p.dj_busy;
        let card = || div().flex_none().p(px(16.)).rounded(px(16.)).border_1().border_color(line).bg(ink.opacity(0.04)).flex().flex_col().gap(px(12.));
        let head_text = |title: String, text: String| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_family(DISPLAY_FONT).text_size(px(17.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(ink).child(title))
                .child(div().mt(px(2.)).text_size(px(13.)).line_height(px(18.85)).text_color(muted).child(text))
        };
        let label = |text: String, first: bool| div().mr(px(2.)).when(!first, |d| d.ml(px(10.))).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(muted).child(text.upper());
        let chip = |id: SharedString, text: String, on: bool, enabled: bool| {
            div()
                .id(id)
                .h(px(29.))
                .px(px(12.))
                .rounded_full()
                .border_1()
                .border_color(if on { lavender } else { line })
                .when(on, |d| d.bg(lavender))
                .flex()
                .items_center()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { on_accent } else { ink })
                .when(!enabled, |d| d.opacity(0.45))
                .when(enabled, |d| d.cursor_pointer().hover(move |s| s.border_color(lavender)))
                .child(text)
        };
        let button = |id: &'static str, icon: &'static str, text: String, ghost: bool, enabled: bool| {
            div()
                .id(id)
                .h(px(if ghost { 34. } else { 32. }))
                .px(px(16.))
                .rounded_full()
                .when(ghost, |d| d.border_1().border_color(line))
                .when(!ghost, |d| d.bg(lavender))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if ghost { ink } else { on_accent })
                .when(!enabled, |d| d.opacity(0.42))
                .when(enabled, |d| d.cursor_pointer())
                .child(ui::icon(icon, 15., if ghost { ink } else { on_accent }))
                .child(text)
        };
        let dj = p.dj.as_ref();
        let on_air = dj.and_then(|d| d.get("active")).and_then(Value::as_bool).unwrap_or(false);
        let mut wrap = div().id("mp-dj").flex_1().min_h_0().overflow_y_scroll().p(px(16.)).flex().flex_col().gap(px(14.));
        if let (Some(err), None) = (&p.dj_error, dj) {
            wrap = wrap.child(div().px(px(8.)).text_size(px(13.)).text_color(Theme::coral()).child(err.clone()));
        }
        if !on_air {
            let mut choice = div().flex().gap(px(8.));
            let half = (pane_w - 2. - 32. - 32. - 2. - 8.) / 2.;
            for (id, name, hint) in DJ_MODES {
                let on = p.dj_mode == id;
                choice = choice.child(
                    div()
                        .id(SharedString::from(format!("mp-dj-mode-{id}")))
                        .w(px(half))
                        .px(px(14.))
                        .py(px(12.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(if on { lavender } else { line })
                        .when(on, |d| d.bg(lavender.opacity(0.14)))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(ink).child(name))
                        .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(hint))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.music_player.as_mut() {
                                p.dj_mode = id;
                                cx.notify();
                            }
                        })),
                );
            }
            let mut vibes = div().flex().flex_wrap().items_center().gap(px(6.)).child(label(t("music.djVibe"), true));
            for (id, name) in VIBES {
                vibes = vibes.child(chip(SharedString::from(format!("mp-dj-vibe-{id}")), name.into(), p.dj_vibe == id, true).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.music_player.as_mut() {
                        p.dj_vibe = id;
                        cx.notify();
                    }
                })));
            }
            let (mode, vibe) = (p.dj_mode, p.dj_vibe);
            wrap = wrap.child(
                card()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(div().flex_none().size(px(52.)).rounded_full().bg(lavender.opacity(0.16)).flex().items_center().justify_center().child(ui::icon("disc-3", 26., lavender)))
                            .child(head_text(t("music.djSet"), t("music.djIntro"))),
                    )
                    .child(choice)
                    .child(vibes)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.))
                            .child(button("mp-dj-start", "zap", t("music.djStart"), false, !locked).when(!locked, |d| d.on_click(cx.listener(move |this, _, _, cx| this.booth(json!({ "op": "club", "mode": mode, "vibe": vibe }), cx)))))
                            .child(button("mp-dj-booth", "external-link", t("music.djFullBooth"), true, true).on_click(cx.listener(|this, _, _, cx| this.open_booth(cx)))),
                    )
                    .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(if in_room { t("music.djHintInRoom") } else { t("music.djHintJoin") })),
            );
        } else if let Some(dj) = dj {
            let auto = dj.get("auto").cloned().unwrap_or(Value::Null);
            let auto_on = auto["on"].as_bool().unwrap_or(false);
            let auto_mode = auto["mode"].as_str().unwrap_or("real").to_string();
            let auto_vibe = auto["vibe"].as_str().unwrap_or("club").to_string();
            let vibe_label = VIBES.iter().find(|v| v.0 == auto_vibe).map(|v| v.1).unwrap_or("Club");
            let paused = dj["paused"].as_bool().unwrap_or(false);
            let master = dj["master"].as_str().map(str::to_string);
            let pulse = gpui::Animation::new(std::time::Duration::from_secs(2)).repeat();
            let coral: Hsla = Theme::coral().into();
            let mut c = card().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_none().px(px(10.)).py(px(4.)).rounded_full().bg(coral.opacity(0.22)).text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(coral).child(t("club.onAir")).with_animation("mp-onair", pulse, |d, t| d.opacity(1. - 0.45 * (1. - (t * std::f32::consts::TAU).cos()) / 2.)))
                    .child(head_text(if auto_on { if auto_mode == "real" { t("music.djMode.real") } else { t("music.djMode.auto") } } else { t("music.djManual") }, format!("{vibe_label} vibe{}", if paused { " · paused" } else { "" })))
                    .child(
                        div()
                            .id("mp-dj-stop")
                            .h(px(29.))
                            .px(px(12.))
                            .rounded_full()
                            .bg(crate::theme::mix(Theme::coral(), 0.85, gpui::black()))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .child(ui::icon("circle-stop", 14., gpui::white()))
                            .child(t("music.djEnd"))
                            .when(locked, |d| d.opacity(0.42))
                            .when(!locked, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.booth(json!({ "op": "stop" }), cx)))),
                    ),
            );
            let mut decks = div().flex().flex_wrap().gap(px(8.));
            let deck_list: Vec<(String, Value)> = ["A", "B"].iter().filter_map(|n| dj["decks"].get(*n).filter(|d| d["loaded"].as_bool().unwrap_or(false) || d["loading"].is_string()).map(|d| (n.to_string(), d.clone()))).collect();
            let inner = pane_w - 2. - 32. - 32. - 2.;
            let cols = if inner >= 448. { deck_list.len().max(1) } else { 1 };
            let deck_w = (inner - 8. * (cols as f32 - 1.)) / cols as f32;
            for (name, d) in &deck_list {
                let title = d["title"].as_str().or(d["loading"].as_str()).unwrap_or("Loading…").to_string();
                let sub = [d["artist"].as_str().map(str::to_string), d["bpm"].as_f64().map(|b| format!("{} BPM", b.round())), d["key"].as_str().map(str::to_string)].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                let thumb: AnyElement = match d["thumbnail"].as_str().filter(|t| !t.is_empty()) {
                    Some(src) => div().size(px(44.)).flex_none().rounded(px(8.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().object_fit(gpui::ObjectFit::Cover)).into_any_element(),
                    None => div().size(px(44.)).flex_none().rounded(px(8.)).bg(rgb(0x252040)).flex().items_center().justify_center().child(ui::icon("music-2", 16., muted)).into_any_element(),
                };
                let text_w = deck_w - 22. - 22. - 10. - 44. - 10. - if d["playing"].as_bool().unwrap_or(false) { 18. } else { 0. };
                decks = decks.child(
                    div()
                        .w(px(deck_w))
                        .p(px(10.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(if master.as_deref() == Some(name.as_str()) { lavender } else { line })
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().flex_none().size(px(22.)).rounded(px(6.)).bg(ink.opacity(0.1)).flex().items_center().justify_center().font_family(MONO_FONT).text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(ink).child(name.clone()))
                        .child(thumb)
                        .child(div().flex_1().min_w_0().flex().flex_col().child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, &title, FontWeight::SEMIBOLD, 14., px(text_w)))).child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(ui::fit(window, &sub, FontWeight::NORMAL, 12., px(text_w)))))
                        .when(d["playing"].as_bool().unwrap_or(false), |el| {
                            el.child(div().flex_none().size(px(8.)).rounded_full().bg(Theme::mint()).shadow(vec![gpui::BoxShadow { color: Hsla::from(Theme::mint()).opacity(0.22), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(4.) }]))
                        }),
                );
            }
            c = c.child(decks);
            if let Some(mix) = dj.get("mix").filter(|m| m.is_object()) {
                let progress = mix["progress"].as_f64().unwrap_or(0.).clamp(0., 1.) as f32;
                c = c.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(muted)
                        .child(format!("Mixing · {}", mix["label"].as_str().unwrap_or_default()))
                        .child(div().h(px(6.)).rounded_full().overflow_hidden().bg(ink.opacity(0.14)).child(div().h_full().w(gpui::relative(progress)).rounded_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(rgb(0x7c5cbf), 0.), gpui::linear_color_stop(rgb(0xc4b5fd), 1.))))),
                );
            }
            // Next transition (a select) and Mix into the next song.
            let style = p.dj_style;
            let style_label = MIX_STYLES.iter().find(|m| m.0 == style).map(|m| m.1).unwrap_or("DJ's choice");
            let mut select = div()
                .relative()
                .child(
                    div()
                        .id("mp-dj-style")
                        .h(px(33.))
                        .pl(px(10.))
                        .pr(px(8.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(line)
                        .bg(Theme::panel())
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .text_color(ink)
                        .cursor_pointer()
                        .child(style_label)
                        .child(ui::icon("chevron-down", 14., ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = this.music_player.as_mut() {
                                p.dj_style_open = !p.dj_style_open;
                                cx.notify();
                            }
                        })),
                );
            if p.dj_style_open {
                let mut menu = div().absolute().top(px(37.)).left_0().w(px(170.)).p(px(4.)).rounded(px(10.)).border_1().border_color(line).bg(Theme::panel()).shadow(ui::card_shadow()).flex().flex_col();
                for (id, name) in MIX_STYLES {
                    menu = menu.child(div().id(SharedString::from(format!("mp-dj-style-{id}"))).px(px(10.)).py(px(6.)).rounded(px(6.)).text_size(px(13.)).text_color(ink).when(id == style, |d| d.bg(lavender.opacity(0.18))).hover(|s| s.bg(gpui::white().opacity(0.08))).cursor_pointer().child(name).on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.music_player.as_mut() {
                            p.dj_style = id;
                            p.dj_style_open = false;
                            cx.notify();
                        }
                    })));
                }
                select = select.child(gpui::deferred(menu).with_priority(3));
            }
            c = c.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.))
                    .child(div().flex().items_center().gap(px(8.)).text_size(px(13.)).text_color(muted).child(t("music.player.djNextTransition")).child(select))
                    .child(button("mp-dj-skip", "skip-forward", t("music.player.djMixNext"), false, !locked).when(!locked, |d| d.on_click(cx.listener(move |this, _, _, cx| this.booth(json!({ "op": "skip", "style": style }), cx))))),
            );
            let mut moves = div().flex().flex_wrap().items_center().gap(px(6.)).child(label(t("music.player.djMoves"), true));
            for (id, name) in MOVES {
                moves = moves.child(chip(SharedString::from(format!("mp-dj-move-{id}")), name.into(), false, !locked).when(!locked, |d| d.on_click(cx.listener(move |this, _, _, cx| this.booth(json!({ "op": "club_move", "move": id }), cx)))));
            }
            c = c.child(moves);
            let mut picks = div().flex().flex_wrap().items_center().gap(px(6.)).child(label(t("music.player.djPicks"), true));
            for (id, name, _) in DJ_MODES {
                picks = picks.child(chip(SharedString::from(format!("mp-dj-pick-{id}")), name.into(), auto_on && auto_mode == id, !locked).when(!locked, |d| d.on_click(cx.listener(move |this, _, _, cx| this.booth(json!({ "op": "auto", "mode": id, "on": true }), cx)))));
            }
            picks = picks.child(label(t("music.djVibe"), false));
            for (id, name) in VIBES {
                picks = picks.child(chip(SharedString::from(format!("mp-dj-v-{id}")), name.into(), auto_vibe == id, !locked).when(!locked, |d| d.on_click(cx.listener(move |this, _, _, cx| this.booth(json!({ "op": "auto", "vibe": id }), cx)))));
            }
            c = c.child(picks);
            let crate_list: Vec<(String, String)> = dj["crate"].as_array().map(|a| a.iter().take(6).map(|t| (t["title"].as_str().unwrap_or_default().to_string(), t["artist"].as_str().unwrap_or_default().to_string())).collect()).unwrap_or_default();
            if !crate_list.is_empty() {
                c = c.child(div().mt(px(4.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(muted).child("IN THE CRATE"));
                let mut list = div().flex().flex_col().gap(px(2.));
                for (n, (title, artist)) in crate_list.iter().enumerate() {
                    list = list.child(
                        div()
                            .px(px(10.))
                            .py(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(div().w(px(22.)).flex_none().flex().justify_end().font_family(MONO_FONT).text_size(px(12.)).text_color(muted).child((n + 1).to_string()))
                            .child(div().flex_1().min_w_0().flex().flex_col().child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, title, FontWeight::SEMIBOLD, 14., px(inner - 64.)))).child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(artist.clone()))),
                    );
                }
                c = c.child(list);
            }
            c = c.child(div().flex().child(div().id("mp-dj-booth2").h(px(29.)).px(px(12.)).rounded_full().border_1().border_color(line).flex().items_center().gap(px(6.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).cursor_pointer().child(ui::icon("external-link", 14., ink)).child(t("music.djFullBooth")).on_click(cx.listener(|this, _, _, cx| this.open_booth(cx)))));
            wrap = wrap.child(c);
        }

        // Between songs: AutoMix, Smart Autoplay, mood radio.
        let settings = p.settings.clone();
        let switch = |id: &'static str, name: &'static str, hint: &'static str, on: bool, enabled: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .px(px(4.))
                .py(px(10.))
                .border_b_1()
                .border_color(line)
                .when(!enabled, |d| d.opacity(0.5))
                .when(enabled, |d| d.cursor_pointer())
                .child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(ink).child(name)).child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(hint)))
                .child(div().flex_none().relative().w(px(38.)).h(px(22.)).rounded_full().bg(if on { lavender } else { ink.opacity(0.18) }).child(div().absolute().top(px(3.)).left(px(if on { 19. } else { 3. })).size(px(16.)).rounded_full().bg(gpui::white())))
        };
        let automix = settings.as_ref().and_then(|s| s["automix"].as_bool()).unwrap_or(false);
        let autoplay = settings.as_ref().and_then(|s| s["autoplay"].as_bool()).unwrap_or(false);
        let ok = in_room && settings.is_some();
        let mut between = card()
            .child(head_text("Between songs".into(), "How the room's player goes from one song to the next while no DJ set is on.".into()))
            .child(switch("mp-automix", "AutoMix", "Songs flow into each other, matched in tempo and key", automix, ok).when(ok, |d| d.on_click(cx.listener(move |this, _, _, cx| this.change_room_setting(format!("/automix {}", if automix { "off" } else { "on" }), cx)))))
            .child(switch("mp-autoplay", "Smart Autoplay", "Keeps playing related songs when the queue runs out", autoplay, ok).when(ok, |d| d.on_click(cx.listener(move |this, _, _, cx| this.change_room_setting(format!("/autoplay {}", if autoplay { "off" } else { "on" }), cx)))));
        if let Some(stations) = settings.as_ref().and_then(|s| s["radio_stations"].as_array()).filter(|a| !a.is_empty()) {
            let current = settings.as_ref().and_then(|s| s["radio"].as_str()).map(str::to_string);
            let mut radios = div().flex().flex_wrap().items_center().gap(px(6.)).child(label(String::from("Mood radio"), true));
            for st in stations {
                let id = st["id"].as_str().unwrap_or_default().to_string();
                let on = current.as_deref() == Some(id.as_str());
                let text = format!("{} {}", st["emoji"].as_str().unwrap_or_default(), st["label"].as_str().unwrap_or_default());
                let target = if on { "off".to_string() } else { id.clone() };
                radios = radios.child(chip(SharedString::from(format!("mp-radio-{id}")), text, on, in_room).tooltip(ui::tooltip(tv("music.player.songPlural", &[("count", &(st["songs"].as_i64().unwrap_or(0)).to_string())]))).when(in_room, |d| d.on_click(cx.listener(move |this, _, _, cx| this.change_room_setting(format!("/radio {target}"), cx)))));
            }
            between = between.child(radios);
        }
        wrap.child(between).into_any_element()
    }

    /// QueuePane: Up next with its count and length, each song (click plays it now, × removes it).
    fn render_player_queue(&self, state: Option<&Room>, in_room: bool, pane_w: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let queue = state.map(|s| s.queue.clone()).unwrap_or_default();
        if queue.is_empty() {
            return empty_state(
                "list-music",
                t("music.nothingUpNext"),
                Some(t("music.nothingUpNextText")),
                Some(("mp-find", t("music.player.findASong"), Box::new(|_, _, _| {}))),
                Some(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.music_player.as_mut() {
                        p.tab = "search";
                        cx.notify();
                    }
                })),
                cx,
            );
        }
        let total: f64 = queue.iter().filter_map(|s| s.duration).sum();
        let lavender: Hsla = Theme::lavender().into();
        let Some(p) = self.music_player.as_ref() else { return div().into_any_element() };
        let shown = self.shown_queue(p, &queue);
        let ids: Vec<String> = shown.iter().map(|s| s.id.clone()).collect();
        let can_move = in_room && shown.len() > 1;
        let dragging = p.drag_drop.clone().filter(|_| cx.has_active_drag());
        let last_other = dragging.as_ref().and_then(|(d, _)| ids.iter().rev().find(|i| *i != d).cloned());
        let mut list = div().flex().flex_col().gap(px(2.));
        for (n, song) in shown.iter().enumerate() {
            let thumb: AnyElement = match &song.thumbnail {
                Some(src) => div().size(px(44.)).flex_none().rounded(px(8.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().rounded(px(8.)).object_fit(gpui::ObjectFit::Cover)).into_any_element(),
                None => div().size(px(44.)).flex_none().rounded(px(8.)).bg(rgb(0x252040)).flex().items_center().justify_center().child(ui::icon("music-2", 16., muted)).into_any_element(),
            };
            let index = n + 1;
            // The room's own position, not the one on screen.
            let real = queue.iter().position(|q| q.id == song.id).map(|i| i + 1);
            let time_w = song.duration.map(|d| clock(Some(d)).chars().count() as f32 * 7.2).unwrap_or(0.);
            let text_w = pane_w - 2. - 32. - if can_move { 42. } else { 0. } - if in_room { 38. } else { 0. } - if in_room && n > 0 { 38. } else { 0. } - 10. - 22. - 12. - 44. - 12. - 12. - time_w - 10.;
            let sub = if song.artist.is_empty() { tv("music.player.addedBy", &[("name", &(song.requested_by).to_string())]) } else { song.artist.clone() };
            let is_dragged = dragging.as_ref().is_some_and(|(d, _)| *d == song.id);
            let before_line = dragging.as_ref().is_some_and(|(d, b)| *d != song.id && b.as_deref() == Some(song.id.as_str()));
            let after_line = dragging.as_ref().is_some_and(|(d, b)| *d != song.id && b.is_none() && last_other.as_deref() == Some(song.id.as_str()));
            let keyed = p.grip.as_deref() == Some(song.id.as_str());
            let line = |dy: f32| vec![gpui::BoxShadow { color: lavender, offset: gpui::point(px(0.), px(dy)), blur_radius: px(0.), spread_radius: px(0.) }];
            let mut row = div()
                .id(SharedString::from(format!("mp-row-{n}")))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(12.))
                .when(is_dragged, |d| d.bg(lavender.opacity(0.14)))
                .when(!is_dragged, |d| d.hover(move |s| s.bg(ink.opacity(0.06))))
                .when(before_line, |d| d.shadow(line(-2.)))
                .when(after_line, |d| d.shadow(line(2.)))
                .on_drag_move::<DraggedSong>({
                    let (id, next) = (song.id.clone(), ids.get(n + 1).cloned());
                    cx.listener(move |this, e: &gpui::DragMoveEvent<DraggedSong>, _, cx| {
                        if !e.bounds.contains(&e.event.position) {
                            return;
                        }
                        let dragged = e.drag(cx).id.clone();
                        let top = e.event.position.y < e.bounds.origin.y + e.bounds.size.height / 2.;
                        // Over the dragged row itself the song stays where it is.
                        let before = if top { Some(id.clone()) } else { next.clone() };
                        let before = if dragged == id { ids_after(&dragged, &id, &next) } else { before };
                        if let Some(p) = this.music_player.as_mut()
                            && p.drag_drop.as_ref() != Some(&(dragged.clone(), before.clone()))
                        {
                            p.drag_drop = Some((dragged, before));
                            cx.notify();
                        }
                    })
                });
            if can_move {
                let ghost = DraggedSong { id: song.id.clone(), title: song.title.clone(), artist: song.artist.clone(), width: pane_w - 2. - 32. };
                let gid = song.id.clone();
                row = row.child(
                    div()
                        .id(SharedString::from(format!("mp-grip-{n}")))
                        .flex_none()
                        .ml(px(4.))
                        .size(px(32.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor(gpui::CursorStyle::OpenHand)
                        .when(keyed, |d| d.bg(lavender.opacity(0.16)))
                        .hover(move |s| s.bg(ink.opacity(0.1)))
                        .tooltip(ui::tooltip(t("music.player.dragHandleTitle")))
                        .child(ui::icon("grip-vertical", 16., if keyed { lavender } else { muted }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.music_player.as_mut() {
                                p.grip = if p.grip.as_deref() == Some(gid.as_str()) { None } else { Some(gid.clone()) };
                                cx.notify();
                            }
                        }))
                        .on_drag(ghost, |d, _, _, cx| cx.new(|_| d.clone())),
                );
            }
            row = row.child(
                div()
                    .id(SharedString::from(format!("mp-row-main-{n}")))
                    .flex_1()
                    .min_w_0()
                    .h(px(60.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .when_some(real.filter(|_| in_room), |d, at| d.cursor_pointer().tooltip(ui::tooltip(t("music.player.playThisNow").to_string())).on_click(cx.listener(move |this, _, _, cx| this.player_command(format!("/skipto {at}"), false, cx))))
                    .child(div().w(px(22.)).flex_none().flex().justify_end().font_family(MONO_FONT).text_size(px(12.)).line_height(px(16.)).text_color(muted).child(index.to_string()))
                    .child(thumb)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(ui::fit(window, &song.title, FontWeight::SEMIBOLD, 14., px(text_w))))
                            .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(ui::fit(window, &sub, FontWeight::NORMAL, 12., px(text_w)))),
                    )
                    .child(div().flex_none().font_family(MONO_FONT).text_size(px(12.)).line_height(px(16.)).text_color(muted).child(song.duration.map(|d| clock(Some(d))).unwrap_or_default())),
            );
            if in_room && n > 0 {
                let (id, first) = (song.id.clone(), ids[0].clone());
                row = row.child(
                    div()
                        .id(SharedString::from(format!("mp-playnext-{n}")))
                        .flex_none()
                        .size(px(32.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(ink.opacity(0.1)))
                        .tooltip(ui::tooltip(t("music.player.playNextTitle")))
                        .child(ui::icon("arrow-up-to-line", 15., ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.queue_commit(&id, Some(&first), cx);
                        })),
                );
            }
            if in_room {
                row = row.child(
                    div()
                        .id(SharedString::from(format!("mp-remove-{n}")))
                        .flex_none()
                        .size(px(32.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(ink.opacity(0.1)))
                        .tooltip(ui::tooltip(t("music.player.removeFromQueueTitle").to_string()))
                        .child(ui::icon("x", 15., ink))
                        .when_some(real, |d, at| d.on_click(cx.listener(move |this, _, _, cx| this.player_command(format!("/remove {at}"), false, cx)))),
                );
            }
            list = list.child(row);
        }
        div()
            .id("mp-queue")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(16.))
            .on_drop::<DraggedSong>(cx.listener(|this, d: &DraggedSong, _, cx| {
                let target = this.music_player.as_mut().and_then(|p| p.drag_drop.take());
                if let Some((id, before)) = target.filter(|(id, _)| *id == d.id) {
                    this.queue_commit(&id, before.as_deref(), cx);
                }
                cx.notify();
            }))
            .child(
                div()
                    .pt(px(4.))
                    .px(px(8.))
                    .pb(px(10.))
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(div().font_family(DISPLAY_FONT).text_size(px(18.)).line_height(px(23.)).font_weight(FontWeight::BOLD).text_color(ink).child(t("music.player.upNext")))
                    .child(div().text_size(px(13.)).line_height(px(19.5)).text_color(muted).child(format!("{}{}", if queue.len() == 1 { t("music.player.songSingle") } else { tv("music.player.songPlural", &[("count", &queue.len().to_string())]) }, if total > 0. { format!(" · {}", clock(Some(total))) } else { String::new() }))),
            )
            .child(list)
            .into_any_element()
    }

    /// LyricsPane: the saved lyrics, timed lines following the song (click one to go there), or
    /// the offer to search for them.
    fn render_player_lyrics(&self, p: &MusicPlayer, track: Option<&Song>, position_ms: f64, can_seek: bool, vh: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = Theme::ink().into();
        let Some(track) = track else {
            return empty_state("mic-vocal", t("music.lyricsEmptyTitle"), Some(t("music.lyricsEmptyText")), None, None::<Click>, cx);
        };
        let room = p.room.clone().unwrap_or_default();
        let key = format!("{room}:{}", self.players.get(&room).and_then(|v| v["track"]["id"].as_str()).unwrap_or_default());
        let have = p.lyrics.as_ref().filter(|l| l.track == key);
        if have.is_none() && p.lyrics_loading.as_deref() != Some(key.as_str()) && p.lyrics_asked.replace(Some(key.clone())).as_deref() != Some(key.as_str()) {
            // Asked for once per song, right after this frame.
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| this.load_player_lyrics(false, cx)).ok();
            })
            .detach();
        }
        // Development: HOFFLE_DEV_PLAYER_WORDS=1 shows made-up timed lines for the song (to look at).
        if std::env::var_os("HOFFLE_DEV_PLAYER_WORDS").is_some() && have.is_none_or(|l| l.lines.is_empty()) {
            let w = |start: f64, end: f64, text: &str| Word { start: Some(start), end: Some(end), text: text.into(), letters: vec![] };
            let fake = Lyrics {
                track: key.clone(),
                lines: vec![
                    (55., "The city is my church".into(), None),
                    (58., "It wraps me in the sparkling twilight".into(), None),
                    (60.5, "Waiting in a car".into(), Some(vec![w(60.5, 60.8, "Waiting"), w(60.8, 61.2, "in"), w(61.2, 61.4, "a"), w(61.4, 62., "car")])),
                    (63., "Waiting for a ride in the dark".into(), None),
                    (66., "At night the city grows".into(), None),
                ],
                plain: String::new(),
            };
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| {
                    if let Some(p) = this.music_player.as_mut() {
                        p.lyrics = Some(fake);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        let Some(lyrics) = have else {
            return div().flex_1().flex().items_center().justify_center().child(ui::icon("loader-2", 22., Theme::muted())).into_any_element();
        };
        if lyrics.lines.is_empty() && lyrics.plain.trim().is_empty() {
            let finding = p.finding;
            let lavender: Hsla = Theme::lavender().into();
            let link = div()
                .id("mp-pick-lyrics")
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(lavender)
                .underline()
                .cursor_pointer()
                .child(t("music.player.pickByHand"))
                .on_click(cx.listener(|this, _, _, cx| this.music_note("Picking lyrics by hand is not in this app yet; use the web player.".into(), cx)))
                .into_any_element();
            let mut el = empty_state_with(
                "mic-vocal",
                t("music.wantLyrics"),
                Some(t("music.player.notSavedLyrics")),
                Some(("mp-find-lyrics", if finding { t("music.searching") } else { t("music.searchLyrics") }, Box::new(|_, _, _| {}))),
                (!finding).then(|| cx.listener(|this, _, _, cx| this.load_player_lyrics(true, cx))),
                Some(link),
            );

            if let Some(err) = &p.lyrics_error {
                el = div().flex_1().flex().flex_col().child(div().mx(px(16.)).mt(px(14.)).px(px(12.)).py(px(8.)).rounded(px(10.)).bg(Hsla::from(Theme::coral()).opacity(0.14)).text_size(px(13.)).child(err.clone())).child(el).into_any_element();
            }
            let _ = track;
            return el;
        }
        let side = (f32::from(window_width(self)) * 0.03).clamp(16., 36.);
        if lyrics.lines.is_empty() {
            return div()
                .id("mp-plain")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(side))
                .pb(px(32.))
                .child(div().mt(px(16.)).text_size(px(18.)).line_height(px(30.6)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(lyrics.plain.clone()))
                .into_any_element();
        }
        let current = lyrics.lines.iter().rposition(|(at, _, _)| *at * 1000. <= position_ms + 150.);
        let playing = self.room_player(&room).is_some_and(|r| !r.paused);
        // Keep the sung line a little above the middle, as the web scrolls it.
        if let Some(n) = current
            && p.last_line.get() != Some(n)
            && let Some(b) = p.lyrics_scroll.bounds_for_item(n)
        {
            let view = p.lyrics_scroll.bounds();
            let offset = p.lyrics_scroll.offset();
            let item_top = b.origin.y - view.origin.y - offset.y;
            let target = item_top - view.size.height * 0.38 + b.size.height / 2.;
            p.lyrics_scroll.set_offset(gpui::point(px(0.), -target.max(px(0.))));
            p.last_line.set(Some(n));
        }
        let size = 27.14f32.clamp(20., 32.);
        let mut list = div().id("mp-lyrics").flex_1().min_h_0().overflow_y_scroll().track_scroll(&p.lyrics_scroll).pt(px(vh * 0.16)).pb(px(vh * 0.3)).px(px(side));
        for (n, (at, text, words)) in lyrics.lines.iter().enumerate() {
            let color = match current {
                Some(c) if c == n => ink,
                Some(c) if n < c => ink.opacity(0.55),
                _ => ink.opacity(0.36),
            };
            let at = *at;
            // SungLine: the sung line word by word, each word filling with the ink as it is sung.
            let sung: Option<AnyElement> = (current == Some(n)).then_some(()).and(words.as_ref()).map(|words| {
                if playing {
                    window.request_animation_frame();
                }
                let seconds = position_ms / 1000.;
                let mut row = div().flex().flex_wrap().gap_x(px(size * 0.26));
                for (i, w) in words.iter().enumerate() {
                    let fill = match w.start {
                        None => if i == 0 { 1. } else { 0. },
                        Some(start) => word_fill(w, (seconds - start) * 1000.),
                    } as f32;
                    row = row.child(
                        div()
                            .relative()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(ink.opacity(0.38))
                            .child(w.text.clone())
                            .child(div().absolute().top_0().left_0().h_full().w(gpui::relative(fill)).overflow_hidden().whitespace_nowrap().text_color(ink).child(w.text.clone())),
                    );
                }
                row.into_any_element()
            });
            list = list.child(
                div()
                    .id(SharedString::from(format!("mp-line-{n}")))
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(12.))
                    .text_size(px(size))
                    .line_height(px(size * 1.3))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .map(|d| match sung {
                        Some(row) => d.child(row),
                        None => d.child(if text.is_empty() { "♪".to_string() } else { text.clone() }),
                    })
                    .when(can_seek, |d| d.cursor_pointer().hover(move |s| s.bg(ink.opacity(0.07)).text_color(ink)).on_click(cx.listener(move |this, _, _, cx| this.player_seek(at * 1000., cx)))),
            );
        }
        list.into_any_element()
    }
}

type Click = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static>;

/// Empty(): the round icon, a Fraunces title, a line, and a button.
fn empty_state(
    icon: &'static str,
    title: String,
    text: Option<String>,
    button: Option<(&'static str, String, Click)>,
    listener: Option<impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static>,
    _cx: &mut Context<Shell>,
) -> AnyElement {
    empty_state_with(icon, title, text, button, listener, None)
}

/// Empty() with a `.mp-link` under its button.
fn empty_state_with(
    icon: &'static str,
    title: String,
    text: Option<String>,
    button: Option<(&'static str, String, Click)>,
    listener: Option<impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static>,
    link: Option<AnyElement>,
) -> AnyElement {
    let lavender: Hsla = Theme::lavender().into();
    let muted: Hsla = Theme::muted().into();
    let on_accent: Hsla = rgb(0x15121f).into();
    let mut el = div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px(px(24.))
        .py(px(40.))
        .text_color(muted)
        .child(div().mb(px(4.)).size(px(64.)).rounded_full().bg(lavender.opacity(0.16)).flex().items_center().justify_center().child(ui::icon(icon, 28., lavender)))
        .child(div().font_family(DISPLAY_FONT).text_size(px(18.)).line_height(px(23.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(title));
    if let Some(text) = text {
        el = el.child(div().max_w(px(336.)).text_center().text_size(px(14.)).line_height(px(21.)).child(text));
    }
    if let Some((id, label, click)) = button {
        let mut b = div()
            .id(id)
            .mt(px(6.))
            .h(px(32.))
            .px(px(16.))
            .rounded_full()
            .bg(lavender)
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(on_accent)
            .cursor_pointer()
            .child(ui::icon("search", 16., on_accent))
            .child(label);
        b = match listener {
            Some(l) => b.on_click(l),
            None => b.on_click(click),
        };
        el = el.child(b);
    }
    if let Some(link) = link {
        el = el.child(div().mt(px(4.)).child(link));
    }
    el.into_any_element()
}


fn window_width(shell: &Shell) -> gpui::Pixels {
    shell.music_window_width.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_fill_follows_letters() {
        let w = Word { start: Some(1.), end: Some(2.), text: "word".into(), letters: vec![250., 500., 750., 1000.] };
        assert_eq!(word_fill(&w, -5.), 0.);
        assert!((word_fill(&w, 125.) - 0.125).abs() < 1e-9);
        assert!((word_fill(&w, 500.) - 0.5).abs() < 1e-9);
        assert_eq!(word_fill(&w, 1500.), 1.);
        let plain = Word { letters: vec![], ..w.clone() };
        assert!((word_fill(&plain, 400.) - 0.4).abs() < 1e-9);
        let untimed = Word { start: None, ..w };
        assert_eq!(word_fill(&untimed, 0.), 1.);
    }
}
