//! The server directory (components/onboarding-directory-dialog.tsx): the rail's compass opens it on
//! Discover (public servers to join or open), "+" opens it on Create (a name, a short description,
//! a starter template or a Discord template link, public or not), and Invite joins by code or link.

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, SharedString, Subscription, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::Theme;
use crate::ui;

/// SERVER_TEMPLATES (lib/server-templates.ts): id and icon; the title is `template.<id>.title`.
const TEMPLATES: [(&str, &str); 8] = [("gaming", "🎮"), ("dnd", "🐉"), ("community", "🌐"), ("study", "📚"), ("friends", "☕"), ("creator", "🎬"), ("devteam", "💻"), ("bookclub", "📖")];

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DirTab {
    Discover,
    Invite,
    Create,
}

pub(super) struct Directory {
    tab: DirTab,
    list: Vec<Value>,
    loading: bool,
    joining: Option<String>,
    busy: bool,
    invite: Entity<TextInput>,
    name: Entity<TextInput>,
    desc: Entity<TextInput>,
    template: String,
    public: bool,
    _subs: Vec<Subscription>,
}

/// looksLikeDiscordTemplate()
fn discord_template(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("discord.new/") || lower.contains("discord.com/template/") || lower.contains("discordapp.com/template/")
}

impl Shell {
    pub(super) fn open_directory(&mut self, tab: DirTab, window: &mut Window, cx: &mut Context<Self>) {
        let look = || Look { size: 14., line_height: 20., height: 20., color: Theme::ink().into(), placeholder: Hsla::from(Theme::muted()) };
        let invite = cx.new(|cx| TextInput::new(t("onboarding.invitePlaceholder"), cx).look(look()));
        let name = cx.new(|cx| TextInput::new(t("discordMove.createPlaceholder"), cx).look(look()));
        let desc = cx.new(|cx| TextInput::new(t("onboarding.shortDescPlaceholder"), cx).look(look()));
        let subs = [(&invite, DirTab::Invite), (&name, DirTab::Create), (&desc, DirTab::Create)]
            .into_iter()
            .map(|(input, which)| {
                cx.subscribe_in(input, window, move |this, _, event, _, cx| match event {
                    InputEvent::Submit if which == DirTab::Invite => this.directory_join_invite(cx),
                    InputEvent::Submit => this.directory_create(cx),
                    InputEvent::Escape => {
                        this.directory = None;
                        cx.notify();
                    }
                    InputEvent::Changed => cx.notify(),
                })
            })
            .collect();
        if tab == DirTab::Create {
            window.focus(&gpui::Focusable::focus_handle(&name, cx));
        }
        self.directory = Some(Directory { tab, list: Vec::new(), loading: true, joining: None, busy: false, invite, name, desc, template: String::new(), public: false, _subs: subs });
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.get_value("/api/servers/public") }).await;
            this.update(cx, |this, cx| {
                if let Some(d) = this.directory.as_mut() {
                    d.loading = false;
                    if let Ok(reply) = reply {
                        d.list = reply["servers"].as_array().cloned().unwrap_or_default();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// After joining or creating: the server list again, then that server (and channel).
    fn directory_land(&mut self, server: Option<String>, channel: Option<String>, note: String, cx: &mut Context<Self>) {
        self.directory = None;
        self.set_notice(note, cx);
        self.load_servers(cx);
        if let Some(server) = server {
            match channel {
                Some(channel) => self.open_server_channel(server, channel, cx),
                None => self.open_server(server, cx),
            }
        }
        cx.notify();
    }

    fn directory_join_public(&mut self, server_id: String, cx: &mut Context<Self>) {
        let Some(d) = self.directory.as_mut() else { return };
        d.joining = Some(server_id.clone());
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/servers/public", json!({ "serverId": server_id })) }).await;
            this.update(cx, |this, cx| {
                match reply {
                    Ok(v) => this.directory_land(v["joinedServerId"].as_str().map(String::from), None, t("onboarding.joined"), cx),
                    Err(e) => {
                        if let Some(d) = this.directory.as_mut() {
                            d.joining = None;
                        }
                        let text = format!("{e:#}");
                        this.set_notice(if text.is_empty() { t("onboarding.joinError") } else { text }, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// handleJoinByInvite(): a code, or a link holding one.
    fn directory_join_invite(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.directory.as_mut() else { return };
        let raw = d.invite.read(cx).text().trim().to_string();
        if raw.is_empty() || d.busy {
            return;
        }
        let code = ["hangout?", "invite/", "/i/"]
            .iter()
            .find_map(|marker| raw.to_ascii_lowercase().find(marker).map(|i| raw[i + marker.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect::<String>()))
            .filter(|c| !c.is_empty())
            .unwrap_or(raw)
            .to_uppercase();
        d.busy = true;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/servers/membership", json!({ "action": "join", "code": code })) }).await;
            this.update(cx, |this, cx| {
                match reply {
                    Ok(v) => this.directory_land(v["serverId"].as_str().map(String::from), v["channelId"].as_str().map(String::from), t("onboarding.joinedInvite"), cx),
                    Err(e) => {
                        if let Some(d) = this.directory.as_mut() {
                            d.busy = false;
                        }
                        let text = format!("{e:#}");
                        this.set_notice(if text.is_empty() { t("onboarding.invalidInvite") } else { text }, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// handleCreateServer(): a starter template, or a Discord template link copied over.
    fn directory_create(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.directory.as_mut() else { return };
        let name = d.name.read(cx).text().trim().to_string();
        if name.is_empty() || d.busy {
            return;
        }
        let desc = d.desc.read(cx).text().trim().to_string();
        let locale = crate::i18n::locale();
        let body = if discord_template(&name) {
            let mut b = json!({ "discordTemplate": name, "isPublic": d.public, "locale": locale });
            if !desc.is_empty() {
                b["description"] = json!(desc);
            }
            b
        } else {
            let mut b = json!({ "name": name, "description": if desc.is_empty() { Value::Null } else { json!(desc) }, "isPublic": d.public, "locale": locale });
            if !d.template.is_empty() {
                b["templateId"] = json!(d.template);
            }
            b
        };
        d.busy = true;
        let client = self.client.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/servers", body) }).await;
            this.update(cx, |this, cx| {
                match reply {
                    Ok(v) => {
                        let name = v["server"]["name"].as_str().unwrap_or("").to_string();
                        this.directory_land(v["server"]["id"].as_str().map(String::from), None, tv("onboarding.created", &[("name", &name)]), cx)
                    }
                    Err(e) => {
                        if let Some(d) = this.directory.as_mut() {
                            d.busy = false;
                        }
                        let text = format!("{e:#}");
                        this.set_notice(if text.is_empty() { t("onboarding.createError") } else { text }, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_directory(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.directory.as_ref()?;
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let line: Hsla = Theme::line().into();
        let lavender: Hsla = Theme::lavender().into();
        let on_accent: Hsla = Theme::on_accent().into();
        let vw = f32::from(window.viewport_size().width);
        let card_w = (vw - 40.).min(576.);
        let tab = |id: &'static str, glyph: &'static str, label: String, which: DirTab| {
            let on = d.tab == which;
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .py(px(8.))
                .rounded(px(8.))
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(on, |b| b.bg(lavender).text_color(on_accent))
                .when(!on, |b| b.text_color(muted).hover(move |s| s.text_color(ink)))
                .when(vw >= 640., |b| b.child(ui::icon(glyph, 14., if on { on_accent } else { muted })))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(d) = this.directory.as_mut() {
                        d.tab = which;
                        let focus = match which {
                            DirTab::Invite => Some(d.invite.clone()),
                            DirTab::Create => Some(d.name.clone()),
                            DirTab::Discover => None,
                        };
                        if let Some(input) = focus {
                            window.focus(&gpui::Focusable::focus_handle(&input, cx));
                        }
                    }
                    cx.notify();
                }))
        };
        let field = |input: &Entity<TextInput>, py: f32| {
            let focused = gpui::Focusable::focus_handle(input, cx).is_focused(window);
            div()
                .w_full()
                .px(px(12.))
                .py(px(py))
                .rounded(px(8.))
                .bg(Theme::paper())
                .border_1()
                .border_color(if focused { lavender } else { line })
                .child(input.clone())
        };
        let label = |text: String| div().mb(px(4.)).text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::MEDIUM).text_color(muted).child(text);
        let wide_button = |id: &'static str, text: String, enabled: bool| {
            div()
                .id(id)
                .w_full()
                .py(px(10.))
                .rounded(px(8.))
                .bg(lavender)
                .flex()
                .justify_center()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(on_accent)
                .when(!enabled, |b| b.opacity(0.5))
                .when(enabled, |b| b.cursor_pointer())
                .child(text)
        };

        let body: AnyElement = match d.tab {
            DirTab::Discover => {
                let mut list = div().id("directory-list").max_h(px(320.)).overflow_y_scroll().pr(px(4.)).flex().flex_col().gap(px(10.));
                if d.loading {
                    list = list.child(div().py(px(24.)).flex().justify_center().text_size(px(14.)).text_color(muted).child(t("onboarding.loadingPublic")));
                } else if d.list.is_empty() {
                    list = list.child(
                        div()
                            .py(px(32.))
                            .px(px(16.))
                            .rounded(px(12.))
                            .bg(Theme::paper())
                            .border_1()
                            .border_color(line)
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(div().mb(px(4.)).text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(muted).child(t("onboarding.noPublicTitle")))
                            .child(div().mb(px(16.)).text_size(px(12.)).text_color(muted).child(t("onboarding.noPublicDesc")))
                            .child(
                                div()
                                    .id("directory-empty-create")
                                    .px(px(16.))
                                    .py(px(8.))
                                    .rounded(px(8.))
                                    .bg(lavender)
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(on_accent)
                                    .cursor_pointer()
                                    .child(t("onboarding.tab.create"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(d) = this.directory.as_mut() {
                                            d.tab = DirTab::Create;
                                            window.focus(&gpui::Focusable::focus_handle(&d.name, cx));
                                        }
                                        cx.notify();
                                    })),
                            ),
                    );
                } else {
                    for (n, srv) in d.list.iter().enumerate() {
                        let id = srv["id"].as_str().unwrap_or("").to_string();
                        let joined = srv["joined"].as_bool().unwrap_or(false);
                        let raid = srv["raidMode"].as_bool().unwrap_or(false);
                        let members = srv["memberCount"].as_u64().unwrap_or(0);
                        let color = crate::theme::css_color(srv["color"].as_str().unwrap_or("")).unwrap_or(gpui::rgb(0xc4b5fd).into());
                        let picture = self.picture(&srv["iconUrl"].as_str().map(str::to_string));
                        let description = srv["description"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
                        let joining = d.joining.as_deref() == Some(id.as_str());
                        let button = if joined {
                            let open_id = id.clone();
                            div()
                                .id(SharedString::from(format!("directory-open-{n}")))
                                .flex_none()
                                .px(px(12.))
                                .py(px(6.))
                                .rounded(px(8.))
                                .bg(line)
                                .hover(|s| s.bg(Theme::lavender_soft()))
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink)
                                .cursor_pointer()
                                .child(t("onboarding.open"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.directory = None;
                                    this.open_server(open_id.clone(), cx);
                                }))
                        } else {
                            let join_id = id.clone();
                            div()
                                .id(SharedString::from(format!("directory-join-{n}")))
                                .flex_none()
                                .px(px(12.))
                                .py(px(6.))
                                .rounded(px(8.))
                                .bg(lavender)
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(on_accent)
                                .when(raid || joining, |b| b.opacity(0.5))
                                .when(!raid && !joining, |b| b.cursor_pointer())
                                .child(if raid { t("onboarding.locked") } else if joining { t("chat.invite.joining") } else { t("common.join") })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !raid && this.directory.as_ref().is_some_and(|d| d.joining.is_none()) {
                                        this.directory_join_public(join_id.clone(), cx);
                                    }
                                }))
                        };
                        list = list.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.))
                                .p(px(12.))
                                .rounded(px(12.))
                                .bg(Theme::paper())
                                .border_1()
                                .border_color(line)
                                .hover(move |s| s.border_color(lavender))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.))
                                        .min_w_0()
                                        .child(
                                            div()
                                                .flex_none()
                                                .size(px(40.))
                                                .rounded(px(12.))
                                                .overflow_hidden()
                                                .bg(color)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(14.))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(gpui::rgb(0x111111))
                                                .map(|b| match picture {
                                                    Some(url) => b.child(gpui::img(url).size(px(40.)).object_fit(gpui::ObjectFit::Cover)),
                                                    None => b.child(srv["icon"].as_str().unwrap_or("").to_string()),
                                                }),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(srv["name"].as_str().unwrap_or("").to_string()))
                                                .when_some(description, |b, text| b.child(div().truncate().text_size(px(12.)).text_color(muted).child(text)))
                                                // SHOW_MEMBERS_FROM: small numbers are left out.
                                                .when(members >= 10, |b| {
                                                    b.child(div().mt(px(2.)).flex().items_center().gap(px(4.)).text_size(px(11.)).text_color(muted).child(ui::icon("users", 11., muted)).child(format!("{} {}", members, if members == 1 { "member" } else { "members" })))
                                                }),
                                        ),
                                )
                                .child(button),
                        );
                    }
                }
                list.into_any_element()
            }
            DirTab::Invite => div()
                .py(px(8.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(div().child(label(t("onboarding.inviteLabel"))).child(field(&d.invite, 10.)))
                .child({
                    let ready = !d.invite.read(cx).text().trim().is_empty() && !d.busy;
                    wide_button("directory-join", t(if d.busy { "chat.invite.joining" } else { "chat.invite.joinServer" }), ready).on_click(cx.listener(|this, _, _, cx| this.directory_join_invite(cx)))
                })
                .into_any_element(),
            DirTab::Create => {
                let name_text = d.name.read(cx).text();
                let link = discord_template(name_text.trim());
                let cols = if vw >= 640. { 3. } else { 2. };
                let inner = card_w - 2. - 2. * if vw >= 640. { 24. } else { 20. } - 4.;
                let cell = (inner - 6. * (cols - 1.)) / cols;
                let chip = |id: SharedString, text: String, on: bool, value: &'static str| {
                    div()
                        .id(id)
                        .w(px(cell))
                        .p(px(8.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(if on { lavender } else { line })
                        .bg(if on { Hsla::from(Theme::lavender_soft()) } else { Theme::paper().into() })
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(if on { ink } else { muted })
                        .when(on, |b| b.font_weight(FontWeight::SEMIBOLD))
                        .when(!on, |b| b.hover(move |s| s.text_color(ink)))
                        .cursor_pointer()
                        .child(div().truncate().child(text))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(d) = this.directory.as_mut() {
                                d.template = value.to_string();
                            }
                            cx.notify();
                        }))
                };
                let mut grid = div().flex().flex_wrap().gap(px(6.)).child(chip("tpl-blank".into(), format!("✨ {}", t("template.blank")), d.template.is_empty(), ""));
                for (id, glyph) in TEMPLATES {
                    grid = grid.child(chip(SharedString::from(format!("tpl-{id}")), format!("{glyph} {}", t(&format!("template.{id}.title"))), d.template == id, id));
                }
                let public = d.public;
                div()
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(div().child(label(t("onboarding.serverName"))).child(field(&d.name, 8.)).child(div().mt(px(4.)).text_size(px(11.)).text_color(muted).child(t("discordMove.createHint"))))
                    .child(div().child(label(t("onboarding.shortDesc"))).child(field(&d.desc, 8.)))
                    .child(div().child(label(t("template.pickerLabel"))).child(div().id("tpl-grid").max_h(px(160.)).overflow_y_scroll().pr(px(4.)).when(link, |b| b.opacity(0.4)).child(grid)))
                    .child(
                        div()
                            .id("directory-public")
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .p(px(12.))
                            .rounded(px(12.))
                            .bg(Theme::paper())
                            .border_1()
                            .border_color(line)
                            .cursor_pointer()
                            .child(div().child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(ink).child(t("onboarding.publicServer"))).child(div().text_size(px(12.)).text_color(muted).child(t("onboarding.publicServerDesc"))))
                            .child(super::server_settings::checkbox(public, false))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(d) = this.directory.as_mut() {
                                    d.public = !d.public;
                                }
                                cx.notify();
                            })),
                    )
                    .child({
                        let ready = !name_text.trim().is_empty() && !d.busy;
                        wide_button("directory-create", t(if d.busy { "onboarding.creating" } else { "onboarding.tab.create" }), ready).on_click(cx.listener(|this, _, _, cx| this.directory_create(cx)))
                    })
                    .into_any_element()
            }
        };
        Some(
            div()
                .id("directory-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::hsla(0., 0., 0., 0.6))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.directory = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("directory")
                        .w(px(card_w))
                        .p(px(if vw >= 640. { 24. } else { 20. }))
                        .rounded(px(16.))
                        .bg(Theme::panel())
                        .border_1()
                        .border_color(line)
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: gpui::point(px(0.), px(25.)), blur_radius: px(50.), spread_radius: px(-12.) }])
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .mb(px(16.))
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .mr(px(12.))
                                        .flex()
                                        .items_center()
                                        .gap(px(10.))
                                        .child(div().flex_none().child(ui::icon("compass", 22., lavender)))
                                        .child(div().flex_1().min_w_0().child(div().text_size(px(18.)).line_height(px(28.)).font_weight(FontWeight::BOLD).text_color(ink).child(t("onboarding.title"))).child(div().text_size(px(12.)).line_height(px(16.)).text_color(muted).child(t("onboarding.subtitle")))),
                                )
                                .child(
                                    div()
                                        .id("directory-close")
                                        .p(px(6.))
                                        .rounded(px(8.))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(Theme::line()))
                                        .tooltip(ui::tooltip(t("common.close")))
                                        .child(ui::icon("x", 18., muted))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.directory = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .mb(px(20.))
                                .p(px(4.))
                                .rounded(px(12.))
                                .bg(Theme::paper())
                                .border_1()
                                .border_color(line)
                                .flex()
                                .gap(px(6.))
                                .child(tab("dir-tab-discover", "globe", t("onboarding.tab.discover"), DirTab::Discover))
                                .child(tab("dir-tab-invite", "ticket", t("onboarding.tab.invite"), DirTab::Invite))
                                .child(tab("dir-tab-create", "plus", t("onboarding.tab.create"), DirTab::Create)),
                        )
                        .child(body),
                )
                .into_any_element(),
        )
    }
}
