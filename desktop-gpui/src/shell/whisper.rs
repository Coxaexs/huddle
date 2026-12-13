//! Whispering in a call (use-voice.ts whisper*, voice-stage stage-body.tsx).
//!
//! Hold a person's ear (or the whisper key from Settings → Voice & Video) and only they hear your
//! microphone; tap the ear to keep whispering until you stop, tap more ears to add people. The media
//! server enforces it (voice.rs `VoiceCmd::Whisper`): everybody else is never sent the microphone.
//! The restriction goes in first and the microphone opens only after, never the other way round.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, rgb, rgba, AnyElement, Context, FontWeight, Hsla};
use serde_json::{json, Value};

use super::{Shell, VoiceCmd};
use crate::theme::Theme;
use crate::ui;

/// MAX_WHISPER_TARGETS: a whisper reaches this many people at most.
const MAX_TARGETS: usize = 8;
/// The web's whisper colour (.tile-whisper.is-live, .whisper-banner).
const PURPLE: u32 = 0x8b7aa8;

#[derive(Default)]
pub(super) struct Whisper {
    /// The seat armed to be whispered to (a connection id): the one the key goes to.
    target: Option<String>,
    /// Whether the key or the ear is down.
    held: bool,
    /// Seats a tap left whispering until stopped.
    latched: Vec<String>,
    /// Seats the audio is confirmed restricted to; the microphone is open only while this is not empty.
    routed: Vec<String>,
    /// What the restriction was last set to, so a change is noticed.
    sent: Vec<String>,
    /// Bumped by every change; a delayed step of an older one stands down.
    epoch: u64,
    /// When the ear went down (a quick tap latches, a longer press is a hold).
    down_at: Option<Instant>,
    /// Seats whispering to us, by connection id.
    by: HashMap<String, Instant>,
}

impl Whisper {
    pub(super) fn open(&self) -> bool {
        !self.routed.is_empty()
    }

    pub(super) fn is_held(&self) -> bool {
        self.held
    }
}

impl Shell {
    /// Seats to whisper to right now: the latched ones plus the held one, only people still here.
    fn whisper_wanted(&self) -> Vec<String> {
        let Some(call) = self.call.as_ref() else { return Vec::new() };
        let here: Vec<&str> = self.rooms.get(&call.channel_id).map(|l| l.iter().map(|p| p.connection_id.as_str()).collect()).unwrap_or_default();
        let w = &self.extras.whisper;
        let mut out: Vec<String> = w.latched.clone();
        if w.held {
            if let Some(t) = &w.target {
                out.push(t.clone());
            }
        }
        out.retain(|c| here.contains(&c.as_str()));
        out.sort();
        out.dedup();
        out
    }

    fn whisper_identity(&self, connection: &str) -> Option<String> {
        let call = self.call.as_ref()?;
        let p = self.rooms.get(&call.channel_id)?.iter().find(|p| p.connection_id == connection)?;
        Some(format!("{}|{}", p.id, p.connection_id))
    }

    /// Reconciles the restriction with what is wanted: restrict first, open the microphone after, and on
    /// release close it first and lift the restriction after.
    fn whisper_sync(&mut self, cx: &mut Context<Self>) {
        let wanted = self.whisper_wanted();
        if wanted == self.extras.whisper.sent {
            return;
        }
        let previous = std::mem::replace(&mut self.extras.whisper.sent, wanted.clone());
        self.extras.whisper.epoch += 1;
        let epoch = self.extras.whisper.epoch;
        if wanted.is_empty() {
            // Close the microphone, tell the room, then lift the restriction a moment later.
            let was_routed = std::mem::take(&mut self.extras.whisper.routed);
            if !was_routed.is_empty() {
                self.hub.send(json!({ "t": "voice-whisper", "to": was_routed, "active": false }));
            }
            self.apply_mic();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                this.update(cx, |this, _| {
                    // Pressed again in the meantime: that whisper owns the restriction now.
                    if this.extras.whisper.epoch == epoch {
                        this.voice.send(VoiceCmd::Whisper(None));
                    }
                })
                .ok();
            })
            .detach();
            cx.notify();
            return;
        }
        let identities: Vec<String> = wanted.iter().filter_map(|c| self.whisper_identity(c)).collect();
        self.voice.send(VoiceCmd::Whisper(Some(identities)));
        // Whoever was routed before but no longer is hears nothing more of it.
        let dropped: Vec<String> = previous.into_iter().filter(|c| !wanted.contains(c)).collect();
        if !dropped.is_empty() && !self.extras.whisper.routed.is_empty() {
            self.hub.send(json!({ "t": "voice-whisper", "to": dropped, "active": false }));
        }
        cx.spawn(async move |this, cx| {
            // Give the restriction a moment to reach the server before any sound leaves.
            cx.background_executor().timer(Duration::from_millis(120)).await;
            this.update(cx, |this, cx| {
                if this.extras.whisper.epoch != epoch {
                    return;
                }
                this.extras.whisper.routed = wanted.clone();
                this.hub.send(json!({ "t": "voice-whisper", "to": wanted, "active": true }));
                this.apply_mic();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// An ear pressed down: whisper to that seat while it is held.
    pub(super) fn whisper_start(&mut self, connection: &str, cx: &mut Context<Self>) {
        let w = &mut self.extras.whisper;
        w.target = Some(connection.to_string());
        w.held = true;
        w.down_at = Some(Instant::now());
        self.whisper_sync(cx);
    }

    /// The ear let go: a quick tap leaves the whisper running, a longer press ends it.
    pub(super) fn whisper_release(&mut self, connection: &str, cx: &mut Context<Self>) {
        let quick = self.extras.whisper.down_at.take().is_some_and(|t| t.elapsed() < Duration::from_millis(350));
        if quick {
            self.whisper_latch(connection, cx);
        } else {
            self.whisper_end(cx);
        }
    }

    /// Keeps whispering to a seat after the finger lifts; the same call again takes it back out.
    pub(super) fn whisper_latch(&mut self, connection: &str, cx: &mut Context<Self>) {
        let w = &mut self.extras.whisper;
        w.held = false;
        w.target = Some(connection.to_string());
        if let Some(i) = w.latched.iter().position(|c| c == connection) {
            w.latched.remove(i);
        } else if w.latched.len() < MAX_TARGETS {
            w.latched.push(connection.to_string());
        }
        self.whisper_sync(cx);
    }

    pub(super) fn whisper_end(&mut self, cx: &mut Context<Self>) {
        self.extras.whisper.held = false;
        self.whisper_sync(cx);
    }

    /// Ends any whisper, held or latched.
    pub(super) fn whisper_stop(&mut self, cx: &mut Context<Self>) {
        self.extras.whisper.held = false;
        self.extras.whisper.latched.clear();
        self.whisper_sync(cx);
    }

    /// The whisper key from Settings went down or up: whispers to the seat armed last.
    pub(super) fn whisper_key(&mut self, down: bool, cx: &mut Context<Self>) {
        if self.call.is_none() {
            return;
        }
        if down && self.extras.whisper.target.is_none() {
            // Nobody picked yet: the first other person in the room.
            let first = self.call.as_ref().and_then(|c| self.rooms.get(&c.channel_id)).and_then(|l| l.iter().find(|p| p.id != self.me.id && !p.bot).map(|p| p.connection_id.clone()));
            self.extras.whisper.target = first;
        }
        if self.extras.whisper.held == down {
            return;
        }
        self.extras.whisper.held = down;
        self.whisper_sync(cx);
    }

    /// Whether a box other than the window itself has the keyboard (the whisper key is a letter, and
    /// typing in a box never counts).
    pub(super) fn typing_in_box(&self, window: &gpui::Window, cx: &gpui::App) -> bool {
        window.focused(cx).is_some_and(|f| f != self.focus)
    }

    /// Leaving the call ends whatever whisper was running, with nothing left to wait for.
    pub(super) fn whisper_reset(&mut self) {
        self.extras.whisper = Whisper::default();
    }

    /// The hub says a seat started or stopped whispering to us.
    pub(super) fn on_voice_whisper(&mut self, value: &Value, cx: &mut Context<Self>) {
        let Some(from) = value["from"].as_str() else { return };
        if value["active"].as_bool().unwrap_or(false) {
            self.extras.whisper.by.insert(from.to_string(), Instant::now());
        } else {
            self.extras.whisper.by.remove(from);
        }
        cx.notify();
    }

    /// Whether a seat is whispering to us now (the "Whispering to you" badge).
    pub(super) fn whispered_by(&self, connection: &str) -> bool {
        self.extras.whisper.by.contains_key(connection)
    }

    /// The ear on a tile (`.tile-whisper`): hold to whisper, tap to keep going.
    pub(super) fn whisper_ear(&self, connection: &str, cx: &mut Context<Self>) -> AnyElement {
        let live = self.extras.whisper.routed.iter().any(|c| c == connection);
        let latched = self.extras.whisper.latched.iter().any(|c| c == connection);
        let on = live || latched;
        let conn_down = connection.to_string();
        let conn_up = connection.to_string();
        let ended_on_down = std::rc::Rc::new(std::cell::Cell::new(false));
        let ended = ended_on_down.clone();
        div()
            .id(gpui::SharedString::from(format!("whisper-{connection}")))
            .ml(px(6.))
            .px(px(6.))
            .py(px(3.))
            .rounded_full()
            .border_1()
            .border_color(if on { rgb(PURPLE) } else { rgba(0xffffff4d) })
            .bg(if on { rgb(PURPLE) } else { rgba(0x00000000) })
            .opacity(if on { 1. } else { 0.7 })
            .hover(|d| d.opacity(1.))
            .cursor_pointer()
            .tooltip(ui::tooltip("Hold to whisper, or tap to keep whispering (tap more people to whisper to them together): only they hear you"))
            .child(ui::icon("ear", 14., if on { Hsla::from(rgb(0xffffff)) } else { Theme::ink().into() }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    // Tapping the one you are already whispering to ends it.
                    let already = this.extras.whisper.latched.iter().any(|c| *c == conn_down);
                    ended.set(already);
                    if already {
                        this.whisper_latch(&conn_down, cx);
                    } else {
                        this.whisper_start(&conn_down, cx);
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if ended_on_down.replace(false) {
                        return;
                    }
                    this.whisper_release(&conn_up, cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    /// `.whisper-banner`: who you are whispering to, with a way out.
    pub(super) fn render_whisper_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let w = &self.extras.whisper;
        let ids = if !w.routed.is_empty() { &w.routed } else { &w.latched };
        if ids.is_empty() {
            return None;
        }
        let call = self.call.as_ref()?;
        let people = self.rooms.get(&call.channel_id)?;
        let names: Vec<String> = ids.iter().map(|id| people.iter().find(|p| p.connection_id == *id).map(|p| p.name().to_string()).unwrap_or_else(|| "someone".into())).collect();
        let list = match names.len() {
            0 | 1 => names.join(""),
            2 => names.join(" and "),
            n => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
        };
        let more = if w.latched.is_empty() { "" } else { " Tap more ears to add people." };
        Some(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .mt(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .pl(px(12.))
                        .pr(px(8.))
                        .py(px(6.))
                        .rounded_full()
                        .bg(rgb(PURPLE))
                        .text_color(rgb(0xffffff))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .shadow(vec![gpui::BoxShadow { color: rgba(0x0000004d).into(), offset: gpui::point(px(0.), px(2.)), blur_radius: px(10.), spread_radius: px(0.) }])
                        .child(ui::icon("ear", 15., Hsla::from(rgb(0xffffff))))
                        .child(div().child("Whispering to ").child(div().font_weight(FontWeight::BOLD).child(list)).child(format!(": nobody else hears you.{more}")).flex().gap(px(0.)))
                        .child(
                            div()
                                .id("whisper-stop")
                                .px(px(10.))
                                .py(px(4.))
                                .rounded_full()
                                .bg(rgba(0x0000004d))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .child("Stop whispering")
                                .on_click(cx.listener(|this, _, _, cx| this.whisper_stop(cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
