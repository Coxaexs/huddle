//! EmailPrompt (components/email-prompt.tsx): asks an account without an email to add one. The
//! address only sticks once the code mailed to it is typed back; "Skip for now" stops the prompt.
//! GET/POST /api/settings/email, POST /api/settings/email/verify, POST /api/settings/email-prompt.

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, Subscription, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{Upper, t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::{DISPLAY_FONT, Theme};

pub(super) struct Email {
    email: Entity<TextInput>,
    password: Entity<TextInput>,
    code: Entity<TextInput>,
    /// The address a code was mailed to, once one was.
    pending: Option<String>,
    error: String,
    busy: bool,
    _subs: Vec<Subscription>,
}

/// accountIsNew: made less than a day ago, too soon to ask.
fn account_is_new(created_at: &str) -> bool {
    crate::model::parse_time(created_at).is_some_and(|made| (chrono::Utc::now() - made).num_milliseconds() < 86_400_000)
}

fn field(placeholder: String, masked: bool, cx: &mut Context<Shell>) -> Entity<TextInput> {
    cx.new(|cx| {
        let input = TextInput::new(placeholder, cx).look(Look { size: 16., line_height: 24., height: 24., color: gpui::white(), placeholder: rgb(0x757575).into() });
        if masked { input.masked() } else { input }
    })
}

impl Shell {
    /// Whether the web would show the prompt now (chat-overlays.tsx).
    fn email_prompt_wanted(&self) -> bool {
        !self.me.id.is_empty()
            && self.me.email.as_deref().is_none_or(str::is_empty)
            && !self.me.is_guest
            && !self.me.email_prompt_skipped
            && !account_is_new(&self.me.created_at)
            && !self.prompts.email_done
            && self.directory.is_none()
            && self.confirm.is_none()
            && self.tutorial.is_none()
            && !self.welcome_pending()
    }

    pub(super) fn email_prompt_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompts.email.is_none() && self.email_prompt_wanted() {
            self.open_email_prompt(None, window, cx);
        }
    }

    fn open_email_prompt(&mut self, pending: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let email = field(t("emailPrompt.placeholder"), false, cx);
        let password = field(String::new(), true, cx);
        let code = field("123456".into(), false, cx);
        let subs = vec![
            cx.subscribe_in(&email, window, |this, _, event, window, cx| {
                if let InputEvent::Submit = event {
                    this.submit_email(window, cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&password, window, |this, _, event, window, cx| {
                if let InputEvent::Submit = event {
                    this.submit_email(window, cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&code, window, |this, input, event, window, cx| match event {
                InputEvent::Changed => {
                    // `.replace(/\D/g, "").slice(0, 6)`
                    let text = input.read(cx).text();
                    let clean: String = text.chars().filter(char::is_ascii_digit).take(6).collect();
                    if clean != text {
                        input.update(cx, |input, cx| input.set_text(clean, cx));
                    }
                    cx.notify();
                }
                InputEvent::Submit => this.submit_email(window, cx),
                InputEvent::Escape => {}
            }),
        ];
        let asking = pending.is_none();
        window.focus(&gpui::Focusable::focus_handle(if asking { &email } else { &code }, cx));
        self.prompts.email = Some(Email { email, password, code, pending, error: String::new(), busy: false, _subs: subs });
        if asking {
            // The server may already hold an address waiting for its code.
            let client = self.client.clone();
            cx.spawn(async move |this, cx| {
                let found = cx.background_executor().spawn(async move { client.settings_get("/api/settings/email") }).await;
                this.update(cx, |this, cx| {
                    if let (Ok(data), Some(prompt)) = (found, this.prompts.email.as_mut())
                        && let Some(address) = data.get("pending").and_then(Value::as_str)
                    {
                        prompt.pending = Some(address.to_string());
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// Development: HOFFLE_DEV_PROMPT=email opens it, email:code in its "check your mail" step.
    pub(super) fn dev_email(&mut self, arg: &str, window: &mut Window, cx: &mut Context<Self>) {
        let pending = (arg == "code").then(|| "qa@example.com".to_string());
        self.open_email_prompt(pending, window, cx);
    }

    /// `save`: sends the address and password, or verifies the code.
    fn submit_email(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.prompts.email.as_mut() else { return };
        if prompt.busy {
            return;
        }
        let (email, password, code) = (prompt.email.read(cx).text(), prompt.password.read(cx).text(), prompt.code.read(cx).text());
        // The button is disabled until these hold.
        let ready = if prompt.pending.is_some() { code.chars().count() == 6 } else { !email.is_empty() && !password.is_empty() };
        if !ready {
            return;
        }
        prompt.error.clear();
        prompt.busy = true;
        let verifying = prompt.pending.is_some();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if verifying {
                        client.settings_post("/api/settings/email/verify", json!({ "code": code }))
                    } else {
                        client.settings_post("/api/settings/email", json!({ "email": email, "password": password }))
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                let Some(prompt) = this.prompts.email.as_mut() else { return };
                prompt.busy = false;
                match result {
                    Ok(data) if verifying => {
                        this.take_user(&data);
                        this.prompts.email = None;
                        this.prompts.email_done = true;
                    }
                    Ok(data) => {
                        prompt.password.update(cx, |p, cx| p.clear(cx));
                        prompt.code.update(cx, |p, cx| p.clear(cx));
                        prompt.pending = data.get("pending").and_then(Value::as_str).map(str::to_string);
                    }
                    Err(error) => prompt.error = if error.to_string().is_empty() { t("emailPrompt.saveFailed") } else { error.to_string() },
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `skip`: "Skip for now" stops the prompt for good.
    fn skip_email(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = self.prompts.email.as_mut() else { return };
        if prompt.busy {
            return;
        }
        prompt.error.clear();
        prompt.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/settings/email-prompt", json!({})) }).await;
            this.update(cx, |this, cx| {
                let Some(prompt) = this.prompts.email.as_mut() else { return };
                prompt.busy = false;
                match result {
                    Ok(data) => {
                        this.take_user(&data);
                        this.me.email_prompt_skipped = true;
                        this.prompts.email = None;
                        this.prompts.email_done = true;
                    }
                    Err(error) => prompt.error = if error.to_string().is_empty() { t("gate.failed") } else { error.to_string() },
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `onUser(data.user)`: what the prompt changed on the account.
    fn take_user(&mut self, data: &Value) {
        if let Some(user) = data.get("user").and_then(|u| serde_json::from_value::<crate::model::User>(u.clone()).ok()) {
            self.me.email = user.email;
            self.me.email_prompt_skipped = user.email_prompt_skipped;
        }
    }

    pub(super) fn render_email_prompt(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.prompts.email.as_ref()?;
        let lavender: Hsla = Theme::lavender().into();
        let on_accent: Hsla = Theme::on_accent().into();
        let pending = prompt.pending.is_some();

        let label = |text: String, first: bool| div().when(!first, |d| d.mt(px(16.))).mb(px(8.)).text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::EXTRA_BOLD).text_color(rgb(0xc9cad2)).child(text.upper());
        let boxed = |input: &Entity<TextInput>, window: &Window, cx: &mut Context<Self>| {
            let focused = gpui::Focusable::focus_handle(input, cx).is_focused(window);
            div()
                .h(px(48.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(12.))
                .bg(rgb(0x17181e))
                .border_1()
                .border_color(if focused { lavender } else { rgb(0x4b4d5b).into() })
                .when(focused, |d| d.shadow(vec![gpui::BoxShadow { color: lavender.opacity(0.32), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(3.) }]))
                .child(div().flex_1().child(input.clone()))
        };

        // The words in the heading and paragraph.
        let (title, lead): (String, AnyElement) = match &prompt.pending {
            Some(address) => {
                let text = tv("emailPrompt.codeSent", &[("email", address)]);
                let at = text.find(address.as_str()).unwrap_or(0);
                let bold = gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() };
                (t("emailPrompt.checkMail"), gpui::StyledText::new(text.clone()).with_highlights(vec![(at..at + address.len(), bold)]).into_any_element())
            }
            None => (t("emailPrompt.title"), t("emailPrompt.about").into_any_element()),
        };

        let primary = |id: &'static str, text: String, enabled: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .mt(px(14.))
                .h(px(48.))
                .w_full()
                .rounded(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(16.))
                .line_height(px(24.))
                .font_weight(FontWeight::EXTRA_BOLD)
                .bg(if enabled { lavender } else { rgb(0x2c2d37).into() })
                .text_color(if enabled { on_accent } else { rgb(0x8b8e9b).into() })
                .when(enabled, |d| d.cursor_pointer().on_click(cx.listener(|this, _, window, cx| this.submit_email(window, cx))))
                .child(text)
        };
        let switch = |id: &'static str, text: String, cx: &mut Context<Self>, act: fn(&mut Shell, &mut Context<Shell>)| {
            let busy = prompt.busy;
            div()
                .id(id)
                .mt(px(14.))
                .h(px(48.))
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .line_height(px(19.5))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(rgb(0xaaaeba))
                .underline()
                .when(!busy, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| act(this, cx))))
                .child(text)
        };

        let busy_label = || t("gate.busy");
        let mut card = div()
            .id("em-card")
            .w(px(420.))
            .p(px(32.))
            .rounded(px(24.))
            .bg(rgb(0x202129))
            .border_1()
            .border_color(rgb(0x41434f))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.45), offset: gpui::point(px(0.), px(28.)), blur_radius: px(90.), spread_radius: px(0.) }])
            .text_color(rgb(0xf5f3ee))
            .flex()
            .flex_col()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // `.username-mark`
            .child(div().size(px(48.)).mb(px(22.)).rounded(px(15.)).bg(lavender).flex().items_center().justify_center().font_family(DISPLAY_FONT).italic().text_size(px(34.)).text_color(on_accent).child("h"))
            .child(ui_eyebrow(window, t("emailPrompt.eyebrow"), lavender))
            .child(div().mt(px(4.)).mb(px(8.)).font_family(DISPLAY_FONT).text_size(px(31.)).line_height(px(32.55)).text_color(rgb(0xf5f3ee)).child(title))
            .child(div().mb(px(24.)).text_size(px(16.)).line_height(px(24.)).text_color(rgb(0xaaaeba)).child(lead));

        if pending {
            card = card.child(label(t("gate.label.code"), true)).child(boxed(&prompt.code, window, cx));
        } else {
            card = card
                .child(label(t("auth.email"), true))
                .child(boxed(&prompt.email, window, cx))
                .child(label(t("security.passwordToConfirm"), false))
                .child(boxed(&prompt.password, window, cx));
        }
        if !prompt.error.is_empty() {
            // `.auth-error`
            card = card.child(div().mt(px(12.)).px(px(12.)).py(px(10.)).rounded(px(10.)).bg(rgba(0xef6b581a)).text_color(rgb(0xef6b58)).text_size(px(13.)).line_height(px(18.2)).child(prompt.error.clone()));
        }
        if pending {
            let ready = !prompt.busy && prompt.code.read(cx).text().chars().count() == 6;
            card = card
                .child(primary("em-save", if prompt.busy { busy_label() } else { t("emailPrompt.verify") }, ready, cx))
                .child(switch("em-another", t("emailPrompt.another"), cx, |this, cx| {
                    if let Some(p) = this.prompts.email.as_mut() {
                        p.pending = None;
                        p.error.clear();
                        cx.notify();
                    }
                }));
        } else {
            let ready = !prompt.busy && !prompt.email.read(cx).text().is_empty() && !prompt.password.read(cx).text().is_empty();
            card = card.child(primary("em-save", if prompt.busy { busy_label() } else { t("emailPrompt.sendCode") }, ready, cx));
        }
        card = card.child(switch("em-skip", t("emailPrompt.skip"), cx, |this, cx| this.skip_email(cx)));

        // `.username-gate`: not closable by a click outside.
        Some(
            div()
                .id("em-gate")
                .absolute()
                .inset_0()
                .bg(rgba(0x0b0c11d1))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(card)
                .into_any_element(),
        )
    }
}

/// `.eyebrow` in the sign-in card: 9px, 800, uppercase, 0.12em, in the accent.
fn ui_eyebrow(window: &Window, text: String, color: Hsla) -> impl IntoElement {
    crate::ui::tracked(window, &text.upper(), 9., FontWeight::EXTRA_BOLD, 1.08, 13.5, 354.).text_color(color)
}
