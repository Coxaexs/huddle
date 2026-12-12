//! GuestBanner (components/guest-banner.tsx): a guest (joined with just a name, `is_guest`) is one
//! cleared cookie away from losing everything, so a bar at the bottom of the window says so until they
//! save the account with a username and password (POST /api/auth/claim). "Later" hides the bar for
//! this run (the web's sessionStorage). The save card is the web's forward-dialog look.

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, Subscription, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use crate::i18n::t;
use crate::input::{InputEvent, Look, TextInput};
use crate::shell::Shell;
use crate::shell::prompts::backdrop;
use crate::ui;

/// The web's maxLength on the two fields.
const USERNAME_MAX: usize = 24;
const EMAIL_MAX: usize = 254;

#[derive(Default)]
pub(crate) struct GuestBar {
    /// "Later" was pressed this run.
    pub later: bool,
    /// The save card, while it is open.
    form: Option<Form>,
}

struct Form {
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    email: Entity<TextInput>,
    error: String,
    busy: bool,
    _subs: Vec<Subscription>,
}

fn field(placeholder: String, masked: bool, cx: &mut Context<Shell>) -> Entity<TextInput> {
    cx.new(|cx| {
        let input = TextInput::new(placeholder, cx).look(Look { size: 13., line_height: 19.5, height: 19.5, color: rgb(0xe8e3f5).into(), placeholder: rgb(0x6f6a86).into() });
        if masked { input.masked() } else { input }
    })
}

impl Shell {
    /// `.guest-bar` shows for a guest, until "Later" or while the tutorial is open.
    fn guest_bar_wanted(&self) -> bool {
        self.me.is_guest && self.tutorial.is_none() && !self.prompts.guest.later
    }

    pub(super) fn guest_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let username = field(t("gate.placeholder.username"), false, cx);
        let password = field(t("gate.placeholder.newPassword"), true, cx);
        let email = field(t("gate.placeholder.email"), false, cx);
        let subs = vec![
            cx.subscribe_in(&username, window, |this, input, event, window, cx| match event {
                InputEvent::Changed => clamp(input, USERNAME_MAX, cx),
                InputEvent::Submit => this.guest_save(window, cx),
                InputEvent::Escape => {}
            }),
            cx.subscribe_in(&password, window, |this, _, event, window, cx| {
                if let InputEvent::Submit = event {
                    this.guest_save(window, cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&email, window, |this, input, event, window, cx| match event {
                InputEvent::Changed => clamp(input, EMAIL_MAX, cx),
                InputEvent::Submit => this.guest_save(window, cx),
                InputEvent::Escape => {}
            }),
        ];
        window.focus(&gpui::Focusable::focus_handle(&username, cx));
        self.prompts.guest.form = Some(Form { username, password, email, error: String::new(), busy: false, _subs: subs });
        cx.notify();
    }

    /// `onSaved`: the claim went through, so the account is no longer a guest's.
    fn guest_save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.prompts.guest.form.as_mut() else { return };
        if form.busy {
            return;
        }
        let username = form.username.read(cx).text().trim().to_string();
        let password = form.password.read(cx).text();
        let email = form.email.read(cx).text().trim().to_string();
        // The button is disabled until these hold.
        if username.is_empty() || password.chars().count() < 8 {
            return;
        }
        form.error.clear();
        form.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { client.settings_post("/api/auth/claim", json!({ "username": username, "password": password, "email": email })) })
                .await;
            this.update(cx, |this, cx| {
                let Some(form) = this.prompts.guest.form.as_mut() else { return };
                form.busy = false;
                match result {
                    Ok(data) => {
                        this.prompts.guest.form = None;
                        this.me.is_guest = data.get("user").and_then(|u| u.get("isGuest")).and_then(Value::as_bool).unwrap_or(false);
                        if let Some(address) = data.get("user").and_then(|u| u.get("email")).and_then(Value::as_str) {
                            this.me.email = Some(address.to_string());
                        }
                    }
                    Err(error) => form.error = if error.to_string().is_empty() { t("guest.saveFailed") } else { error.to_string() },
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `.guest-bar`: centred at the bottom, as wide as half the window (the web's left:50% box).
    pub(super) fn render_guest_bar(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if !self.guest_bar_wanted() {
            return out;
        }
        if self.prompts.guest.form.is_none() {
            let half = window.viewport_size().width / 2.;
            let save = div()
                .id("guest-save")
                .flex_none()
                .px(px(12.))
                .py(px(7.))
                .rounded(px(10.))
                .bg(rgb(0x7c5cbf))
                .text_color(rgb(0x15121f))
                .font_weight(FontWeight::BOLD)
                .whitespace_nowrap()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.guest_open(window, cx)))
                .child(t("guest.save"));
            let later = div()
                .id("guest-later")
                .flex_none()
                .size(px(28.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.prompts.guest.later = true;
                    cx.notify();
                }))
                .child(ui::icon("x", 14., rgb(0x9d95bc)));
            let bar = div()
                .max_w(half)
                .pl(px(16.))
                .pr(px(10.))
                .py(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(14.))
                .bg(rgb(0x1e1b2e))
                .border_1()
                .border_color(rgba(0xa78bfa59))
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.4), offset: gpui::point(px(0.), px(16.)), blur_radius: px(40.), spread_radius: px(0.) }])
                .text_color(rgb(0xe8e3f5))
                .text_size(px(13.))
                .line_height(px(19.5))
                .child(div().min_w_0().child(t("guest.bar")))
                .child(save)
                .child(later);
            out.push(div().id("guest-bar").absolute().bottom(px(18.)).left_0().right_0().flex().justify_center().child(bar).into_any_element());
        }
        if let Some(form) = self.prompts.guest.form.as_ref() {
            out.push(self.guest_card(form, window, cx));
        }
        out
    }

    /// `.custom-dialog-backdrop` with the `.forward-dialog-card guest-save-card` form inside.
    fn guest_card(&self, form: &Form, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let accent: Hsla = rgb(0xa78bfa).into();
        let hoffy = self.hoffy("guest", "happy", "wave", 64., crate::shell::hoffy_motion::Motion::Wave, cx);
        let ready = !form.busy && !form.username.read(cx).text().trim().is_empty() && form.password.read(cx).text().chars().count() >= 8;

        let boxed = |input: &Entity<TextInput>| {
            let focused = gpui::Focusable::focus_handle(input, cx).is_focused(window);
            div()
                .h(px(37.5))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(px(10.))
                .bg(rgba(0x00000040))
                .border_1()
                .border_color(if focused { accent } else { rgba(0xffffff14).into() })
                .child(div().flex_1().child(input.clone()))
        };
        let label = |text: String| div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(rgb(0x9d95bc)).child(text);
        let group = |text: String, input: &Entity<TextInput>| div().flex().flex_col().gap(px(6.)).child(label(text)).child(boxed(input));

        let cancel = div()
            .id("guest-cancel")
            .h(px(35.5))
            .px(px(16.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .border_1()
            .border_color(rgba(0xffffff1a))
            .text_size(px(13.))
            .line_height(px(19.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(0xb8b0cf))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.prompts.guest.form = None;
                cx.notify();
            }))
            .child(t("common.cancel"));
        let submit = div()
            .id("guest-submit")
            .h(px(33.5))
            .px(px(18.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(if ready { accent } else { rgba(0xa78bfa66).into() })
            .text_color(rgb(0x15121f))
            .text_size(px(13.))
            .line_height(px(19.5))
            .font_weight(FontWeight::SEMIBOLD)
            .when(ready, |d| d.cursor_pointer().on_click(cx.listener(|this, _, window, cx| this.guest_save(window, cx))))
            .child(if form.busy { t("gate.busy") } else { t("guest.save") });

        let mut card = div()
            .id("guest-card")
            .w(px(420.))
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .rounded(px(16.))
            .bg(rgb(0x1e1b2e))
            .border_1()
            .border_color(rgba(0xffffff1a))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.45), offset: gpui::point(px(0.), px(20.)), blur_radius: px(40.), spread_radius: px(0.) }])
            .text_color(rgb(0xe8e3f5))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex().justify_center().child(hoffy))
            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(rgb(0xffffff)).child(t("guest.saveTitle")))
            .child(div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(0xa19bb6)).child(t("guest.saveLead")))
            .child(group(t("gate.label.username"), &form.username))
            .child(group(t("gate.label.password"), &form.password))
            .child(group(t("gate.label.email"), &form.email));
        if !form.error.is_empty() {
            // `.auth-error`
            card = card.child(div().px(px(12.)).py(px(10.)).rounded(px(10.)).bg(rgba(0xef6b581a)).text_color(rgb(0xef6b58)).text_size(px(13.)).line_height(px(18.2)).child(form.error.clone()));
        }
        card = card.child(div().flex().justify_end().gap(px(8.)).child(cancel).child(submit));

        backdrop("guest-backdrop", 0x000000bf, cx, |this, cx| {
            this.prompts.guest.form = None;
            cx.notify();
        })
        .child(card)
        .into_any_element()
    }
}

/// Cuts a field back to the web's maxLength (characters, not bytes).
fn clamp(input: &Entity<TextInput>, max: usize, cx: &mut Context<Shell>) {
    let text = input.read(cx).text();
    if text.chars().count() > max {
        let cut: String = text.chars().take(max).collect();
        input.update(cx, |input, cx| input.set_text(cut, cx));
    }
}
