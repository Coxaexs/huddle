//! What ChatShell layers over the page that is not a menu: the edit history, Follow channel, the
//! add-an-email prompt, the "new audio device" offer, the session-notes banner and the connection
//! banner. Each lives in its own file (edit_history, follow_channel, email_prompt, device_prompt,
//! banners); this holds the state they share, the page-level backdrop and the glue to `Shell`.

use std::collections::HashMap;

use gpui::{AnyElement, Context, Stateful, Window, div, prelude::*, rgba};
use serde_json::Value;

use super::Shell;

// The guest bar and save card (guest_banner.rs) and the update banner (update_banner.rs).
#[path = "guest_banner.rs"]
mod guest_banner;
#[path = "update_banner.rs"]
mod update_banner;

#[derive(Default)]
pub(super) struct Prompts {
    pub edit: Option<super::edit_history::EditHistory>,
    pub follow: Option<super::follow_channel::Follow>,
    pub email: Option<super::email_prompt::Email>,
    pub e2ee: Option<super::e2ee::E2ee>,
    /// Skipped, or finished, this run: the prompt does not come back.
    pub email_done: bool,
    pub device: super::device_prompt::Device,
    /// SessionNotesState by voice channel id (hub: `ready.sessionNotes`, `session-notes`).
    pub notes: HashMap<String, Value>,
    pub notes_stopping: bool,
    pub net: super::banners::Net,
    pub guest: guest_banner::GuestBar,
    pub update: update_banner::Update,
    dev_done: bool,
    /// HOFFLE_DEV_PROMPT=follow-go:<channel>: press Follow once the list has loaded.
    dev_go: bool,
}

/// A dialog backdrop over the page (`.modal-backdrop` 0x0b0c11b8, `.custom-dialog-backdrop` 0x000000bf,
/// `.username-gate` 0x0b0c11d1; none blur here), its dialog centred, a click outside closes.
pub(super) fn backdrop(id: &'static str, color: u32, cx: &mut Context<Shell>, close: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .bg(rgba(color))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| close(this, cx)))
}

/// toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }).
pub(super) fn when(iso: Option<&str>) -> String {
    let Some(time) = iso.and_then(crate::model::parse_time) else { return String::new() };
    let local = time.with_timezone(&chrono::Local);
    let locale = std::env::var("HOFFLE_LOCALE").ok().or_else(sys_locale::get_locale).unwrap_or_default().replace('_', "-");
    let (chrono_locale, pattern) = match locale.split('-').next().unwrap_or("en") {
        "tr" => (chrono::Locale::tr_TR, "%-d %b %-H:%M"),
        "de" => (chrono::Locale::de_DE, "%-d. %b, %-H:%M"),
        "fr" => (chrono::Locale::fr_FR, "%-d %b, %-H:%M"),
        "es" => (chrono::Locale::es_ES, "%-d %b, %-H:%M"),
        "pt" => (chrono::Locale::pt_BR, "%-d de %b, %-H:%M"),
        "nl" => (chrono::Locale::nl_NL, "%-d %b %-H:%M"),
        _ => (chrono::Locale::en_US, "%b %-d, %-I:%M %p"),
    };
    local.format_localized(pattern, chrono_locale).to_string()
}

impl Shell {
    pub(super) fn render_prompts(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        out.extend(self.render_session_notes(window, cx));
        out.extend(self.render_edit_history(window, cx));
        out.extend(self.render_follow_channel(window, cx));
        out.extend(self.render_email_prompt(window, cx));
        out.extend(self.render_e2ee_dialog(window, cx));
        out.extend(self.render_device_prompt(cx));
        out.extend(self.render_connection_banner());
        out.extend(self.render_update_banner(cx));
        out.extend(self.render_guest_bar(window, cx));
        out
    }

    /// Escape closes the topmost of these (each listens for it on the web). True when one did.
    pub(super) fn prompts_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.e2ee_escape(cx) {
            return true;
        }
        if self.prompts.edit.take().is_some() || self.prompts.follow.take().is_some() {
            window.focus(&gpui::Focusable::focus_handle(&self.composer, cx));
            cx.notify();
            return true;
        }
        false
    }

    /// Once per frame, from `render`: opens what should be open, and the development hooks.
    pub(super) fn prompts_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.email_prompt_tick(window, cx);
        self.e2ee_tick(cx);
        self.device_prompt_tick(cx);
        self.banners_tick(cx);
        self.update_tick(cx);
        if self.prompts.dev_go && self.prompts.follow.as_ref().is_some_and(|f| f.loaded()) {
            self.prompts.dev_go = false;
            self.submit_follow(cx);
        }
        if self.prompts.dev_done {
            return;
        }
        let Ok(spec) = std::env::var("HOFFLE_DEV_PROMPT") else { return };
        let (which, arg) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
        // Everything below wants the first channel loaded.
        if !self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c)) {
            return;
        }
        self.prompts.dev_done = true;
        match which {
            "edit" => self.open_edit_history(arg.to_string(), cx),
            "follow" | "follow-go" => {
                self.prompts.dev_go = which == "follow-go";
                let name = self.channel_by_id(arg).map(|c| c.name.clone()).unwrap_or_default();
                self.open_follow(arg.to_string(), name, cx);
            }
            "email" => self.dev_email(arg, window, cx),
            "device" => self.dev_device(arg, cx),
            "net" => self.prompts.net.dev = Some(arg.to_string()),
            // HOFFLE_DEV_PROMPT=guest opens the save card; update shows the "updated" offer.
            "guest" => self.guest_open(window, cx),
            "update" => self.prompts.update.found = true,
            "notes" => {
                let (room, by) = arg.split_once(',').unwrap_or((arg, "QA Friend"));
                self.prompts.notes.insert(room.to_string(), serde_json::json!({ "startedAt": 0, "startedBy": "qa-user-2", "startedByName": by, "postChannelId": "general" }));
            }
            _ => {}
        }
        cx.notify();
    }
}
