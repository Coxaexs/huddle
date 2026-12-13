//! /ic: speaking in character (hooks/chat-shell/use-shell-commands.ts, the IC pill in
//! chat/shell/composer.tsx, and `icChar` in use-shell-actions.ts). `/ic` alone switches in-character
//! mode on or off for the open channel, `/ic <text>` sends just that once. While it is on, what you
//! send goes out with your tabletop character's name and portrait (`asCharacter`). The character
//! sheets are the room's shared `characters`, read from the hub for the call you are in.

use std::collections::HashMap;

use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};
use serde_json::{Map, Value, json};

use super::Shell;
use crate::i18n::tv;
use crate::theme::Theme;
use crate::ui;

#[derive(Default)]
pub(super) struct IcMode {
    /// The call's room the sheets below belong to.
    room: Option<String>,
    characters: Map<String, Value>,
    /// icModeByChannel.
    on: HashMap<String, bool>,
}

impl Shell {
    /// The hub's `lounge-shared` (characters) and `lounge-state` (everything shared) for the call's room.
    pub(super) fn ic_on_event(&mut self, kind: &str, value: &Value) {
        let Some(room) = self.call.as_ref().map(|c| c.channel_id.clone()) else { return };
        if value["channelId"].as_str() != Some(room.as_str()) {
            return;
        }
        match kind {
            "lounge-shared" if value["key"].as_str() == Some("characters") => {
                self.ic.characters = value["value"].as_object().cloned().unwrap_or_default();
            }
            "lounge-state" if !value["shard"].as_bool().unwrap_or(false) => {
                self.ic.characters = value["shared"]["characters"].as_object().cloned().unwrap_or_default();
            }
            _ => return,
        }
        self.ic.room = Some(room);
    }

    /// Your character sheet in the call you are in: HOFFLE_DEV_IC=<name> stands in for one in tests.
    fn ic_sheet(&self) -> Option<Value> {
        if let Ok(name) = std::env::var("HOFFLE_DEV_IC") {
            return Some(json!({ "name": name }));
        }
        let room = self.call.as_ref().map(|c| &c.channel_id)?;
        if self.ic.room.as_ref() != Some(room) {
            return None;
        }
        self.ic.characters.get(&self.me.id).filter(|c| c["name"].as_str().is_some_and(|n| !n.is_empty())).cloned()
    }

    fn ic_is_on(&self) -> bool {
        std::env::var_os("HOFFLE_DEV_IC_ON").is_some() || self.channel_id.as_ref().is_some_and(|c| self.ic.on.get(c).copied().unwrap_or(false))
    }

    /// icChar for a send: the character to speak as, when in-character mode is on in a server channel.
    pub(super) fn ic_speaker(&self) -> Option<Value> {
        if self.home || !self.ic_is_on() {
            return None;
        }
        let sheet = self.ic_sheet()?;
        Some(json!({ "name": sheet["name"], "portraitUrl": sheet["portraitUrl"], "color": self.me.color }))
    }

    /// `/ic [message]`.
    pub(super) fn run_ic(&mut self, value: &str, cx: &mut Context<Self>) {
        self.pending_command = None;
        let Some(channel) = self.channel_id.clone().filter(|_| !self.home) else {
            self.set_notice("In-character messages belong to a server channel.", cx);
            return;
        };
        let Some(sheet) = self.ic_sheet() else {
            self.set_notice("Create a tabletop character first to speak in character.", cx);
            return;
        };
        let name = sheet["name"].as_str().unwrap_or_default().to_string();
        if value.is_empty() {
            let next = !self.ic.on.get(&channel).copied().unwrap_or(false);
            self.ic.on.insert(channel, next);
            self.set_notice(if next { format!("Speaking in character as {name}.") } else { format!("Stopped speaking in character as {name}.") }, cx);
            return;
        }
        let character = json!({ "name": name, "portraitUrl": sheet["portraitUrl"], "color": self.me.color });
        let (client, text) = (self.client.clone(), value.to_string());
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.send_as_character(&channel, &text, None, character) }).await;
            this.update(cx, |this, cx| {
                match result {
                    // The hub echoes it too; the copy is dropped as a duplicate.
                    Ok(message) => {
                        crate::sounds::msn("send");
                        this.add_message(message, cx)
                    }
                    Err(err) => {
                        crate::sounds::msn("error");
                        this.status = Some(format!("Not sent: {err}").into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The pill that switches it off again: only while in-character mode is on.
    pub(super) fn ic_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.home || !self.ic_is_on() {
            return None;
        }
        let name = self.ic_sheet()?["name"].as_str()?.to_string();
        Some(
            div()
                .id("tb-ic")
                .h(px(27.))
                .px(px(7.))
                .rounded(px(10.))
                .bg(Theme::lavender_soft())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(9.))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(Theme::lavender())
                .cursor_pointer()
                .tooltip(ui::tooltip(tv("composer.icToggleTitle", &[("name", name.as_str())])))
                .child(tv("composer.icPill", &[("name", name.as_str())]))
                .on_click(cx.listener(|this, _, _, cx| this.run_ic("", cx)))
                .into_any_element(),
        )
    }
}
