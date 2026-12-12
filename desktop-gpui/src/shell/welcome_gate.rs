//! WelcomeGate (components/server-welcome.tsx): what a newcomer sees the first time they open a server
//! with a welcome screen: the rules, the intro form, the role picker, "Leave server" / "Submit and join".
//! Like the web, it asks GET /api/servers/<id>/welcome once per server per session (`welcomeChecked`),
//! never for the server's owner, and only shows when the answer says `pending`.

use std::collections::HashSet;

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, Subscription, Window, div, prelude::*, px, rgb};
use serde_json::{Map, Value, json};

use super::Shell;
use super::role_picker::{PickTarget, discord_btn, pickable_roles, render_pick_list};
use crate::i18n::{Upper, t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::textarea::TextArea;
use crate::theme::Theme;

enum FieldInput {
    Line(Entity<TextInput>),
    Long(Entity<TextArea>),
}

struct GateField {
    id: String,
    label: String,
    required: bool,
    date: bool,
    input: FieldInput,
}

pub(super) struct WelcomeGate {
    server_id: String,
    server_name: String,
    rules: String,
    fields: Vec<GateField>,
    picked: HashSet<String>,
    error: String,
    sending: bool,
    _subs: Vec<Subscription>,
}

#[derive(Default)]
pub(super) struct WelcomeState {
    /// welcomeChecked: servers already asked this session.
    checked: HashSet<String>,
    /// The server a GET is out for.
    asking: Option<String>,
    gate: Option<WelcomeGate>,
}

impl WelcomeGate {
    fn answer(&self, field: &GateField, cx: &gpui::App) -> String {
        match &field.input {
            FieldInput::Line(i) => {
                let text = i.read(cx).text();
                if field.date { iso_date(&text) } else { text }
            }
            FieldInput::Long(a) => a.read(cx).value(),
        }
    }

    /// `missing`: a required question with nothing (or only spaces) in it.
    fn missing(&self, cx: &gpui::App) -> bool {
        self.fields.iter().any(|f| f.required && self.answer(f, cx).trim().is_empty())
    }
}

/// The date box takes dd.mm.yyyy (or yyyy-mm-dd); the API wants yyyy-mm-dd.
fn iso_date(text: &str) -> String {
    let t = text.trim();
    let parts: Vec<&str> = t.split(['.', '/', '-']).collect();
    if parts.len() == 3 {
        if parts[0].len() == 4 {
            return format!("{}-{:0>2}-{:0>2}", parts[0], parts[1], parts[2]);
        }
        if parts[2].len() == 4 {
            return format!("{}-{:0>2}-{:0>2}", parts[2], parts[1], parts[0]);
        }
    }
    t.to_string()
}

impl Shell {
    /// chat-overlays.tsx `welcomePending`: a server that is not yours is open and its welcome
    /// screen has not been checked yet (other prompts wait for it).
    pub(super) fn welcome_pending(&self) -> bool {
        !self.home && self.server().is_some_and(|s| s.owner_id.as_deref() != Some(self.me.id.as_str()) && !self.welcome.checked.contains(&s.id))
    }

    /// Called every frame: the first time a server (not yours, not home) is open, ask whether its
    /// welcome screen is waiting for you.
    pub(super) fn welcome_tick(&mut self, cx: &mut Context<Self>) {
        if self.home {
            return;
        }
        let Some(server) = self.server().cloned() else { return };
        // A gate for another server goes away (the web unmounts it, so it asks again on return).
        if self.welcome.gate.as_ref().is_some_and(|g| g.server_id != server.id) {
            self.welcome.gate = None;
        }
        let forced = std::env::var_os("HOFFLE_DEV_WELCOME").is_some();
        if server.owner_id.as_deref() == Some(self.me.id.as_str()) && !forced {
            return;
        }
        if self.welcome.checked.contains(&server.id) || self.welcome.asking.as_deref() == Some(&server.id) || self.welcome.gate.is_some() {
            return;
        }
        self.welcome.asking = Some(server.id.clone());
        let client = self.client.clone();
        let path = format!("/api/servers/{}/welcome", url::form_urlencoded::byte_serialize(server.id.as_bytes()).collect::<String>());
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
            this.update(cx, |this, cx| {
                this.welcome.asking = None;
                let pending = result.as_ref().ok().and_then(|v| v.get("pending")).and_then(Value::as_bool).unwrap_or(false) || (forced && result.is_ok());
                match result {
                    Ok(v) if pending && this.server().is_some_and(|s| s.id == server.id) => this.open_welcome_gate(&server.id, &server.name, &v["welcome"], cx),
                    _ => {
                        this.welcome.checked.insert(server.id.clone());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_welcome_gate(&mut self, server_id: &str, server_name: &str, config: &Value, cx: &mut Context<Self>) {
        let mut subs = Vec::new();
        let mut fields = Vec::new();
        for f in config["fields"].as_array().cloned().unwrap_or_default() {
            let kind = f["type"].as_str().unwrap_or("text").to_string();
            let look = Look { size: 14., line_height: 21., height: 21., color: gpui::white(), placeholder: Hsla::from(gpui::white()).opacity(0.4) };
            let input = if kind == "long" {
                let area = cx.new(|cx| TextArea::new("", cx).text(14., 21.).color(gpui::white()).min_height(63.).enter_newline());
                subs.push(cx.subscribe(&area, |_, _, _, cx| cx.notify()));
                FieldInput::Long(area)
            } else {
                let placeholder = if kind == "date" { "gg.aa.yyyy" } else { "" };
                let line = cx.new(|cx| TextInput::new(placeholder, cx).look(look));
                subs.push(cx.subscribe(&line, |this, _, event, cx| match event {
                    InputEvent::Submit => this.accept_welcome(cx),
                    _ => cx.notify(),
                }));
                FieldInput::Line(line)
            };
            fields.push(GateField { id: f["id"].as_str().unwrap_or_default().to_string(), label: f["label"].as_str().unwrap_or_default().to_string(), required: f["required"].as_bool().unwrap_or(false), date: kind == "date", input });
        }
        self.welcome.gate = Some(WelcomeGate {
            server_id: server_id.to_string(),
            server_name: server_name.to_string(),
            rules: config["rules"].as_str().unwrap_or_default().to_string(),
            fields,
            picked: HashSet::new(),
            error: String::new(),
            sending: false,
            _subs: subs,
        });
    }

    pub(super) fn toggle_gate_pick(&mut self, role_id: String, cx: &mut Context<Self>) {
        if let Some(g) = self.welcome.gate.as_mut()
            && !g.picked.remove(&role_id)
        {
            g.picked.insert(role_id);
        }
        cx.notify();
    }

    /// accept(): POST the answers and the picked roles; then the gate is done.
    fn accept_welcome(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.welcome.gate.as_mut() else { return };
        if g.sending || g.missing(cx) {
            return;
        }
        g.sending = true;
        g.error.clear();
        let mut answers = Map::new();
        for f in &g.fields {
            let value = g.answer(f, cx);
            if !value.is_empty() {
                answers.insert(f.id.clone(), Value::String(value));
            }
        }
        let mut roles: Vec<String> = g.picked.iter().cloned().collect();
        roles.sort();
        let server_id = g.server_id.clone();
        let path = format!("/api/servers/{}/welcome", url::form_urlencoded::byte_serialize(server_id.as_bytes()).collect::<String>());
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let body = json!({ "answers": answers, "roles": roles });
            let result = cx.background_executor().spawn(async move { client.settings_post(&path, body) }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.welcome.checked.insert(server_id.clone());
                        this.welcome.gate = None;
                        // The picked roles are on the server now.
                        this.load_servers(cx);
                    }
                    Err(e) => {
                        if let Some(g) = this.welcome.gate.as_mut() {
                            g.sending = false;
                            let msg = e.to_string();
                            g.error = if msg.is_empty() { t("welcome.gateFailed") } else { msg };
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

    /// onLeave: checked, then leave the server.
    fn leave_from_gate(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.welcome.gate.take() else { return };
        self.welcome.checked.insert(g.server_id.clone());
        self.leave_server(g.server_id, cx);
    }

    pub(super) fn render_welcome_gate(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let g = self.welcome.gate.as_ref()?;
        if self.home || self.server().is_none_or(|s| s.id != g.server_id) {
            return None;
        }
        let server = self.server()?;
        let ink: Hsla = Theme::ink().into();
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let card_w = (vw - 32.).min(520.);
        let inner = card_w - 42.;
        let h3 = |text: String| div().mt(px(16.)).mb(px(8.)).text_size(px(12.)).line_height(px(18.)).text_color(ink.opacity(0.7)).child(text.upper());
        let (backdrop, card) = Self::dialog_shell("welcome-backdrop", "welcome-gate", card_w, vh - 48., None, cx);
        let mut card = card.child(div().mb(px(12.)).text_size(px(16.)).line_height(px(24.)).text_color(ink).child(tv("welcome.gateTitle", &[("server", &g.server_name)])));
        if !g.rules.trim().is_empty() {
            card = card.child(h3(t("welcome.rules"))).child(div().px(px(12.)).py(px(10.)).rounded(px(8.)).bg(Hsla { h: 0., s: 0., l: 0.498, a: 0.1 }).text_size(px(16.)).line_height(px(24.)).text_color(ink).child(g.rules.clone()));
        }
        if !g.fields.is_empty() {
            card = card.child(h3(t("welcome.gateIntro")));
            for f in &g.fields {
                let boxed = |child: AnyElement, h: Option<f32>| {
                    let b = div().px(px(12.)).py(px(10.)).rounded(px(6.)).bg(rgb(0x1e1f22)).border_1().border_color(Hsla::from(gpui::white()).opacity(0.08)).flex().items_center().child(div().flex_1().min_w_0().child(child));
                    match h {
                        Some(h) => b.h(px(h)).items_start(),
                        None => b.h(px(43.)),
                    }
                };
                let input: AnyElement = match &f.input {
                    FieldInput::Line(i) => boxed(i.clone().into_any_element(), None).into_any_element(),
                    FieldInput::Long(a) => boxed(a.clone().into_any_element(), Some(85.)).into_any_element(),
                };
                card = card.child(
                    div()
                        .mb(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(13.)).line_height(px(19.5)).text_color(ink).child(format!("{}{}", f.label, if f.required { " *" } else { "" })))
                        .child(input),
                );
            }
        }
        if !pickable_roles(&server.roles).is_empty() {
            card = card.child(h3(t("rolePicker.title"))).child(render_pick_list(&server.roles, &g.picked, inner, PickTarget::Gate, cx)).child(div().my(px(8.)).text_size(px(13.)).line_height(px(19.5)).text_color(ink.opacity(0.75)).child(t("rolePicker.later")));
        }
        if !g.error.is_empty() {
            card = card.child(div().text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0xf23f43)).child(g.error.clone()));
        }
        let missing = g.missing(cx);
        let sending = g.sending;
        let submit = discord_btn("welcome-submit", t(if g.fields.is_empty() { "welcome.gateAgree" } else { "welcome.gateSubmit" }), true);
        let submit = if missing || sending { submit.cursor_default() } else { submit.on_click(cx.listener(|this, _, _, cx| this.accept_welcome(cx))) };
        card = card.child(
            div()
                .mt(px(16.))
                .flex()
                .justify_between()
                .gap(px(8.))
                .child(discord_btn("welcome-leave", t("welcome.gateLeave"), false).on_click(cx.listener(|this, _, _, cx| this.leave_from_gate(cx))))
                .child(submit),
        );
        let _ = FontWeight::NORMAL;
        Some(backdrop.child(card).into_any_element())
    }
}
