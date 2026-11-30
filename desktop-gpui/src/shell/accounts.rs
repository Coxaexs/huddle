//! Several accounts at once (components/account-switcher.tsx, /api/auth/accounts): the accounts
//! signed in on this computer in the presence menu, switching with one click, removing one,
//! signing every one out, and Add account (a sign-in that keeps the current one).

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, SharedString, Subscription, Window, div, prelude::*, px, rgb};
use serde_json::Value;

use super::{Shell, ShellEvent};
use crate::i18n::{t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::Theme;
use crate::ui;

#[derive(Default)]
pub(super) struct Accounts {
    pub list: Vec<Value>,
    pub max: usize,
    pub loaded: bool,
    pub busy: bool,
}

pub(super) struct AddAccount {
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    code: Entity<TextInput>,
    ticket: Option<String>,
    error: Option<String>,
    busy: bool,
    _subs: Vec<Subscription>,
}

impl Shell {
    /// The list, read each time the presence menu opens.
    pub(super) fn load_accounts(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.accounts_list() }).await;
            this.update(cx, |this, cx| {
                let a = &mut this.accounts;
                a.loaded = true;
                if let Ok(reply) = reply {
                    a.list = reply["accounts"].as_array().cloned().unwrap_or_default();
                    a.max = reply["maxAccounts"].as_u64().unwrap_or(5) as usize;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The app starts over as whoever the client is signed in as now (the web reloads the page).
    fn restart_as_current(&mut self, cx: &mut Context<Self>) {
        self.leave_voice(cx);
        cx.emit(ShellEvent::Restart(self.client.clone()));
    }

    fn switch_account(&mut self, user_id: String, cx: &mut Context<Self>) {
        if self.accounts.busy {
            return;
        }
        self.accounts.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.accounts_switch(&user_id) }).await;
            this.update(cx, |this, cx| {
                this.accounts.busy = false;
                match reply {
                    Ok(_) => {
                        this.status_open = false;
                        this.restart_as_current(cx);
                    }
                    Err(e) => this.set_notice(format!("{e:#}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn remove_account(&mut self, user_id: String, cx: &mut Context<Self>) {
        if self.accounts.busy {
            return;
        }
        self.accounts.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let id = user_id.clone();
            let reply = cx.background_executor().spawn(async move { client.accounts_remove(&id) }).await;
            this.update(cx, |this, cx| {
                this.accounts.busy = false;
                if let Ok(reply) = reply {
                    if reply["clearedActive"].as_bool().unwrap_or(false) {
                        this.status_open = false;
                        this.restart_as_current(cx);
                        return;
                    }
                    this.accounts.list.retain(|a| a["userId"].as_str() != Some(user_id.as_str()));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sign_out_all(&mut self, cx: &mut Context<Self>) {
        if self.accounts.busy {
            return;
        }
        self.accounts.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx.background_executor().spawn(async move { client.logout_all() }).await;
            this.update(cx, |this, cx| {
                this.accounts.busy = false;
                this.status_open = false;
                this.sign_out(cx);
            })
            .ok();
        })
        .detach();
    }

    /// `.account-switcher` at the foot of the presence menu.
    pub(super) fn render_account_switcher(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = &self.accounts;
        if !a.loaded {
            return None;
        }
        let ink: Hsla = Theme::ink().into();
        let busy = a.busy;
        let row = |id: SharedString| {
            div()
                .id(id)
                .w_full()
                .flex()
                .items_center()
                .gap(px(9.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(ink)
                .cursor_pointer()
                .hover(|s| s.bg(Theme::lavender_soft()))
        };
        let slot = |name: &str| div().size(px(12.)).flex_none().flex().items_center().justify_center().child(ui::icon(name, 13., Theme::muted()));
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            // `.status-menu-divider`
            .child(div().my(px(4.)).h(px(1.)).bg(Theme::line()))
            .child(div().px(px(10.)).pt(px(4.)).pb(px(2.)).text_size(px(10.)).font_weight(FontWeight::BOLD).opacity(0.6).child(crate::i18n::Upper::upper(&t("accounts.section"))));
        for (n, acc) in a.list.iter().enumerate() {
            let user_id = acc["userId"].as_str().unwrap_or("").to_string();
            let active = acc["isActive"].as_bool().unwrap_or(false);
            let display = acc["displayName"].as_str().unwrap_or("").to_string();
            let username = acc["username"].as_str().unwrap_or("").to_string();
            let picture = self.picture(&acc["avatarUrl"].as_str().map(str::to_string));
            let switch_id = user_id.clone();
            section = section.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .id(SharedString::from(format!("account-{n}")))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .text_color(ink)
                            .when(!busy, |d| d.cursor_pointer().hover(|s| s.bg(Theme::lavender_soft())))
                            .child(ui::avatar(picture, acc["avatar"].as_str().unwrap_or(""), acc["color"].as_str().unwrap_or(""), &display, 20.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().truncate().text_size(px(12.)).line_height(px(14.4)).font_weight(FontWeight::SEMIBOLD).child(display.clone()))
                                    .child(div().truncate().text_size(px(10.)).line_height(px(12.)).opacity(0.65).child(format!("@{username}"))),
                            )
                            .when(active, |d| d.child(ui::icon("check", 13., ink)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if active {
                                    this.status_open = false;
                                    cx.notify();
                                } else {
                                    this.switch_account(switch_id.clone(), cx);
                                }
                            })),
                    )
                    .when(!active, |d| {
                        let remove_id = user_id.clone();
                        d.child(
                            div()
                                .id(SharedString::from(format!("account-remove-{n}")))
                                .flex_none()
                                .size(px(24.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .opacity(0.65)
                                .cursor_pointer()
                                .hover(|s| s.opacity(1.))
                                .tooltip(ui::tooltip(tv("accounts.remove", &[("name", &display)])))
                                .child(ui::icon("x", 12., ink))
                                .on_click(cx.listener(move |this, _, _, cx| this.remove_account(remove_id.clone(), cx))),
                        )
                    }),
            );
        }
        if a.list.len() < a.max.max(1) {
            section = section.child(row("account-add".into()).child(slot("user-plus")).child(t("accounts.add")).on_click(cx.listener(|this, _, window, cx| {
                this.status_open = false;
                this.open_add_account(window, cx);
            })));
        } else {
            section = section.child(div().px(px(10.)).py(px(4.)).text_size(px(11.)).opacity(0.65).child(t("accounts.limitReached")));
        }
        if a.list.len() > 1 {
            section = section.child(row("account-signout-all".into()).child(slot("log-out")).child(t("accounts.signOutAll")).on_click(cx.listener(|this, _, _, cx| this.sign_out_all(cx))));
        }
        Some(section.into_any_element())
    }

    pub(super) fn open_add_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let look = || Look { size: 14., line_height: 20., height: 20., color: Theme::ink().into(), placeholder: Hsla::from(Theme::muted()) };
        let username = cx.new(|cx| TextInput::new("", cx).look(look()));
        let password = cx.new(|cx| TextInput::new("", cx).look(look()).masked());
        let code = cx.new(|cx| TextInput::new("", cx).look(look()));
        let subs = [&username, &password, &code]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, event, _, cx| match event {
                    InputEvent::Submit => this.submit_add_account(cx),
                    InputEvent::Escape => {
                        this.add_account = None;
                        cx.notify();
                    }
                    _ => {}
                })
            })
            .collect();
        window.focus(&gpui::Focusable::focus_handle(&username, cx));
        self.add_account = Some(AddAccount { username, password, code, ticket: None, error: None, busy: false, _subs: subs });
        cx.notify();
    }

    pub(super) fn dev_add_account(&mut self, user: String, pass: String, cx: &mut Context<Self>) {
        if let Some(d) = self.add_account.as_ref() {
            d.username.update(cx, |i, cx| i.set_text(user, cx));
            d.password.update(cx, |i, cx| i.set_text(pass, cx));
        }
        self.submit_add_account(cx);
    }

    /// handleSubmit(): the password (or the two-factor code); signed in, the app starts over as
    /// the new account, the old one kept in the vault.
    fn submit_add_account(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.add_account.as_mut() else { return };
        if d.busy {
            return;
        }
        let (username, password, code, ticket) = (d.username.read(cx).text().trim().to_string(), d.password.read(cx).text(), d.code.read(cx).text().trim().to_string(), d.ticket.clone());
        if ticket.is_none() && (username.is_empty() || password.is_empty()) {
            return;
        }
        d.busy = true;
        d.error = None;
        cx.notify();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    match ticket {
                        Some(ticket) => client.second_factor(&ticket, &code).map(|_| None),
                        None => client.login(&username, &password).map(|outcome| match outcome {
                            crate::api::LoginOutcome::SecondFactor { ticket } => Some(ticket),
                            crate::api::LoginOutcome::SignedIn(_) => None,
                        }),
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                let Some(d) = this.add_account.as_mut() else { return };
                d.busy = false;
                match result {
                    Ok(Some(ticket)) => d.ticket = Some(ticket),
                    Ok(None) => {
                        this.add_account = None;
                        this.restart_as_current(cx);
                    }
                    Err(e) => {
                        let text = format!("{e:#}");
                        d.error = Some(if text.is_empty() { t("accounts.failed") } else { text });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_add_account(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.add_account.as_ref()?;
        let ink: Hsla = Theme::ink().into();
        let field = |label: String, input: &Entity<TextInput>| {
            let focused = gpui::Focusable::focus_handle(input, cx).is_focused(window);
            div().flex().flex_col().gap(px(6.)).text_size(px(13.)).child(label).child(
                div()
                    .h(px(38.))
                    .px(px(12.))
                    .rounded(px(10.))
                    .bg(Theme::paper())
                    .border_1()
                    .border_color(if focused { Theme::lavender() } else { Theme::line() })
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(input.clone())),
            )
        };
        let button = |id: &'static str, label: String, primary: bool| {
            div()
                .id(id)
                .h(px(36.))
                .px(px(14.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .font_weight(FontWeight::BOLD)
                .text_size(px(14.))
                .cursor_pointer()
                .when(primary, |b| b.bg(Theme::lavender()).text_color(rgb(0x15121f)))
                .when(!primary, |b| b.border_1().border_color(Theme::line()).text_color(ink).hover(|s| s.bg(Theme::hover())))
                .child(label)
        };
        let close = cx.listener(|this, _, _, cx| {
            this.add_account = None;
            cx.notify();
        });
        Some(
            div()
                .id("add-account-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::hsla(0., 0., 0., 0.6))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.add_account = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("add-account")
                        .w(px(420.))
                        .rounded(px(16.))
                        .bg(Theme::panel())
                        .border_1()
                        .border_color(Theme::line())
                        .text_color(ink)
                        .overflow_hidden()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px(px(20.))
                                .py(px(14.))
                                .border_b_1()
                                .border_color(Theme::line())
                                .child(div().text_size(px(17.)).font_weight(FontWeight::BOLD).child(t("accounts.modalTitle")))
                                .child(div().id("add-account-x").cursor_pointer().tooltip(ui::tooltip(t("accounts.cancel"))).child(ui::icon("x", 18., ink)).on_click(close)),
                        )
                        .child(
                            div()
                                .px(px(20.))
                                .py(px(18.))
                                .flex()
                                .flex_col()
                                .gap(px(14.))
                                .child(div().text_size(px(13.)).opacity(0.8).child(t("accounts.modalLead")))
                                .map(|b| match d.ticket {
                                    Some(_) => b.child(field(t("accounts.twoFactorCode"), &d.code)),
                                    None => b.child(field(t("gate.label.username"), &d.username)).child(field(t("accounts.password"), &d.password)),
                                })
                                .when_some(d.error.clone(), |b, e| b.child(div().text_size(px(13.)).text_color(Theme::coral()).child(e)))
                                .child(
                                    div()
                                        .flex()
                                        .justify_end()
                                        .gap(px(8.))
                                        .mt(px(4.))
                                        .child(button("add-account-cancel", t("accounts.cancel"), false).on_click(cx.listener(|this, _, _, cx| {
                                            this.add_account = None;
                                            cx.notify();
                                        })))
                                        .child(button("add-account-submit", if d.busy { "…".into() } else { t("accounts.submit") }, true).on_click(cx.listener(|this, _, _, cx| this.submit_add_account(cx)))),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
