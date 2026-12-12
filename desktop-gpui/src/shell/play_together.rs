//! Play together (components/game-invite-button.tsx, play-card.tsx, lib/play-together.ts): the
//! "Invite to <game>" and "Invite to listen along" pills beside the composer's +, and the chat card
//! of an invite: who is playing what, Ask to join / Let in / Join, and how to get into the game.

use crate::i18n::{t, tv};
use gpui::{AnyElement, ClipboardItem, Context, FontWeight, Hsla, SharedString, div, prelude::*, px, rgb};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use super::Shell;
use super::listen_along::{live_activity, live_spotify};
use crate::model::Message;
use crate::theme::{Theme, mix};
use crate::ui;

const STEAM_POLL: Duration = Duration::from_secs(60);
const ME_POLL: Duration = Duration::from_secs(20);
const STARDEW_MOD_URL: &str = "/hangout/mods/HofflePlayTogether-Stardew-1.0.0.zip";

#[derive(Default)]
pub(super) struct Play {
    /// Your own activity and song, as the account has them (the web gets these from the desktop app).
    me: Option<(Option<Value>, Option<Value>)>,
    me_asked: RefCell<Option<Instant>>,
    /// Steam's answer: the game key and its name.
    steam: Option<(String, String)>,
    steam_unusable: bool,
    steam_asked: RefCell<Option<Instant>>,
    /// "channel:game" or "channel:song" of the invite just sent.
    sent: Option<String>,
    busy: bool,
    /// Per card.
    card_busy: HashSet<String>,
    card_errors: HashMap<String, String>,
    joined: HashMap<String, Value>,
    checks: HashMap<String, Value>,
    check_asked: RefCell<HashMap<String, Instant>>,
    copied: Option<String>,
    /// PlayPrompts: the pop-ups at the bottom right, oldest first.
    prompts: Vec<Prompt>,
    prompt_seq: u64,
    /// When each invite pill appeared (game-invite-in, 0.25 s).
    pills: RefCell<HashMap<&'static str, Instant>>,
}

/// One pop-up of PlayPrompts.
enum PromptKind {
    Ask { message_id: String, game: String, from_id: String, from_name: String },
    Listen { name: String, on: bool },
    Accepted { message_id: String, game: String, host: String },
    Declined { game: String, host: String },
}

struct Prompt {
    id: u64,
    kind: PromptKind,
}

/// KNOWN_STEAM_APPS: the games the desktop app can spot by name.
const KNOWN_STEAM_APPS: [(&str, u64); 22] = [
    ("terraria", 105600),
    ("factorio", 427520),
    ("rimworld", 294100),
    ("baldur's gate 3", 1086940),
    ("elden ring", 1245620),
    ("rocket league", 252950),
    ("dota 2", 570),
    ("counter-strike 2", 730),
    ("apex legends", 1172470),
    ("among us", 945360),
    ("valheim", 892970),
    ("lethal company", 1966720),
    ("don't starve together", 322330),
    ("deep rock galactic", 548430),
    ("it takes two", 1426210),
    ("phasmophobia", 739630),
    ("no man's sky", 275850),
    ("risk of rain 2", 632360),
    ("palworld", 1623730),
    ("hades", 1145360),
    ("grand theft auto v", 271590),
    ("cyberpunk 2077", 1091500),
];
const STARDEW_APP: u64 = 413150;

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(40).collect::<String>().trim_matches('-').to_string()
}

/// gameKeyForActivity(): the game key for something the desktop app detected by name.
fn game_key_for_activity(name: &str) -> Option<String> {
    let clean = name.trim();
    if clean.is_empty() || clean.eq_ignore_ascii_case("a steam game") {
        return None;
    }
    let lower = clean.to_lowercase();
    if lower == "stardew valley" {
        return Some("stardew".into());
    }
    if let Some((_, app)) = KNOWN_STEAM_APPS.iter().find(|(n, _)| *n == lower) {
        return Some(if *app == STARDEW_APP { "stardew".into() } else { format!("steam:{app}") });
    }
    let s = slug(clean);
    (!s.is_empty()).then(|| format!("app:{s}"))
}

/// playGameInfo(): the name and emoji of a game (featured, or as stored on the card).
fn game_info(game: &str, name: Option<&str>) -> (String, &'static str) {
    if game == "stardew" {
        return ("Stardew Valley".into(), "🌱");
    }
    (name.filter(|n| !n.is_empty()).unwrap_or("a game").to_string(), "🎮")
}

/// GAME_LINK_PATTERN: the only non-web links Hoffle opens for someone.
fn is_game_link(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("steam://") else { return false };
    let digits = |s: &str, min: usize, max: usize| (min..=max).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit());
    let steam_id = |s: &str| s.len() == 17 && s.starts_with("7656119") && s.chars().all(|c| c.is_ascii_digit());
    let parts: Vec<&str> = rest.split('/').collect();
    match parts.as_slice() {
        ["joinlobby", app, lobby, id] => digits(app, 1, 10) && digits(lobby, 15, 20) && steam_id(id),
        ["run", app] => digits(app, 1, 10),
        ["rungameid", app] => digits(app, 1, 20),
        ["friends", "add", id] => steam_id(id),
        ["connect", addr] => addr.split_once(':').is_some_and(|(ip, port)| digits(port, 1, 5) && ip.split('.').count() == 4 && ip.split('.').all(|p| digits(p, 1, 3))),
        _ => false,
    }
}

impl Shell {
    fn games_on(&self) -> bool {
        !self.disabled_command_modules().contains("games")
    }

    fn music_module_on(&self) -> bool {
        !self.disabled_command_modules().contains("music")
    }

    /// Your own account's activity and song, re-read every 20 s while the composer is up.
    fn refresh_me(&self, cx: &mut Context<Self>) {
        {
            let mut asked = self.play.me_asked.borrow_mut();
            if asked.is_some_and(|t| t.elapsed() < ME_POLL) {
                return;
            }
            *asked = Some(Instant::now());
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_get("/api/auth/session") }).await;
            if let Ok(value) = result {
                let pick = |k: &str| value.pointer(&format!("/user/{k}")).filter(|v| v.is_object()).cloned();
                let (activity, spotify) = (pick("activity"), pick("spotifyActivity"));
                this.update(cx, |this, cx| {
                    this.play.me = Some((activity, spotify));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Steam's answer for the game you are in (a minute apart, five when it can't tell).
    fn refresh_steam(&self, cx: &mut Context<Self>) {
        {
            let mut asked = self.play.steam_asked.borrow_mut();
            let wait = if self.play.steam_unusable { STEAM_POLL * 5 } else { STEAM_POLL };
            if asked.is_some_and(|t| t.elapsed() < wait) {
                return;
            }
            *asked = Some(Instant::now());
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/play", json!({ "action": "detect" })) }).await;
            if let Ok(value) = result {
                this.update(cx, |this, cx| {
                    this.play.steam_unusable = !(value["steamLinked"] == true && value["keyConfigured"] == true);
                    this.play.steam = value["game"].as_object().and_then(|g| {
                        let key = g.get("key")?.as_str()?.to_string();
                        let name = g.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| game_info(&key, None).0);
                        Some((key, name))
                    });
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// `.composer-invite-actions`: the game pill, then the listen-along pill.
    pub(super) fn render_invite_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(channel) = self.channel_id.clone() else { return Vec::new() };
        if self.games_on() {
            self.refresh_steam(cx);
        }
        self.refresh_me(cx);
        let (activity, spotify) = match &self.play.me {
            Some((a, s)) => (a.clone(), s.clone()),
            None => (self.me.activity.clone(), None),
        };
        let mut out = Vec::new();
        let mut shown: Vec<&'static str> = Vec::new();
        let pop = |id: &'static str, cx: &mut Context<Self>| -> f32 {
            let (since, fresh) = {
                let mut pills = self.play.pills.borrow_mut();
                let fresh = !pills.contains_key(id);
                (pills.entry(id).or_insert_with(Instant::now).elapsed().as_secs_f32(), fresh)
            };
            if fresh {
                cx.spawn(async move |this, cx| {
                    for _ in 0..18 {
                        cx.background_executor().timer(Duration::from_millis(16)).await;
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            (since / 0.25).min(1.)
        };

        // The Steam answer is best, then what the desktop app spotted (the account's activity).
        let desktop = live_activity(activity.as_ref())
            .filter(|a| a["kind"] == "playing")
            .and_then(|a| game_key_for_activity(a["name"].as_str().unwrap_or("")).map(|k| (k, a["name"].as_str().unwrap_or("").to_string())));
        let game = if self.games_on() { self.play.steam.clone().or(desktop) } else { None };
        if let Some((key, raw_name)) = game {
            let name = game_info(&key, Some(&raw_name)).0;
            let tag = format!("{channel}:{key}");
            let done = self.play.sent.as_deref() == Some(tag.as_str());
            let title = tv("play.button.title", &[("game", &name)]);
            let label = if done { t("play.button.sent") } else { tv("play.button.invite", &[("game", &name)]) };
            let (channel, busy) = (channel.clone(), self.play.busy);
            shown.push("game-invite");
            out.push(
                Self::invite_pill("game-invite", "gamepad-2", label, false, done, busy, pop("game-invite", cx))
                    .tooltip(ui::tooltip(title))
                    .on_click(cx.listener(move |this, _, _, cx| this.send_game_invite(channel.clone(), key.clone(), name.clone(), cx)))
                    .into_any_element(),
            );
        }
        if self.music_module_on()
            && let Some(song) = live_spotify(spotify.as_ref())
        {
            let song_name = song["song"].as_str().unwrap_or("").to_string();
            let tag = format!("{channel}:{song_name}");
            let done = self.play.sent.as_deref() == Some(tag.as_str());
            let title = tv("listen.invite.title", &[("song", &song_name)]);
            let label = if done { t("play.button.sent") } else { t("listen.invite.button") };
            let (channel, busy) = (channel.clone(), self.play.busy);
            shown.push("listen-invite");
            out.push(
                Self::invite_pill("listen-invite", "headphones", label, true, done, busy, pop("listen-invite", cx))
                    .tooltip(ui::tooltip(title))
                    .on_click(cx.listener(move |this, _, _, cx| this.send_listen_invite(channel.clone(), tag.clone(), cx)))
                    .into_any_element(),
            );
        }
        // A pill that went away plays its pop-in again next time.
        self.play.pills.borrow_mut().retain(|id, _| shown.contains(id));
        out
    }

    /// `.game-invite-button`: a 32px pill, lavender (mint for listening, soft mint once sent).
    fn invite_pill(id: &'static str, icon: &'static str, label: String, listen: bool, done: bool, busy: bool, pop: f32) -> gpui::Stateful<gpui::Div> {
        let (bg, fg): (Hsla, Hsla) = if done {
            (mix(Theme::mint(), 0.3, Theme::card()), Theme::ink().into())
        } else if listen {
            (Theme::mint().into(), rgb(0x0b2e17).into())
        } else {
            (Theme::lavender().into(), Theme::on_accent().into())
        };
        let (bg, fg) = if busy { (mix(bg, 0.7, Theme::card()), mix(fg, 0.7, Theme::card())) } else { (bg, fg) };
        // game-invite-in: fades in and grows from 90%.
        let pop = 1. - (1. - pop).powi(2);
        let (bg, fg) = (bg.opacity(pop), fg.opacity(pop));
        let grow = 0.9 + 0.1 * pop;
        div()
            .id(id)
            .flex_none()
            .max_w(px(220.))
            .h(px(32. * grow))
            .ml(px(2.))
            .mr(px(4.))
            .px(px(10. * grow))
            .rounded_full()
            .bg(bg)
            .text_color(fg)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .child(ui::icon(icon, 16., fg))
            .child(div().min_w_0().truncate().child(label))
    }

    fn send_game_invite(&mut self, channel: String, key: String, name: String, cx: &mut Context<Self>) {
        if self.play.busy {
            return;
        }
        self.play.busy = true;
        let client = self.client.clone();
        let tag = format!("{channel}:{key}");
        cx.spawn(async move |this, cx| {
            let body = json!({ "action": "start", "channelId": channel, "game": key, "name": name });
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/play", body) }).await;
            this.update(cx, |this, cx| {
                this.play.busy = false;
                match result {
                    Ok(_) => this.play.sent = Some(tag),
                    Err(e) => this.toast(if e.to_string().is_empty() { t("play.error") } else { e.to_string() }, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn send_listen_invite(&mut self, channel: String, tag: String, cx: &mut Context<Self>) {
        if self.play.busy {
            return;
        }
        self.play.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/listen", json!({ "action": "invite", "channelId": channel })) }).await;
            this.update(cx, |this, cx| {
                this.play.busy = false;
                match result {
                    Ok(_) => this.play.sent = Some(tag),
                    Err(e) => this.toast(if e.to_string().is_empty() { t("listen.error") } else { e.to_string() }, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The hub's `play` event, for you only (PlayPrompts' `hoffle:play` listener).
    pub(super) fn on_play_event(&mut self, data: &Value, cx: &mut Context<Self>) {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let kind = data["kind"].as_str().unwrap_or("");
        self.play.prompt_seq += 1;
        let id = self.play.prompt_seq;
        if kind == "listen" {
            // Someone started or stopped following your Spotify.
            self.play.prompts.push(Prompt { id, kind: PromptKind::Listen { name: text(&data["from"]["name"]), on: data["on"].as_bool().unwrap_or(false) } });
            self.drop_prompt_later(id, cx);
        } else if kind == "ask" {
            let (message_id, from_id) = (text(&data["messageId"]), text(&data["from"]["id"]));
            self.play.prompts.retain(|p| !matches!(&p.kind, PromptKind::Ask { message_id: m, from_id: f, .. } if *m == message_id && *f == from_id));
            self.play.prompts.push(Prompt { id, kind: PromptKind::Ask { message_id, game: text(&data["game"]), from_id, from_name: text(&data["from"]["name"]) } });
        } else if data["accepted"].as_bool().unwrap_or(false) {
            let message_id = text(&data["messageId"]);
            self.play.prompts.retain(|p| !matches!(&p.kind, PromptKind::Accepted { message_id: m, .. } if *m == message_id));
            self.play.prompts.push(Prompt { id, kind: PromptKind::Accepted { message_id: message_id.clone(), game: text(&data["game"]), host: text(&data["host"]) } });
            // Like Discord: once you are let in, the desktop app opens the game.
            self.play_join(message_id, cx);
        } else {
            self.play.prompts.push(Prompt { id, kind: PromptKind::Declined { game: text(&data["game"]), host: text(&data["host"]) } });
            self.drop_prompt_later(id, cx);
        }
        cx.notify();
    }

    /// HOFFLE_DEV_PLAY_PROMPTS: one of each pop-up (they stay: no 6 s timer).
    pub(super) fn dev_play_prompts(&mut self, cx: &mut Context<Self>) {
        for event in [
            json!({ "kind": "listen", "from": { "id": "u2", "name": "QA Friend" }, "on": true }),
            json!({ "kind": "ask", "messageId": "m1", "channelId": "c", "game": "Stardew Valley", "from": { "id": "u2", "name": "QA Friend" } }),
            json!({ "kind": "answer", "messageId": "m2", "channelId": "c", "game": "Terraria", "host": "QA Friend", "accepted": false }),
        ] {
            self.on_play_event(&event, cx);
        }
        self.play.prompts.push(Prompt { id: 99, kind: PromptKind::Accepted { message_id: "m3".into(), game: "Stardew Valley".into(), host: "QA Friend".into() } });
    }

    fn drop_prompt_later(&self, id: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            this.update(cx, |this, cx| {
                this.play.prompts.retain(|p| p.id != id);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// answer(): Let in / Not now.
    fn answer_prompt(&mut self, id: u64, message_id: String, user_id: String, accept: bool, cx: &mut Context<Self>) {
        self.play.prompts.retain(|p| p.id != id);
        let client = self.client.clone();
        cx.spawn(async move |_, cx| {
            let body = json!({ "action": "answer", "messageId": message_id, "userId": user_id, "accept": accept });
            let _ = cx.background_executor().spawn(async move { client.settings_post("/api/play", body) }).await;
        })
        .detach();
        cx.notify();
    }

    /// `.play-prompts`: pop-ups stacked above the bottom right corner.
    pub(super) fn render_play_prompts(&self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.play.prompts.is_empty() {
            return None;
        }
        let strip = |text: &str| crate::markdown::inline(text, "").text;
        let width = 360f32.min(f32::from(window.viewport_size().width) - 32.);
        let mut stack = div().absolute().right(px(16.)).bottom(px(96.)).w(px(width)).flex().flex_col().gap(px(8.));
        for prompt in &self.play.prompts {
            let id = prompt.id;
            let para = |text: String| div().text_size(px(13.)).line_height(px(18.85)).child(text);
            let mut body = div().flex().flex_col();
            match &prompt.kind {
                PromptKind::Ask { message_id, game, from_id, from_name } => {
                    let (m1, f1, m2, f2) = (message_id.clone(), from_id.clone(), message_id.clone(), from_id.clone());
                    body = body.child(para(tv("play.prompt.ask", &[("name", &strip(from_name)), ("game", game)]))).child(
                        div()
                            .mt(px(10.))
                            .flex()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(Self::play_button(format!("pp-letin-{id}"), t("play.action.letIn"), true).on_click(cx.listener(move |this, _, _, cx| this.answer_prompt(id, m1.clone(), f1.clone(), true, cx))))
                            .child(Self::play_button(format!("pp-notnow-{id}"), t("play.action.notNow"), false).on_click(cx.listener(move |this, _, _, cx| this.answer_prompt(id, m2.clone(), f2.clone(), false, cx)))),
                    );
                }
                PromptKind::Accepted { message_id, game, host } => {
                    body = body.child(para(tv("play.prompt.accepted", &[("host", &strip(host)), ("game", game)])));
                    if let Some(result) = self.play.joined.get(message_id) {
                        body = body.child(self.render_join_help(message_id, result, cx));
                    } else {
                        let mid = message_id.clone();
                        body = body.child(
                            div()
                                .mt(px(10.))
                                .flex()
                                .flex_wrap()
                                .gap(px(6.))
                                .child(Self::play_button(format!("pp-join-{id}"), t("play.action.join"), true).on_click(cx.listener(move |this, _, _, cx| this.play_join(mid.clone(), cx)))),
                        );
                    }
                    if let Some(error) = self.play.card_errors.get(message_id) {
                        body = body.child(div().mt(px(6.)).text_size(px(12.)).line_height(px(18.)).text_color(Theme::coral()).child(error.clone()));
                    }
                }
                PromptKind::Listen { name, on } => {
                    body = body.child(para(tv(if *on { "listen.prompt.on" } else { "listen.prompt.off" }, &[("name", &strip(name))])));
                }
                PromptKind::Declined { game, host } => {
                    body = body.child(para(tv("play.prompt.declined", &[("host", &strip(host)), ("game", game)])));
                }
            }
            stack = stack.child(
                div()
                    .id(SharedString::from(format!("play-prompt-{id}")))
                    .relative()
                    .w_full()
                    .pl(px(14.))
                    .pr(px(34.))
                    .py(px(12.))
                    .rounded(px(14.))
                    .border_1()
                    .border_color(Theme::line())
                    .bg(Theme::paper())
                    .text_color(Theme::ink())
                    .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.28), offset: gpui::point(px(0.), px(10.)), blur_radius: px(30.), spread_radius: px(0.) }])
                    .child(body)
                    .child(
                        div()
                            .id(SharedString::from(format!("play-prompt-x-{id}")))
                            .absolute()
                            .top(px(6.))
                            .right(px(6.))
                            .px(px(8.))
                            .py(px(2.))
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .text_color(Theme::muted())
                            .cursor_pointer()
                            .tooltip(ui::tooltip(t("play.action.dismiss")))
                            .child("\u{d7}")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.play.prompts.retain(|p| p.id != id);
                                cx.notify();
                            })),
                    ),
            );
        }
        Some(stack.into_any_element())
    }

    /// act(): ask, answer, close.
    fn play_act(&mut self, message: String, action: &'static str, extra: Value, then_join: bool, cx: &mut Context<Self>) {
        if !self.play.card_busy.insert(message.clone()) {
            return;
        }
        self.play.card_errors.remove(&message);
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let mut body = json!({ "action": action, "messageId": message });
            if let (Some(b), Some(e)) = (body.as_object_mut(), extra.as_object()) {
                b.extend(e.clone());
            }
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/play", body) }).await;
            this.update(cx, |this, cx| {
                this.play.card_busy.remove(&message);
                match result {
                    Ok(_) if then_join => this.play_join(message, cx),
                    Ok(_) => {}
                    Err(e) => {
                        this.play.card_errors.insert(message, if e.to_string().is_empty() { t("play.error") } else { e.to_string() });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// joinPlayInvite(): asks for the join details (only works once let in), opens the game and puts
    /// the host's invite code on the clipboard.
    fn play_join(&mut self, message: String, cx: &mut Context<Self>) {
        if !self.play.card_busy.insert(message.clone()) {
            return;
        }
        self.play.card_errors.remove(&message);
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let id = message.clone();
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/play", json!({ "action": "join", "messageId": id })) }).await;
            this.update(cx, |this, cx| {
                this.play.card_busy.remove(&message);
                match result {
                    Ok(mut value) => {
                        if let Some(url) = value.pointer("/plan/url").and_then(Value::as_str).filter(|u| is_game_link(u)) {
                            cx.open_url(url);
                        }
                        if let Some(code) = value.pointer("/plan/inviteCode").and_then(Value::as_str) {
                            cx.write_to_clipboard(ClipboardItem::new_string(code.to_string()));
                        }
                        value["via"] = json!("link");
                        this.play.joined.insert(message, value);
                    }
                    Err(e) => {
                        this.play.card_errors.insert(message, if e.to_string().is_empty() { t("play.error") } else { e.to_string() });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The host sees whether friends can come in with one click, or what is missing.
    fn ask_play_check(&self, message: &str, game: &str, cx: &mut Context<Self>) {
        {
            let mut asked = self.play.check_asked.borrow_mut();
            if asked.get(message).is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
                return;
            }
            asked.insert(message.to_string(), Instant::now());
        }
        let (client, id, game) = (self.client.clone(), message.to_string(), game.to_string());
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/play", json!({ "action": "check", "game": game })) }).await;
            if let Ok(value) = result {
                this.update(cx, |this, cx| {
                    this.play.checks.insert(id, value);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn play_button(id: impl Into<SharedString>, label: String, primary: bool) -> gpui::Stateful<gpui::Div> {
        let (bg, fg): (Hsla, Hsla) = if primary { (Theme::lavender().into(), Theme::on_accent().into()) } else { (mix(Theme::ink(), 0.08, Theme::paper()), Theme::ink().into()) };
        div()
            .id(id.into())
            .flex_none()
            .px(px(12.))
            .py(px(5.))
            .rounded(px(8.))
            .border_1()
            .border_color(gpui::transparent_black())
            .bg(bg)
            .text_color(fg)
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .child(label)
    }

    /// JoinHelp: after Join, "joining the farm" or how to get in by hand.
    fn render_join_help(&self, message: &str, result: &Value, cx: &mut Context<Self>) -> AnyElement {
        let plan = &result["plan"];
        let host = crate::markdown::inline(result["host"].as_str().unwrap_or(""), "").text;
        let game_key = result["game"].as_str().unwrap_or("");
        let game = game_info(game_key, result["name"].as_str()).0;
        let muted: Hsla = Theme::muted().into();
        let how = plan["how"].as_str().unwrap_or("manual");
        let para = |text: String| div().mb(px(6.)).text_size(px(13.)).line_height(px(18.85)).child(text);
        let why = |text: String| div().mb(px(6.)).text_size(px(12.)).line_height(px(16.8)).text_color(muted).child(text);
        let mut help = div().mt(px(10.)).flex().flex_col();
        let code = plan["inviteCode"].as_str().filter(|c| !c.is_empty()).map(str::to_string);
        let code_row = |code: String, this_msg: String, copied: bool, cx: &mut Context<Self>| {
            let text = code.clone();
            div()
                .my(px(6.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().px(px(10.)).py(px(4.)).rounded(px(8.)).bg(mix(Theme::ink(), 0.08, Theme::paper())).text_size(px(14.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).child(code))
                .child(Self::play_button(format!("play-copy-{this_msg}"), t(if copied { "play.action.copied" } else { "play.action.copy" }), false).on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    this.play.copied = Some(this_msg.clone());
                    cx.notify();
                })))
        };
        let copied = self.play.copied.as_deref() == Some(message);
        if how == "lobby" || how == "server" {
            help = help.child(para(tv("play.help.joining", &[("host", &host), ("game", &game)]))).child(why(tv("play.help.friends", &[("host", &host)])));
            if let Some(code) = code.clone() {
                help = help.child(why(tv("play.help.codeLobby", &[("host", &host)]))).child(code_row(code, message.to_string(), copied, cx));
            }
        } else if how == "code" && code.is_some() {
            help = help.child(para(tv("play.help.opening", &[("game", &game)]))).child(para(t("play.help.code"))).child(code_row(code.clone().unwrap_or_default(), message.to_string(), copied, cx));
        } else {
            if plan["url"].as_str().is_some() {
                help = help.child(para(tv("play.help.opening", &[("game", &game)])));
            }
            help = help.child(para(if game_key == "stardew" { tv("play.help.steps.stardew", &[("host", &host)]) } else { tv("play.help.steps.any", &[("host", &host), ("game", &game)]) }));
            let reason = plan["reason"].as_str().unwrap_or("no-lobby");
            help = help.child(why(tv(&format!("play.reason.{reason}"), &[("host", &host), ("game", &game)])));
            if plan["addFriendUrl"].as_str().is_some() {
                help = help.child(why(tv("play.help.friends", &[("host", &host)])));
            }
        }
        if how != "manual" && game_key == "stardew" {
            let url = self.client.absolute(STARDEW_MOD_URL);
            help = help.child(
                div().mb(px(6.)).text_size(px(12.)).line_height(px(16.8)).child(
                    div()
                        .id(SharedString::from(format!("play-getmod-{message}")))
                        .text_color(Theme::lavender())
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .child(t("play.help.getMod"))
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                ),
            );
        }
        let mut actions = div().mt(px(10.)).flex().flex_wrap().gap(px(6.));
        if let Some(url) = plan["url"].as_str().filter(|u| is_game_link(u)).map(str::to_string) {
            let label = if how == "lobby" || how == "server" { t("play.action.joinAgain") } else { tv("play.action.openGame", &[("game", &game)]) };
            actions = actions.child(Self::play_button(format!("play-open-{message}"), label, false).on_click(move |_, _, cx| cx.open_url(&url)));
        }
        if let Some(url) = plan["addFriendUrl"].as_str().filter(|u| is_game_link(u)).map(str::to_string) {
            actions = actions.child(Self::play_button(format!("play-friend-{message}"), tv("play.action.addFriend", &[("host", &host)]), false).on_click(move |_, _, cx| cx.open_url(&url)));
        }
        if how == "manual" {
            let id = message.to_string();
            actions = actions.child(Self::play_button(format!("play-retry-{message}"), t("play.action.checkAgain"), false).on_click(cx.listener(move |this, _, _, cx| {
                this.play.joined.remove(&id);
                this.play_join(id.clone(), cx);
            })));
        }
        help.child(actions).into_any_element()
    }

    /// PlayCard: `.play-card`.
    pub(super) fn render_play_card(&self, message: &Message, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if message.kind.as_deref() != Some("play") {
            return None;
        }
        let play = message.payload.as_ref()?.get("play")?.clone();
        let id = message.id.clone();
        let game = play["game"].as_str().unwrap_or("").to_string();
        let (name, emoji) = game_info(&game, play["name"].as_str());
        let host = crate::markdown::inline(play["host"]["name"].as_str().unwrap_or(""), "").text;
        let is_host = play["host"]["id"] == self.me.id.as_str();
        let open = play["status"] == "open";
        let ask_first = play["askFirst"] != false;
        let requests = play["requests"].as_array().cloned().unwrap_or_default();
        let mine = requests.iter().find(|r| r["id"] == self.me.id.as_str()).cloned();
        let mine_status = mine.as_ref().and_then(|m| m["status"].as_str()).unwrap_or("");
        let pending: Vec<&Value> = requests.iter().filter(|r| r["status"] == "asked").collect();
        let inside: Vec<String> = requests.iter().filter(|r| r["status"] == "accepted").map(|r| crate::markdown::inline(r["name"].as_str().unwrap_or(""), "").text).collect();
        let busy = self.play.card_busy.contains(&id);
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let mint: Hsla = Theme::mint().into();
        let card_bg = mix(Theme::paper(), 0.92, mint);
        let has_mod = game == "stardew";
        if is_host && open {
            self.ask_play_check(&id, &game, cx);
        }

        let status = if !open {
            tv("play.status.closed", &[("host", &host)])
        } else if is_host {
            if pending.is_empty() { t("play.status.hostOpen") } else { tv("play.status.hostWaiting", &[("count", &pending.len().to_string())]) }
        } else {
            match mine_status {
                "accepted" => tv("play.status.letIn", &[("host", &host)]),
                "asked" => tv("play.status.asked", &[("host", &host)]),
                "declined" => tv("play.status.declined", &[("host", &host)]),
                _ if ask_first => tv("play.status.invited", &[("host", &host), ("game", &name)]),
                _ => tv("play.status.anyone", &[("host", &host), ("game", &name)]),
            }
        };

        let mut card = div()
            .mt(px(8.))
            .w(px(width.min(420.)))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(14.))
            .bg(card_bg)
            .border_1()
            .border_color(mix(Theme::line(), 0.7, mint))
            .text_color(if open { ink } else { mix(ink, 0.7, card_bg) })
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().flex_none().size(px(36.)).rounded(px(10.)).bg(mix(card_bg, 0.8, mint)).flex().items_center().justify_center().text_size(px(20.)).child(emoji))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).child(name.clone()))
                            .child(div().text_size(px(12.)).line_height(px(16.8)).text_color(muted).child(tv("play.subtitle", &[("host", &host)]))),
                    ),
            )
            .child(div().mt(px(10.)).text_size(px(14.)).line_height(px(20.3)).child(status));
        if !inside.is_empty() {
            card = card.child(div().mt(px(4.)).text_size(px(12.)).line_height(px(16.8)).text_color(muted).child(tv("play.inside", &[("names", &inside.join(", "))])));
        }
        if is_host && open && !pending.is_empty() {
            let mut list = div().mt(px(10.)).flex().flex_col().gap(px(6.));
            for (n, r) in pending.iter().enumerate() {
                let user = r["id"].as_str().unwrap_or("").to_string();
                let (a, b) = ((user.clone(), id.clone()), (user.clone(), id.clone()));
                list = list.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .child(div().flex_1().min_w_0().truncate().child(crate::markdown::inline(r["name"].as_str().unwrap_or(""), "").text))
                        .child(Self::play_button(format!("play-letin-{n}-{}", id), t("play.action.letIn"), true).on_click(cx.listener(move |this, _, _, cx| {
                            this.play_act(a.1.clone(), "answer", json!({ "userId": a.0, "accept": true }), false, cx);
                        })))
                        .child(Self::play_button(format!("play-notnow-{n}-{}", id), t("play.action.notNow"), false).on_click(cx.listener(move |this, _, _, cx| {
                            this.play_act(b.1.clone(), "answer", json!({ "userId": b.0, "accept": false }), false, cx);
                        }))),
                );
            }
            card = card.child(list);
        }
        if is_host && open && let Some(check) = self.play.checks.get(&id) {
            let one_click = check["oneClick"] == true;
            let reason = check["reason"].as_str().unwrap_or("no-lobby");
            let mut b = div()
                .mt(px(10.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(10.))
                .bg(if one_click { mix(mint, 0.16, card_bg) } else { mix(rgb(0xf1cf65), 0.14, card_bg) })
                .text_size(px(13.))
                .line_height(px(18.85));
            if one_click {
                b = b.child(t("play.check.oneClick"));
            } else {
                let text = if has_mod && (reason == "host-not-linked" || reason == "no-key") {
                    tv("play.check.waitMod", &[("game", &name)])
                } else if has_mod {
                    tv(&format!("play.check.{reason}"), &[("game", &name)])
                } else {
                    tv(&format!("play.checkAny.{reason}"), &[("game", &name)])
                };
                b = b.child(text);
                if reason == "host-not-linked" || (has_mod && reason == "no-key") {
                    let mut row = div().mt(px(10.)).flex().flex_wrap().gap(px(6.));
                    if has_mod {
                        let url = self.client.absolute(STARDEW_MOD_URL);
                        row = row.child(
                            div()
                                .id(SharedString::from(format!("play-mod-{id}")))
                                .px(px(12.))
                                .py(px(5.))
                                .rounded(px(8.))
                                .bg(Theme::lavender())
                                .text_color(Theme::on_accent())
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .child(t("play.action.getMod"))
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        );
                    }
                    if reason == "host-not-linked" {
                        let link_id = id.clone();
                        row = row.child(Self::play_button(format!("play-steam-{link_id}"), t("play.action.linkSteam"), false).on_click(cx.listener(|this, _, _, cx| this.start_steam_link(cx))));
                    }
                    b = b.child(row);
                }
            }
            card = card.child(b);
        }

        // The buttons.
        let mut actions = div().mt(px(10.)).flex().flex_wrap().gap(px(6.));
        let mut any = false;
        let joined = self.play.joined.get(&id);
        if open && !is_host && mine.is_none() {
            let (mid, label) = (id.clone(), t(if ask_first { "play.action.ask" } else { "play.action.join" }));
            actions = actions.child(Self::play_button(format!("play-ask-{id}"), label, true).on_click(cx.listener(move |this, _, _, cx| this.play_act(mid.clone(), "ask", json!({}), !ask_first, cx))));
            any = true;
        }
        if open && !is_host && mine_status == "declined" {
            let mid = id.clone();
            actions = actions.child(Self::play_button(format!("play-again-{id}"), t("play.action.askAgain"), false).on_click(cx.listener(move |this, _, _, cx| this.play_act(mid.clone(), "ask", json!({}), false, cx))));
            any = true;
        }
        if open && !is_host && mine_status == "accepted" && joined.is_none() {
            let mid = id.clone();
            actions = actions.child(Self::play_button(format!("play-join-{id}"), t("play.action.join"), true).on_click(cx.listener(move |this, _, _, cx| this.play_join(mid.clone(), cx))));
            any = true;
        }
        if open && is_host {
            let mid = id.clone();
            actions = actions.child(Self::play_button(format!("play-close-{id}"), t("play.action.close"), false).on_click(cx.listener(move |this, _, _, cx| this.play_act(mid.clone(), "close", json!({}), false, cx))));
            any = true;
        }
        if any && !busy {
            card = card.child(actions);
        } else if any {
            card = card.child(actions.opacity(0.7));
        }
        if let Some(result) = joined {
            card = card.child(self.render_join_help(&id, result, cx));
        }
        if let Some(error) = self.play.card_errors.get(&id) {
            card = card.child(div().mt(px(6.)).text_size(px(12.)).line_height(px(18.)).text_color(Theme::coral()).child(error.clone()));
        }
        Some(card.into_any_element())
    }

    /// startSteamLink(): "Sign in through Steam" in the browser.
    fn start_steam_link(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/integrations/steam", json!({})) }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(v) => {
                        if let Some(url) = v["url"].as_str() {
                            cx.open_url(url);
                        }
                    }
                    Err(e) => this.toast(if e.to_string().is_empty() { t("play.error") } else { e.to_string() }, cx),
                }
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(game_key_for_activity("Stardew Valley").as_deref(), Some("stardew"));
        assert_eq!(game_key_for_activity("Valheim").as_deref(), Some("steam:892970"));
        assert_eq!(game_key_for_activity("My Cool Game!").as_deref(), Some("app:my-cool-game"));
        assert!(game_key_for_activity("a steam game").is_none());
    }

    #[test]
    fn links() {
        assert!(is_game_link("steam://run/413150"));
        assert!(is_game_link("steam://joinlobby/413150/109775241234567890/76561198012345678"));
        assert!(!is_game_link("https://x.com"));
        assert!(!is_game_link("steam://run/abc"));
    }
}
