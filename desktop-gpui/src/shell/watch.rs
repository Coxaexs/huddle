//! The room's watch party on the voice stage (voice-stage/tiles.tsx TileVideo + WatchSurface, the focused
//! tile's bar in voice-stage/stage-body.tsx, lib/watch-source.ts, lib/watch-sync.ts, watch-subtitles.tsx):
//! the web's own player runs in a web view over the stage (resources/web/watch.html, built by
//! tools/export-watch.sh). The film, its "Go Ahead" prompt, its play / pause / end buttons, its volume and
//! the subtitle picker and overlay are the web's. The app keeps the room's shared watch state from the hub
//! (`lounge-state` / `lounge-shared`), tells the page, and sends what it says (pause, end, next film).
//!
//! The web shows the film as a tile in the people grid, to focus; the app has one place for it: the
//! stage body, as the focused tile. A click on the picture folds it to a small tile at the top, which
//! brings it back.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px, rgb};
use serde_json::{Value, json};

use super::Shell;
use crate::theme::Theme;
use crate::ui;
use crate::webview::WebOverlay;

#[derive(Default)]
pub(super) struct Watch {
    room: Option<String>,
    view: Option<WebOverlay>,
    ready: bool,
    /// The room's shared `watch` and `queue` (lounge-shared.ts), as the hub last said.
    state: Option<Value>,
    queue: Value,
    /// Folded to the small tile (a click on the picture).
    folded: bool,
    /// What was last told to the page, where its box was drawn, and whether it was placed.
    sent: Option<String>,
    rect: Option<String>,
    frame: Rc<Cell<Option<(f32, f32, f32, f32)>>>,
    shown: bool,
    /// A player is showing the party (hub `watching`).
    party: bool,
    pub(super) party_sent: Option<bool>,
}

impl Shell {
    /// Hub lounge events for the call's room: the shared watch party and its queue.
    pub(super) fn watch_hub(&mut self, value: &Value) {
        let Some(room) = self.watch.room.clone() else { return };
        if value["channelId"].as_str() != Some(room.as_str()) {
            return;
        }
        crate::trace(format!("watch hub {} {}", value["t"], value["key"]));
        match value["t"].as_str().unwrap_or("") {
            "lounge-state" if !value["shard"].as_bool().unwrap_or(false) => {
                self.watch.state = value["shared"]["watch"].as_object().map(|_| value["shared"]["watch"].clone());
                self.watch.queue = value["shared"]["queue"].clone();
            }
            "lounge-shared" => match value["key"].as_str().unwrap_or("") {
                "watch" => self.watch.state = value["value"].as_object().map(|_| value["value"].clone()),
                "queue" => self.watch.queue = value["value"].clone(),
                _ => {}
            },
            _ => {}
        }
    }

    /// The film the stage plays: the room's watch party, unless the Living Room already shows it on its screen.
    fn watch_film(&self) -> Option<&Value> {
        let room = self.watch.room.as_ref()?;
        if self.living_room_showing() || self.stage.as_ref().map(|s| &s.channel_id) != Some(room) {
            return None;
        }
        self.watch.state.as_ref().filter(|w| w["url"].as_str().is_some_and(|u| !u.is_empty()))
    }

    /// Each frame: follow the call, read what the page said, keep it told and placed.
    pub(super) fn watch_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let room = self.living_room_for();
        if room != self.watch.room {
            if let Some(view) = &self.watch.view {
                view.set_hidden(true);
            }
            self.watch = Watch { room: room.clone(), ..Default::default() };
            if room.is_some() {
                // A joiner asks for who is where and what is shared (the hub answers with lounge-state).
                self.hub.send(json!({ "t": "lounge-sync" }));
            }
        }
        if self.watch.room.is_none() {
            return;
        }
        let url = self.watch_film().and_then(|w| w["url"].as_str()).map(String::from);
        if url.is_some() && self.watch.view.is_none() {
            let base = self.client.base().to_string();
            let session = self.client.token().map(|t| (crate::api::SESSION_COOKIE.to_string(), t));
            self.watch.view = crate::webview::watch_view(window, &base, session);
        }
        let mut changed = false;
        let messages = self.watch.view.as_ref().map(|v| v.messages()).unwrap_or_default();
        for raw in messages {
            let Ok(m) = serde_json::from_str::<Value>(&raw) else { continue };
            crate::trace(format!("watch page said {}", m["t"]));
            match m["t"].as_str().unwrap_or("") {
                "ready" => {
                    let init = json!({ "roomId": self.watch.room, "theme": crate::theme::active_theme(), "locale": crate::i18n::locale() });
                    if let Some(view) = &self.watch.view {
                        view.eval(&format!("window.__init({init})"));
                    }
                    // HOFFLE_DEV_WATCH_EVAL=<js>;;<seconds>;;<probe js>;;<png path> (tests): run js in the page after
                    // the wait, then probe it every 5 s into the trace and take its picture.
                    if let Ok(spec) = std::env::var("HOFFLE_DEV_WATCH_EVAL") {
                        let parts: Vec<String> = spec.split(";;").map(String::from).collect();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(std::time::Duration::from_secs(parts[1].parse().unwrap_or(8))).await;
                            this.update(cx, |this, _| {
                                if let Some(view) = &this.watch.view {
                                    view.eval(&parts[0]);
                                }
                            })
                            .ok();
                            for round in 0..6 {
                                cx.background_executor().timer(std::time::Duration::from_secs(5)).await;
                                let probe = parts[2].clone();
                                let path = parts[3].clone();
                                this.update(cx, |this, _| {
                                    if let Some(view) = &this.watch.view {
                                        view.eval_with(&probe, |text| crate::trace(format!("watch probe {text}")));
                                        view.snapshot(&path.replace(".png", &format!("{round}.png")));
                                    }
                                })
                                .ok();
                            }
                        })
                        .detach();
                    }
                    self.watch.ready = true;
                    self.watch.sent = None;
                    self.watch.rect = None;
                }
                "state" => {
                    let party = m["party"].as_bool().unwrap_or(false);
                    if party != self.watch.party {
                        self.watch.party = party;
                    }
                }
                // Anyone may pause the party or take it off the screen (stage-body.tsx).
                "pause" => {
                    if let Some(w) = self.watch.state.clone() {
                        let value = json!({ "url": w["url"], "title": w["title"], "position": m["position"], "paused": m["paused"] });
                        self.hub.send(json!({ "t": "lounge-set", "key": "watch", "value": value }));
                    }
                }
                "stop" => self.hub.send(json!({ "t": "lounge-set", "key": "watch", "value": Value::Null })),
                // The film ended: the room moves on to the queue (voice-stage.tsx watchPlayback.onEnded).
                "ended" => {
                    let has_next = self.watch.queue["films"].as_array().is_some_and(|f| !f.is_empty());
                    if has_next {
                        self.hub.send(json!({ "t": "lounge-set", "key": "queue", "value": { "op": "next", "from": m["url"] } }));
                    }
                }
                "unfocus" => {
                    self.watch.folded = true;
                    changed = true;
                }
                "error" => crate::trace(format!("watch page: {}", m["message"])),
                _ => {}
            }
        }
        // A new film keeps you tuned in and focused (one key per room); the party ending brings the tile back next time.
        if url.is_none() && self.watch.folded {
            self.watch.folded = false;
            changed = true;
        }
        if self.watch.ready {
            let text = json!({ "watch": self.watch_film().cloned().unwrap_or(Value::Null), "clockOffset": (self.hub_now() - chrono::Utc::now().timestamp_millis() as f64).round(), "deafened": self.deafened }).to_string();
            if self.watch.sent.as_ref() != Some(&text)
                && let Some(view) = &self.watch.view
            {
                view.eval(&format!("window.__set({text})"));
                self.watch.sent = Some(text);
            }
        }
        // Real viewer counts: the screens received and whether a player shows the party (use-shell-voice.ts).
        let party = self.watch.party && url.is_some();
        if self.watch.party_sent != Some(party) {
            self.watch.party_sent = Some(party);
            self.send_watching();
        }
        self.place_watch();
        if changed {
            cx.notify();
        }
    }

    /// The view over the window, drawing only the stage's box; the page told where it is.
    fn place_watch(&mut self) {
        let spot = self.watch.frame.take();
        let no_film = self.watch_film().is_none();
        let shown = !no_film && !self.watch.folded && !self.chat_covered();
        let Some(view) = self.watch.view.as_mut() else { return };
        match spot {
            Some((x, y, w, h)) if shown => {
                let (ww, wh) = view.parent_size();
                view.set_frame(0., 0., ww, wh);
                view.set_region(x, y, w, h);
                let rect = format!("{x}|{y}|{w}|{h}");
                if self.watch.ready && self.watch.rect.as_deref() != Some(rect.as_str()) {
                    view.eval(&format!("window.__setRect({x}, {y}, {w}, {h})"));
                    self.watch.rect = Some(rect);
                }
                view.set_hidden(false);
                self.watch.shown = true;
            }
            _ => {
                view.set_region(0., 0., 0., 0.);
                // A folded film keeps playing (as a tile in the grid does); only its box goes.
                view.eval("window.__setRect(0, 0, 0, 0)");
                self.watch.rect = None;
                self.watch.shown = false;
                if no_film {
                    view.set_hidden(true);
                }
            }
        }
    }

    pub(super) fn dev_watch_shot(&self, path: &str) {
        if let Some(view) = &self.watch.view {
            view.snapshot(path);
        }
    }

    /// The film's box over the stage (above the call bar), or its folded tile. Mounted once in stage.rs.
    pub(super) fn render_watch(&self, bar_height: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let w = self.watch_film()?;
        if self.chat_covered() {
            return None;
        }
        if !self.watch.folded {
            let frame = self.watch.frame.clone();
            return Some(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom(px(bar_height))
                    .child(gpui::canvas(|_, _, _| {}, move |bounds, _, _, _| frame.set(Some((f32::from(bounds.origin.x), f32::from(bounds.origin.y), f32::from(bounds.size.width), f32::from(bounds.size.height))))).absolute().top_0().left_0().size_full())
                    .into_any_element(),
            );
        }
        // `.video-hidden-placeholder`: the film's small tile, to bring it back.
        let title = w["title"].as_str().filter(|t| !t.is_empty()).unwrap_or("Video Stream").to_string();
        Some(
            div().absolute().top(px(12.)).left_0().right_0().flex().justify_center().child(
                div()
                    .id("watch-tile")
                    .h(px(34.))
                    .px(px(14.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(Theme::line())
                    .bg(rgb(0x14130f))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xe6e0d4))
                    .cursor_pointer()
                    .child(ui::icon("film", 16., rgb(0xe6e0d4)))
                    .child(title)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.watch.folded = false;
                        cx.notify();
                    })),
            )
            .into_any_element(),
        )
    }
}
