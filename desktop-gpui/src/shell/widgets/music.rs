//! The music widgets (components/widgets/music-widgets.tsx): Controls, Queue, History, Cover, Lyrics,
//! Quick add, Playlists and Rooms. They read the room's player the way the Music widget does.

use super::parts::*;
use super::*;

/// useRoomMusic(): the room these widgets show, and what plays there.
pub(super) struct RoomMusic {
    /// The room you are in.
    pub room: Option<String>,
    /// A room of this server playing something, when you are in none.
    pub elsewhere: Option<(String, String)>,
    pub room_id: Option<String>,
    pub state: Option<Value>,
    pub track: Option<Value>,
    pub playing: bool,
}

impl RoomMusic {
    fn text(&self, key: &str) -> String {
        self.track.as_ref().and_then(|t| t[key].as_str()).unwrap_or("").to_string()
    }
    fn thumb(&self) -> Option<String> {
        self.track.as_ref().and_then(|t| t["thumbnail"].as_str()).filter(|s| !s.is_empty()).map(str::to_string)
    }
    fn list(&self, key: &str) -> Vec<Value> {
        self.state.as_ref().and_then(|s| s[key].as_array().cloned()).unwrap_or_default()
    }
}

fn str_of(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}

fn thumb_of(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

impl Shell {
    pub(super) fn room_music(&self) -> RoomMusic {
        let room = self.call.as_ref().map(|c| c.channel_id.clone());
        let rooms: Vec<(String, String)> = self.server().map(|s| s.channels.iter().filter(|c| c.kind == "voice").map(|c| (c.id.clone(), c.name.clone())).collect()).unwrap_or_default();
        let elsewhere = if room.is_some() { None } else { rooms.iter().find(|(id, _)| self.players.get(id).is_some_and(|p| !p["track"].is_null())).cloned() };
        let room_id = room.clone().or_else(|| elsewhere.as_ref().map(|e| e.0.clone()));
        let state = room_id.as_ref().and_then(|r| self.players.get(r)).cloned();
        let track = state.as_ref().and_then(|s| s.get("track")).filter(|t| !t.is_null()).cloned();
        let playing = track.is_some() && !state.as_ref().and_then(|s| s["paused"].as_bool()).unwrap_or(false);
        RoomMusic { room, elsewhere, room_id, state, track, playing }
    }

    /// songProgress(): (position ms, duration ms, percent) for a room's player; none for a live stream.
    pub(super) fn song_progress(&self, state: Option<&Value>) -> Option<(f64, f64, f64)> {
        let state = state?;
        let track = state.get("track").filter(|t| !t.is_null())?;
        let duration = track["duration"].as_f64().filter(|d| *d > 0.).map(|d| d * 1000.)?;
        let at = state["positionMs"].as_f64().unwrap_or(0.);
        let updated = state["updatedAt"].as_f64().unwrap_or(0.);
        let raw = if state["paused"].as_bool().unwrap_or(false) { at } else { at + (self.hub_now() - updated).max(0.) };
        let position = raw.min(duration);
        Some((position, duration, position / duration * 100.))
    }

    /// TrackBar: the song's bar; a thin line at small size.
    fn track_bar(&self, size: &str, rm: &RoomMusic) -> Option<AnyElement> {
        let (position, duration, percent) = self.song_progress(rm.state.as_ref())?;
        Some(if size == "small" { edge_bar(percent) } else { progress(percent, position, duration, true) })
    }

    fn idle_line(&self, rm: &RoomMusic) -> String {
        t(if rm.room.is_some() { "widget.music.idle" } else { "widget.music.joinFirst" })
    }

    /// The input a placement owns.
    fn widget_input(&self, uid: &str) -> Option<Entity<TextInput>> {
        self.widgets.queue.get(uid).cloned()
    }

    /// A button that runs a music command in your room.
    fn music_cmd_btn(&self, uid: &str, id: String, small: bool, main: bool, disabled: bool, icon: &'static str, isz: f32, tip: String, command: String, live: bool, cx: &mut Context<Shell>) -> gpui::Stateful<gpui::Div> {
        let u = uid.to_string();
        mw_btn(id, small, main, disabled, ui::icon(icon, isz, if main { Theme::on_accent() } else { Theme::ink() }).into_any_element())
            .tooltip(ui::tooltip(tip))
            .when(live && !disabled, |d| d.on_click(cx.listener(move |this, _, _, cx| this.widget_music_run(u.clone(), command.clone(), cx))))
    }

    // ---- Controls -----------------------------------------------------------------------------

    pub(super) fn render_wmusic_controls(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let rm = self.room_music();
        let busy = self.widgets.busy.contains(uid);
        let note = self.widgets.notes.get(uid).cloned();
        let can_run = rm.room.is_some();
        let off = busy || rm.track.is_none() || !can_run;
        let loop_mode = rm.state.as_ref().and_then(|s| s["loop"].as_str()).unwrap_or("off").to_string();
        let isz = if small { 14. } else { 16. };
        let main = self.music_cmd_btn(uid, format!("mc-main-{uid}"), small, true, off, if rm.playing { "pause" } else { "play" }, isz, t(if rm.playing { "widget.music.pause" } else { "widget.music.play" }), (if rm.playing { "/pause" } else { "/resume" }).into(), live, cx);
        let skip = self.music_cmd_btn(uid, format!("mc-skip-{uid}"), small, false, off, "skip-forward", 14., t("widget.music.skip"), "/skip".into(), live, cx);
        let tile = Tile::icon(rm.thumb(), "music-2");
        let title = if rm.text("title").is_empty() { t("widget.musicControls") } else { rm.text("title") };
        let bar = self.track_bar(size, &rm);
        if small {
            let right = div().flex_none().flex().items_center().gap(px(4.)).child(main).child(skip).into_any_element();
            return self.mw_shell(Head::new(size, tile, title).note(note).bar(bar).right(Some(right)), vec![]);
        }
        let subtitle = if rm.track.is_some() { rm.text("artist") } else { self.idle_line(&rm) };
        let next = match loop_mode.as_str() {
            "off" => "queue",
            "queue" => "track",
            _ => "off",
        };
        let looping = loop_mode != "off";
        let mut loop_btn = self.music_cmd_btn(uid, format!("mc-loop-{uid}"), false, false, off, if loop_mode == "track" { "repeat-1" } else { "repeat" }, 14., t("widget.musicControls.loop"), format!("/loop {next}"), live, cx);
        if looping {
            loop_btn = loop_btn.border_color(lavender());
        }
        let replay = self.music_cmd_btn(uid, format!("mc-replay-{uid}"), false, false, off, "rotate-ccw", 14., t("widget.musicControls.replay"), "/replay".into(), live, cx);
        let shuffle = self.music_cmd_btn(uid, format!("mc-shuffle-{uid}"), false, false, busy || rm.list("queue").is_empty() || !can_run, "shuffle", 14., t("widget.musicControls.shuffle"), "/shuffle".into(), live, cx);
        let stop = self.music_cmd_btn(uid, format!("mc-stop-{uid}"), false, false, off, "square", 13., t("widget.musicControls.stop"), "/stop".into(), live, cx);
        let transport = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .child(loop_btn)
            .child(replay)
            .child(main.min_w(px(36.)).w(px(36.)).h(px(36.)).rounded_full())
            .child(skip)
            .child(shuffle)
            .child(stop)
            .into_any_element();
        self.mw_shell(Head::new(size, tile, title).big().sub(subtitle).note(note).bar(bar), vec![transport])
    }

    // ---- Queue --------------------------------------------------------------------------------

    pub(super) fn render_wmusic_queue(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let rm = self.room_music();
        let busy = self.widgets.busy.contains(uid);
        let note = self.widgets.notes.get(uid).cloned();
        let can_run = rm.room.is_some();
        let queue = rm.list("queue");
        let next = queue.first();
        let small = size == "small";
        let tile = Tile::icon(next.and_then(|n| thumb_of(n, "thumbnail")), "list-music");
        let bar = self.track_bar(size, &rm);
        if small {
            let title = next.map(|n| str_of(n, "title")).filter(|s| !s.is_empty()).unwrap_or_else(|| t("widget.musicQueue"));
            return self.mw_shell(Head::new(size, tile, title).sub(if next.is_some() { t("widget.music.upNext") } else { t("widget.musicQueue.empty") }).note(note).bar(bar), vec![]);
        }
        let seconds: f64 = queue.iter().map(|q| q["duration"].as_f64().unwrap_or(0.)).sum();
        let count = tc("widget.musicQueue.count", queue.len() as i64, &[]);
        let subtitle = if queue.is_empty() { t("widget.musicQueue.empty") } else if seconds > 0. { format!("{count} · {}", clock(seconds * 1000.)) } else { count };
        let shown = if size == "large" { 12 } else { 4 };
        let mut rows = Vec::new();
        for (i, item) in queue.iter().take(shown).enumerate() {
            let mut r = RowSpec::new(format!("{uid}-q{i}"), str_of(item, "title"));
            r.thumb = Some(thumb(&self.client, thumb_of(item, "thumbnail").as_deref(), div().child((i + 1).to_string()).into_any_element()));
            r.subtitle = Some(str_of(item, "artist")).filter(|s| !s.is_empty());
            r.label = Some(t("widget.musicQueue.jump"));
            if can_run && !busy && live {
                let u = uid.to_string();
                r.on_click = Some(Rc::new(move |this, cx| this.widget_music_run(u.clone(), format!("/skipto {}", i + 1), cx)));
            }
            if can_run {
                r.end_on_hover = true;
                r.end = Some(self.music_cmd_btn(uid, format!("mq-rm-{uid}-{i}"), false, false, busy, "x", 13., t("widget.musicQueue.remove"), format!("/remove {}", i + 1), live, cx).into_any_element());
            }
            rows.push(row(r, cx));
        }
        let mut kids = Vec::new();
        if !rows.is_empty() {
            kids.push(list(format!("xw-list-{uid}"), rows));
        }
        if queue.len() > shown {
            kids.push(more(tv("widget.music.more", &[("count", &(queue.len() - shown).to_string())])));
        }
        self.mw_shell(Head::new(size, tile, t("widget.musicQueue")).sub(subtitle).note(note).bar(bar), kids)
    }

    // ---- History ------------------------------------------------------------------------------

    pub(super) fn render_wmusic_history(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let rm = self.room_music();
        let busy = self.widgets.busy.contains(uid);
        let note = self.widgets.notes.get(uid).cloned();
        let can_run = rm.room.is_some();
        let history = rm.list("history");
        let last = history.first();
        let tile = Tile::icon(last.and_then(|n| thumb_of(n, "thumbnail")), "history");
        let bar = self.track_bar(size, &rm);
        if size == "small" {
            let title = last.map(|n| str_of(n, "title")).filter(|s| !s.is_empty()).unwrap_or_else(|| t("widget.musicHistory"));
            return self.mw_shell(Head::new(size, tile, title).sub(if last.is_some() { t("widget.musicHistory") } else { t("widget.musicHistory.empty") }).note(note).bar(bar), vec![]);
        }
        let shown = if size == "large" { 12 } else { 4 };
        let mut rows = Vec::new();
        for (i, item) in history.iter().take(shown).enumerate() {
            let mut r = RowSpec::new(format!("{uid}-h{i}"), str_of(item, "title"));
            r.thumb = Some(thumb(&self.client, thumb_of(item, "thumbnail").as_deref(), ui::icon("music-2", 13., lavender()).into_any_element()));
            r.subtitle = Some(str_of(item, "artist")).filter(|s| !s.is_empty());
            if can_run {
                let what = thumb_of(item, "pageUrl").unwrap_or_else(|| str_of(item, "title"));
                r.end_on_hover = true;
                r.end = Some(self.music_cmd_btn(uid, format!("mh-again-{uid}-{i}"), false, false, busy, "plus", 13., t("widget.musicHistory.again"), format!("/playnext {what}"), live, cx).into_any_element());
            }
            rows.push(row(r, cx));
        }
        let kids = if rows.is_empty() { vec![] } else { vec![list(format!("xw-list-{uid}"), rows)] };
        let subtitle = if history.is_empty() { t("widget.musicHistory.empty") } else { tc("widget.musicQueue.count", history.len() as i64, &[]) };
        self.mw_shell(Head::new(size, tile, t("widget.musicHistory")).sub(subtitle).note(note).bar(bar), kids)
    }

    // ---- Cover --------------------------------------------------------------------------------

    pub(super) fn render_wmusic_cover(&self, p: &Placement, area: &str, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let rm = self.room_music();
        let bar = self.track_bar(size, &rm);
        if size == "small" || rm.track.is_none() {
            let title = if rm.text("title").is_empty() { t("widget.musicCover") } else { rm.text("title") };
            let subtitle = if rm.track.is_some() { rm.text("artist") } else { self.idle_line(&rm) };
            return self.mw_shell(Head::new(size, Tile::icon(rm.thumb(), "music-2"), title).sub(subtitle).bar(bar), vec![]);
        }
        // The widget is as wide as its area; the picture is 16:10 (medium) or square (large).
        let width = match area {
            "members-top" => 238.,
            "call" => 560.,
            _ => 222.,
        };
        let height = if size == "large" { width } else { width * 0.625_f32 }.min(if area == "call" { 220. } else { 1000. });
        let room = rm.room_id.clone();
        let art: AnyElement = match rm.thumb() {
            Some(src) => gpui::img(self.client.absolute(&super::super::links::proxied(&src))).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(ui::icon("music-2", 36., lavender())).into_any_element(),
        };
        let white_bar = self.song_progress(rm.state.as_ref()).map(|(pos, dur, pct)| {
            div()
                .relative()
                .mt(px(6.))
                .mb(px(15.))
                .h(px(4.))
                .rounded_full()
                .bg(gpui::rgba(0xffffff40))
                .child(div().absolute().top_0().left_0().bottom_0().w(gpui::relative((pct / 100.) as f32)).rounded_full().bg(gpui::white()))
                .child(div().absolute().top(px(7.)).left_0().text_size(px(10.5)).line_height(px(13.)).text_color(gpui::rgba(0xffffffd9)).child(clock(pos)))
                .child(div().absolute().top(px(7.)).right_0().text_size(px(10.5)).line_height(px(13.)).text_color(gpui::rgba(0xffffffd9)).child(clock(dur)))
        });
        let text = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(1.))
            .pt(px(30.))
            .px(px(10.))
            .pb(px(10.))
            .bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgba(0x00000000), 0.), gpui::linear_color_stop(gpui::rgba(0x000000c4), 1.)))
            .text_color(gpui::white())
            .child(div().w_full().overflow_hidden().whitespace_nowrap().text_size(px(13.)).font_weight(FontWeight(650.)).child(rm.text("title")))
            .children(Some(rm.text("artist")).filter(|s| !s.is_empty()).map(|a| div().w_full().overflow_hidden().whitespace_nowrap().text_size(px(11.5)).text_color(gpui::rgba(0xffffffcc)).child(a)))
            .children(white_bar);
        div()
            .id(SharedString::from(format!("xw-cover-{uid}")))
            .relative()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .bg(Theme::chat_bg())
            .cursor_pointer()
            .tooltip(ui::tooltip(t("widget.musicCover.open")))
            .child(art)
            .child(text)
            .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.open_music_player(room.clone(), cx))))
            .into_any_element()
    }

    // ---- Lyrics -------------------------------------------------------------------------------

    pub(super) fn render_wmusic_lyrics(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let rm = self.room_music();
        let track_id = rm.track.as_ref().map(|t| str_of(t, "id")).unwrap_or_default();
        let answer = rm.room_id.as_ref().and_then(|r| self.widgets.lyrics.get(r)).filter(|(id, _)| *id == track_id).map(|(_, v)| v.clone());
        let lines: Vec<(f64, String)> = answer
            .as_ref()
            .and_then(|a| a["lines"].as_array())
            .map(|a| a.iter().map(|l| (l[0].as_f64().unwrap_or(0.), l[1].as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        let seconds = rm.state.as_ref().map(|s| {
            let at = s["positionMs"].as_f64().unwrap_or(0.);
            let updated = s["updatedAt"].as_f64().unwrap_or(0.);
            (if s["paused"].as_bool().unwrap_or(false) { at } else { at + (self.hub_now() - updated).max(0.) }) / 1000.
        }).unwrap_or(0.);
        let mut index = 0;
        for (i, (at, _)) in lines.iter().enumerate() {
            if *at <= seconds {
                index = i;
            }
        }
        let line_text = |i: usize| lines.get(i).map(|l| l.1.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "♪".into());
        let now = line_text(index);
        let tile = Tile::icon(rm.thumb(), "mic-vocal");
        let bar = self.track_bar(size, &rm);
        let idle = self.idle_line(&rm);
        let full = rm.room_id.clone().map(|room| {
            mw_btn(format!("ml-full-{uid}"), small, false, false, ui::icon("maximize-2", 14., Theme::ink()).into_any_element())
                .tooltip(ui::tooltip(t("widget.musicLyrics.open")))
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.open_music_player(Some(room.clone()), cx))))
                .into_any_element()
        });
        if small {
            let title = if !lines.is_empty() { now } else if !rm.text("title").is_empty() { rm.text("title") } else { t("widget.musicLyrics") };
            let sub = if !lines.is_empty() { None } else if rm.track.is_some() { Some(t("widget.musicLyrics.none")) } else { Some(idle) };
            return self.mw_shell(Head::new(size, tile, title).sub_opt(sub).bar(bar), vec![]);
        }
        if rm.track.is_none() {
            return self.mw_shell(Head::new(size, tile, t("widget.musicLyrics")).sub(idle), vec![]);
        }
        if lines.is_empty() {
            let plain_text = answer.as_ref().and_then(|a| a["lyrics"].as_str()).filter(|s| !s.is_empty()).map(str::to_string);
            let sub = if plain_text.is_some() { rm.text("artist") } else { t("widget.musicLyrics.none") };
            let kids = match plain_text {
                Some(text) if size == "large" => vec![plain(format!("xw-text-{uid}"), text)],
                _ => vec![],
            };
            return self.mw_shell(Head::new(size, tile, rm.text("title")).sub(sub).right(full).bar(bar), kids);
        }
        let around = if size == "large" { 2 } else { 1 };
        let mut col = div().flex().flex_col().items_center().gap(px(5.)).p(px(2.)).text_center();
        for i in index.saturating_sub(around)..index {
            col = col.child(div().w_full().text_size(px(12.)).line_height(px(15.6)).text_color(Theme::muted()).child(line_text(i)));
        }
        col = col.child(div().w_full().text_size(px(14.5)).line_height(px(18.9)).font_weight(FontWeight(650.)).text_color(Theme::ink()).child(now));
        for i in index + 1..(index + 1 + around).min(lines.len()) {
            col = col.child(div().w_full().text_size(px(12.)).line_height(px(15.6)).text_color(Theme::muted()).child(line_text(i)));
        }
        self.mw_shell(Head::new(size, tile, rm.text("title")).sub(rm.text("artist")).right(full).bar(bar), vec![col.into_any_element()])
    }

    // ---- Quick add ----------------------------------------------------------------------------

    pub(super) fn render_wmusic_search(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let rm = self.room_music();
        let busy = self.widgets.busy.contains(uid);
        let note = self.widgets.notes.get(uid).cloned();
        let can_run = rm.room.is_some();
        let local = self.widgets.local(uid);
        let bar = self.track_bar(size, &rm);
        let tile = Tile::icon(None, "search");
        if !can_run {
            return self.mw_shell(Head::new(size, tile, t("widget.musicSearch")).sub(self.idle_line(&rm)).bar(bar), vec![]);
        }
        let input = input_box(if small { "plus" } else { "search" }, self.widget_input(uid), small);
        if small {
            let isz = 13.;
            let art = self.mw_art(None, ui::icon("search", isz, lavender()).into_any_element(), 26., 6.);
            let mid = match &note {
                Some(n) => div().flex_1().min_w_0().truncate().text_size(px(11.5)).text_color(Theme::muted()).child(n.clone()).into_any_element(),
                None => input,
            };
            return div().relative().flex().items_center().gap(px(8.)).px(px(6.)).py(px(5.)).text_size(px(13.)).child(art).child(mid).children(bar).into_any_element();
        }
        let mut rows = Vec::new();
        for (i, item) in local.results.iter().take(if size == "large" { 8 } else { 4 }).enumerate() {
            let url = str_of(item, "url");
            let done = local.added.contains(&url);
            let mut r = RowSpec::new(format!("{uid}-s{i}"), str_of(item, "title"));
            r.thumb = Some(thumb(&self.client, thumb_of(item, "thumbnail").as_deref(), ui::icon("music-2", 13., lavender()).into_any_element()));
            r.subtitle = Some(str_of(item, "artist")).filter(|s| !s.is_empty());
            let u = uid.to_string();
            let disabled = busy || done;
            r.end = Some(
                mw_btn(format!("ms-add-{uid}-{i}"), false, false, disabled, ui::icon(if done { "check" } else { "plus" }, 13., Theme::ink()).into_any_element())
                    .tooltip(ui::tooltip(t("widget.music.queueAdd")))
                    .when(live && !disabled, |d| d.on_click(cx.listener(move |this, _, _, cx| this.widget_search_add(u.clone(), url.clone(), cx))))
                    .into_any_element(),
            );
            rows.push(row(r, cx));
        }
        let mut kids = vec![div().flex().child(input).into_any_element()];
        if !rows.is_empty() {
            kids.push(list(format!("xw-list-{uid}"), rows));
        }
        self.mw_shell(Head::new(size, tile, t("widget.musicSearch")).sub(if local.searching { "…".to_string() } else { t("widget.musicSearch.hint") }).note(note).bar(bar), kids)
    }

    // ---- Playlists ----------------------------------------------------------------------------

    pub(super) fn render_wmusic_playlists(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let rm = self.room_music();
        let note = self.widgets.notes.get(uid).cloned();
        let lists: Option<&Vec<Value>> = rm.room.as_ref().and_then(|r| self.widgets.lists.get(r));
        let first = lists.and_then(|l| l.first());
        let tile = Tile::icon(first.and_then(|f| thumb_of(f, "cover")), "library");
        let bar = self.track_bar(size, &rm);
        let Some(room) = rm.room.clone() else {
            return self.mw_shell(Head::new(size, tile, t("widget.musicPlaylists")).sub(self.idle_line(&rm)).bar(bar), vec![]);
        };
        let play_btn = |name: String, main: bool, id: String, cx: &mut Context<Self>| {
            let (u, room) = (uid.to_string(), room.clone());
            mw_btn(id, small, main, false, ui::icon("play", 13., if main { Theme::on_accent() } else { Theme::ink() }).into_any_element())
                .tooltip(ui::tooltip(t("widget.music.play")))
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.widget_playlist_play(u.clone(), room.clone(), name.clone(), cx))))
                .into_any_element()
        };
        if small {
            let name = first.map(|f| str_of(f, "name")).filter(|s| !s.is_empty());
            let title = name.clone().unwrap_or_else(|| t("widget.musicPlaylists"));
            let right = name.map(|n| play_btn(n, true, format!("mp-play-{uid}"), cx));
            return self.mw_shell(Head::new(size, tile, title).sub_opt(if first.is_some() { None } else { Some(t("widget.musicPlaylists.empty")) }).note(note).bar(bar).right(right), vec![]);
        }
        let all: Vec<&Value> = lists.map(|l| l.iter().collect()).unwrap_or_default();
        let mut rows = Vec::new();
        for (i, item) in all.iter().take(if size == "large" { 12 } else { 4 }).enumerate() {
            let name = str_of(item, "name");
            let mut r = RowSpec::new(format!("{uid}-p{i}"), name.clone());
            r.thumb = Some(thumb(&self.client, thumb_of(item, "cover").as_deref(), ui::icon("library", 13., lavender()).into_any_element()));
            r.subtitle = Some(tc("widget.musicQueue.count", item["count"].as_i64().unwrap_or(0), &[]));
            r.end = Some(play_btn(name, false, format!("mp-play-{uid}-{i}"), cx));
            rows.push(row(r, cx));
        }
        let kids = if rows.is_empty() { vec![] } else { vec![list(format!("xw-list-{uid}"), rows)] };
        let sub = if all.is_empty() { t("widget.musicPlaylists.empty") } else { tc("widget.musicPlaylists.count", all.len() as i64, &[]) };
        self.mw_shell(Head::new(size, tile, t("widget.musicPlaylists")).sub(sub).note(note).bar(bar), kids)
    }

    // ---- Rooms --------------------------------------------------------------------------------

    pub(super) fn render_wmusic_rooms(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let own = self.call.as_ref().map(|c| c.channel_id.clone());
        let rooms: Vec<(String, String, Value)> = self
            .server()
            .map(|s| s.channels.iter().filter(|c| c.kind == "voice").filter_map(|c| self.players.get(&c.id).filter(|p| !p["track"].is_null()).map(|p| (c.id.clone(), c.name.clone(), p.clone()))).collect())
            .unwrap_or_default();
        let first = rooms.first();
        let join = |id: &str, key: String, cx: &mut Context<Self>| -> AnyElement {
            if own.as_deref() == Some(id) {
                return div().text_size(px(11.)).text_color(Theme::muted()).child(t("widget.musicRooms.here")).into_any_element();
            }
            let id = id.to_string();
            div()
                .id(SharedString::from(key))
                .flex_none()
                .px(px(10.))
                .py(px(5.))
                .rounded(px(8.))
                .bg(lavender())
                .text_color(Theme::on_accent())
                .text_size(px(12.))
                .font_weight(FontWeight(650.))
                .cursor_pointer()
                .child(t("widget.music.join"))
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.join_voice(id.clone(), cx))))
                .into_any_element()
        };
        if small {
            let tile = Tile::icon(first.and_then(|f| thumb_of(&f.2["track"], "thumbnail")), "radio");
            let title = first.map(|f| str_of(&f.2["track"], "title")).filter(|s| !s.is_empty()).unwrap_or_else(|| t("widget.musicRooms"));
            let bar = first.and_then(|f| self.song_progress(Some(&f.2))).map(|(_, _, pct)| edge_bar(pct));
            let right = first.map(|f| join(&f.0, format!("mr-join-{uid}"), cx));
            return self.mw_shell(Head::new(size, tile, title).sub(first.map(|f| f.1.clone()).unwrap_or_else(|| t("widget.musicRooms.none"))).right(right).bar(bar), vec![]);
        }
        let mut rows = Vec::new();
        for (i, (id, name, state)) in rooms.iter().take(8).enumerate() {
            let mut r = RowSpec::new(format!("{uid}-r{i}"), name.clone());
            r.thumb = Some(thumb(&self.client, thumb_of(&state["track"], "thumbnail").as_deref(), ui::icon("music-2", 13., lavender()).into_any_element()));
            r.subtitle = Some(str_of(&state["track"], "title")).filter(|s| !s.is_empty());
            r.bar = self.song_progress(Some(state)).map(|(_, _, pct)| row_bar(pct));
            r.end = Some(join(id, format!("mr-join-{uid}-{i}"), cx));
            rows.push(row(r, cx));
        }
        let kids = if rows.is_empty() { vec![] } else { vec![list(format!("xw-list-{uid}"), rows)] };
        let sub = if rooms.is_empty() { t("widget.musicRooms.none") } else { tc("widget.musicRooms.count", rooms.len() as i64, &[]) };
        self.mw_shell(Head::new(size, Tile::icon(None, "radio"), t("widget.musicRooms")).sub(sub), kids)
    }

    // ---- actions --------------------------------------------------------------------------------

    /// add(): a found song (or typed words) goes to the queue; next when something plays.
    fn widget_search_add(&mut self, uid: String, what: String, cx: &mut Context<Self>) {
        let playing = self.room_music().track.is_some();
        self.widgets.local_mut(&uid).added.push(what.clone());
        self.widget_music_run(uid, format!("{} {what}", if playing { "/playnext" } else { "/play" }), cx);
    }

    /// The Quick add box: small adds what was typed; the others search for it.
    pub(super) fn widget_search_submit(&mut self, uid: &str, cx: &mut Context<Self>) {
        let Some(input) = self.widgets.queue.get(uid).cloned() else { return };
        let text = input.read(cx).text().trim().to_string();
        if text.is_empty() {
            return;
        }
        let small = self.widgets.layout.widgets.iter().find(|w| w.uid == uid).is_some_and(|w| w.size == "small");
        if small {
            input.update(cx, |i, cx| i.set_text("", cx));
            self.widget_search_add(uid.to_string(), text, cx);
            return;
        }
        self.widgets.local_mut(uid).searching = true;
        let client = self.client.clone();
        let uid = uid.to_string();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.music_search(&text) }).await;
            this.update(cx, |this, cx| {
                let local = this.widgets.local_mut(&uid);
                local.searching = false;
                local.results = reply.ok().and_then(|v| v["results"].as_array().cloned()).unwrap_or_default();
                local.added.clear();
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// play(): start one of the room's playlists.
    fn widget_playlist_play(&mut self, uid: String, room: String, name: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let body = json!({ "voiceChannelId": room, "name": name, "mode": "play" });
            let reply = cx.background_executor().spawn(async move { client.music_playlist_play(body) }).await;
            this.update(cx, |this, cx| match reply {
                Ok(v) => {
                    if let Some(m) = v["message"].as_str().filter(|m| !m.is_empty()) {
                        this.widget_note(&uid, m.to_string(), cx);
                    }
                }
                Err(e) => {
                    let text = e.to_string();
                    this.widget_note(&uid, if text.is_empty() { t("widget.failed") } else { text }, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// What the placed music widgets need from the server: the saved lyrics of the song on, and the
    /// room's playlists. Asked once per song and room.
    pub(super) fn music_widgets_fetch(&mut self, cx: &mut Context<Self>) {
        let has = |id: &str| self.widgets.layout.widgets.iter().any(|w| w.id == id);
        let (lyrics, playlists) = (has("music-lyrics"), has("music-playlists"));
        if !lyrics && !playlists {
            return;
        }
        let rm = self.room_music();
        if lyrics && let (Some(room), Some(track)) = (rm.room_id.clone(), rm.track.as_ref().map(|t| str_of(t, "id"))) {
            let fresh = self.widgets.lyrics.get(&room).is_some_and(|(id, _)| *id == track);
            if !fresh && !track.is_empty() && self.widgets.asking_lyrics.insert(format!("{room}/{track}")) {
                let client = self.client.clone();
                let key = format!("{room}/{track}");
                cx.spawn(async move |this, cx| {
                    let r = room.clone();
                    let reply = cx.background_executor().spawn(async move { client.music_lyrics(&r, false) }).await;
                    this.update(cx, |this, cx| {
                        this.widgets.asking_lyrics.remove(&key);
                        let value = reply.unwrap_or_else(|_| json!({ "trackId": null }));
                        this.widgets.lyrics.insert(room, (track, value));
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
        }
        if playlists && let Some(room) = rm.room.clone() {
            if !self.widgets.lists.contains_key(&room) && self.widgets.asking_lists.insert(room.clone()) {
                let client = self.client.clone();
                cx.spawn(async move |this, cx| {
                    let r = room.clone();
                    let reply = cx.background_executor().spawn(async move { client.music_playlists(&r) }).await;
                    this.update(cx, |this, cx| {
                        this.widgets.asking_lists.remove(&room);
                        let list = reply.ok().and_then(|v| v["playlists"].as_array().cloned()).unwrap_or_default();
                        this.widgets.lists.insert(room, list);
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
        }
    }
}
