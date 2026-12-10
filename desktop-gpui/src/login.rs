//! Sign in. The web app's own sign-in page (auth-gate.tsx) runs over the window in a web view, so
//! creating an account (with its challenge), forgotten passwords, two-step codes and passkeys (in the
//! system browser, as the desktop app does) all work as on the web; once the page holds a session,
//! the app takes it and goes on natively. Where no web view can be made, a plain form: username and
//! password, then a code when two-factor is on.

use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton, Render,
    SharedString, Subscription, Window, div, prelude::*, px,
};

use crate::i18n::t;
use crate::api::{self, Client, LoginOutcome};
use crate::input::{InputEvent, TextInput};
use crate::model::User;
use crate::theme::Theme;

pub enum LoginEvent {
    SignedIn(Client, User),
}

pub struct LoginView {
    base: String,
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    code: Entity<TextInput>,
    ticket: Option<String>,
    client: Option<Client>,
    busy: bool,
    error: Option<SharedString>,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
    /// The web sign-in page, and whether a session it made is being checked.
    gate: Option<crate::webview::WebOverlay>,
    checking: bool,
}

impl EventEmitter<LoginEvent> for LoginView {}

/// The sign-up's note for the chat (welcome-tutorial.tsx FIRST_RUN_KEY: `{ invite, joined }`), taken
/// once by the chat, which opens the welcome tutorial.
static FIRST_RUN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn take_first_run() -> Option<String> {
    FIRST_RUN.lock().unwrap().take()
}

impl LoginView {
    pub fn new(base: String, username: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let user_input = cx.new(|cx| {
            let mut input = TextInput::new(t("account.username"), cx);
            if let Some(name) = &username {
                input.set_text(name.clone(), cx);
            }
            input
        });
        let password = cx.new(|cx| TextInput::new(t("account.password"), cx).masked());
        let code = cx.new(|cx| TextInput::new("6-digit code or a recovery code", cx));
        let subs = vec![
            cx.subscribe_in(&user_input, window, |this, _, event, window, cx| {
                if let InputEvent::Submit = event {
                    window.focus(&this.password.focus_handle(cx));
                }
            }),
            cx.subscribe_in(&password, window, |this, _, event, window, cx| {
                if let InputEvent::Submit = event {
                    this.submit(window, cx);
                }
            }),
            cx.subscribe_in(&code, window, |this, _, event, window, cx| {
                if let InputEvent::Submit = event {
                    this.submit(window, cx);
                }
            }),
        ];
        let focus_target = if username.is_some() { &password } else { &user_input };
        window.focus(&focus_target.focus_handle(cx));
        // The web page starts signed out (a session left in the web views would sign straight back in).
        crate::webview::delete_session_cookie(&base, api::SESSION_COOKIE);
        let gate = if std::env::var_os("HOFFLE_NATIVE_SIGN_IN").is_some() { None } else { crate::webview::sign_in_view(window, &base) };
        if gate.is_some() {
            // Watch for the session the page makes.
            let session = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(std::time::Duration::from_millis(600)).await;
                    let Ok(base) = this.update(cx, |this, _| this.base.clone()) else { return };
                    let found = session.clone();
                    crate::webview::session_cookie(&base, api::SESSION_COOKIE, move |token| *found.borrow_mut() = token);
                    cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                    let token = session.borrow_mut().take();
                    if let Some(token) = token
                        && this.update(cx, |this, cx| this.take_web_session(token, cx)).is_err()
                    {
                        return;
                    }
                }
            })
            .detach();
        }
        Self {
            base,
            username: user_input,
            password,
            code,
            ticket: None,
            client: None,
            busy: false,
            error: None,
            focus: cx.focus_handle(),
            _subs: subs,
            gate,
            checking: false,
        }
    }

    /// The page signed in: check the session, keep it like a native sign-in, and go on.
    fn take_web_session(&mut self, token: String, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        let client = Client::new(&self.base, Some(token));
        cx.spawn(async move |this, cx| {
            let worker = client.clone();
            let user = cx.background_executor().spawn(async move { worker.session() }).await;
            this.update(cx, |this, cx| {
                this.checking = false;
                if let Ok(Some(user)) = user {
                    // A development run (HOFFLE_SESSION set) never touches the saved session.
                    let dev = std::env::var_os("HOFFLE_SESSION").is_some();
                    if !dev {
                        api::store::save(&api::store::Saved { base: client.base().to_string(), token: client.token(), username: Some(user.username.clone()), accounts: None });
                    }
                    // The page's account vault comes along, so Add account keeps this one.
                    let (base, vault_client) = (client.base().to_string(), client.clone());
                    crate::webview::session_cookie(&base, api::ACCOUNTS_COOKIE, move |vault| {
                        if vault.is_some() {
                            vault_client.set_accounts(vault.clone());
                            if !dev {
                                let mut saved = api::store::load();
                                saved.accounts = vault;
                                api::store::save(&saved);
                            }
                        }
                    });
                    this.gate = None;
                    cx.emit(LoginEvent::SignedIn(client, user));
                }
            })
            .ok();
        })
        .detach();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.error = None;
        let username = self.username.read(cx).text().trim().to_string();
        let password = self.password.read(cx).text();
        let code = self.code.read(cx).text().trim().to_string();
        if self.ticket.is_none() && (username.is_empty() || password.is_empty()) {
            self.error = Some("Enter your username and password.".into());
            cx.notify();
            return;
        }
        let client = self.client.clone().unwrap_or_else(|| Client::new(&self.base, None));
        self.client = Some(client.clone());
        let ticket = self.ticket.clone();
        self.busy = true;
        cx.notify();
        let _ = window;
        cx.spawn(async move |this, cx| {
            let worker = client.clone();
            let name = username.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    match ticket {
                        Some(ticket) => worker.second_factor(&ticket, &code).map(LoginOutcome::SignedIn),
                        None => worker.login(&name, &password),
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(LoginOutcome::SignedIn(user)) => {
                        if std::env::var_os("HOFFLE_SESSION").is_none() {
                            api::store::save(&api::store::Saved {
                                base: client.base().to_string(),
                                token: client.token(),
                                username: Some(user.username.clone()),
                                accounts: client.accounts(),
                            });
                        }
                        cx.emit(LoginEvent::SignedIn(client, user));
                    }
                    Ok(LoginOutcome::SecondFactor { ticket }) => {
                        this.ticket = Some(ticket);
                    }
                    Err(err) => this.error = Some(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Focusable for LoginView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for LoginView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(gate) = self.gate.as_mut() {
            // Over the whole window; links it hands over open in the browser.
            for raw in gate.messages() {
                let Ok(m) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
                match m["t"].as_str().unwrap_or("") {
                    "open" => {
                        if let Some(url) = m["url"].as_str() {
                            cx.open_url(url);
                        }
                    }
                    // Just signed up: the chat opens the welcome tutorial.
                    "first-run" => *FIRST_RUN.lock().unwrap() = m["note"].as_str().map(str::to_string),
                    _ => {}
                }
            }
            // HOFFLE_DEBUG: what the gate shows, once it has had time to load (the web view is not in
            // the app's own frame snapshots).
            static TRACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if std::env::var_os("HOFFLE_DEBUG").is_some() && !TRACED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_secs(6)).await;
                    // HOFFLE_DEV_GATE_JS: a script run in the page (to fill in the sign-up in a test),
                    // then what the page shows 6 seconds later.
                    if let Ok(js) = std::env::var("HOFFLE_DEV_GATE_JS") {
                        this.update(cx, |this, _| {
                            if let Some(gate) = this.gate.as_ref() {
                                gate.eval_with(&js, |_| {});
                            }
                        })
                        .ok();
                        cx.background_executor().timer(std::time::Duration::from_secs(6)).await;
                    }
                    this.update(cx, |this, _| {
                        if let Some(gate) = this.gate.as_ref() {
                            gate.eval_with(
                                "JSON.stringify({ url: location.href, title: document.title, text: (document.body && document.body.innerText || '').replace(/\\s+/g, ' ').slice(0, 300) })",
                                |out| crate::trace(format!("sign-in gate: {out}")),
                            );
                        }
                    })
                    .ok();
                })
                .detach();
            }
            let (w, h) = gate.parent_size();
            gate.set_frame(0., 0., w, h);
            gate.set_region(0., 0., w, h);
            gate.set_hidden(false);
            window.request_animation_frame();
            return div().size_full().bg(Theme::paper()).into_any_element();
        }
        // The code step needs its field focused once it appears.
        if self.ticket.is_some() && !self.code.focus_handle(cx).contains_focused(window, cx) && !self.busy {
            window.focus(&self.code.focus_handle(cx));
        }
        let second_step = self.ticket.is_some();
        let base = self.base.clone();
        let label = |text: String| div().text_size(px(12.)).text_color(Theme::muted()).mb_1().child(text);

        let mut card = div()
            .w(px(380.))
            .p_8()
            .rounded(px(Theme::radius()))
            .bg(Theme::panel())
            .border_1()
            .border_color(Theme::line())
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_size(px(26.)).child("🦋"))
                    .child(div().text_size(px(22.)).font_weight(gpui::FontWeight::BOLD).child("Hoffle")),
            )
            .child(div().text_color(Theme::muted()).text_size(px(13.)).child(if second_step {
                "Two-factor is on for this account. Enter the code from your authenticator app."
            } else {
                "Welcome back. Sign in to pick up where you left off."
            }));

        if second_step {
            card = card.child(div().child(label(t("gate.label.code"))).child(self.code.clone()));
        } else {
            card = card
                .child(div().child(label(t("auth.username"))).child(self.username.clone()))
                .child(div().child(label(t("auth.password"))).child(self.password.clone()));
        }
        if let Some(error) = &self.error {
            card = card.child(div().text_size(px(13.)).text_color(Theme::coral()).child(error.clone()));
        }
        card = card.child(
            div()
                .id("sign-in")
                .mt_1()
                .h(px(40.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .bg(if self.busy { Theme::lavender_muted() } else { Theme::lavender() })
                .text_color(Theme::paper())
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(if self.busy { "Signing in…" } else if second_step { "Verify" } else { "Sign in" })
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, window, cx| this.submit(window, cx))),
        );
        card = card.child(
            div()
                .id("web")
                .text_size(px(12.))
                .text_color(Theme::muted())
                .cursor_pointer()
                .hover(|s| s.text_color(Theme::lavender()))
                .child("New here, or signing in with a passkey? Open Hoffle in your browser.")
                .on_click(move |_, _, cx| cx.open_url(&base)),
        );

        div()
            .size_full()
            .bg(Theme::paper())
            .text_color(Theme::ink())
            .flex()
            .items_center()
            .justify_center()
            .child(card)
            .into_any_element()
    }
}
