//! Settings -> Server / Community -> Invites (settings/invites-tab.tsx): account invite codes
//! (people with a code can make an account here), their defaults, and for the owner who may make codes.
//! Shown only to the owner and people allowed to invite (canCreateInvites).

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AnyElement, AppContext as _, Context, Entity, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::{MONO_FONT, Theme};
use crate::ui;

/// INVITE_USE_CHOICES in lib/invite-limits.ts.
const USES: [u32; 9] = [1, 5, 10, 25, 50, 100, 200, 500, 1000];

/// Whether the nav lists Invites (set from the account every render).
pub(super) static CAN_INVITE: AtomicBool = AtomicBool::new(false);

pub(super) struct Invites {
    list: Option<Vec<Value>>,
    perms: Option<Vec<Value>>,
    /// 0 is "their choice" / "none"; the rest index the themes / servers.
    theme: usize,
    server: usize,
    uses: usize,
    /// Which select is open: "theme", "server" or "uses".
    menu: Option<&'static str>,
    updating: Option<String>,
    search: Entity<TextInput>,
}

impl Invites {
    pub(super) fn new(cx: &mut Context<Shell>) -> Self {
        let look = Look { size: 16., line_height: 24., height: 24., color: gpui::white().into(), placeholder: Hsla::from(Theme::ink()).opacity(0.5) };
        let search = cx.new(|cx| TextInput::new(t("settings.invites.filterPlaceholder"), cx).look(look));
        cx.subscribe(&search, |_: &mut Shell, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            }
        })
        .detach();
        Self { list: None, perms: None, theme: 0, server: 0, uses: 0, menu: None, updating: None, search }
    }
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl Shell {
    /// The tab opened: the codes, and for the owner who may make them.
    pub(super) fn load_invites(&mut self, cx: &mut Context<Self>) {
        let admin = self.me.is_admin;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let list = client.get_value("/api/invites").ok();
                    let perms = if admin { client.get_value("/api/invites/permissions").ok() } else { None };
                    (list, perms)
                })
                .await;
            this.update(cx, |this, cx| {
                if let Some(list) = result.0 {
                    this.extras.invites.list = Some(list["invites"].as_array().cloned().unwrap_or_default());
                }
                if let Some(perms) = result.1 {
                    this.extras.invites.perms = Some(perms["users"].as_array().cloned().unwrap_or_default());
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn invite_status(&mut self, text: String, cx: &mut Context<Self>) {
        self.settings_status(Some(text.clone()), cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(3000)).await;
            this.update(cx, |this, cx| this.settings_status_if(&text, cx)).ok();
        })
        .detach();
    }

    fn create_invite(&mut self, cx: &mut Context<Self>) {
        let i = &self.extras.invites;
        let themes = crate::theme::builtin_themes();
        let mut body = json!({ "maxUses": USES[i.uses] });
        if i.theme > 0 {
            if let Some(theme) = themes.get(i.theme - 1) {
                body["defaultTheme"] = json!(theme.id);
            }
        }
        if i.server > 0 {
            if let Some(server) = self.servers.get(i.server - 1) {
                body["defaultServerId"] = json!(server.id);
            }
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/invites", body) }).await;
            this.update(cx, |this, cx| match result {
                Ok(v) => {
                    if let (Some(list), invite) = (this.extras.invites.list.as_mut(), v["invite"].clone()) {
                        list.insert(0, invite);
                    }
                    this.invite_status("Invite code created! Copy the link or code to share.".into(), cx);
                }
                Err(e) => {
                    let message = e.to_string();
                    this.settings_error(if message.is_empty() { "Could not make a code.".into() } else { message }, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn revoke_invite(&mut self, code: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let path = format!("/api/invites?code={}", url::form_urlencoded::byte_serialize(code.as_bytes()).collect::<String>());
        let mark = code.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx.background_executor().spawn(async move { client.settings_delete(&path, json!({})) }).await;
            this.update(cx, |this, cx| {
                if let Some(list) = this.extras.invites.list.as_mut() {
                    for invite in list.iter_mut().filter(|v| v["code"] == mark.as_str()) {
                        invite["revoked"] = json!(true);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn settings_toggle_invite(&mut self, user_id: String, current: bool, cx: &mut Context<Self>) {
        self.extras.invites.updating = Some(user_id.clone());
        let client = self.client.clone();
        let body = json!({ "userId": user_id, "canInvite": !current });
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/invites/permissions", body) }).await;
            this.update(cx, |this, cx| {
                this.extras.invites.updating = None;
                match result {
                    Ok(v) => {
                        let can = v["canInvite"].as_bool().unwrap_or(!current);
                        if let Some(perms) = this.extras.invites.perms.as_mut() {
                            for u in perms.iter_mut().filter(|u| u["id"] == user_id.as_str()) {
                                u["canInvite"] = json!(can);
                            }
                        }
                    }
                    Err(e) => this.settings_error(e.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_invites_page(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let i = &self.extras.invites;
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let hint_color: Hsla = rgb(0xaaaeba).into();
        let themes = crate::theme::builtin_themes();
        let mut out: Vec<AnyElement> = Vec::new();
        out.push(div().mb(px(12.)).text_size(px(13.)).line_height(px(19.5)).text_color(hint_color).child(t("settings.invites.intro")).into_any_element());

        // The three selects.
        let theme_options: Vec<String> = std::iter::once(t("settings.invites.theirChoice")).chain(themes.iter().map(|x| x.name.clone())).collect();
        let server_options: Vec<String> = std::iter::once(t("settings.invites.none")).chain(self.servers.iter().map(|x| x.name.clone())).collect();
        let uses_options: Vec<String> = USES.iter().map(|&n| if n == 1 { t("settings.invites.onePerson") } else { tv("settings.invites.manyPeople", &[("count", &n.to_string())]) }).collect();
        let select = |key: &'static str, label: String, options: Vec<String>, current: usize, cx: &mut Context<Self>| {
            let open = i.menu == Some(key);
            let mut sel = div().relative().child(
                div()
                    .id(SharedString::from(format!("inv-sel-{key}")))
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(17.))
                    .px(px(4.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(ink)
                    .child(options.get(current).cloned().unwrap_or_default())
                    .child(ui::icon("chevron-down", 14., ink))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let i = &mut this.extras.invites;
                        i.menu = if i.menu == Some(key) { None } else { Some(key) };
                        cx.notify();
                    })),
            );
            if open {
                let mut list = div().absolute().top(px(22.)).left_0().right_0().max_h(px(240.)).py(px(4.)).rounded(px(8.)).bg(Theme::paper()).border_1().border_color(Theme::line()).shadow(ui::card_shadow()).flex().flex_col().overflow_hidden();
                for (n, name) in options.into_iter().enumerate() {
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("inv-opt-{key}-{n}")))
                            .px(px(12.))
                            .py(px(5.))
                            .text_size(px(13.))
                            .text_color(ink)
                            .cursor_pointer()
                            .when(n == current, |d| d.bg(ink.opacity(0.08)))
                            .hover(|s| s.bg(ink.opacity(0.08)))
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let i = &mut this.extras.invites;
                                match key {
                                    "theme" => i.theme = n,
                                    "server" => i.server = n,
                                    _ => i.uses = n,
                                }
                                i.menu = None;
                                cx.notify();
                            })),
                    );
                }
                sel = sel.child(gpui::deferred(list).with_priority(4));
            }
            div().flex_1().min_w(px(180.)).flex().flex_col().gap(px(4.)).text_size(px(12.)).line_height(px(18.)).text_color(muted).child(label).child(sel)
        };
        out.push(
            div()
                .mb(px(28.))
                .flex()
                .gap(px(12.))
                .child(select("theme", t("settings.invites.defaultTheme"), theme_options, i.theme, cx))
                .child(select("server", t("settings.invites.defaultServer"), server_options, i.server, cx))
                .child(select("uses", t("settings.invites.uses"), uses_options, i.uses, cx))
                .into_any_element(),
        );
        out.push(
            div()
                .flex()
                .child(
                    div()
                        .id("inv-create")
                        .h(px(42.))
                        .px(px(20.))
                        .rounded(px(10.))
                        .bg(Theme::lavender())
                        .flex()
                        .items_center()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(rgb(0x15121f))
                        .cursor_pointer()
                        .child(t("settings.invites.createBtn"))
                        .on_click(cx.listener(|this, _, _, cx| this.create_invite(cx))),
                )
                .into_any_element(),
        );

        // `.invite-list`.
        let line: Hsla = rgb(0x41434f).into();
        let ghost = |id: SharedString, label: String| {
            div().id(id).flex_none().px(px(10.)).py(px(6.)).rounded(px(8.)).border_1().border_color(rgb(0x4b4d5b)).text_size(px(13.)).line_height(px(19.5)).text_color(hint_color).cursor_pointer().hover(|s| s.bg(ink.opacity(0.06))).child(label)
        };
        let mut list = div().mt(px(14.)).flex().flex_col();
        let invites = i.list.clone().unwrap_or_default();
        for invite in &invites {
            let code = s(&invite["code"]);
            let tag: Vec<String> = [
                invite["defaultTheme"].as_str().filter(|x| !x.is_empty()).map(|id| themes.iter().find(|th| th.id == id).map(|th| th.name.clone()).unwrap_or_else(|| id.to_string())),
                invite["defaultServerId"].as_str().filter(|x| !x.is_empty()).map(|id| self.servers.iter().find(|sv| sv.id == id).map(|sv| sv.name.clone()).unwrap_or_else(|| id.to_string())),
            ]
            .into_iter()
            .flatten()
            .collect();
            let revoked = invite["revoked"].as_bool().unwrap_or(false);
            let spent = invite["spent"].as_bool().unwrap_or(false);
            let state = if revoked {
                t("settings.invites.revoked")
            } else if spent {
                t("settings.invites.used")
            } else {
                let max = invite["maxUses"].as_i64().filter(|m| *m != 0).map(|m| m.to_string()).unwrap_or_else(|| "∞".into());
                tv("settings.invites.usesCount", &[("used", &invite["uses"].as_i64().unwrap_or(0).to_string()), ("max", &max)])
            };
            let link = format!("https://hoffle.online/i/{}", url::form_urlencoded::byte_serialize(code.trim().to_uppercase().as_bytes()).collect::<String>());
            let (c1, c2, c3) = (code.clone(), code.clone(), code.clone());
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(line)
                    .text_size(px(13.))
                    .line_height(px(19.5))
                    .child(div().flex_none().px(px(10.)).py(px(6.)).rounded(px(8.)).bg(rgb(0x17181e)).font_family(MONO_FONT).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(code.clone()))
                    .when(!tag.is_empty(), |d| d.child(div().flex_none().text_size(px(12.)).text_color(muted).child(tag.join(" · "))))
                    .child(div().flex_1().text_color(muted).child(state))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(ghost(SharedString::from(format!("inv-link-{c1}")), t("settings.invites.copyLink")).on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()));
                                this.invite_status(t("settings.invites.linkCopied"), cx);
                            })))
                            .child(ghost(SharedString::from(format!("inv-code-{c2}")), t("settings.invites.copyCode")).on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(c2.clone()));
                                this.invite_status(t("settings.invites.codeCopied"), cx);
                            })))
                            .when(!revoked && !spent, |d| d.child(ghost(SharedString::from(format!("inv-rev-{c3}")), t("settings.invites.revoke")).on_click(cx.listener(move |this, _, _, cx| this.revoke_invite(c3.clone(), cx))))),
                    ),
            );
        }
        if invites.is_empty() {
            list = list.child(div().flex().py(px(10.)).border_t_1().border_color(line).text_size(px(13.)).line_height(px(19.5)).text_color(muted).child(t("settings.invites.empty")));
        }
        out.push(list.into_any_element());

        // Who may make codes (owner only).
        if self.me.is_admin {
            let query = i.search.read(cx).text().to_lowercase();
            let mut people = div().max_h(px(220.)).flex().flex_col().gap(px(8.)).overflow_hidden();
            let users = i.perms.clone().unwrap_or_default();
            for u in users.iter().filter(|u| query.is_empty() || s(&u["displayName"]).to_lowercase().contains(&query) || s(&u["username"]).to_lowercase().contains(&query)) {
                let id = s(&u["id"]);
                let can = u["canInvite"].as_bool().unwrap_or(false);
                let busy = i.updating.as_deref() == Some(id.as_str());
                let right: AnyElement = if u["isAdmin"].as_bool().unwrap_or(false) {
                    div().px(px(8.)).py(px(3.)).rounded(px(4.)).bg(rgba(0xebb93226)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xffd67c)).child(t("settings.invites.ownerAlways")).into_any_element()
                } else {
                    let (bg, fg, border): (Hsla, Hsla, Hsla) = if can { (rgba(0x57f28733).into(), rgb(0x57f287).into(), rgba(0x57f28766).into()) } else { (rgba(0xffffff14).into(), rgb(0xaaaeba).into(), rgb(0x4b4d5b).into()) };
                    let toggle = id.clone();
                    div()
                        .id(SharedString::from(format!("inv-perm-{id}")))
                        .px(px(12.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(fg)
                        .when(!busy, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.settings_toggle_invite(toggle.clone(), can, cx))))
                        .child(if busy { t("settings.invites.updating") } else if can { t("settings.invites.canInvite") } else { t("settings.invites.allowInvite") })
                        .into_any_element()
                };
                people = people.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(rgba(0xffffff0a))
                        .border_1()
                        .border_color(rgba(0xffffff0f))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(ui::avatar(self.picture(&u["avatarUrl"].as_str().map(str::to_string)), &s(&u["avatar"]), &s(&u["color"]), &s(&u["displayName"]), 28.))
                                .child(
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .gap(px(4.))
                                        .child(div().text_size(px(13.)).line_height(px(19.5)).font_weight(FontWeight::MEDIUM).text_color(gpui::white()).child(s(&u["displayName"])))
                                        .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(format!("@{}", s(&u["username"])))),
                                ),
                        )
                        .child(right),
                );
            }
            if users.is_empty() {
                people = people.child(div().text_center().text_size(px(13.)).line_height(px(19.5)).text_color(hint_color).child(t("settings.invites.loadingMembers")));
            }
            let focused = gpui::Focusable::focus_handle(i.search.read(cx), cx).is_focused(window);
            out.push(
                div()
                    .mt(px(24.))
                    .pt(px(20.))
                    .border_t_1()
                    .border_color(line)
                    .flex()
                    .flex_col()
                    .child(div().mb(px(4.)).text_size(px(15.)).line_height(px(22.5)).font_weight(FontWeight::SEMIBOLD).text_color(gpui::white()).child(t("settings.invites.permsTitle")))
                    .child(div().mb(px(12.)).text_size(px(13.)).line_height(px(19.5)).text_color(hint_color).child(t("settings.invites.permsDesc")))
                    .child(
                        div()
                            .mb(px(12.))
                            .h(px(42.))
                            .px(px(12.))
                            .rounded(px(10.))
                            .bg(rgb(0x17181e))
                            .border_1()
                            .border_color(if focused { Hsla::from(Theme::lavender()) } else { rgb(0x4b4d5b).into() })
                            .flex()
                            .items_center()
                            .child(div().flex_1().child(i.search.clone())),
                    )
                    .child(people)
                    .into_any_element(),
            );
        }
        out
    }
}
