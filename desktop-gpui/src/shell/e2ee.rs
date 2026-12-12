//! DM end-to-end encryption in the UI (components/chat/dm-e2ee-badge.tsx and
//! components/settings/dm-e2ee-section.tsx): the "Şifreli" pill in a DM header, its dialog (safety
//! number, encrypted key backup) and the backup section in Settings. The crypto is in crate::e2ee.

use std::collections::{HashMap, HashSet};

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, Subscription, Window, div, prelude::*, px, rgb, rgba};

use super::Shell;
use crate::e2ee::{Bundle, BackupStatus};
use crate::i18n::{Upper, t};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::Theme;
use crate::ui;

static DEV_SENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static DEV_BACKUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DEV_OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Which box a backup action reads its secret from.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Where {
    Dialog,
    Settings,
}

pub(super) struct E2ee {
    dialog_input: Entity<TextInput>,
    settings_input: Entity<TextInput>,
    bundles: HashMap<String, Bundle>,
    fetching: HashSet<String>,
    status: Option<BackupStatus>,
    status_fetching: bool,
    open: Option<String>,
    changing: bool,
    busy: bool,
    error: Option<String>,
    success: Option<String>,
    copied: bool,
    editing_settings: bool,
    _subs: Vec<Subscription>,
}

fn field(placeholder: String, masked: bool, size: f32, cx: &mut Context<Shell>) -> Entity<TextInput> {
    cx.new(|cx| {
        let input = TextInput::new(placeholder, cx).look(Look { size, line_height: size * 1.5, height: size * 1.5, color: Theme::ink().into(), placeholder: Theme::quiet().into() });
        if masked { input.masked() } else { input }
    })
}

impl Shell {
    /// Once per frame: the state exists, the open DM's keys are known, Settings has the backup's status.
    pub(super) fn e2ee_tick(&mut self, cx: &mut Context<Self>) {
        if self.prompts.e2ee.is_none() {
            let dialog_input = field(t("header.e2eeBackupPlaceholder"), false, 12., cx);
            let settings_input = field(t("header.e2eeBackupPinHint"), true, 16., cx);
            let subs = vec![cx.subscribe(&settings_input, |this, input, event, cx| {
                if let InputEvent::Changed = event {
                    // `.replace(/\D/g, "").slice(0, 6)` in Settings (not while unlocking: any secret goes there).
                    let locked = this.prompts.e2ee.as_ref().and_then(|e| e.status.as_ref()).is_some_and(|s| s.has_backup && !s.matches_this_device);
                    if !locked {
                        let text = input.read(cx).text();
                        let clean: String = text.chars().filter(char::is_ascii_digit).take(6).collect();
                        if clean != text {
                            input.update(cx, |i, cx| i.set_text(clean, cx));
                        }
                    }
                    cx.notify();
                }
                if let InputEvent::Submit = event {
                    this.e2ee_save_or_restore(Where::Settings, cx);
                }
            })];
            self.prompts.e2ee = Some(E2ee { dialog_input, settings_input, bundles: HashMap::new(), fetching: HashSet::new(), status: None, status_fetching: false, open: None, changing: false, busy: false, error: None, success: None, copied: false, editing_settings: false, _subs: subs });
        }
        // Development: HOFFLE_DEV_E2EE=open opens the dialog of the open DM once its keys are in.
        if std::env::var("HOFFLE_DEV_E2EE").as_deref() == Ok("open")
            && let Some(channel) = self.channel_id.clone()
            && self.prompts.e2ee.as_ref().is_some_and(|e| e.bundles.contains_key(&channel) && e.status.is_some() && e.open.is_none())
            && !DEV_OPENED.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            self.open_e2ee_dialog(channel, cx);
        }
        // The open DM's key bundle (the pill shows once it is known).
        if let Some(channel) = self.channel_id.clone()
            && self.dms.iter().any(|d| d.channel_id == channel)
            && let Some(state) = self.prompts.e2ee.as_mut()
            && !state.bundles.contains_key(&channel)
            && state.fetching.insert(channel.clone())
        {
            let client = self.client.clone();
            let id = channel.clone();
            cx.spawn(async move |this, cx| {
                let bundle = cx
                    .background_executor()
                    .spawn(async move {
                        crate::e2ee::ensure_registered(&client);
                        crate::e2ee::key_bundle(&client, &id, true)
                    })
                    .await;
                this.update(cx, |this, cx| {
                    if let Some(state) = this.prompts.e2ee.as_mut() {
                        state.fetching.remove(&channel);
                        if let Some(bundle) = bundle {
                            state.bundles.insert(channel, bundle);
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        // Development: HOFFLE_DEV_E2EE_SEND=<text> sends it once into the open DM (test copies only).
        if let Ok(text) = std::env::var("HOFFLE_DEV_E2EE_SEND")
            && let Some(channel) = self.channel_id.clone()
            && self.prompts.e2ee.as_ref().is_some_and(|e| e.bundles.contains_key(&channel))
            && !DEV_SENT.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            let client = self.client.clone();
            cx.background_executor().spawn(async move { client.send(&channel, &text, None) }).detach();
        }
        // Development: HOFFLE_DEV_E2EE_BACKUP=save:<pin> or restore:<pin>, once the backup's state is in.
        if let Ok(spec) = std::env::var("HOFFLE_DEV_E2EE_BACKUP")
            && let Some((_, pin)) = spec.split_once(':')
            && self.prompts.e2ee.as_ref().is_some_and(|e| e.status.is_some() && !e.busy)
            && !DEV_BACKUP.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            if let Some(state) = self.prompts.e2ee.as_ref() {
                state.dialog_input.update(cx, |i, cx| i.set_text(pin.to_string(), cx));
            }
            self.e2ee_save_or_restore(Where::Dialog, cx);
        }
        // The backup's state: for the pill's amber dot, the dialog and Settings.
        if self.prompts.e2ee.as_ref().is_some_and(|e| e.status.is_none() && !e.status_fetching) {
            self.e2ee_refresh_status(cx);
        }
    }

    fn e2ee_refresh_status(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.prompts.e2ee.as_mut() else { return };
        state.status_fetching = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let status = cx.background_executor().spawn(async move { crate::e2ee::backup_status(&client) }).await;
            this.update(cx, |this, cx| {
                if let Some(state) = this.prompts.e2ee.as_mut() {
                    state.status = Some(status);
                    state.status_fetching = false;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Re-reads the keys of the DM and the backup after something changed.
    fn e2ee_refresh_all(&mut self, cx: &mut Context<Self>) {
        let channels: Vec<String> = self.prompts.e2ee.as_ref().map(|e| e.bundles.keys().cloned().collect()).unwrap_or_default();
        if let Some(state) = self.prompts.e2ee.as_mut() {
            state.bundles.clear();
            state.status = None;
            state.status_fetching = false;
        }
        let _ = channels;
        cx.notify();
    }

    pub(super) fn open_e2ee_dialog(&mut self, channel: String, cx: &mut Context<Self>) {
        let Some(state) = self.prompts.e2ee.as_mut() else { return };
        state.open = Some(channel);
        state.copied = false;
        state.changing = false;
        state.error = None;
        state.success = None;
        state.dialog_input.update(cx, |i, cx| i.clear(cx));
        // The pill and the backup's state, fresh.
        state.status = None;
        state.status_fetching = false;
        state.bundles.clear();
        cx.notify();
    }

    /// The dialog is up (link players, which sit above GPUI's drawing, hide meanwhile).
    pub(super) fn e2ee_dialog_open(&self) -> bool {
        self.prompts.e2ee.as_ref().is_some_and(|e| e.open.is_some())
    }

    pub(super) fn e2ee_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(state) = self.prompts.e2ee.as_mut()
            && state.open.take().is_some()
        {
            cx.notify();
            return true;
        }
        false
    }

    /// The pill in a DM header (renders nothing until the DM's keys are known).
    pub(super) fn render_e2ee_badge(&self, channel: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.prompts.e2ee.as_ref()?;
        let bundle = state.bundles.get(channel)?;
        let needs_restore = state.status.as_ref().is_some_and(|s| s.has_backup && !s.matches_this_device);
        let ready = bundle.ready;
        let emerald = rgb(0x34d399);
        let channel = channel.to_string();
        let pill = div()
            .id("dm-e2ee-badge")
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(8.))
            .py(px(2.))
            .rounded_full()
            .border_1()
            .text_size(px(11.))
            .line_height(px(16.5))
            .whitespace_nowrap()
            .cursor_pointer()
            .when(ready, |d| d.font_weight(FontWeight::SEMIBOLD).bg(Hsla::from(rgb(0x10b981)).opacity(0.15)).text_color(emerald).border_color(Hsla::from(rgb(0x10b981)).opacity(0.25)).hover(|s| s.bg(Hsla::from(rgb(0x10b981)).opacity(0.25))))
            .when(!ready, |d| d.font_weight(FontWeight::MEDIUM).bg(Hsla::from(Theme::line()).opacity(0.6)).border_color(gpui::transparent_black()).text_color(Theme::muted()).hover(|s| s.text_color(Theme::ink())))
            .tooltip(ui::tooltip(t(if ready { "header.e2eeActiveTitle" } else { "header.e2eePendingTitle" })))
            .child(ui::icon(if ready { "lock" } else { "lock-open" }, 11., if ready { Hsla::from(emerald) } else { Hsla::from(Theme::muted()) }))
            .child(t(if ready { "header.e2eeActive" } else { "header.e2eePending" }))
            .when(needs_restore, |d| d.child(div().flex_none().size(px(6.)).rounded_full().bg(rgb(0xfbbf24))))
            .on_click(cx.listener(move |this, _, _, cx| this.open_e2ee_dialog(channel.clone(), cx)));
        Some(pill.into_any_element())
    }

    /// The pill's width in the header's heading (the gap before it, and itself).
    pub(super) fn e2ee_badge_width(&self, window: &Window, channel: &str) -> gpui::Pixels {
        let Some(bundle) = self.prompts.e2ee.as_ref().and_then(|e| e.bundles.get(channel)) else { return px(0.) };
        let key = if bundle.ready { "header.e2eeActive" } else { "header.e2eePending" };
        let weight = if bundle.ready { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM };
        let dot = if self.prompts.e2ee.as_ref().and_then(|e| e.status.as_ref()).is_some_and(|s| s.has_backup && !s.matches_this_device) { 10. } else { 0. };
        px(8. + 2. + 16. + 11. + 4. + dot) + ui::text_width(window, &t(key), weight, 11.)
    }

    fn e2ee_input(&self, at: Where) -> Option<Entity<TextInput>> {
        let state = self.prompts.e2ee.as_ref()?;
        Some(if at == Where::Dialog { state.dialog_input.clone() } else { state.settings_input.clone() })
    }

    /// Save a backup (PIN or passphrase), or unlock one made on another device.
    fn e2ee_save_or_restore(&mut self, at: Where, cx: &mut Context<Self>) {
        let Some(input) = self.e2ee_input(at) else { return };
        let Some(state) = self.prompts.e2ee.as_mut() else { return };
        if state.busy {
            return;
        }
        let Some(status) = state.status.clone() else { return };
        let secret = input.read(cx).text();
        let restoring = status.has_backup && !status.matches_this_device;
        let secret = if at == Where::Settings && !restoring { secret.chars().filter(char::is_ascii_digit).collect::<String>() } else { secret.trim().to_string() };
        if restoring {
            if secret.is_empty() {
                return;
            }
        } else if at == Where::Dialog && secret.chars().count() < 6 {
            state.error = Some(t("header.e2eeBackupTooShort"));
            cx.notify();
            return;
        } else if at == Where::Settings && secret.len() != 6 {
            state.error = Some(t("header.e2eeBackupPinInvalid"));
            cx.notify();
            return;
        }
        state.busy = true;
        state.error = None;
        state.success = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result: Result<String, String> = cx
                .background_executor()
                .spawn(async move {
                    if restoring {
                        crate::e2ee::restore_backup(&client, &secret).map(|_| t("header.e2eeBackupRestored"))
                    } else {
                        crate::e2ee::create_backup(&client, &secret, "pin").map(|_| t("header.e2eeBackupSaved")).map_err(|e| e.to_string())
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                let ok = result.is_ok();
                if let Some(state) = this.prompts.e2ee.as_mut() {
                    state.busy = false;
                    match result {
                        Ok(text) => {
                            state.success = Some(text);
                            state.changing = false;
                            state.editing_settings = false;
                        }
                        Err(e) => state.error = Some(e),
                    }
                }
                if ok {
                    if let Some(input) = this.e2ee_input(at) {
                        input.update(cx, |i, cx| i.clear(cx));
                    }
                    this.e2ee_refresh_all(cx);
                    // Messages that were locked open now: reload the open channel.
                    if restoring && let Some(channel) = this.channel_id.clone() {
                        this.messages.remove(&channel);
                        this.fetch_messages(channel, None, cx);
                        this.reload_dms(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn e2ee_delete(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.prompts.e2ee.as_mut() else { return };
        if state.busy {
            return;
        }
        state.busy = true;
        state.error = None;
        state.success = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { crate::e2ee::delete_backup(&client) }).await;
            this.update(cx, |this, cx| {
                if let Some(state) = this.prompts.e2ee.as_mut() {
                    state.busy = false;
                    state.changing = false;
                    state.editing_settings = false;
                    match result {
                        Ok(()) => state.success = Some(t("header.e2eeBackupRemoved")),
                        Err(e) => state.error = Some(e.to_string()),
                    }
                }
                this.e2ee_refresh_all(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn reload_dms(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let dms = cx.background_executor().spawn(async move { client.dms() }).await;
            this.update(cx, |this, cx| {
                if let Ok(dms) = dms {
                    this.dms = dms;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The dialog over the page (`fixed inset-0 bg-black/60`, a 448px card).
    pub(super) fn render_e2ee_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.prompts.e2ee.as_ref()?;
        let channel = state.open.clone()?;
        let ready = state.bundles.get(&channel).is_some_and(|b| b.ready);
        let safety = state.bundles.get(&channel).and_then(|b| b.safety_number.clone());
        let lavender: Hsla = Theme::lavender().into();
        let emerald = rgb(0x34d399);
        let muted: Hsla = Theme::muted().into();
        let ink: Hsla = Theme::ink().into();
        let status = state.status.clone();

        let mut card = div()
            .id("e2ee-card")
            .w(px(448.))
            .max_h(px(680.))
            .p(px(20.))
            .rounded(px(16.))
            .bg(Theme::panel())
            .border_1()
            .border_color(Theme::line())
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(25.)), blur_radius: px(50.), spread_radius: px(-12.) }])
            .text_color(ink)
            .flex()
            .flex_col()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .mb(px(12.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(ui::icon("shield-check", 20., if ready { Hsla::from(emerald) } else { muted }))
                            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).child(t("header.e2eeDialogTitle"))),
                    )
                    .child(
                        div()
                            .id("e2ee-x")
                            .p(px(4.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|s| s.bg(Hsla::from(Theme::line()).opacity(0.5)))
                            .child(ui::icon("x", 16., muted))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.e2ee_escape(cx);
                            })),
                    ),
            )
            .child(div().mb(px(16.)).text_size(px(12.)).line_height(px(19.5)).text_color(muted).child(t(if ready { "header.e2eeDialogDesc" } else { "header.e2eePendingTitle" })));

        let inner_box = || div().rounded(px(12.)).bg(Theme::chat_bg()).border_1().border_color(Theme::line()).p(px(14.));
        if ready && let Some(number) = safety {
            let copy_number = number.clone();
            card = card.child(
                inner_box()
                    .mb(px(16.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mb(px(8.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(muted).child(t("header.e2eeSafetyNumber").upper()))
                            .child(
                                div()
                                    .id("e2ee-copy")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(lavender)
                                    .cursor_pointer()
                                    .child(ui::icon(if state.copied { "check" } else { "copy" }, 12., lavender))
                                    .child(t(if state.copied { "header.e2eeCopied" } else { "header.e2eeCopy" }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_number.clone()));
                                        if let Some(s) = this.prompts.e2ee.as_mut() {
                                            s.copied = true;
                                        }
                                        cx.spawn(async move |this, cx| {
                                            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                                            this.update(cx, |this, cx| {
                                                if let Some(s) = this.prompts.e2ee.as_mut() {
                                                    s.copied = false;
                                                }
                                                cx.notify();
                                            })
                                            .ok();
                                        })
                                        .detach();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().py(px(4.)).flex().justify_center().font_family(crate::theme::MONO_FONT).text_size(px(14.)).line_height(px(20.)).child(number))
                    .child(div().mt(px(8.)).w_full().text_center().text_size(px(11.)).line_height(px(17.9)).text_color(muted).child(t("header.e2eeSafetyHint"))),
            );
        }

        if let Some(status) = status {
            let needs_restore = status.has_backup && !status.matches_this_device;
            let backed_up = status.has_backup && status.matches_this_device;
            let boxed = |window: &Window, cx: &mut Context<Self>| {
                let focused = gpui::Focusable::focus_handle(&state.dialog_input, cx).is_focused(window);
                div().flex_1().min_w_0().px(px(12.)).py(px(8.)).rounded(px(8.)).bg(Theme::panel()).border_1().border_color(if focused { lavender } else { Theme::line().into() }).child(state.dialog_input.clone())
            };
            let button = |id: &'static str, text: String, enabled: bool, fill: Hsla, fg: Hsla| {
                div().id(id).w_full().py(px(8.)).px(px(12.)).rounded(px(8.)).flex().justify_center().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).bg(fill.opacity(if enabled { 1. } else { 0.5 })).text_color(fg).when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.9))).child(text)
            };
            let mut section = inner_box().mb(px(12.)).flex().flex_col().gap(px(10.)).child(
                div().flex().items_center().gap(px(8.)).child(ui::icon("key-round", 15., lavender)).child(div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).child(t("header.e2eeBackupTitle"))),
            );
            let typed = state.dialog_input.read(cx).text();
            if needs_restore {
                let can = !state.busy && !typed.trim().is_empty();
                section = section
                    .child(div().text_size(px(12.)).line_height(px(19.5)).text_color(rgb(0xfcd34d)).child(t("header.e2eeBackupRestoreNeeded")))
                    .child(boxed(window, cx))
                    .child(button("e2ee-unlock", t(if state.busy { "header.e2eeBackupUnlocking" } else { "header.e2eeBackupUnlock" }), can, lavender, rgb(0x0d0b1a).into()).when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.e2ee_save_or_restore(Where::Dialog, cx)))));
            } else if backed_up && !state.changing {
                section = section.child(div().text_size(px(12.)).line_height(px(19.5)).text_color(Hsla::from(emerald).opacity(0.9)).child(t(if status.mode == "password" { "header.e2eeBackupAutoActive" } else { "header.e2eeBackupActive" })));
                if status.mode == "pin" {
                    let small = |id: &'static str, icon: &'static str, text: String, color: Hsla| {
                        div().id(id).flex().items_center().gap(px(6.)).px(px(10.)).py(px(6.)).rounded(px(8.)).bg(Theme::panel()).border_1().border_color(Theme::line()).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(color).cursor_pointer().child(ui::icon(icon, 12., color)).child(text)
                    };
                    section = section.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(small("e2ee-change", "refresh-cw", t("header.e2eeBackupChange"), ink).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.prompts.e2ee.as_mut() {
                                    s.changing = true;
                                    s.error = None;
                                    s.success = None;
                                    s.dialog_input.update(cx, |i, cx| i.clear(cx));
                                }
                                cx.notify();
                            })))
                            .child(small("e2ee-delete", "trash-2", t("header.e2eeBackupDelete"), rgb(0xfb7185).into()).on_click(cx.listener(|this, _, _, cx| this.e2ee_delete(cx)))),
                    );
                }
            } else {
                let can = !state.busy && typed.trim().chars().count() >= 6;
                section = section
                    .child(div().text_size(px(12.)).line_height(px(19.5)).text_color(muted).child(t("header.e2eeBackupMissing")))
                    .child(
                        div().flex().gap(px(6.)).child(boxed(window, cx)).child(
                            div().id("e2ee-gen").px(px(10.)).py(px(8.)).rounded(px(8.)).bg(Theme::panel()).border_1().border_color(Theme::line()).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().cursor_pointer().child(t("header.e2eeBackupGenerate")).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.prompts.e2ee.as_ref() {
                                    s.dialog_input.update(cx, |i, cx| i.set_text(crate::e2ee::recovery_code(), cx));
                                }
                                cx.notify();
                            })),
                        ),
                    )
                    .when(typed.trim().chars().count() >= 6, |d| {
                        let code = typed.trim().to_string();
                        d.child(div().id("e2ee-copy-code").flex().items_center().gap(px(4.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(lavender).cursor_pointer().child(ui::icon("copy", 12., lavender)).child(t("header.e2eeCopy")).on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone())))))
                    })
                    .child(button("e2ee-save", t(if state.busy { "header.e2eeBackupSaving" } else { "header.e2eeBackupSave" }), can, rgb(0x10b981).into(), rgb(0x06251a).into()).when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.e2ee_save_or_restore(Where::Dialog, cx)))));
            }
            if let Some(error) = &state.error {
                section = section.child(div().text_size(px(12.)).text_color(rgb(0xfb7185)).child(error.clone()));
            }
            if let Some(ok) = &state.success {
                section = section.child(div().text_size(px(12.)).text_color(emerald).child(ok.clone()));
            }
            card = card.child(section);
        }
        card = card.child(
            div().mt(px(4.)).flex().justify_end().child(
                div().id("e2ee-close").px(px(14.)).py(px(6.)).rounded(px(8.)).bg(Theme::line()).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).cursor_pointer().child(t("header.e2eeClose")).on_click(cx.listener(|this, _, _, cx| {
                    this.e2ee_escape(cx);
                })),
            ),
        );
        Some(
            super::prompts::backdrop("e2ee-backdrop", 0x00000099, cx, |this, cx| {
                this.e2ee_escape(cx);
            })
            .child(card)
            .into_any_element(),
        )
    }

    /// Settings, Account: the backup section (`DmEncryptionBackupSection`: a 6-digit PIN).
    pub(super) fn render_e2ee_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(state) = self.prompts.e2ee.as_ref() else { return Vec::new() };
        let Some(status) = state.status.clone() else { return Vec::new() };
        let ink: Hsla = Theme::ink().into();
        let hint = |text: String| div().mb(px(12.)).text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0xaaaeba)).child(text);
        let needs_restore = status.has_backup && !status.matches_this_device;
        let pin_mode = status.has_backup && status.mode == "pin";
        let typed = state.settings_input.read(cx).text();
        let focused = gpui::Focusable::focus_handle(&state.settings_input, cx).is_focused(window);
        let input_box = div()
            .mt(px(6.))
            .h(px(42.))
            .px(px(12.))
            .rounded(px(10.))
            .flex()
            .items_center()
            .bg(rgba(0x00000040))
            .border_1()
            .border_color(if focused { Theme::lavender() } else { Theme::line() })
            .child(div().flex_1().child(state.settings_input.clone()));
        let label = |text: String| div().mt(px(10.)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(rgb(0xc9cad2)).child(text.upper());
        let primary = |id: &'static str, text: String, enabled: bool| {
            div().id(id).mt(px(14.)).h(px(42.)).px(px(16.)).rounded(px(10.)).flex().items_center().text_size(px(16.)).font_weight(FontWeight::EXTRA_BOLD).bg(Hsla::from(Theme::lavender()).opacity(if enabled { 1. } else { 0.45 })).text_color(rgb(0x15121f)).when(enabled, |d| d.cursor_pointer()).child(text)
        };
        let mut section = div()
            .id("sec-e2ee")
            .flex_none()
            .w(px(480.))
            .p(px(18.))
            .rounded(px(12.))
            .bg(rgba(0x00000038))
            .border_1()
            .border_color(Theme::line())
            .flex()
            .flex_col()
            .child(div().mb(px(4.)).text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(ink).child(t("header.e2eeBackupTitle").upper()));
        if needs_restore {
            let can = !state.busy && !typed.trim().is_empty();
            section = section
                .child(hint(t("header.e2eeBackupRestoreNeeded")))
                .child(label(t("header.e2eeBackupPlaceholder")))
                .child(input_box)
                .child(primary("e2ee-s-unlock", t(if state.busy { "header.e2eeBackupUnlocking" } else { "header.e2eeBackupUnlock" }), can).when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.e2ee_save_or_restore(Where::Settings, cx)))));
        } else if pin_mode && !state.editing_settings {
            section = section.child(hint(t("header.e2eeBackupActive"))).child(
                div()
                    .mt(px(10.))
                    .flex()
                    .gap(px(8.))
                    .child(primary("e2ee-s-change", t("header.e2eeBackupChange"), true).mt(px(0.)).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.prompts.e2ee.as_mut() {
                            s.editing_settings = true;
                            s.error = None;
                            s.success = None;
                            s.settings_input.update(cx, |i, cx| i.clear(cx));
                        }
                        cx.notify();
                    })))
                    .child(div().id("e2ee-s-delete").h(px(42.)).px(px(16.)).rounded(px(10.)).flex().items_center().text_size(px(16.)).font_weight(FontWeight::EXTRA_BOLD).bg(rgb(0xef6b58)).text_color(rgb(0x15121f)).cursor_pointer().child(t("header.e2eeBackupDelete")).on_click(cx.listener(|this, _, _, cx| this.e2ee_delete(cx)))),
            );
        } else {
            let digits = typed.chars().filter(char::is_ascii_digit).count();
            let can = !state.busy && digits == 6;
            section = section
                .child(hint(t(if status.has_backup && status.mode == "password" { "header.e2eeBackupAutoActive" } else { "header.e2eeBackupMissing" })))
                .child(label(t("header.e2eeBackupPlaceholder")))
                .child(input_box)
                .child(primary("e2ee-s-save", t(if state.busy { "header.e2eeBackupSaving" } else { "header.e2eeBackupSave" }), can).when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.e2ee_save_or_restore(Where::Settings, cx)))));
        }
        if let Some(error) = &state.error {
            section = section.child(div().mt(px(8.)).text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0xf43f5e)).child(error.clone()));
        }
        if let Some(ok) = &state.success {
            section = section.child(div().mt(px(8.)).text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0x34d399)).child(ok.clone()));
        }
        vec![section.into_any_element()]
    }
}
