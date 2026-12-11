//! RolePickerDialog and RolePickList (components/role-picker.tsx, `.role-pick*` in globals.css):
//! server menu → "Pick your roles". Each tap saves straight away (POST /api/servers/<id>/role-picker).
//! The list is also what the welcome gate shows (welcome_gate.rs).

use std::collections::HashSet;

use gpui::{AnyElement, Context, FontWeight, Hsla, Stateful, Window, div, prelude::*, px, rgb, rgba};
use serde_json::json;

use super::Shell;
use crate::i18n::{t, tv};
use crate::model::Role;
use crate::theme::Theme;
use crate::ui;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Saving {
    Idle,
    Saving,
    Saved,
    Failed,
}

pub(super) struct RolePicker {
    server_id: String,
    /// None until the GET answers.
    selected: Option<HashSet<String>>,
    status: Saving,
    latest: u64,
}

/// Where a tap on a role goes.
#[derive(Clone, Copy)]
pub(super) enum PickTarget {
    Dialog,
    Gate,
}

/// pickableRoles: offered and without permissions, in the admin's order.
pub(super) fn pickable_roles(roles: &[Role]) -> Vec<&Role> {
    let mut list: Vec<&Role> = roles.iter().filter(|r| r.pick.is_some() && r.permissions == 0).collect();
    list.sort_by_key(|r| r.pick.as_ref().map(|p| p.order).unwrap_or(0));
    list
}

/// roleHandle: spaces become dashes (@Game-Master).
fn role_handle(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join("-")
}

/// `.discord-btn` (primary-indigo or secondary-gray).
pub(super) fn discord_btn(id: &'static str, text: String, primary: bool) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(18.))
        .py(px(9.))
        .rounded(px(4.))
        .bg(if primary { Hsla::from(Theme::lavender()) } else { rgb(0x4e5058).into() })
        .text_size(px(13.5))
        .line_height(px(20.25))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if primary { Hsla::from(rgb(0x15121f)) } else { gpui::white() })
        .cursor_pointer()
        .child(text)
}

/// RolePickList: a grid of `.role-pick` buttons, `width` px wide (auto-fill, minmax(200px, 1fr), gap 8).
pub(super) fn render_pick_list(roles: &[Role], selected: &HashSet<String>, width: f32, target: PickTarget, cx: &mut Context<Shell>) -> AnyElement {
    let offered = pickable_roles(roles);
    let cols = (((width + 8.) / 208.).floor() as usize).max(1);
    let item_w = (width - 8. * (cols as f32 - 1.)) / cols as f32;
    let lavender: Hsla = Theme::lavender().into();
    let ink: Hsla = Theme::ink().into();
    let mut list = div().flex().flex_col().gap(px(8.));
    for (r, chunk) in offered.chunks(cols).enumerate() {
        let mut row = div().flex().gap(px(8.));
        for (c, role) in chunk.iter().enumerate() {
            let on = selected.contains(&role.id);
            let pick = role.pick.clone().unwrap_or_default();
            let id = role.id.clone();
            let name_color = crate::theme::css_color(&role.color).unwrap_or(ink);
            let gray = |a: f32| Hsla { h: 0., s: 0., l: 0.498, a };
            row = row.child(
                div()
                    .id(gpui::SharedString::from(format!("role-pick-{r}-{c}")))
                    .w(px(item_w))
                    .flex_none()
                    .min_h(px(52.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if on { lavender } else { gray(0.25) })
                    .bg(if on { lavender.opacity(0.18) } else { gray(0.08) })
                    .when(!on, |d| d.hover(move |s| s.bg(gray(0.16))))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .cursor_pointer()
                    .child(div().flex_none().w(px(28.)).flex().justify_center().text_size(px(22.)).line_height(px(22.)).text_color(ink).child(if pick.emoji.is_empty() { "•".to_string() } else { pick.emoji.clone() }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(name_color).child(role.name.clone()))
                            .when(!pick.note.is_empty(), |d| d.child(div().text_size(px(12.)).line_height(px(16.2)).text_color(ink.opacity(0.75)).child(pick.note.clone()))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .size(px(20.))
                            .rounded_full()
                            .border(px(1.5))
                            .border_color(if on { lavender } else { gray(0.5) })
                            .when(on, |d| d.bg(lavender))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(on, |d| d.child(ui::icon("check", 14., rgb(0x15121f)))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_pick(target, id.clone(), cx))),
            );
        }
        list = list.child(row);
    }
    list.into_any_element()
}

impl Shell {
    /// pickableRoles(activeServer.roles).length > 0: whether the server menu offers Pick your roles.
    pub(super) fn roles_offered(&self) -> bool {
        self.server().is_some_and(|s| !pickable_roles(&s.roles).is_empty())
    }

    /// Development: tap the n-th offered role once, when the picker has loaded.
    pub(super) fn dev_role_picker_tap(&mut self, n: usize, cx: &mut Context<Self>) {
        let ready = self.role_picker.as_ref().is_some_and(|p| p.selected.is_some() && p.status == Saving::Idle && p.latest == 0);
        if !ready {
            return;
        }
        let id = self.server().and_then(|s| pickable_roles(&s.roles).get(n).map(|r| r.id.clone()));
        if let Some(id) = id {
            self.toggle_dialog_pick(id, cx);
        }
    }

    /// Server menu → Pick your roles.
    pub(super) fn open_role_picker(&mut self, cx: &mut Context<Self>) {
        let Some(server_id) = self.server().map(|s| s.id.clone()) else { return };
        self.server_menu = false;
        self.role_picker = Some(RolePicker { server_id: server_id.clone(), selected: None, status: Saving::Idle, latest: 0 });
        let client = self.client.clone();
        let path = format!("/api/servers/{}/role-picker", url::form_urlencoded::byte_serialize(server_id.as_bytes()).collect::<String>());
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
            this.update(cx, |this, cx| {
                let ids: HashSet<String> = result.ok().and_then(|v| v.get("roleIds").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_string)).collect())).unwrap_or_default();
                if let Some(p) = this.role_picker.as_mut().filter(|p| p.server_id == server_id) {
                    p.selected = Some(ids);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn close_role_picker(&mut self, cx: &mut Context<Self>) {
        self.role_picker = None;
        cx.notify();
    }

    pub(super) fn toggle_pick(&mut self, target: PickTarget, role_id: String, cx: &mut Context<Self>) {
        match target {
            PickTarget::Gate => self.toggle_gate_pick(role_id, cx),
            PickTarget::Dialog => self.toggle_dialog_pick(role_id, cx),
        }
    }

    /// toggle(): flip it, save the whole set; a failure puts the old set back.
    fn toggle_dialog_pick(&mut self, role_id: String, cx: &mut Context<Self>) {
        let Some(p) = self.role_picker.as_mut() else { return };
        let Some(before) = p.selected.clone() else { return };
        let mut next = before.clone();
        if !next.remove(&role_id) {
            next.insert(role_id);
        }
        p.selected = Some(next.clone());
        p.status = Saving::Saving;
        p.latest += 1;
        let (call, server_id) = (p.latest, p.server_id.clone());
        let client = self.client.clone();
        let path = format!("/api/servers/{}/role-picker", url::form_urlencoded::byte_serialize(server_id.as_bytes()).collect::<String>());
        let mut ids: Vec<String> = next.into_iter().collect();
        ids.sort();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post(&path, json!({ "roleIds": ids })) }).await;
            this.update(cx, |this, cx| {
                let Some(p) = this.role_picker.as_mut().filter(|p| p.latest == call) else { return };
                match result {
                    Ok(v) => {
                        p.selected = Some(v.get("roleIds").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_string)).collect()).unwrap_or_default());
                        p.status = Saving::Saved;
                    }
                    Err(_) => {
                        p.selected = Some(before);
                        p.status = Saving::Failed;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `.poll-dialog-backdrop` + `.poll-dialog-card`: the backdrop and the card inside it.
    pub(super) fn dialog_shell(id: &'static str, card_id: &'static str, card_w: f32, max_h: f32, on_backdrop: Option<Box<dyn Fn(&mut Shell, &mut Context<Shell>)>>, cx: &mut Context<Self>) -> (Stateful<gpui::Div>, Stateful<gpui::Div>) {
        let backdrop = div().id(id).absolute().inset_0().p(px(20.)).bg(rgba(0x000000bf)).flex().items_center().justify_center();
        let backdrop = match on_backdrop {
            Some(f) => backdrop.on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| f(this, cx))),
            None => backdrop.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        };
        let card = div()
            .id(card_id)
            .w(px(card_w))
            .max_h(px(max_h))
            .flex_none()
            .p(px(20.))
            .rounded(px(12.))
            .bg(rgb(0x2b2d31))
            .border_1()
            .border_color(Hsla::from(gpui::white()).opacity(0.1))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(16.)), blur_radius: px(32.), spread_radius: px(0.) }])
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
        (backdrop, card)
    }

    pub(super) fn render_role_picker(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.role_picker.as_ref()?;
        let server = self.server().filter(|s| s.id == p.server_id)?;
        let ink: Hsla = Theme::ink().into();
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        // min(560px, 100vw - 32px), held to the card's 520px max-width.
        let card_w = (vw - 32.).min(520.);
        let inner = card_w - 42.;
        let offered = pickable_roles(&server.roles);
        let example = offered.first().map(|r| format!("@{}", role_handle(&r.name))).unwrap_or_else(|| "@role".into());
        let hint = |text: String| div().my(px(8.)).text_size(px(13.)).line_height(px(19.5)).text_color(ink.opacity(0.75)).child(text);
        let (backdrop, card) = Self::dialog_shell("role-picker-backdrop", "role-picker", card_w, vh - 48., Some(Box::new(|this, cx| this.close_role_picker(cx))), cx);
        let body: AnyElement = match &p.selected {
            Some(selected) if !offered.is_empty() => render_pick_list(&server.roles, selected, inner, PickTarget::Dialog, cx),
            Some(_) => hint(t("rolePicker.none")).into_any_element(),
            None => div().text_size(px(14.)).text_color(Theme::muted()).child("…").into_any_element(),
        };
        let (status_text, status_color) = match p.status {
            Saving::Idle => (String::new(), ink.opacity(0.75)),
            Saving::Saving => ("…".to_string(), ink.opacity(0.75)),
            Saving::Saved => (t("rolePicker.saved"), ink.opacity(0.75)),
            Saving::Failed => (t("rolePicker.failed"), Hsla::from(rgb(0xf23f43))),
        };
        Some(
            backdrop
                .child(
                    card.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(16.)).line_height(px(24.)).text_color(ink).child(t("rolePicker.title")))
                            .child(
                                div()
                                    .id("role-picker-x")
                                    .p(px(6.))
                                    .rounded(px(4.))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Hsla::from(gpui::white()).opacity(0.1)))
                                    .child(ui::icon("x", 18., rgb(0xb5bac1)))
                                    .on_click(cx.listener(|this, _, _, cx| this.close_role_picker(cx))),
                            ),
                    )
                    .child(hint(tv("rolePicker.hint", &[("example", &example)])))
                    .child(body)
                    .child(
                        div()
                            .mt(px(16.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(13.)).line_height(px(19.5)).text_color(status_color).child(status_text))
                            .child(discord_btn("role-picker-done", t("rolePicker.done"), true).on_click(cx.listener(|this, _, _, cx| this.close_role_picker(cx)))),
                    ),
                )
                .into_any_element(),
        )
    }
}
