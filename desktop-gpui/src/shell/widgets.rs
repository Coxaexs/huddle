//! Widgets (components/widgets/*, lib/layout-prefs.ts, app/lib/layout-store.ts, lib/bot-widgets.ts):
//! small cards members pin to the channel list, the member list, the header or the call line. They
//! are a bot's own card (`/api/widgets`, kept current by the hub's `bot-widget`) or one of the
//! built-in Music widgets. The placements live on the account (`user.layout`, saved to
//! `/api/settings/layout`); Customize (the tray along the bottom) places, resizes and removes them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{AnyElement, AppContext as _, Context, Entity, FontWeight, Hsla, SharedString, Subscription, Window, div, prelude::*, px, rgb};
use serde_json::{Map, Value, json};

use super::Shell;
use crate::i18n::{Upper, t, tc, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::{Theme, mix};
use crate::ui;

mod dnd;
mod music;
mod parts;
mod tabs;


const AREAS: [&str; 5] = ["header", "sidebar-top", "sidebar-bottom", "members-top", "call"];
const SIZES: [&str; 3] = ["small", "medium", "large"];
const MAX_WIDGETS: usize = 40;
const BUTTON: i64 = 2;
const STRING_SELECT: i64 = 3;
const LINK_STYLE: i64 = 5;

/// AREA_SIZES: the header is one line high; the channel list is narrow at the top.
fn area_sizes(area: &str) -> &'static [&'static str] {
    match area {
        "header" => &["small"],
        "sidebar-top" => &["small", "medium"],
        "call" => &["small", "large"],
        _ => &["small", "medium", "large"],
    }
}

/// maxInArea: the header and the call line are one row, so they hold fewer.
fn max_in_area(area: &str) -> usize {
    if area == "header" || area == "call" { 6 } else { 12 }
}

/// fitSize: the wanted size when both allow it, else the nearest both allow.
fn fit_size(area: &str, wanted: &str, offered: &[String]) -> Option<String> {
    let allowed: Vec<&str> = area_sizes(area).iter().copied().filter(|s| offered.iter().any(|o| o == s)).collect();
    if allowed.is_empty() {
        return None;
    }
    if allowed.contains(&wanted) {
        return Some(wanted.to_string());
    }
    let rank = SIZES.iter().position(|s| *s == wanted).unwrap_or(1) as i32;
    allowed.into_iter().min_by_key(|s| (SIZES.iter().position(|x| x == s).unwrap_or(1) as i32 - rank).abs()).map(str::to_string)
}

fn all_sizes() -> Vec<String> {
    SIZES.iter().map(|s| s.to_string()).collect()
}

#[derive(Clone)]
struct Placement {
    uid: String,
    id: String,
    area: String,
    size: String,
}

/// The account's layout. Only the widgets are edited here; the rest (panel sides, toolbars) is kept
/// as it came so saving never loses it.
#[derive(Clone, Default)]
struct Layout {
    raw: Map<String, Value>,
    widgets: Vec<Placement>,
}

/// WIDGET_ID: music, music-<name>, dnd-<name> or bot:<botId>:<name>.
fn widget_id_ok(id: &str) -> bool {
    let word = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase());
    if id == "music" {
        return true;
    }
    if let Some(rest) = id.strip_prefix("music-").or_else(|| id.strip_prefix("dnd-")) {
        return word(rest);
    }
    if let Some(rest) = id.strip_prefix("bot:") {
        let mut parts = rest.splitn(2, ':');
        let (bot, name) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        return (1..=64).contains(&bot.len())
            && bot.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            && (1..=32).contains(&name.len())
            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    }
    false
}

fn fresh_uid(taken: &HashSet<String>) -> String {
    loop {
        let n = rand_u64();
        let uid: String = (0..8).map(|i| char::from_digit(((n >> (i * 5)) % 36) as u32, 36).unwrap_or('a')).collect();
        if !taken.contains(&uid) {
            return uid;
        }
    }
}

fn rand_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

impl Layout {
    /// normalizeLayout, for the widgets: anything unknown falls away.
    fn from_value(value: &Value) -> Layout {
        let raw = value.as_object().cloned().unwrap_or_default();
        let mut widgets: Vec<Placement> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut per_area: HashMap<String, usize> = HashMap::new();
        for item in raw.get("widgets").and_then(Value::as_array).into_iter().flatten() {
            if widgets.len() >= MAX_WIDGETS {
                break;
            }
            let id = item.get("id").and_then(Value::as_str).unwrap_or("");
            let area = item.get("area").and_then(Value::as_str).unwrap_or("");
            if !widget_id_ok(id) || !AREAS.contains(&area) {
                continue;
            }
            if *per_area.get(area).unwrap_or(&0) >= max_in_area(area) {
                continue;
            }
            let wanted = item.get("size").and_then(Value::as_str).filter(|s| SIZES.contains(s)).unwrap_or("medium");
            let Some(size) = fit_size(area, wanted, &all_sizes()) else { continue };
            let uid = item.get("uid").and_then(Value::as_str).filter(|u| !u.is_empty() && u.len() <= 16 && u.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) && !seen.contains(*u));
            let mut key = uid.map(str::to_string).unwrap_or_else(|| format!("w{}", widgets.len()));
            while seen.contains(&key) {
                key.push('x');
            }
            seen.insert(key.clone());
            *per_area.entry(area.to_string()).or_insert(0) += 1;
            widgets.push(Placement { uid: key, id: id.to_string(), area: area.to_string(), size });
        }
        Layout { raw, widgets }
    }

    fn to_value(&self) -> Value {
        let mut map = self.raw.clone();
        map.insert("widgets".into(), Value::Array(self.widgets.iter().map(|w| json!({ "uid": w.uid, "id": w.id, "area": w.area, "size": w.size })).collect()));
        for (key, default) in [("channels", json!("left")), ("members", json!("right")), ("callBar", json!("bottom")), ("toolbars", json!({})), ("hide", json!([]))] {
            map.entry(key).or_insert(default);
        }
        Value::Object(map)
    }

    /// isDefaultLayout.
    fn is_default(&self) -> bool {
        let text = |k: &str, d: &str| self.raw.get(k).and_then(Value::as_str).is_none_or(|v| v == d);
        self.widgets.is_empty()
            && text("channels", "left")
            && text("members", "right")
            && text("callBar", "bottom")
            && self.raw.get("toolbars").and_then(Value::as_object).is_none_or(|m| m.is_empty())
            && self.raw.get("hide").and_then(Value::as_array).is_none_or(|a| a.is_empty())
    }

    fn room_for(&self, area: &str, skipping: Option<&str>) -> bool {
        let list = self.widgets.iter().filter(|w| Some(w.uid.as_str()) != skipping);
        list.clone().filter(|w| w.area == area).count() < max_in_area(area) && list.count() < MAX_WIDGETS
    }

    /// placeWidget: a copy of a widget in an area, before another placement when given.
    fn place(&mut self, id: &str, area: &str, before: Option<&str>, offered: &[String]) {
        let Some(size) = fit_size(area, "medium", offered) else { return };
        if !self.room_for(area, None) {
            return;
        }
        let uid = fresh_uid(&self.widgets.iter().map(|w| w.uid.clone()).collect());
        let at = before.and_then(|b| self.widgets.iter().position(|w| w.uid == b)).unwrap_or(self.widgets.len());
        self.widgets.insert(at, Placement { uid, id: id.to_string(), area: area.to_string(), size });
    }

    /// moveWidget(): one placement to an area (before another), keeping its size where the area allows.
    fn move_to(&mut self, uid: &str, area: &str, before: Option<&str>, offered: &[String]) {
        let Some(at) = self.widgets.iter().position(|w| w.uid == uid) else { return };
        let mut widget = self.widgets[at].clone();
        let Some(size) = fit_size(area, &widget.size, offered) else { return };
        if !self.room_for(area, Some(uid)) {
            return;
        }
        self.widgets.remove(at);
        widget.area = area.to_string();
        widget.size = size;
        let to = before.and_then(|b| self.widgets.iter().position(|w| w.uid == b)).unwrap_or(self.widgets.len());
        self.widgets.insert(to, widget);
    }

    fn remove(&mut self, uid: &str) {
        self.widgets.retain(|w| w.uid != uid);
    }

    fn resize(&mut self, uid: &str, size: &str, offered: &[String]) {
        for w in self.widgets.iter_mut().filter(|w| w.uid == uid) {
            if let Some(next) = fit_size(&w.area, size, offered) {
                w.size = next;
            }
        }
    }
}

/// One bot widget (lib/bot-widgets.ts BotWidget).
#[derive(Clone)]
struct Bot {
    key: String,
    bot_id: String,
    bot_name: String,
    bot_avatar: String,
    server_id: String,
    name: String,
    channel_id: Option<String>,
    title: String,
    sizes: Vec<String>,
    web_url: Option<String>,
    content: String,
    embeds: Vec<Value>,
    components: Vec<Value>,
}

impl Bot {
    fn from_value(v: &Value) -> Option<Bot> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let sizes: Vec<String> = v.get("sizes").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).filter(|x| SIZES.contains(x)).map(str::to_string).collect()).unwrap_or_default();
        Some(Bot {
            key: v.get("key")?.as_str()?.to_string(),
            bot_id: s("botId"),
            bot_name: s("botName"),
            bot_avatar: s("botAvatar"),
            server_id: s("serverId"),
            name: s("name"),
            channel_id: v.get("channelId").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string),
            title: s("title"),
            sizes: if sizes.is_empty() { all_sizes() } else { sizes },
            web_url: v.get("webviewUrl").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string),
            content: s("content"),
            embeds: v.get("embeds").and_then(Value::as_array).cloned().unwrap_or_default(),
            components: v.get("components").and_then(Value::as_array).cloned().unwrap_or_default(),
        })
    }
}

/// How a built-in widget is switched on: the music bot, any bot with the room player, or D&D.
#[derive(Clone, Copy, PartialEq)]
enum Needs {
    Music,
    Player,
    Dnd,
}

/// BUILTIN_WIDGETS that this app draws: id, icon, title and description keys, and what it needs.
const BUILTIN: [(&str, &str, &str, &str, Needs); 22] = [
    ("music", "♫", "widget.music", "widget.music.desc", Needs::Player),
    ("music-controls", "⏯", "widget.musicControls", "widget.musicControls.desc", Needs::Player),
    ("music-queue", "📜", "widget.musicQueue", "widget.musicQueue.desc", Needs::Player),
    ("music-history", "🕘", "widget.musicHistory", "widget.musicHistory.desc", Needs::Player),
    ("music-cover", "💿", "widget.musicCover", "widget.musicCover.desc", Needs::Player),
    ("music-lyrics", "🎤", "widget.musicLyrics", "widget.musicLyrics.desc", Needs::Music),
    ("music-search", "🔎", "widget.musicSearch", "widget.musicSearch.desc", Needs::Music),
    ("music-playlists", "📂", "widget.musicPlaylists", "widget.musicPlaylists.desc", Needs::Music),
    ("music-rooms", "🔊", "widget.musicRooms", "widget.musicRooms.desc", Needs::Player),
    ("dnd-dice", "🎲", "widget.dndDice", "widget.dndDice.desc", Needs::Dnd),
    ("dnd-rolls", "📊", "widget.dndRolls", "widget.dndRolls.desc", Needs::Dnd),
    ("dnd-initiative", "⚔", "widget.dndInitiative", "widget.dndInitiative.desc", Needs::Dnd),
    ("dnd-party", "🛡", "widget.dndParty", "widget.dndParty.desc", Needs::Dnd),
    ("dnd-me", "🧙", "widget.dndMe", "widget.dndMe.desc", Needs::Dnd),
    ("dnd-slots", "✨", "widget.dndSlots", "widget.dndSlots.desc", Needs::Dnd),
    ("dnd-spell", "📖", "widget.dndSpell", "widget.dndSpell.desc", Needs::Dnd),
    ("dnd-monster", "🐉", "widget.dndMonster", "widget.dndMonster.desc", Needs::Dnd),
    ("dnd-item", "🗡", "widget.dndItem", "widget.dndItem.desc", Needs::Dnd),
    ("dnd-condition", "💫", "widget.dndCondition", "widget.dndCondition.desc", Needs::Dnd),
    ("dnd-feat", "🏅", "widget.dndFeat", "widget.dndFeat.desc", Needs::Dnd),
    ("dnd-class", "📜", "widget.dndClass", "widget.dndClass.desc", Needs::Dnd),
    ("dnd-stash", "🪙", "widget.dndStash", "widget.dndStash.desc", Needs::Dnd),
];

fn builtin(id: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str, Needs)> {
    BUILTIN.iter().find(|b| b.0 == id)
}

/// A placement's own little state: search results, the dice tray, a lookup's answer.
#[derive(Default)]
struct Local {
    results: Vec<Value>,
    added: Vec<String>,
    searching: bool,
    count: u32,
    mode: String,
    secret: bool,
    answer: Option<Value>,
    asked: String,
    error: Option<String>,
    looking: bool,
}

impl Widgets {
    fn local(&self, uid: &str) -> &Local {
        static NONE: std::sync::OnceLock<Local> = std::sync::OnceLock::new();
        self.locals.get(uid).unwrap_or_else(|| NONE.get_or_init(Local::default))
    }
    fn local_mut(&mut self, uid: &str) -> &mut Local {
        self.locals.entry(uid.to_string()).or_default()
    }
}

/// The part of the shell this file keeps: the placements, the bots' widgets and Customize's state.
#[derive(Default)]
pub(super) struct Widgets {
    layout: Layout,
    layout_loaded: bool,
    layout_loading: bool,
    by_server: HashMap<String, Vec<Bot>>,
    loading: HashSet<String>,
    customizing: bool,
    tab: CTab,
    armed: Option<String>,
    notes: HashMap<String, String>,
    busy: HashSet<String>,
    asking: HashSet<String>,
    select_open: Option<String>,
    queue: HashMap<String, Entity<TextInput>>,
    subs: Vec<Subscription>,
    save_gen: u64,
    ticking: bool,
    dev_done: bool,
    locals: HashMap<String, Local>,
    /// Saved lyrics by room: (the song's id, the answer).
    lyrics: HashMap<String, (String, Value)>,
    asking_lyrics: HashSet<String>,
    lists: HashMap<String, Vec<Value>>,
    asking_lists: HashSet<String>,
    table: dnd::Table,
    /// The dice seen since the app opened, newest first.
    rolls: Vec<Value>,
    stash: HashMap<String, Value>,
    asking_stash: HashSet<String>,
    dev_table: bool,
}

/// Customize's tabs.
#[derive(Clone, Copy, PartialEq, Default)]
enum CTab {
    #[default]
    Layout,
    Widgets,
    Buttons,
}

impl CTab {
    const ALL: [(CTab, &'static str); 3] = [(CTab::Layout, "layout"), (CTab::Widgets, "widgets"), (CTab::Buttons, "buttons")];
}

/// What the Customize palette lists.
struct Entry {
    id: String,
    title: String,
    description: String,
    icon: String,
    bot_name: Option<String>,
    sizes: Vec<String>,
}

fn clock(ms: f64) -> String {
    let seconds = (ms / 1000.).floor().max(0.) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// A rounded tile of an icon, or a picture (`.mw-art`).
fn lavender() -> Hsla {
    Theme::lavender().into()
}

fn mw_btn(id: impl Into<SharedString>, small: bool, main: bool, disabled: bool, content: AnyElement) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .flex_none()
        .min_w(px(if small { 24. } else { 28. }))
        .h(px(if small { 24. } else { 28. }))
        .px(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(if small || main { gpui::transparent_black() } else { Theme::line().into() })
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .line_height(px(13.))
        .text_color(if main { Theme::on_accent() } else { Theme::ink() })
        .when(main, |d| d.bg(lavender()))
        .when(disabled, |d| d.opacity(0.5))
        .when(!disabled, |d| d.cursor_pointer().hover(move |s| if main { s.opacity(0.92) } else { s.bg(mix(Theme::ink(), 0.08, gpui::transparent_black())) }))
        .child(content)
}

impl Shell {
    // ---- state ----------------------------------------------------------------------------

    pub(super) fn widgets_customizing(&self) -> bool {
        self.widgets.customizing
    }

    /// Opens Customize (Settings → Appearance → "Yerleşimi ve bileşenleri özelleştir…").
    pub(super) fn open_customize(&mut self, cx: &mut Context<Self>) {
        self.widgets.customizing = true;
        self.widgets.armed = None;
        cx.notify();
    }

    /// Esc: drops a picked-up widget, else closes the tray (CustomizeBar's key listener).
    pub(super) fn widgets_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.widgets.customizing {
            return false;
        }
        if self.widgets.armed.is_some() {
            self.widgets.armed = None;
        } else {
            self.widgets.customizing = false;
        }
        cx.notify();
        true
    }

    /// drop(): a dragged widget lands in an area (before another placement, or at the end).
    fn drop_widget(&mut self, area: &str, before: Option<&str>, d: &tabs::DragWidget, cx: &mut Context<Self>) {
        let placed: Vec<&Placement> = self.widgets.layout.widgets.iter().filter(|w| w.area == area).collect();
        let full = placed.len() >= max_in_area(area);
        let takes = fit_size(area, "medium", &d.offered).is_some() && (!full || d.uid.as_ref().is_some_and(|u| placed.iter().any(|w| &w.uid == u)));
        if !takes || (d.uid.is_some() && d.uid.as_deref() == before) {
            return;
        }
        let (area, before, d2) = (area.to_string(), before.map(str::to_string), d.clone());
        self.set_widget_layout(move |l| match &d2.uid {
            Some(uid) => l.move_to(uid, &area, before.as_deref(), &d2.offered),
            None => l.place(&d2.id, &area, before.as_deref(), &d2.offered),
        }, cx);
        self.widgets.armed = None;
    }

    /// Once a frame: loads the account's layout and the server's bot widgets when first needed, and
    /// redraws each second while a placed Music widget moves.
    pub(super) fn widgets_tick(&mut self, cx: &mut Context<Self>) {
        if !self.widgets.layout_loaded && !self.widgets.layout_loading {
            self.widgets.layout_loading = true;
            let client = self.client.clone();
            cx.spawn(async move |this, cx| {
                let reply = cx.background_executor().spawn(async move { client.get_value("/api/auth/session") }).await;
                this.update(cx, |this, cx| {
                    this.widgets.layout_loading = false;
                    if let Ok(reply) = reply {
                        this.widgets.layout = Layout::from_value(&reply["user"]["layout"]);
                        this.widgets.layout_loaded = true;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        if let Some(server) = self.server_id.clone().filter(|_| !self.home && self.widgets.layout_loaded) {
            self.load_server_widgets(&server, false, cx);
        }
        // HOFFLE_DEV_WIDGETS=customize[:<widget id>]: Customize open (with that widget picked up).
        if !self.widgets.dev_done && self.widgets.layout_loaded && self.server_id.is_some() {
            if let Ok(spec) = std::env::var("HOFFLE_DEV_WIDGETS") {
                self.widgets.dev_done = true;
                self.widgets.customizing = spec.starts_with("customize");
                let rest = spec.strip_prefix("customize").unwrap_or("");
                let (tab, id) = match rest.split_once(':') {
                    Some((tab, id)) => (tab, Some(id.to_string())),
                    None => (rest, None),
                };
                self.widgets.tab = match tab {
                    "@widgets" => CTab::Widgets,
                    "@buttons" => CTab::Buttons,
                    _ if id.is_some() => CTab::Widgets,
                    _ => CTab::Layout,
                };
                self.widgets.armed = id;
            }
        }
        // The text boxes some widgets have, one per placement.
        let wanted: Vec<(String, String)> = self
            .widgets
            .layout
            .widgets
            .iter()
            .filter_map(|w| {
                let hint = match w.id.as_str() {
                    "music" | "music-search" => t("widget.music.queueAdd"),
                    "dnd-dice" => "2d6+3".into(),
                    "dnd-spell" => "Fireball".into(),
                    "dnd-monster" => "Goblin".into(),
                    "dnd-item" => "Longsword".into(),
                    "dnd-condition" => "Grappled".into(),
                    "dnd-feat" => "Alert".into(),
                    "dnd-class" => "Paladin".into(),
                    _ => return None,
                };
                Some((w.uid.clone(), hint))
            })
            .collect();
        for (uid, hint) in wanted {
            if !self.widgets.queue.contains_key(&uid) {
                let input = cx.new(|cx| TextInput::new(hint, cx).look(Look { size: 12.5, line_height: 16., height: 16., color: Theme::ink().into(), placeholder: Theme::muted().into() }));
                let key = uid.clone();
                let sub = cx.subscribe(&input, move |this, _, event, cx| {
                    if let InputEvent::Submit = event {
                        this.widget_input_submit(&key, cx);
                    }
                });
                self.widgets.subs.push(sub);
                self.widgets.queue.insert(uid, input);
            }
        }
        self.music_widgets_fetch(cx);
        self.dnd_widgets_sync(cx);
        // One redraw a second while a placed music widget is playing (half a second for lyrics).
        let any_music = self.widgets.layout.widgets.iter().any(|w| (w.id == "music" && w.size != "small") || (w.id.starts_with("music-") && w.id != "music-search" && w.id != "music-playlists"));
        let live_lyrics = self.widgets.layout.widgets.iter().any(|w| w.id == "music-lyrics");
        let playing = self.widgets_music_room().is_some_and(|r| self.players.get(&r).is_some_and(|p| !p["track"].is_null() && !p["paused"].as_bool().unwrap_or(false)));
        if any_music && playing && !self.widgets.ticking {
            self.widgets.ticking = true;
            let every = if live_lyrics { 500 } else { 1000 };
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(every)).await;
                this.update(cx, |this, cx| {
                    this.widgets.ticking = false;
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn load_server_widgets(&mut self, server_id: &str, force: bool, cx: &mut Context<Self>) {
        if !force && (self.widgets.by_server.contains_key(server_id) || self.widgets.loading.contains(server_id)) {
            return;
        }
        self.widgets.loading.insert(server_id.to_string());
        let client = self.client.clone();
        let server = server_id.to_string();
        cx.spawn(async move |this, cx| {
            let path = format!("/api/widgets?serverId={server}");
            let reply = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
            this.update(cx, |this, cx| {
                this.widgets.loading.remove(&server);
                if let Ok(reply) = reply {
                    let list = reply["widgets"].as_array().map(|a| a.iter().filter_map(Bot::from_value).collect()).unwrap_or_default();
                    this.widgets.by_server.insert(server, list);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The hub's `bot-widget` (receiveBotWidget): a bot changed or removed one of its widgets.
    pub(super) fn on_bot_widget(&mut self, value: &Value, cx: &mut Context<Self>) {
        let Some(server) = value["serverId"].as_str() else { return };
        // Not loaded yet: the first load fetches the current set anyway.
        let Some(list) = self.widgets.by_server.get_mut(server) else { return };
        let same_scope = |a: &Option<String>, b: &Value| b.as_str() == Some("*") || a.as_deref() == b.as_str().filter(|s| !s.is_empty());
        if let Some(incoming) = value.get("widget").and_then(Bot::from_value) {
            let scope = incoming.channel_id.clone();
            list.retain(|w| !(w.key == incoming.key && w.channel_id == scope));
            list.insert(0, incoming);
        } else if let Some(removed) = value.get("removed") {
            let key = removed["key"].as_str().unwrap_or_default().to_string();
            list.retain(|w| !(w.key == key && same_scope(&w.channel_id, &removed["channelId"])));
        }
        cx.notify();
    }

    /// setLayout: shown now, saved to the account a moment later (dragging makes several changes).
    fn set_widget_layout(&mut self, change: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        change(&mut self.widgets.layout);
        self.widgets.layout = Layout::from_value(&self.widgets.layout.to_value());
        self.widgets.save_gen += 1;
        let gen_ = self.widgets.save_gen;
        let body = json!({ "layout": self.widgets.layout.to_value() });
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(600)).await;
            let current = this.update(cx, |this, _| this.widgets.save_gen == gen_).unwrap_or(false);
            if current {
                cx.background_executor().spawn(async move { client.settings_post("/api/settings/layout", body) }).await.ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn widget_note(&mut self, uid: &str, text: String, cx: &mut Context<Self>) {
        self.widgets.notes.insert(uid.to_string(), text.clone());
        let uid = uid.to_string();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(4)).await;
            this.update(cx, |this, cx| {
                if this.widgets.notes.get(&uid) == Some(&text) {
                    this.widgets.notes.remove(&uid);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The bot widget to show: the room you are in, else the channel you have open, else server-wide.
    fn pick_widget(&self, key: &str) -> Option<&Bot> {
        let list = self.widgets.by_server.get(self.server_id.as_ref()?)?;
        let rooms = [self.call.as_ref().map(|c| c.channel_id.clone()), self.channel_id.clone()];
        for room in rooms.iter().flatten() {
            if let Some(found) = list.iter().find(|w| w.key == key && w.channel_id.as_deref() == Some(room.as_str())) {
                return Some(found);
            }
        }
        list.iter().find(|w| w.key == key && w.channel_id.is_none())
    }

    /// useWidgetCatalog: the widgets placeable in this server.
    fn widget_catalog(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = BUILTIN
            .iter()
            .filter(|b| self.builtin_available(b.4))
            .map(|b| Entry {
                id: b.0.into(),
                title: t(b.2),
                description: t(b.3),
                icon: b.1.into(),
                bot_name: match b.4 {
                    Needs::Music => Some("Music + Watch".into()),
                    Needs::Dnd => Some("D&D Bot".into()),
                    Needs::Player => None,
                },
                sizes: all_sizes(),
            })
            .collect();
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut distinct: Vec<&Bot> = Vec::new();
        for w in self.server_id.as_ref().and_then(|s| self.widgets.by_server.get(s)).into_iter().flatten() {
            match seen.get(&w.key) {
                None => {
                    seen.insert(w.key.clone(), distinct.len());
                    distinct.push(w);
                }
                Some(&at) if distinct[at].channel_id.is_some() && w.channel_id.is_none() => distinct[at] = w,
                _ => {}
            }
        }
        for w in distinct {
            let embed = w.embeds.first().and_then(|e| e["description"].as_str()).unwrap_or("");
            let description = if embed.is_empty() { &w.content } else { embed };
            entries.push(Entry {
                id: w.key.clone(),
                title: w.title.clone(),
                description: description.lines().next().unwrap_or("").chars().take(80).collect(),
                icon: w.bot_avatar.clone(),
                bot_name: Some(w.bot_name.clone()),
                sizes: w.sizes.clone(),
            });
        }
        entries
    }

    /// widgetAvailable(): a built-in widget works where its bot is (D&D needs a server).
    fn builtin_available(&self, needs: Needs) -> bool {
        let music = self.server().is_none_or(|s| s.music_bot != Some(false));
        match needs {
            Needs::Music | Needs::Player => music,
            Needs::Dnd => !self.home && self.server_id.is_some(),
        }
    }

    fn offered_sizes(&self, id: &str) -> Vec<String> {
        if builtin(id).is_some() {
            return all_sizes();
        }
        self.server_id.as_ref().and_then(|s| self.widgets.by_server.get(s)).and_then(|l| l.iter().find(|w| w.key == id)).map(|w| w.sizes.clone()).unwrap_or_else(all_sizes)
    }

    // ---- actions ----------------------------------------------------------------------------

    /// BotWidget.press: a button or select reaches the bot as an ordinary component interaction.
    fn widget_press(&mut self, uid: String, bot: Bot, custom_id: String, component_type: i64, values: Option<Vec<String>>, cx: &mut Context<Self>) {
        if !self.widgets.busy.insert(uid.clone()) {
            return;
        }
        let mut body = json!({
            "serverId": bot.server_id, "botId": bot.bot_id, "name": bot.name, "channelId": bot.channel_id,
            "contextChannelId": self.channel_id, "customId": custom_id, "componentType": component_type,
        });
        if let Some(values) = values {
            body["values"] = json!(values);
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/widgets/press", body) }).await;
            this.update(cx, |this, cx| {
                this.widgets.busy.remove(&uid);
                let (ok, reason) = match &reply {
                    Ok(v) => (v["ok"].as_bool().unwrap_or(false), v["reason"].as_str().map(str::to_string)),
                    Err(_) => (false, Some("failed".into())),
                };
                if !ok {
                    let text = if reason.as_deref() == Some("offline") { t("widget.offline") } else { t("widget.failed") };
                    this.widget_note(&uid, text, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The room the Music widgets show: yours, or else one playing in this server.
    fn widgets_music_room(&self) -> Option<String> {
        if let Some(call) = self.call.as_ref() {
            return Some(call.channel_id.clone());
        }
        self.server()?.channels.iter().find(|c| c.kind == "voice" && self.players.get(&c.id).is_some_and(|p| !p["track"].is_null())).map(|c| c.id.clone())
    }

    /// run(): a music command in your room, the way the slash commands do (the DJ booth gets it too).
    fn widget_music_run(&mut self, uid: String, command: String, cx: &mut Context<Self>) {
        let Some(room) = self.call.as_ref().map(|c| c.channel_id.clone()) else { return };
        if !self.widgets.busy.insert(uid.clone()) {
            return;
        }
        let client = self.client.clone();
        let is_play = command.starts_with("/play");
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.music_command(&command, &room, None, true) }).await;
            this.update(cx, |this, cx| {
                this.widgets.busy.remove(&uid);
                match reply {
                    Ok(v) => {
                        if is_play && let Some(text) = v["text"].as_str().filter(|t| !t.is_empty()) {
                            this.widget_note(&uid, text.to_string(), cx);
                        }
                    }
                    Err(e) => {
                        let text = e.to_string();
                        this.widget_note(&uid, if text.is_empty() { t("widget.failed") } else { text }, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Enter in a placement's text box.
    fn widget_input_submit(&mut self, uid: &str, cx: &mut Context<Self>) {
        let id = self.widgets.layout.widgets.iter().find(|w| w.uid == uid).map(|w| w.id.clone()).unwrap_or_default();
        match id.as_str() {
            "music" => self.widget_queue_submit(uid, cx),
            "music-search" => self.widget_search_submit(uid, cx),
            "dnd-dice" => self.dice_custom_submit(uid, cx),
            other => {
                if let Some(kind) = other.strip_prefix("dnd-") {
                    self.lookup_submit(uid, kind.to_string(), cx);
                }
            }
        }
    }

    fn widget_queue_submit(&mut self, uid: &str, cx: &mut Context<Self>) {
        let Some(input) = self.widgets.queue.get(uid).cloned() else { return };
        let text = input.read(cx).text().trim().to_string();
        if text.is_empty() {
            return;
        }
        input.update(cx, |i, cx| i.set_text("", cx));
        self.widgets.asking.remove(uid);
        let playing = self.widgets_music_room().is_some_and(|r| self.players.get(&r).is_some_and(|p| !p["track"].is_null()));
        self.widget_music_run(uid.to_string(), format!("{} {text}", if playing { "/playnext" } else { "/play" }), cx);
    }

    /// The Music + Watch dashboard (openDashboard); opened in the browser here.
    fn widget_music_dashboard(&mut self, uid: String, cx: &mut Context<Self>) {
        let rooms: Vec<String> = self.server().map(|s| s.channels.iter().filter(|c| c.kind == "voice").map(|c| c.id.clone()).collect()).unwrap_or_default();
        let Some(target) = self.widgets_music_room().or_else(|| rooms.first().cloned()) else { return };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.musicwatch_link(&target, "") }).await;
            this.update(cx, |this, cx| match reply {
                Ok(v) => {
                    if let Some(url) = v["url"].as_str() {
                        cx.open_url(url);
                    }
                }
                Err(e) => this.widget_note(&uid, e.to_string(), cx),
            })
            .ok();
        })
        .detach();
    }

    // ---- drawing ----------------------------------------------------------------------------

    /// `<WidgetArea area=…/>`: the widgets placed in one area; nothing at all when there are none
    /// (so the default layout is untouched), a labelled drop zone while customizing.
    pub(super) fn render_widget_area(&self, area: &str, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let w = &self.widgets;
        let customizing = w.customizing;
        let placed: Vec<&Placement> = w.layout.widgets.iter().filter(|p| p.area == area).collect();
        if !customizing && placed.is_empty() {
            return None;
        }
        let full = placed.len() >= max_in_area(area);
        let armed_sizes = w.armed.as_ref().map(|id| self.offered_sizes(id));
        let can_take = armed_sizes.as_ref().is_some_and(|s| fit_size(area, "medium", s).is_some() && !full);
        let row = area == "header";

        let mut bodies: Vec<AnyElement> = Vec::new();
        for p in &placed {
            if let Some(el) = self.render_placement(p, area, window, cx) {
                bodies.push(el);
            }
        }

        let (pad_t, pad_b, pad_x) = match area {
            "sidebar-bottom" => (0., 8., 8.),
            "members-top" => (0., 12., 0.),
            "header" => (0., 0., 0.),
            "call" => (0., 8., 12.),
            _ => (8., 0., 8.),
        };
        let base = div().flex().flex_none().min_w_0().gap(px(if row { 6. } else { 8. })).pt(px(pad_t)).pb(px(pad_b)).px(px(pad_x));
        let base = if row { base.flex_row().items_center() } else { base.flex_col() };
        let base = if area == "call" { base.flex_row().flex_wrap().justify_center().items_center().w_full() } else { base };

        if !customizing {
            let base = if area.starts_with("sidebar-") { base.flex_none().max_h(px(300.)).overflow_hidden() } else { base };
            return Some(base.children(bodies).into_any_element());
        }

        // A labelled drop zone (.widget-zone).
        let strip = false;
        let label = if strip { t(&format!("area.{area}.strip")) } else { t(&format!("area.{area}")) };
        let area_name = area.to_string();
        let lav = lavender();
        let armed_on = w.armed.is_some();
        let (border, bg) = if armed_on && can_take { (lav, mix(lav, 0.16, gpui::transparent_black())) } else { (mix(lav, 0.55, gpui::transparent_black()), mix(lav, 0.06, gpui::transparent_black())) };
        let zone = div()
            .id(SharedString::from(format!("widget-zone-{area}")))
            .relative()
            .flex_none()
            .flex()
            .min_w_0()
            .gap(px(if row { 6. } else { 8. }))
            .min_h(px(if row { 34. } else { 46. }))
            .when(!row, |d| d.m(px(6.)).pt(px(22.)).pb(px(6.)).px(px(6.)).flex_col())
            .when(row, |d| d.flex_row().items_center().py(px(3.)).px(px(6.)).min_w(px(140.)))
            .border(px(1.5))
            .border_dashed()
            .border_color(border)
            .rounded(px(12.))
            .bg(bg)
            .when(armed_on && !can_take, |d| d.opacity(0.45))
            .when(armed_on && can_take, |d| d.cursor_pointer())
            .drag_over::<tabs::DragWidget>(move |s, _, _, _| s.border_color(lav).bg(mix(lav, 0.16, gpui::transparent_black())))
            .on_drop(cx.listener({
                let area = area.to_string();
                move |this, d: &tabs::DragWidget, _, cx| this.drop_widget(&area, None, d, cx)
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(id) = this.widgets.armed.clone() else { return };
                let offered = this.offered_sizes(&id);
                if fit_size(&area_name, "medium", &offered).is_none() || !this.widgets.layout.room_for(&area_name, None) {
                    return;
                }
                this.set_widget_layout(|l| l.place(&id, &area_name, None, &offered), cx);
                this.widgets.armed = None;
            }))
            .child(
                div()
                    .when(!row, |d| d.absolute().top(px(4.)).left(px(10.)))
                    .flex_none()
                    .text_size(px(10.))
                    .line_height(px(13.))
                    .font_weight(FontWeight(750.))
                    .text_color(lav)
                    .child(label.upper())
                    .when(full, |d| d.child(div().italic().child(format!(" · {}", t("customize.full"))))),
            )
            .children(bodies);
        Some(zone.into_any_element())
    }

    /// One placement: its body in a `.widget` box, wrapped in the edit bar while customizing.
    fn render_placement(&self, p: &Placement, area: &str, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let customizing = self.widgets.customizing;
        let live = !customizing;
        let mut name = p.id.clone();
        let body: Option<AnyElement> = if let Some(b) = builtin(&p.id) {
            name = t(b.2);
            if self.builtin_available(b.4) {
                Some(match p.id.as_str() {
                    "music" => self.render_music_widget(p, area, live, window, cx),
                    "music-controls" => self.render_wmusic_controls(p, live, cx),
                    "music-queue" => self.render_wmusic_queue(p, live, cx),
                    "music-history" => self.render_wmusic_history(p, live, cx),
                    "music-cover" => self.render_wmusic_cover(p, area, live, cx),
                    "music-lyrics" => self.render_wmusic_lyrics(p, live, cx),
                    "music-search" => self.render_wmusic_search(p, live, cx),
                    "music-playlists" => self.render_wmusic_playlists(p, live, cx),
                    "music-rooms" => self.render_wmusic_rooms(p, live, cx),
                    other => match self.render_dnd_widget(other, p, live, cx) {
                        Some(el) => el,
                        None => return None,
                    },
                })
            } else if customizing {
                Some(self.widget_missing(&name))
            } else {
                None
            }
        } else if let Some(bot) = self.pick_widget(&p.id) {
            name = bot.title.clone();
            Some(self.render_bot_widget(p, bot, live, window, cx))
        } else if customizing {
            name = p.id.split(':').nth(2).unwrap_or(&p.id).to_string();
            Some(self.widget_missing(&name))
        } else {
            None
        };
        let body = body?;
        let small = p.size == "small";
        let in_header = area == "header";
        let frame = div()
            .flex_none()
            .min_w_0()
            .border_1()
            .border_color(Theme::line())
            .rounded(px(if small { 10. } else { 12. }))
            .bg(Theme::card())
            .text_color(Theme::ink())
            .overflow_hidden()
            .when(in_header, |d| d.max_w(px(300.)))
            .when(area == "call" && p.size == "large", |d| d.flex_1().max_w(px(880.)).min_w(px(560.)));
        if !customizing {
            return Some(frame.child(body).into_any_element());
        }

        // Edit bar: grip, name, the sizes the area and the widget share, remove.
        let offered = self.offered_sizes(&p.id);
        let sizes: Vec<&str> = area_sizes(area).iter().copied().filter(|s| offered.iter().any(|o| o == s)).collect();
        let lav = lavender();
        let uid = p.uid.clone();
        let mut bar = div()
            .flex()
            .items_center()
            .gap(px(3.))
            .pl(px(6.))
            .pr(px(4.))
            .py(px(3.))
            .text_size(px(11.))
            .bg(mix(lav, 0.14, Theme::panel()))
            .when(!in_header, |d| d.border_b_1().border_color(Theme::line()))
            .child(ui::icon("grip-vertical", 13., Theme::muted()));
        if !in_header {
            bar = bar.child(div().flex_1().min_w_0().truncate().font_weight(FontWeight(650.)).child(name.clone()));
            if sizes.len() > 1 {
                for size in &sizes {
                    let active = p.size == *size;
                    let (uid, size_s, offered) = (uid.clone(), size.to_string(), offered.clone());
                    bar = bar.child(
                        div()
                            .id(SharedString::from(format!("wsize-{uid}-{size}")))
                            .min_w(px(20.))
                            .h(px(20.))
                            .px(px(4.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(if active { gpui::transparent_black() } else { Theme::line().into() })
                            .bg(if active { lav } else { Theme::panel().into() })
                            .text_color(if active { Theme::on_accent() } else { Theme::ink() })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .tooltip(ui::tooltip(tv("customize.sizeLabel", &[("size", &t(&format!("customize.size.{size}")))])))
                            .child(t(&format!("customize.size.{size}")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let (u, s, o) = (uid.clone(), size_s.clone(), offered.clone());
                                this.set_widget_layout(move |l| l.resize(&u, &s, &o), cx);
                            })),
                    );
                }
            }
        } else {
            bar = bar.flex_none();
        }
        let remove_uid = uid.clone();
        let remove_label = tv("customize.remove", &[("name", &name)]);
        bar = bar.child(
            div()
                .id(SharedString::from(format!("wremove-{uid}")))
                .min_w(px(20.))
                .h(px(20.))
                .px(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(Theme::line())
                .bg(Theme::panel())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0xdc2626)).border_color(gpui::transparent_black()))
                .tooltip(ui::tooltip(remove_label))
                .child(ui::icon("x", 13., Theme::ink()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let u = remove_uid.clone();
                    this.set_widget_layout(move |l| l.remove(&u), cx);
                })),
        );
        let editing = if in_header { frame.flex().items_center().child(div().flex_1().min_w_0().child(body)).child(bar) } else { frame.child(bar).child(body) };
        let drag = tabs::DragWidget { id: p.id.clone(), uid: Some(p.uid.clone()), offered: self.offered_sizes(&p.id), title: name.clone() };
        let (area_s, before) = (area.to_string(), p.uid.clone());
        Some(
            editing
                .id(SharedString::from(format!("wedit-{}", p.uid)))
                .on_drag(drag, |d, _, _, cx| cx.new(|_| tabs::Ghost(d.title.clone())))
                .on_drop(cx.listener(move |this, d: &tabs::DragWidget, _, cx| this.drop_widget(&area_s, Some(&before), d, cx)))
                .into_any_element(),
        )
    }

    fn widget_missing(&self, name: &str) -> AnyElement {
        div().p(px(10.)).text_size(px(11.5)).text_color(Theme::muted()).child(tv("widget.notHere", &[("name", name)])).into_any_element()
    }

    /// `.mw-art`: a picture or an icon tile.
    fn mw_art(&self, image: Option<&str>, glyph: AnyElement, size: f32, radius: f32) -> AnyElement {
        let tile = div().flex_none().size(px(size)).rounded(px(radius)).overflow_hidden().bg(Theme::chat_bg());
        match image {
            Some(src) => tile.child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().rounded(px(radius)).object_fit(gpui::ObjectFit::Cover)).into_any_element(),
            None => tile.flex().items_center().justify_center().text_size(px(15.)).text_color(lavender()).child(glyph).into_any_element(),
        }
    }

    // ---- the Music widget -------------------------------------------------------------------

    fn render_music_widget(&self, p: &Placement, area: &str, live: bool, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let uid = p.uid.clone();
        let size = p.size.as_str();
        let small = size == "small";
        let room = self.call.as_ref().map(|c| c.channel_id.clone());
        let voice_rooms: Vec<(String, String)> = self.server().map(|s| s.channels.iter().filter(|c| c.kind == "voice").map(|c| (c.id.clone(), c.name.clone())).collect()).unwrap_or_default();
        let elsewhere = if room.is_some() { None } else { voice_rooms.iter().find(|(id, _)| self.players.get(id).is_some_and(|p| !p["track"].is_null())).cloned() };
        let shown = room.clone().or_else(|| elsewhere.as_ref().map(|e| e.0.clone()));
        let state = shown.as_ref().and_then(|r| self.players.get(r));
        let track = state.and_then(|s| s.get("track")).filter(|t| !t.is_null());
        let paused = state.and_then(|s| s["paused"].as_bool()).unwrap_or(false);
        let playing = track.is_some() && !paused;
        let text = |k: &str| track.and_then(|t| t[k].as_str()).unwrap_or("").to_string();
        let (title, artist) = (text("title"), text("artist"));
        let thumb = track.and_then(|t| t["thumbnail"].as_str()).filter(|s| !s.is_empty()).map(str::to_string);
        let duration = track.and_then(|t| t["duration"].as_f64()).filter(|d| *d > 0.).map(|d| d * 1000.).unwrap_or(0.);
        let position = if track.is_none() {
            0.
        } else {
            let at = state.and_then(|s| s["positionMs"].as_f64()).unwrap_or(0.);
            let updated = state.and_then(|s| s["updatedAt"].as_f64()).unwrap_or(0.);
            let raw = if paused { at } else { at + (self.hub_now() - updated).max(0.) };
            if duration > 0. { raw.min(duration) } else { raw }
        };
        let progress = if duration > 0. { (position / duration * 100.).min(100.) } else { 0. };
        let busy = self.widgets.busy.contains(&uid);
        let note = self.widgets.notes.get(&uid).cloned();
        let asking = self.widgets.asking.contains(&uid);
        let input = self.widgets.queue.get(&uid).cloned();
        let has_track = track.is_some();
        let q_label = t(if has_track { "widget.music.queueNext" } else { "widget.music.queueAdd" });
        let subtitle = if has_track {
            match &elsewhere {
                Some((_, name)) => tv("widget.music.playingIn", &[("room", name)]),
                None => artist.clone(),
            }
        } else if room.is_some() {
            t("widget.music.idle")
        } else {
            t("widget.music.joinFirst")
        };
        let icon_px = if small { 13. } else { 18. };
        let art = self.mw_art(thumb.as_deref(), ui::icon("music-2", icon_px, lavender()).into_any_element(), if small { 26. } else if area == "call" { 38. } else { 44. }, if small { 6. } else { 8. });

        // Play/pause and skip (only in your own room, with a song).
        let controls = (room.is_some() && has_track).then(|| {
            let (a, b) = (uid.clone(), uid.clone());
            let label = t(if playing { "widget.music.pause" } else { "widget.music.play" });
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    mw_btn(format!("wm-play-{uid}"), small, true, busy, ui::icon(if playing { "pause" } else { "play" }, 14., Theme::on_accent()).into_any_element())
                        .tooltip(ui::tooltip(label))
                        .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.widget_music_run(a.clone(), (if playing { "/pause" } else { "/resume" }).into(), cx)))),
                )
                .child(
                    mw_btn(format!("wm-skip-{uid}"), small, false, busy, ui::icon("skip-forward", 14., Theme::ink()).into_any_element())
                        .tooltip(ui::tooltip(t("widget.music.skip")))
                        .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.widget_music_run(b.clone(), "/skip".into(), cx)))),
                )
        });
        let join = elsewhere.clone().map(|(id, _)| {
            div()
                .id(SharedString::from(format!("wm-join-{uid}")))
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
        });
        let queue_box = (room.is_some()).then(|| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .h(px(if small { 26. } else { 32. }))
                .rounded(px(8.))
                .border_1()
                .border_color(Theme::line())
                .bg(Theme::chat_bg())
                .text_color(Theme::muted())
                .child(ui::icon("plus", 13., Theme::muted()))
                .children(input.clone().map(|i| div().flex_1().min_w_0().child(i)))
        });
        let player_btn = (!voice_rooms.is_empty()).then(|| {
            let target = shown.clone();
            mw_btn(format!("wm-full-{uid}"), small, false, false, ui::icon("maximize-2", 14., Theme::ink()).into_any_element())
                .tooltip(ui::tooltip("Full-screen player"))
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.open_music_player(target.clone(), cx))))
        });
        let web_label = tv("widget.openWebTitle", &[("name", "Music + Watch")]);
        let web_btn = (!voice_rooms.is_empty()).then(|| {
            let u = uid.clone();
            mw_btn(format!("wm-web-{uid}"), small, false, false, ui::icon("globe", 14., Theme::ink()).into_any_element())
                .tooltip(ui::tooltip(web_label))
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.widget_music_dashboard(u.clone(), cx))))
        });
        let bar = |with_times: bool| {
            let track_bg = mix(Theme::ink(), 0.12, gpui::transparent_black());
            div()
                .relative()
                .flex_none()
                .h(px(4.))
                .rounded_full()
                .bg(track_bg)
                .mb(px(if with_times { 14. } else { 0. }))
                .child(div().absolute().top_0().left_0().bottom_0().w(gpui::relative((progress / 100.) as f32)).rounded_full().bg(lavender()))
                .when(with_times, |d| {
                    d.child(div().absolute().top(px(7.)).left_0().text_size(px(10.5)).line_height(px(13.)).text_color(Theme::muted()).child(clock(position)))
                        .child(div().absolute().top(px(7.)).right_0().text_size(px(10.5)).line_height(px(13.)).text_color(Theme::muted()).child(clock(duration)))
                })
        };

        let heading = |strong_px: f32| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().text_size(px(strong_px)).font_weight(FontWeight(650.)).child(if title.is_empty() { t("widget.music") } else { title.clone() }))
        };

        if small {
            return div()
                .relative()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(6.))
                .py(px(5.))
                .text_size(px(13.))
                .child(art)
                .child(if asking {
                    queue_box.map(|q| q.into_any_element()).unwrap_or_else(|| div().into_any_element())
                } else {
                    heading(12.5)
                        .when(!has_track, |d| d.child(div().truncate().text_size(px(11.5)).text_color(Theme::muted()).child(subtitle.clone())))
                        .into_any_element()
                })
                .children(controls)
                .when(room.is_some() && !asking, |d| {
                    let u = uid.clone();
                    d.child(
                        mw_btn(format!("wm-add-{uid}"), true, false, false, ui::icon("plus", 14., Theme::ink()).into_any_element())
                            .tooltip(ui::tooltip(q_label.clone()))
                            .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| {
                                this.widgets.asking.insert(u.clone());
                                cx.notify();
                            }))),
                    )
                })
                .children(join)
                .when(has_track && duration > 0., |d| d.child(div().absolute().left(px(6.)).right(px(6.)).bottom(px(0.)).child(bar(false).h(px(2.)))))
                .into_any_element();
        }

        if area == "call" {
            return div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(8.))
                .text_size(px(13.))
                .child(art)
                .child(div().flex_none().w(px(200.)).flex().flex_col().child(div().truncate().font_weight(FontWeight(650.)).child(if title.is_empty() { t("widget.music") } else { title.clone() })).child(div().truncate().text_size(px(11.5)).text_color(Theme::muted()).child(subtitle.clone())))
                .when(has_track && duration > 0., |d| d.child(div().flex_1().min_w(px(120.)).child(bar(true))))
                .children(controls)
                .children(join)
                .children(queue_box.map(|q| q.w(px(220.))))
                .children(player_btn)
                .children(web_btn)
                .children(note.map(|n| div().flex_none().w(px(200.)).truncate().text_size(px(11.5)).text_color(Theme::muted()).child(n)))
                .into_any_element();
        }

        let up_next: Vec<Value> = state.and_then(|s| s["queue"].as_array().cloned()).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(10.))
            .text_size(px(13.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .child(art)
                    .child(heading(13.).child(div().truncate().text_size(px(11.5)).text_color(Theme::muted()).child(subtitle.clone()))),
            )
            .when(has_track && duration > 0., |d| d.child(bar(true)))
            .child(div().flex().items_center().gap(px(6.)).children(controls).children(join).child(div().flex_1()).children(player_btn).children(web_btn))
            .children(queue_box.map(|q| q.flex_none().w_full()))
            .children(note.map(|n| div().text_size(px(11.5)).text_color(Theme::muted()).child(n)))
            .when(size == "large" && !up_next.is_empty(), |d| {
                d.child(
                    div()
                        .border_t_1()
                        .border_color(Theme::line())
                        .pt(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(Theme::muted()).child(t("widget.music.upNext").upper()))
                        .children(up_next.iter().take(4).map(|item| {
                            div()
                                .flex()
                                .gap(px(6.))
                                .min_w_0()
                                .text_size(px(12.))
                                .child(div().truncate().child(item["title"].as_str().unwrap_or("").to_string()))
                                .child(div().min_w_0().truncate().text_color(Theme::muted()).child(item["artist"].as_str().unwrap_or("").to_string()))
                        }))
                        .when(up_next.len() > 4, |d| d.child(div().text_size(px(11.)).text_color(Theme::muted()).child(tv("widget.music.more", &[("count", &(up_next.len() - 4).to_string())])))),
                )
            })
            .into_any_element()
    }

    // ---- a bot's widget ---------------------------------------------------------------------

    /// BotWidget: small is one line (thumbnail, title, the first row's buttons); medium and large
    /// render the embed and components the way a bot message does.
    fn render_bot_widget(&self, p: &Placement, bot: &Bot, live: bool, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let uid = p.uid.clone();
        let size = p.size.as_str();
        let note = self.widgets.notes.get(&uid).cloned();
        let busy = self.widgets.busy.contains(&uid);
        let rows: Vec<&Value> = bot.components.iter().collect();
        let web_label = tv("widget.openWebTitle", &[("name", &bot.title)]);
        let web = bot.web_url.clone().map(|url| {
            mw_btn(format!("bw-web-{uid}"), size == "small", false, false, ui::icon("globe", 14., Theme::ink()).into_any_element())
                .tooltip(ui::tooltip(web_label.clone()))
                .when(live, |d| d.on_click(move |_, _, cx| cx.open_url(&url)))
        });
        let embeds: Vec<&Value> = bot.embeds.iter().take(if size == "large" { 2 } else { 1 }).collect();

        if size == "small" {
            let embed = embeds.first();
            let thumb = embed.and_then(|e| e["thumbnail"]["url"].as_str().or_else(|| e["author"]["icon_url"].as_str())).filter(|u| u.starts_with("http") || u.starts_with('/')).map(str::to_string);
            let line = embed
                .and_then(|e| e["title"].as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| bot.content.lines().next().filter(|s| !s.is_empty()).map(str::to_string))
                .unwrap_or_else(|| bot.title.clone());
            let buttons: Vec<&Value> = rows.first().and_then(|r| r["components"].as_array()).map(|a| a.iter().filter(|c| c["type"].as_i64() == Some(BUTTON)).take(4).collect()).unwrap_or_default();
            let mut controls = div().flex_none().flex().items_center().gap(px(4.));
            for (i, b) in buttons.iter().enumerate() {
                let emoji = b["emoji"]["name"].as_str().filter(|s| !s.is_empty());
                let label = b["label"].as_str().unwrap_or("");
                let shown = if b["style"].as_i64() == Some(LINK_STYLE) && b["url"].is_string() {
                    emoji.map(str::to_string).or_else(|| (!label.is_empty()).then(|| label.to_string())).unwrap_or_else(|| "•".into())
                } else {
                    emoji.map(str::to_string).unwrap_or_else(|| if label.is_empty() { "•".into() } else { label.chars().take(3).collect() })
                };
                let title = if label.is_empty() { emoji.unwrap_or("").to_string() } else { label.to_string() };
                if b["style"].as_i64() == Some(LINK_STYLE) && let Some(url) = b["url"].as_str().map(str::to_string) {
                    controls = controls.child(
                        mw_btn(format!("bw-btn-{uid}-{i}"), true, false, false, div().child(shown).into_any_element())
                            .tooltip(ui::tooltip(title))
                            .when(live, |d| d.on_click(move |_, _, cx| cx.open_url(&url))),
                    );
                    continue;
                }
                let id = b["custom_id"].as_str().unwrap_or("").to_string();
                let disabled = b["disabled"].as_bool().unwrap_or(false) || id.is_empty() || busy;
                let (u, bt) = (uid.clone(), bot.clone());
                controls = controls.child(
                    mw_btn(format!("bw-btn-{uid}-{i}"), true, b["style"].as_i64() == Some(1), disabled, div().child(shown).into_any_element())
                        .tooltip(ui::tooltip(title))
                        .when(live && !disabled, |d| d.on_click(cx.listener(move |this, _, _, cx| this.widget_press(u.clone(), bt.clone(), id.clone(), BUTTON, None, cx)))),
                );
            }
            let art = self.mw_art(thumb.as_deref(), div().child(bot.bot_avatar.clone()).into_any_element(), 26., 6.);
            return div()
                .relative()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(6.))
                .py(px(5.))
                .text_size(px(13.))
                .child(art)
                .child(div().flex_1().min_w_0().truncate().text_size(px(12.5)).font_weight(FontWeight(650.)).child(line))
                .child(controls)
                .children(web)
                .children(note.map(|n| div().absolute().right(px(4.)).bottom(px(-2.)).text_size(px(10.5)).text_color(Theme::muted()).child(n)))
                .into_any_element();
        }

        // Medium is the headline: no fields, picture or footer, one row of buttons.
        let medium = size == "medium";
        let head = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(div().flex_none().text_size(px(14.)).child(bot.bot_avatar.clone()))
            .child(div().min_w_0().truncate().text_size(px(12.5)).font_weight(FontWeight::BOLD).child(bot.title.clone()))
            .child(div().flex_none().text_size(px(11.)).text_color(Theme::muted()).child(bot.bot_name.clone()))
            .child(div().flex_1())
            .children(web);
        let mut col = div().flex().flex_col().gap(px(8.)).p(px(10.)).text_size(px(13.)).child(head);
        if !bot.content.is_empty() {
            col = col.child(div().text_size(px(12.5)).child(bot.content.clone()));
        }
        let mut stack = div().flex().flex_col().gap(px(8.));
        for (i, e) in embeds.iter().enumerate() {
            stack = stack.child(self.render_embed(&uid, i, e, medium, cx));
        }
        let shown_rows: Vec<&Value> = rows.iter().copied().take(if medium { 1 } else { 5 }).collect();
        for (ri, row) in shown_rows.iter().enumerate() {
            let mut line = div().flex().flex_wrap().gap(px(6.));
            for (ci, c) in row["components"].as_array().into_iter().flatten().take(5).enumerate() {
                if let Some(el) = self.render_component(&uid, bot, ri * 10 + ci, c, live, cx) {
                    line = line.child(el);
                }
            }
            stack = stack.child(line);
        }
        col = col.child(stack);
        // An open select's choices.
        col.children(note.map(|n| div().text_size(px(11.5)).text_color(Theme::muted()).child(n))).into_any_element()
    }

    /// One embed, as `.bw .bot-embed`: a colour bar, title, description, fields, picture, footer.
    fn render_embed(&self, uid: &str, index: usize, e: &Value, medium: bool, _cx: &mut Context<Self>) -> AnyElement {
        let color = match &e["color"] {
            Value::Number(n) => n.as_u64().filter(|c| *c > 0).map(|c| Hsla::from(rgb(c as u32))),
            Value::String(s) if s.len() == 7 && s.starts_with('#') => u32::from_str_radix(&s[1..], 16).ok().map(|c| Hsla::from(rgb(c))),
            _ => None,
        };
        let bar = color.unwrap_or_else(|| mix(Theme::lavender(), 0.7, Theme::line()));
        let thumb = e["thumbnail"]["url"].as_str().filter(|u| u.starts_with("http") || u.starts_with('/'));
        let mut main = div().flex_1().min_w_0().flex().flex_col().gap(px(4.));
        if let Some(name) = e["author"]["name"].as_str().filter(|s| !s.is_empty()) {
            main = main.child(div().flex().items_center().gap(px(8.)).text_size(px(13.)).font_weight(FontWeight::BOLD).child(name.to_string()));
        }
        if let Some(title) = e["title"].as_str().filter(|s| !s.is_empty()) {
            let link = e["url"].as_str().filter(|u| u.starts_with("http")).map(str::to_string);
            main = main.child(
                div()
                    .id(SharedString::from(format!("bw-title-{uid}-{index}")))
                    .text_size(px(14.))
                    .line_height(px(19.6))
                    .font_weight(FontWeight(800.))
                    .text_color(if link.is_some() { lavender() } else { Theme::ink().into() })
                    .child(title.to_string())
                    .when_some(link, |d, url| d.cursor_pointer().on_click(move |_, _, cx| cx.open_url(&url))),
            );
        }
        if let Some(text) = e["description"].as_str().filter(|s| !s.is_empty()) {
            let body = crate::rich::message_body(&format!("bw-{uid}-{index}"), text, &self.me.username, true, Rc::new(|_| {}), None);
            main = main.child(div().when(medium, |d| d.max_h(px(36.4)).overflow_hidden()).text_size(px(13.)).line_height(px(18.2)).child(body));
        }
        let fields: Vec<&Value> = e["fields"].as_array().map(|a| a.iter().filter(|f| f["name"].is_string() || f["value"].is_string()).collect()).unwrap_or_default();
        if !medium && !fields.is_empty() {
            // repeat(auto-fill, minmax(84px, 1fr)) in a column about 187px wide.
            let mut grid = div().flex().flex_wrap().gap_x(px(10.)).gap_y(px(6.)).mt(px(4.));
            for f in fields {
                let inline = f["inline"].as_bool().unwrap_or(false);
                grid = grid.child(
                    div()
                        .min_w_0()
                        .when(inline, |d| d.w(px(88.)))
                        .when(!inline, |d| d.w_full())
                        .child(div().text_size(px(12.5)).line_height(px(17.5)).font_weight(FontWeight(800.)).child(f["name"].as_str().unwrap_or("").to_string()))
                        .child(div().text_size(px(12.5)).line_height(px(17.5)).child(f["value"].as_str().unwrap_or("").to_string())),
                );
            }
            main = main.child(grid);
        }
        if !medium && let Some(src) = e["image"]["url"].as_str().filter(|u| u.starts_with("http") || u.starts_with('/')) {
            main = main.child(div().max_h(px(160.)).rounded(px(6.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).max_h(px(160.)).rounded(px(6.))));
        }
        if !medium && let Some(footer) = e["footer"]["text"].as_str().filter(|s| !s.is_empty()) {
            main = main.child(div().text_size(px(12.)).line_height(px(16.8)).text_color(Theme::muted()).child(footer.to_string()));
        }
        div()
            .flex()
            .gap(px(10.))
            .pl(px(10.))
            .border_l(px(3.))
            .border_color(bar)
            .child(main)
            .when_some(thumb, |d, src| {
                d.child(div().flex_none().size(px(48.)).rounded(px(6.)).overflow_hidden().child(gpui::img(self.client.absolute(&super::links::proxied(src))).size_full().rounded(px(6.)).object_fit(gpui::ObjectFit::Cover)))
            })
            .into_any_element()
    }

    /// A button or select of a bot's component row (`.bot-button`, `.bot-select`).
    fn render_component(&self, uid: &str, bot: &Bot, n: usize, c: &Value, live: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let kind = c["type"].as_i64()?;
        let busy = self.widgets.busy.contains(uid);
        let disabled_flag = c["disabled"].as_bool().unwrap_or(false);
        let base = |id: String| {
            div()
                .id(SharedString::from(id))
                .min_h(px(28.))
                .px(px(10.))
                .py(px(4.))
                .rounded(px(8.))
                .border_1()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.5))
                .line_height(px(18.75))
                .font_weight(FontWeight::SEMIBOLD)
        };
        if kind == BUTTON {
            let label: String = [c["emoji"]["name"].as_str().unwrap_or(""), c["label"].as_str().unwrap_or("")].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
            let style = c["style"].as_i64().unwrap_or(2);
            if style == LINK_STYLE {
                let href = c["url"].as_str().filter(|u| u.starts_with("http") || u.starts_with('/')).map(str::to_string);
                let disabled = disabled_flag || href.is_none();
                return Some(
                    base(format!("bw-c-{uid}-{n}"))
                        .border_color(Theme::line())
                        .text_color(Theme::ink())
                        .when(disabled, |d| d.opacity(0.5))
                        .child(if label.is_empty() { t("chat.bot.open") } else { label })
                        .child(ui::icon("external-link", 12., Theme::ink()))
                        .when(!disabled && live, |d| {
                            let url = href.unwrap_or_default();
                            d.cursor_pointer().on_click(move |_, _, cx| cx.open_url(&url))
                        })
                        .into_any_element(),
                );
            }
            let id = c["custom_id"].as_str().unwrap_or("").to_string();
            let disabled = disabled_flag || id.is_empty() || busy;
            let (bg, fg, border): (Hsla, Hsla, Hsla) = match style {
                1 => (rgb(0x5865f2).into(), gpui::white(), gpui::transparent_black()),
                3 => (rgb(0x248046).into(), gpui::white(), gpui::transparent_black()),
                4 => (rgb(0xda373c).into(), gpui::white(), gpui::transparent_black()),
                _ => (gpui::transparent_black(), Theme::ink().into(), Theme::line().into()),
            };
            let (u, bt) = (uid.to_string(), bot.clone());
            return Some(
                base(format!("bw-c-{uid}-{n}"))
                    .bg(bg)
                    .text_color(fg)
                    .border_color(border)
                    .when(disabled, |d| d.opacity(0.5))
                    .when(busy && !disabled_flag, |d| d.opacity(0.7))
                    .child(if label.is_empty() { "…".to_string() } else { label })
                    .when(!disabled && live, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.widget_press(u.clone(), bt.clone(), id.clone(), BUTTON, None, cx))))
                    .into_any_element(),
            );
        }
        if kind == STRING_SELECT && c["options"].as_array().is_some_and(|o| !o.is_empty()) {
            let id = c["custom_id"].as_str().unwrap_or("").to_string();
            let key = format!("{uid}/{n}");
            let open = self.widgets.select_open.as_deref() == Some(key.as_str());
            let disabled = disabled_flag || busy;
            let options: Vec<(String, String)> = c["options"].as_array().into_iter().flatten().filter_map(|o| Some((o["label"].as_str()?.to_string(), o["value"].as_str()?.to_string()))).collect();
            let placeholder = c["placeholder"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| t("chat.bot.choose"));
            let key2 = key.clone();
            let mut wrap = div().flex().flex_col().gap(px(2.)).w_full().child(
                base(format!("bw-s-{uid}-{n}"))
                    .w_full()
                    .justify_between()
                    .border_color(Theme::line())
                    .text_color(Theme::ink())
                    .when(disabled, |d| d.opacity(0.5))
                    .child(div().truncate().child(placeholder))
                    .child(ui::icon("chevron-down", 14., Theme::muted()))
                    .when(!disabled && live, |d| {
                        d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                            this.widgets.select_open = if this.widgets.select_open.as_deref() == Some(key2.as_str()) { None } else { Some(key2.clone()) };
                            cx.notify();
                        }))
                    }),
            );
            if open {
                let mut list = div().flex().flex_col().rounded(px(8.)).border_1().border_color(Theme::line()).bg(Theme::panel()).p(px(4.));
                for (oi, (label, value)) in options.into_iter().enumerate() {
                    let (u, bt, cid) = (uid.to_string(), bot.clone(), id.clone());
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("bw-o-{uid}-{n}-{oi}")))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .text_size(px(12.5))
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::hover()))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.widgets.select_open = None;
                                this.widget_press(u.clone(), bt.clone(), cid.clone(), STRING_SELECT, Some(vec![value.clone()]), cx);
                            })),
                    );
                }
                wrap = wrap.child(list);
            }
            return Some(wrap.into_any_element());
        }
        None
    }

    // ---- Customize ----------------------------------------------------------------------------

    /// CustomizeBar: the tray along the bottom: every widget this server offers, to pick up and set
    /// down in a zone, and the call line's zone (so it can be filled outside a call).
    pub(super) fn render_customize_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.widgets.customizing {
            return None;
        }
        let w = &self.widgets;
        let catalog = self.widget_catalog();
        let placed_count = |id: &str| w.layout.widgets.iter().filter(|p| p.id == id).count();
        let armed_title = w.armed.as_ref().and_then(|id| catalog.iter().find(|e| &e.id == id)).map(|e| e.title.clone());
        let lav = lavender();
        let tab = w.tab;
        let hint = match tab {
            CTab::Widgets => match &armed_title {
                Some(name) => tv("customize.hintPlacing", &[("name", name)]),
                None => t("customize.hint"),
            },
            CTab::Buttons => t("customize.hintButtons"),
            CTab::Layout => t("customize.hintLayout"),
        };

        let button = |id: &'static str, label: String, primary: bool| {
            div()
                .id(id)
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(14.))
                .py(px(7.))
                .rounded(px(10.))
                .text_size(px(13.))
                .font_weight(FontWeight(650.))
                .cursor_pointer()
                .when(primary, |d| d.bg(lav).text_color(Theme::on_accent()))
                .when(!primary, |d| d.border_1().border_color(Theme::line()).text_color(Theme::ink()))
                .child(label)
        };
        let mut head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(16.))
            .pt(px(10.))
            .pb(px(6.))
            .min_w_0()
            .child(div().flex_none().text_size(px(15.)).font_weight(FontWeight::BOLD).child(t("customize.title")))
            .child(div().flex_none().flex().gap(px(2.)).p(px(3.)).rounded(px(11.)).bg(mix(Theme::ink(), 0.06, gpui::transparent_black())).children(CTab::ALL.iter().map(|(id, key)| {
                let (id, active) = (*id, *id == tab);
                div()
                    .id(SharedString::from(format!("ctab-{key}")))
                    .px(px(12.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .text_size(px(12.5))
                    .font_weight(FontWeight(650.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(Theme::panel()).text_color(Theme::ink()).shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.12), offset: gpui::point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.) }]))
                    .when(!active, |d| d.text_color(Theme::muted()))
                    .child(t(&format!("customize.tab.{key}")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.widgets.tab = id;
                        cx.notify();
                    }))
            })))
            .child(div().min_w_0().truncate().text_size(px(12.5)).text_color(Theme::muted()).child(hint));
        if !self.members_open && tab == CTab::Widgets {
            head = head.child(div().min_w_0().truncate().text_size(px(12.5)).text_color(Theme::muted()).child(t("customize.membersClosed")));
        }
        head = head.child(div().flex_1());
        if !w.layout.is_default() {
            head = head.child(button("customize-reset", t("layout.reset"), false).on_click(cx.listener(|this, _, _, cx| {
                this.widgets.armed = None;
                this.set_widget_layout(|l| *l = Layout::default(), cx);
            })));
        }
        head = head.child(
            button("customize-done", t("customize.done"), true)
                .child(ui::icon("check", 15., Theme::on_accent()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.widgets.customizing = false;
                    this.widgets.armed = None;
                    cx.notify();
                })),
        );

        let mut palette = div().flex().flex_wrap().gap(px(8.)).items_start().content_start().pb(px(4.));
        for entry in &catalog {
            let armed = w.armed.as_deref() == Some(entry.id.as_str());
            let count = placed_count(&entry.id);
            let mut small_line = String::new();
            if let Some(bot) = &entry.bot_name {
                small_line = tv("customize.by", &[("bot", bot)]);
            }
            if count > 0 {
                small_line.push_str(&format!(" · {}", tv("customize.placedCount", &[("count", &count.to_string())])));
            }
            let id = entry.id.clone();
            palette = palette.child(
                div()
                    .id(SharedString::from(format!("palette-{}", entry.id)))
                    .flex_none()
                    .w(px(210.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if armed { lav } else { Theme::line().into() })
                    .when(armed, |d| d.shadow(vec![gpui::BoxShadow { color: mix(lav, 0.35, gpui::transparent_black()), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.) }]))
                    .bg(Theme::card())
                    .cursor_pointer()
                    .hover(move |s| if armed { s } else { s.border_color(mix(lav, 0.6, Theme::line())) })
                    .tooltip(ui::tooltip(entry.description.clone()))
                    .child(
                        div()
                            .flex_none()
                            .size(px(34.))
                            .rounded(px(10.))
                            .bg(mix(lav, 0.16, gpui::transparent_black()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(17.))
                            .child(entry.icon.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().truncate().text_size(px(13.)).font_weight(FontWeight::BOLD).child(entry.title.clone()))
                            .child(div().truncate().text_size(px(11.)).text_color(Theme::muted()).child(small_line)),
                    )
                    .on_drag(tabs::DragWidget { id: entry.id.clone(), uid: None, offered: entry.sizes.clone(), title: entry.title.clone() }, |d, _, _, cx| cx.new(|_| tabs::Ghost(d.title.clone())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.widgets.armed = if this.widgets.armed.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) };
                        cx.notify();
                    })),
            );
        }
        if catalog.is_empty() {
            palette = palette.child(div().text_size(px(12.)).text_color(Theme::muted()).child(t("customize.noBots")));
        }
        let content: AnyElement = match tab {
            CTab::Layout => self.render_customize_layout_tab(cx),
            CTab::Buttons => self.render_customize_buttons_tab(cx),
            CTab::Widgets => {
                let call_zone = self.render_widget_area("call", window, cx).map(|z| div().flex().mt(px(4.)).child(div().flex_1().max_w(px(720.)).child(z)));
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().flex_none().text_size(px(11.)).font_weight(FontWeight(750.)).text_color(Theme::muted()).child(t("customize.widgets").upper()))
                    .child(palette)
                    .children(call_zone)
                    .into_any_element()
            }
        };
        let body = div().flex_1().min_h_0().flex().px(px(16.)).pt(px(4.)).pb(px(12.)).overflow_hidden().child(content);

        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(280.))
                .flex()
                .flex_col()
                .bg(Theme::panel())
                .border_t_1()
                .border_color(Theme::line())
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.18), offset: gpui::point(px(0.), px(-12.)), blur_radius: px(32.), spread_radius: px(0.) }])
                .text_color(Theme::ink())
                .occlude()
                .child(head)
                .child(body)
                .into_any_element(),
        )
    }
}
