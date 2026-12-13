//! Four small web pieces the native shell lacked:
//! - Settings -> Profile -> Connections -> Discord account (settings/discord-account.tsx);
//! - the server's Minecraft status in the channel sidebar (game-server-widget.tsx);
//! - servers on other Hoffles on the rail (chat/remote-servers-rail.tsx);
//! - Server Settings -> Access: "Let people from other Hoffles join" (server-settings/federation-access.tsx).
//!
//! Federation shows up exactly when the web shows it: the rail only with remote servers joined, the
//! Access card only when the instance federates at all (instanceMode is not "off").
//! The Minecraft server's settings panel itself is integrations.rs; the game overlay settings
//! (settings/overlay-settings.tsx) and the federated sign-in / consent pages are not in this app,
//! see PARITY.

use std::time::{Duration, Instant};

use gpui::{AnyElement, AppContext as _, Context, Entity, FontWeight, Hsla, ObjectFit, SharedString, Window, div, img, prelude::*, px, rgb};
use serde_json::{Value, json};

use super::Shell;
use super::context_menu::{Confirm, ConfirmAction};
use crate::i18n::{Upper, t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::{MONO_FONT, Theme};
use crate::ui;

/// How often an open sidebar asks the game server's status (POLL_MS).
const POLL: Duration = Duration::from_secs(45);

/// The editor's Connections tab: the links so far (`socialLinks`) and the add form.
pub(super) struct Conn {
    pub(super) links: Vec<(String, String, Option<String>)>,
    platform: usize,
    menu: bool,
    url: Entity<TextInput>,
    label: Entity<TextInput>,
}

/// SOCIAL_PLATFORMS in settings/profile-tab.tsx.
const PLATFORMS: [(&str, &str); 9] = [
    ("github", "GitHub"),
    ("twitter", "Twitter / X"),
    ("discord", "Discord"),
    ("youtube", "YouTube"),
    ("twitch", "Twitch"),
    ("instagram", "Instagram"),
    ("spotify", "Spotify"),
    ("steam", "Steam"),
    ("website", "Website"),
];

fn tuples(links: &[crate::model::SocialLink]) -> Vec<(String, String, Option<String>)> {
    links.iter().map(|l| (l.platform.clone(), l.url.clone(), l.label.clone().filter(|x| !x.is_empty()))).collect()
}

impl Conn {
    pub(super) fn new(links: &[crate::model::SocialLink], cx: &mut Context<Shell>) -> Self {
        let look = Look { size: 14.5, line_height: 20., height: 20., color: Theme::ink().into(), placeholder: Theme::muted().into() };
        let url = cx.new(|cx| TextInput::new("https://…", cx).look(look));
        let label = cx.new(|cx| TextInput::new(t("profileEditor.labelOptional"), cx).look(look));
        for input in [&url, &label] {
            cx.subscribe(input, |this: &mut Shell, _, event, cx| {
                if matches!(event, InputEvent::Submit) {
                    this.conn_add(cx);
                }
                cx.notify();
            })
            .detach();
        }
        Self { links: tuples(links), platform: 0, menu: false, url, label }
    }

    pub(super) fn reset(&mut self, links: &[crate::model::SocialLink]) {
        self.links = tuples(links);
    }

    pub(super) fn dirty(&self, links: &[crate::model::SocialLink]) -> bool {
        self.links != tuples(links)
    }

    pub(super) fn json(&self) -> Value {
        Value::Array(self.links.iter().map(|(p, u, l)| json!({ "platform": p, "url": u, "label": l })).collect())
    }
}

pub(super) struct Extras {
    pub(super) dmove: Option<super::dmove::DMove>,
    dmove_dev: bool,
    conn_dev: bool,
    pub(super) conn: super::conn_modal::ConnModal,
    pub(super) whisper: super::whisper::Whisper,
    mic: Option<crate::mic_test::MicTest>,
    mic_level: f32,
    mic_error: String,
    pub(super) invites: super::settings_invites::Invites,
    // Discord account link.
    discord: Option<Value>,
    discord_loading: bool,
    discord_busy: bool,
    discord_error: String,
    discord_copied: Option<Instant>,
    discord_polling: bool,
    // Game server widget.
    gs_for: Option<String>,
    gs: Option<Value>,
    gs_open: bool,
    gs_busy: bool,
    gs_output: String,
    gs_input: Entity<TextInput>,
    gs_loop: bool,
    // Remote servers on the rail.
    remote_started: bool,
    remote: Vec<Value>,
    // Server Settings -> Access.
    fed_for: Option<String>,
    fed: Option<(String, bool)>,
    fed_saving: bool,
}

impl Extras {
    pub(super) fn new(cx: &mut Context<Shell>) -> Self {
        let look = Look { size: 11., line_height: 16., height: 16., color: Theme::ink().into(), placeholder: Hsla::from(Theme::ink()).opacity(0.5) };
        let gs_input = cx.new(|cx| TextInput::new(t("sidebar.mc.rconPlaceholder"), cx).look(look).mono());
        cx.subscribe(&gs_input, |this: &mut Shell, _, event, cx| {
            if matches!(event, InputEvent::Submit) {
                this.gs_run(cx);
            }
        })
        .detach();
        Self {
            dmove: None,
            dmove_dev: false,
            conn_dev: false,
            conn: Default::default(),
            whisper: Default::default(),
            mic: None,
            mic_level: -80.,
            mic_error: String::new(),
            invites: super::settings_invites::Invites::new(cx),
            discord: None,
            discord_loading: false,
            discord_busy: false,
            discord_error: String::new(),
            discord_copied: None,
            discord_polling: false,
            gs_for: None,
            gs: None,
            gs_open: false,
            gs_busy: false,
            gs_output: String::new(),
            gs_input,
            gs_loop: false,
            remote_started: false,
            remote: Vec::new(),
            fed_for: None,
            fed: None,
            fed_saving: false,
        }
    }
}

fn enc(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

fn text_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl Shell {
    fn conn_mut(&mut self) -> Option<&mut Conn> {
        self.profile_editor.as_mut().map(|e| &mut e.conn)
    }

    /// The Add button: one more link, the form emptied.
    fn conn_add(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.profile_editor.as_ref().map(|e| &e.conn) else { return };
        let url = c.url.read(cx).text().trim().to_string();
        if url.is_empty() {
            return;
        }
        let label = c.label.read(cx).text().trim().to_string();
        let platform = PLATFORMS[c.platform].0.to_string();
        let (u, l) = (c.url.clone(), c.label.clone());
        if let Some(c) = self.conn_mut() {
            c.links.push((platform, url, Some(label).filter(|x| !x.is_empty())));
        }
        u.update(cx, |i, cx| i.clear(cx));
        l.update(cx, |i, cx| i.clear(cx));
        cx.notify();
    }

    /// The Connections tab's Add Connection form and link list (after the Discord card).
    pub(super) fn render_connections(&self, c: &Conn, accent: Hsla, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let boxed = |child: AnyElement| div().min_h(px(43.75)).px(px(12.)).py(px(10.)).text_size(px(14.5)).line_height(px(21.75)).rounded(px(10.)).border_1().border_color(ink.opacity(0.1)).bg(gpui::rgba(0x13101ab3)).flex().items_center().child(child);
        let can = !c.url.read(cx).text().trim().is_empty();
        let (platform_id, platform_name) = PLATFORMS[c.platform];
        let _ = platform_id;
        let mut select = div().relative().w(px(150.)).flex_none().child(
            div()
                .id("pe-link-platform")
                .cursor_pointer()
                .child(boxed(div().flex().items_center().justify_between().w_full().text_color(ink).child(platform_name.to_string()).child(ui::icon("chevron-down", 16., ink)).into_any_element()))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(c) = this.conn_mut() {
                        c.menu = !c.menu;
                    }
                    cx.notify();
                })),
        );
        if c.menu {
            let mut list = div().absolute().top(px(46.)).left_0().w(px(150.)).py(px(4.)).rounded(px(8.)).bg(Theme::paper()).border_1().border_color(Theme::line()).shadow(ui::card_shadow()).flex().flex_col();
            for (n, (_, name)) in PLATFORMS.iter().enumerate() {
                list = list.child(
                    div()
                        .id(SharedString::from(format!("pe-link-opt-{n}")))
                        .px(px(12.))
                        .py(px(6.))
                        .text_size(px(14.))
                        .text_color(ink)
                        .cursor_pointer()
                        .hover(|s| s.bg(ink.opacity(0.08)))
                        .child(name.to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(c) = this.conn_mut() {
                                c.platform = n;
                                c.menu = false;
                            }
                            cx.notify();
                        })),
                );
            }
            select = select.child(gpui::deferred(list).with_priority(4));
        }
        let add = div()
            .id("pe-link-add")
            .flex_none()
            .h(px(38.))
            .px(px(16.))
            .rounded(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .text_size(px(14.))
            .line_height(px(21.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if can { accent } else { accent.opacity(0.5) })
            .text_color(if can { gpui::white() } else { crate::theme::mix(gpui::white(), 0.5, Theme::paper()) })
            .child(ui::icon("plus", 14., if can { gpui::white() } else { crate::theme::mix(gpui::white(), 0.5, Theme::paper()) }))
            .child("Add")
            .when(can, |d| d.cursor_pointer().hover(|s| s.bg(crate::theme::mix(gpui::white(), 0.1, accent))).on_click(cx.listener(|this, _, _, cx| this.conn_add(cx))));
        let form = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().gap(px(8.)).child(select).child(div().flex_1().min_w_0().child(boxed(c.url.clone().into_any_element()))))
            .child(div().w(px(150.)).child(boxed(c.label.clone().into_any_element())))
            .child(div().flex().child(add));
        let field = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().text_size(px(13.5)).line_height(px(20.25)).font_weight(FontWeight::BOLD).text_color(ink).child(t("profileEditor.addConnection")))
            .child(form)
            .child(div().text_size(px(12.5)).line_height(px(18.75)).text_color(muted).child(t("profileEditor.addConnectionHint")));
        let mut out = vec![field.into_any_element()];
        if c.links.is_empty() {
            out.push(div().p(px(18.)).rounded(px(12.)).border_1().border_dashed().border_color(ink.opacity(0.15)).text_center().text_size(px(13.)).text_color(muted).child("No connections yet.").into_any_element());
        } else {
            let mut list = div().flex().flex_col().gap(px(8.));
            for (n, (platform, url, label)) in c.links.iter().enumerate() {
                let glyph = match platform.to_lowercase().trim() {
                    "github" => "social-github",
                    "twitter" | "x" => "social-twitter",
                    "discord" => "social-discord",
                    "youtube" => "social-youtube",
                    "twitch" => "social-twitch",
                    "instagram" => "social-instagram",
                    "spotify" => "music",
                    "steam" => "social-steam",
                    _ => "globe",
                };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(12.))
                        .bg(ink.opacity(0.05))
                        .child(div().flex_none().size(px(34.)).rounded(px(9.)).bg(gpui::white()).flex().items_center().justify_center().child(ui::icon(glyph, 14., rgb(0x111111))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(ink).child(capitalize(label.as_deref().filter(|l| !l.is_empty()).unwrap_or(platform))))
                                .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).overflow_hidden().text_ellipsis().whitespace_nowrap().child(url.clone())),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("pe-link-rm-{n}")))
                                .size(px(32.))
                                .rounded(px(8.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(gpui::rgba(0xda373c2e)))
                                .child(ui::icon("trash-2", 14., muted))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(c) = this.conn_mut() {
                                        if n < c.links.len() {
                                            c.links.remove(n);
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                );
            }
            out.push(list.into_any_element());
        }
        out
    }

    /// Called every render: starts the loads these pieces need once, and the polls.
    pub(super) fn extras_tick(&mut self, cx: &mut Context<Self>) {
        // Development: HOFFLE_DEV_CONN=1 opens the voice connection card once in a call.
        if std::env::var_os("HOFFLE_DEV_CONN").is_some() && self.call.as_ref().is_some_and(|c| matches!(c.state, super::CallState::Connected)) && !self.extras.conn_dev {
            self.extras.conn_dev = true;
            self.conn_modal_toggle(cx);
        }
        // Development: HOFFLE_DEV_DMOVE=1 opens the Discord-move dialog on made-up numbers.
        if std::env::var_os("HOFFLE_DEV_DMOVE").is_some() && self.extras.dmove.is_none() && !self.servers.is_empty() && !self.extras.dmove_dev {
            self.extras.dmove_dev = true;
            let id = self.servers[0].id.clone();
            self.show_discord_move(id, "The Hangout".into(), &json!({ "categories": 4, "channels": 12, "roles": 5, "privateChannels": ["mods", "staff"], "skipped": 2 }), cx);
        }
        super::settings_invites::CAN_INVITE.store(self.me.is_admin || self.me.can_invite, std::sync::atomic::Ordering::Relaxed);
        // RemoteServersRail: asked once when the rail mounts.
        if !self.extras.remote_started {
            self.extras.remote_started = true;
            let client = self.client.clone();
            cx.spawn(async move |this, cx| {
                let result = cx.background_executor().spawn(async move { client.get_value("/api/federation/remote-servers") }).await;
                this.update(cx, |this, cx| {
                    this.extras.remote = result.ok().and_then(|v| v.get("servers").and_then(Value::as_array).cloned()).unwrap_or_default();
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        // GameServerWidget: the open server's status, again every 45 s.
        let want = if self.home { None } else { self.server_id.clone() };
        if self.extras.gs_for != want {
            self.extras.gs_for = want.clone();
            self.extras.gs = None;
            if let Some(id) = want {
                self.gs_load(id, cx);
            }
        }
        if !self.extras.gs_loop {
            self.extras.gs_loop = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(POLL).await;
                    let ok = this
                        .update(cx, |this, cx| {
                            if let Some(id) = this.extras.gs_for.clone() {
                                this.gs_load(id, cx);
                            }
                        })
                        .is_ok();
                    if !ok {
                        break;
                    }
                }
            })
            .detach();
        }
        // DiscordAccountLink: when Connections is showing.
        let on_links = self.profile_editor.as_ref().is_some_and(|e| e.details == "links");
        if on_links && self.extras.discord.is_none() && !self.extras.discord_loading {
            self.discord_call(None, cx);
        }
        let waiting = self.extras.discord.as_ref().is_some_and(|d| !d["code"].is_null() && d["link"].is_null());
        if on_links && waiting && !self.extras.discord_polling {
            self.extras.discord_polling = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(4)).await;
                    let go = this
                        .update(cx, |this, cx| {
                            let on = this.profile_editor.as_ref().is_some_and(|e| e.details == "links");
                            let waiting = this.extras.discord.as_ref().is_some_and(|d| !d["code"].is_null() && d["link"].is_null());
                            if on && waiting {
                                this.discord_call(None, cx);
                            } else {
                                this.extras.discord_polling = false;
                            }
                            on && waiting
                        })
                        .unwrap_or(false);
                    if !go {
                        break;
                    }
                }
            })
            .detach();
        }
        if self.profile_editor.is_none() {
            // The component remounts, and asks again, every time the editor opens.
            self.extras.discord = None;
            self.extras.discord_error.clear();
        }
        // FederationAccess: Server Settings -> Access.
        let access = self.server_settings.as_ref().filter(|s| matches!(s.tab, "access" | "community")).map(|s| s.server_id_pub());
        if access != self.extras.fed_for {
            self.extras.fed_for = access.clone();
            self.extras.fed = None;
            if let Some(id) = access {
                let client = self.client.clone();
                let path = format!("/api/servers/{}/federation", enc(&id));
                cx.spawn(async move |this, cx| {
                    let result = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
                    this.update(cx, |this, cx| {
                        if this.extras.fed_for.as_deref() == Some(id.as_str()) {
                            this.extras.fed = result.ok().map(|v| (text_of(&v["instanceMode"]), v["allowRemote"].as_bool().unwrap_or(false)));
                            // HOFFLE_DEV_SS_SCROLL again: the page just grew by this card.
                            if let Some(y) = std::env::var("HOFFLE_DEV_SS_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor().timer(Duration::from_millis(1200)).await;
                                    this.update(cx, |this, cx| {
                                        if let Some(s) = this.server_settings.as_ref() {
                                            s.main_scroll.set_offset(gpui::point(px(0.), px(-y)));
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                                })
                                .detach();
                            }
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        }
    }

    // ------------------------------------------------------------------ Mic test

    pub(super) fn mic_checking(&self) -> bool {
        self.extras.mic.is_some()
    }

    pub(super) fn mic_level(&self) -> f32 {
        self.extras.mic_level
    }

    pub(super) fn mic_error(&self) -> &str {
        &self.extras.mic_error
    }

    /// "Let's check" / "Stop checking": the microphone played back to you, with its level.
    pub(super) fn toggle_mic_test(&mut self, cx: &mut Context<Self>) {
        if self.extras.mic.take().is_some() {
            self.extras.mic_level = -80.;
            return cx.notify();
        }
        self.extras.mic_error.clear();
        let (input, output) = self.chosen_audio_devices();
        match crate::mic_test::MicTest::start(input, output) {
            Ok(test) => {
                self.extras.mic = Some(test);
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_millis(60)).await;
                        let go = this
                            .update(cx, |this, cx| {
                                let level = this.extras.mic.as_mut().map(|m| m.db());
                                if let Some(level) = level {
                                    this.extras.mic_level = level;
                                    cx.notify();
                                }
                                level.is_some()
                            })
                            .unwrap_or(false);
                        if !go {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(e) => self.extras.mic_error = e,
        }
        cx.notify();
    }

    /// The settings page closed: nothing keeps listening.
    pub(super) fn stop_mic_test(&mut self) {
        self.extras.mic = None;
        self.extras.mic_level = -80.;
    }

    // ------------------------------------------------------------------ Discord account

    /// `call()`: GET (None), POST (link / new code) or DELETE (unlink) /api/settings/discord.
    fn discord_call(&mut self, method: Option<&'static str>, cx: &mut Context<Self>) {
        self.extras.discord_error.clear();
        if method.is_none() {
            self.extras.discord_loading = true;
        } else {
            self.extras.discord_busy = true;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    match method {
                        None => client.get_value("/api/settings/discord"),
                        Some("POST") => client.settings_post("/api/settings/discord", json!({})),
                        _ => client.settings_delete("/api/settings/discord", json!({})),
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                this.extras.discord_loading = false;
                this.extras.discord_busy = false;
                match result {
                    Ok(v) => this.extras.discord = Some(v),
                    Err(e) => {
                        let message = e.to_string();
                        this.extras.discord_error = if message.is_empty() { t("settings.discordLink.genericError") } else { message };
                        // The web keeps showing nothing until a first answer; it never gets one here either.
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `<DiscordAccountLink />`, in the editor's Connections tab; `accent` is the editor's `--pe-accent`.
    pub(super) fn render_discord_account(&self, accent: Hsla, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.extras.discord.as_ref()?;
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let busy = self.extras.discord_busy;
        let hint = |text: String| div().text_size(px(12.5)).line_height(px(18.75)).text_color(muted).child(text);
        let small = |text: String| div().text_size(px(12.5)).line_height(px(18.75)).text_color(muted).child(text);
        // `.pe-btn`: 38px, 10px radius, 14px / 600, icon + 6px + label.
        let pe_btn = |id: &'static str, icon: &'static str, label: String, primary: bool, disabled: bool| {
            let fg: Hsla = if primary { gpui::white() } else { ink };
            div()
                .id(id)
                .flex_none()
                .h(px(38.))
                .px(px(16.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .text_size(px(14.))
                .line_height(px(21.))
                .font_weight(FontWeight::SEMIBOLD)
                .when(primary, |d| d.bg(if disabled { accent.opacity(0.5) } else { accent }))
                .when(!disabled, |d| d.cursor_pointer().when(primary, |d| d.hover(|s| s.bg(crate::theme::mix(gpui::white(), 0.1, accent)))))
                .text_color(if disabled { crate::theme::mix(fg, 0.5, Theme::paper()) } else { fg })
                .child(ui::icon(icon, 14., if disabled { crate::theme::mix(fg, 0.5, Theme::paper()) } else { fg }))
                .child(label)
        };
        let row = || div().p(px(12.)).rounded(px(12.)).border_1().border_color(ink.opacity(0.12)).flex().items_center().gap(px(12.));
        let body: AnyElement = if state["link"].is_object() {
            let link = &state["link"];
            let name = link["discordName"].as_str().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| t("settings.discordLink.fallbackName"));
            let date = link["linkedAt"].as_str().map(date_label).unwrap_or_default();
            row()
                .child(div().flex_none().size(px(32.)).rounded_full().bg(rgb(0x5865f2)).flex().items_center().justify_center().child(ui::icon("link-2", 14., gpui::white())))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(ink).child(name))
                        .child(small(tv("settings.discordLink.linkedDesc", &[("date", &date)]))),
                )
                .child(pe_btn("dl-unlink", "unlink", t("settings.discordLink.unlink"), false, busy).when(!busy, |b| b.on_click(cx.listener(|this, _, _, cx| this.discord_call(Some("DELETE"), cx)))))
                .into_any_element()
        } else if state["code"].is_object() {
            let code = text_of(&state["code"]["code"]);
            let command = format!("/hoffle-account link code:{code}");
            let bot = state["botName"].as_str().filter(|b| !b.is_empty()).unwrap_or("Hoffle").to_string();
            let copied = self.extras.discord_copied.is_some_and(|at| at.elapsed() < Duration::from_millis(1500));
            let copy_command = command.clone();
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(hint(tv("settings.discordLink.runInDiscord", &[("bot", &bot)])))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_1().min_w_0().px(px(10.)).py(px(8.)).rounded(px(8.)).bg(gpui::rgba(0x00000040)).font_family(MONO_FONT).text_size(px(13.)).line_height(px(19.5)).text_color(ink).child(command))
                        .child(pe_btn("dl-copy", if copied { "check" } else { "copy" }, if copied { t("common.copied") } else { t("common.copy") }, false, false).on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_command.clone()));
                            this.extras.discord_copied = Some(Instant::now());
                            cx.spawn(async move |this, cx| {
                                cx.background_executor().timer(Duration::from_millis(1500)).await;
                                this.update(cx, |_, cx| cx.notify()).ok();
                            })
                            .detach();
                            cx.notify();
                        }))),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(12.5))
                        .line_height(px(18.75))
                        .text_color(muted)
                        .child(t("settings.discordLink.waiting"))
                        .child(
                            div()
                                .id("dl-new-code")
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent)
                                .when(!busy, |d| d.cursor_pointer().hover(|s| s.underline()).on_click(cx.listener(|this, _, _, cx| this.discord_call(Some("POST"), cx))))
                                .child(ui::icon("refresh-cw", 12., accent))
                                .child(t("settings.discordLink.newCode")),
                        ),
                )
                .into_any_element()
        } else {
            let available = state["available"].as_bool().unwrap_or(false);
            let disabled = busy || !available;
            row()
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(small(t("settings.discordLink.unlinkedDesc"))))
                .child(pe_btn("dl-link", "link-2", t("settings.discordLink.linkBtn"), true, disabled).when(!disabled, |b| b.on_click(cx.listener(|this, _, _, cx| this.discord_call(Some("POST"), cx)))))
                .into_any_element()
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().text_size(px(13.5)).line_height(px(20.25)).font_weight(FontWeight::BOLD).text_color(ink).child(t("settings.discordLink.title")))
                .child(body)
                .when(!self.extras.discord_error.is_empty(), |d| d.child(div().text_size(px(12.5)).line_height(px(18.75)).text_color(rgb(0xff8f93)).child(self.extras.discord_error.clone())))
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ Game server widget

    fn gs_load(&mut self, server_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let path = format!("/api/game-servers?serverId={}", enc(&server_id));
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
            this.update(cx, |this, cx| {
                if this.extras.gs_for.as_deref() == Some(server_id.as_str()) {
                    this.extras.gs = result.ok();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The RCON line's Enter: POST /api/game-servers/rcon, then the status again 1.5 s later.
    fn gs_run(&mut self, cx: &mut Context<Self>) {
        let command = self.extras.gs_input.read(cx).text();
        let Some(server_id) = self.extras.gs_for.clone() else { return };
        if command.trim().is_empty() || self.extras.gs_busy {
            return;
        }
        self.extras.gs_busy = true;
        let client = self.client.clone();
        let body = json!({ "serverId": server_id, "command": command });
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/game-servers/rcon", body) }).await;
            let ok = result.is_ok();
            this.update(cx, |this, cx| {
                this.extras.gs_busy = false;
                match result {
                    Ok(v) => {
                        let out = text_of(&v["output"]);
                        this.extras.gs_output = if out.is_empty() { t("sidebar.mc.done") } else { out };
                        this.extras.gs_input.update(cx, |i, cx| i.clear(cx));
                    }
                    Err(e) => {
                        let message = e.to_string();
                        this.extras.gs_output = if message.is_empty() { t("sidebar.mc.rconFailed") } else { message };
                    }
                }
                cx.notify();
            })
            .ok();
            if ok {
                cx.background_executor().timer(Duration::from_millis(1500)).await;
                this.update(cx, |this, cx| {
                    if let Some(id) = this.extras.gs_for.clone() {
                        this.gs_load(id, cx);
                    }
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// `<GameServerWidget />`: nothing until a Minecraft server is set up in Integrations.
    pub(super) fn render_game_server(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let info = self.extras.gs.as_ref()?;
        if !info["configured"].as_bool().unwrap_or(false) || !info["status"].is_object() {
            return None;
        }
        let status = &info["status"];
        let online = status["online"].as_bool().unwrap_or(false);
        let open = self.extras.gs_open;
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let count = if online {
            tv("sidebar.mc.playing", &[("online", &status["playersOnline"].as_i64().unwrap_or(0).to_string()), ("max", &status["maxPlayers"].as_i64().unwrap_or(0).to_string())])
        } else {
            t("sidebar.mc.offline")
        };
        let summary = div()
            .id("game-server-summary")
            .w_full()
            .px(px(8.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .child(div().flex_none().size(px(8.)).rounded_full().bg(if online { Theme::mint() } else { Theme::muted() }))
            .child(ui::icon("gamepad-2", 14., ink))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Minecraft"))
            .child(div().flex_1().text_color(muted).child(count))
            .child(ui::icon(if open { "chevron-up" } else { "chevron-down" }, 13., ink))
            .on_click(cx.listener(|this, _, _, cx| {
                this.extras.gs_open = !this.extras.gs_open;
                cx.notify();
            }));
        let mut widget = div()
            .flex_none()
            .mx(px(8.))
            .my(px(6.))
            .rounded(px(8.))
            .bg(Theme::panel())
            .border_1()
            .border_color(Theme::line())
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(ink)
            .flex()
            .flex_col()
            .child(summary);
        if open {
            let port = status["port"].as_i64().unwrap_or(25565);
            let version = status["version"].as_str().filter(|v| !v.is_empty());
            let address = format!("{}{}{}", text_of(&status["host"]), if port == 25565 { String::new() } else { format!(":{port}") }, version.map(|v| format!(" · {v}")).unwrap_or_default());
            let p = |text: String, size: f32| div().text_size(px(size)).line_height(px(size * 1.5)).text_color(muted).child(text);
            let mut details = div().px(px(8.)).pb(px(7.)).flex().flex_col().gap(px(5.)).child(p(address, 11.5));
            if let Some(motd) = status["motd"].as_str().filter(|m| !m.is_empty()) {
                details = details.child(p(motd.to_string(), 11.5));
            }
            let players: Vec<String> = status["players"].as_array().map(|a| a.iter().map(text_of).collect()).unwrap_or_default();
            if !players.is_empty() {
                details = details.child(
                    div().flex().flex_wrap().gap(px(4.)).children(players.into_iter().map(|name| div().px(px(6.)).py(px(1.)).rounded(px(4.)).bg(ink.opacity(0.08)).text_size(px(12.)).line_height(px(18.)).text_color(ink).child(name))),
                );
            }
            if info["manager"].as_bool().unwrap_or(false) && info["settings"]["hasRcon"].as_bool().unwrap_or(false) {
                let focused = gpui::Focusable::focus_handle(self.extras.gs_input.read(cx), cx).is_focused(window);
                details = details.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .child(ui::icon("terminal", 12., muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(6.))
                                .py(px(3.))
                                .rounded(px(5.))
                                .bg(Theme::paper())
                                .border_1()
                                .border_color(if focused { ink.opacity(0.5) } else { Theme::line().into() })
                                .child(self.extras.gs_input.clone()),
                        ),
                );
            }
            if !self.extras.gs_output.is_empty() {
                details = details.child(div().max_h(px(80.)).px(px(6.)).py(px(4.)).rounded(px(5.)).bg(Theme::paper()).font_family(MONO_FONT).text_size(px(11.)).line_height(px(16.5)).text_color(ink).child(self.extras.gs_output.clone()));
            }
            widget = widget.child(details);
        }
        Some(widget.into_any_element())
    }

    // ------------------------------------------------------------------ Remote servers on the rail

    /// `<RemoteServersRail />`: one tile per server joined on another Hoffle (nothing without any).
    pub(super) fn render_remote_servers(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.extras
            .remote
            .iter()
            .map(|server| {
                let name = text_of(&server["name"]);
                let instance = text_of(&server["instance"]);
                let server_id = text_of(&server["serverId"]);
                let url = text_of(&server["url"]);
                let label = tv("federation.rail.title", &[("server", &name), ("host", &instance)]);
                let letters: String = name.split_whitespace().filter_map(|w| w.chars().next()).collect::<String>().chars().take(2).collect::<String>().upper();
                let letters = if letters.is_empty() { "SV".to_string() } else { letters };
                let face: AnyElement = match server["iconUrl"].as_str().filter(|u| !u.is_empty()) {
                    Some(u) => img(ui::square(self.picture(&Some(u.to_string())).unwrap_or_else(|| u.to_string()))).size(px(42.)).rounded(px(14.)).object_fit(ObjectFit::Cover).into_any_element(),
                    None => div().text_size(px(15.)).font_weight(FontWeight::EXTRA_BOLD).text_color(Theme::muted()).child(letters).into_any_element(),
                };
                let forget = tv("federation.rail.forget", &[("server", &name)]);
                let (open_url, key) = (url.clone(), SharedString::from(format!("remote-{instance}-{server_id}")));
                let mark = div()
                    .id(key)
                    .relative()
                    .size(px(44.))
                    .rounded(px(16.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .bg(Theme::ink_faint())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.rounded(px(12.)))
                    .tooltip(ui::tooltip(label))
                    .child(face)
                    .child(
                        div()
                            .absolute()
                            .left(px(-2.))
                            .top(px(28.))
                            .size(px(18.))
                            .rounded_full()
                            .bg(Theme::voice_badge())
                            .border_2()
                            .border_color(Theme::panel())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon("globe", 11., gpui::white())),
                    )
                    .on_click(move |_, _, cx| cx.open_url(&open_url))
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.confirm = Some(Confirm { title: "Hoffle".into(), text: forget.clone(), ok: "OK".into(), cancel: "Cancel".into(), action: ConfirmAction::ForgetRemote(instance.clone(), server_id.clone()) });
                            cx.notify();
                        }),
                    );
                div().relative().w(px(60.)).flex().justify_center().flex_none().child(mark).into_any_element()
            })
            .collect()
    }

    /// The rail's confirm said yes: DELETE it from the account's list and from the rail.
    pub(super) fn forget_remote_server(&mut self, instance: String, server_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let path = format!("/api/federation/remote-servers?instance={}&server={}", enc(&instance), enc(&server_id));
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_delete(&path, json!({})) }).await;
            if result.is_ok() {
                this.update(cx, |this, cx| {
                    this.extras.remote.retain(|s| !(text_of(&s["instance"]) == instance && text_of(&s["serverId"]) == server_id));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    // ------------------------------------------------------------------ Server Settings -> Access

    /// `<FederationAccess />`: only when the instance federates (instanceMode is not "off").
    pub(super) fn render_federation_access(&self, server_id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (mode, allow) = self.extras.fed.as_ref()?;
        if mode == "off" || mode.is_empty() || self.extras.fed_for.as_deref() != Some(server_id) {
            return None;
        }
        let allow = *allow;
        let saving = self.extras.fed_saving;
        let ink: Hsla = Theme::ink().into();
        let id = server_id.to_string();
        Some(
            div()
                .id("federation-access")
                .p(px(16.))
                .rounded(px(12.))
                .bg(Theme::panel())
                .border_1()
                .border_color(Theme::line())
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink)
                                .child(div().opacity(if allow { 1. } else { 0.6 }).child(ui::icon("network", 16., if allow { Hsla::from(rgb(0xa78bfa)) } else { ink })))
                                .child(t("federation.server.title")),
                        )
                        .child(div().mt(px(4.)).opacity(0.75).text_size(px(12.)).line_height(px(16.)).text_color(ink).whitespace_normal().child(t("federation.server.desc"))),
                )
                .child(
                    div()
                        .id("federation-allow")
                        .mt(px(2.))
                        .child(super::server_settings::checkbox(allow, false))
                        .when(!saving, |d| {
                            d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.set_federation_allow(id.clone(), !allow, cx)))
                        }),
                )
                .into_any_element(),
        )
    }

    fn set_federation_allow(&mut self, server_id: String, next: bool, cx: &mut Context<Self>) {
        let Some((mode, previous)) = self.extras.fed.clone() else { return };
        self.extras.fed = Some((mode.clone(), next));
        self.extras.fed_saving = true;
        let client = self.client.clone();
        let path = format!("/api/servers/{}/federation", enc(&server_id));
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_put(&path, json!({ "allowRemote": next })) }).await;
            this.update(cx, |this, cx| {
                this.extras.fed_saving = false;
                match result {
                    Ok(_) => this.server_notice(if next { t("federation.server.on") } else { t("federation.server.off") }, cx),
                    Err(e) => {
                        this.extras.fed = Some((mode, previous));
                        let message = e.to_string();
                        this.server_notice(if message.is_empty() { t("federation.server.error") } else { message }, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

/// `new Date(x).toLocaleDateString(locale)`: day.month.year for Turkish, the usual short form elsewhere.
fn date_label(iso: &str) -> String {
    let parts: Vec<&str> = iso.get(..10).unwrap_or("").split('-').collect();
    let [y, m, d] = parts[..] else { return iso.to_string() };
    let (y, m, d) = (y.to_string(), m.trim_start_matches('0').to_string(), d.trim_start_matches('0').to_string());
    match crate::i18n::locale() {
        "en" => format!("{m}/{d}/{y}"),
        "tr" | "de" | "ru" => format!("{d}.{m}.{y}"),
        "pt-BR" | "es" | "fr" => format!("{d:0>2}/{m:0>2}/{y}"),
        "nl" => format!("{d}-{m}-{y}"),
        _ => format!("{y}-{m:0>2}-{d:0>2}"),
    }
}

/// `text-transform: capitalize`.
fn capitalize(text: &str) -> String {
    text.split(' ').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
}
