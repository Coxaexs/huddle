//! The retro skins (retro-chrome.tsx, theme-css/winamp.css, teamspeak.css, msn.css): the window
//! furniture the CSS alone can't draw. MSN and TeamSpeak 2 get the Windows XP title bar and menu
//! bar (TeamSpeak also its toolbar, server info pane and status bar); Classic Winamp gets its main
//! window, equalizer and the panels drawn as Winamp windows. `Shell::retro_panels` lays the whole
//! window out instead of the usual rail | sidebar | chat | members row.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use gpui::{AnyElement, Context, FontWeight, Hsla, IntoElement, Window, div, linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::Theme;
use crate::ui::icon;

#[path = "msn_today.rs"]
mod msn_today;

/// Which menu of the bar is open (0 = none, n = the nth).
static MENU: AtomicUsize = AtomicUsize::new(0);
/// Winamp's equalizer window is docked (the web remembers it as `huddle-winamp-eq`).
static EQ_OPEN: AtomicBool = AtomicBool::new(true);

const TS_FACE: u32 = 0xece9d8;
const TS_HI: u32 = 0xffffff;
const TS_SHADOW: u32 = 0xaca899;
const TS_NAVY: u32 = 0x0a246a;
const TS_FONT: &str = "Tahoma";

const WA_FACE: u32 = 0x393948;
const WA_HI: u32 = 0x5b5b72;
const WA_LO: u32 = 0x1b1b26;
const WA_INK: u32 = 0x00e800;
const WA_DIM: u32 = 0x00a000;
const WA_SELECT: u32 = 0x0000c6;
const WA_EDGE: u32 = 0x0a0a10;

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Today,
    Search,
    Members,
    Mute,
    Deafen,
    Leave,
    Settings,
    Shortcuts,
    SignOut,
    Next,
    Prev,
    Noop,
}

struct Item {
    label: String,
    act: Act,
    on: bool,
    checked: Option<bool>,
}

fn item(label: impl Into<String>, act: Act, on: bool, checked: Option<bool>) -> Item {
    Item { label: label.into(), act, on, checked }
}

fn sep() -> Item {
    Item { label: String::new(), act: Act::Noop, on: false, checked: None }
}

/// The skin's own shell: a window of this colour behind everything.
fn blue_bar(h: f32, bands: [(f32, u32, u32); 4]) -> gpui::Div {
    let _ = h;
    let mut col = div().w_full().h_full().flex().flex_col();
    for (height, top, bottom) in bands {
        col = col.child(div().w_full().h(px(height)).flex_none().bg(linear_gradient(180., linear_color_stop(rgb(top), 0.), linear_color_stop(rgb(bottom), 1.))));
    }
    col
}

impl Shell {
    fn retro_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        MENU.store(0, Ordering::Relaxed);
        match act {
            Act::Today => msn_today::open(),
            Act::Search => self.open_user_search(window, cx),
            Act::Members => self.members_open = !self.members_open,
            Act::Mute => self.toggle_mute(cx),
            Act::Deafen => self.toggle_deafen(cx),
            Act::Leave => self.leave_voice(cx),
            Act::Settings => self.open_settings(window, cx),
            Act::Shortcuts => self.shortcuts_open = true,
            Act::SignOut => self.sign_out(cx),
            Act::Next | Act::Prev => {
                let Some(server) = self.server() else { return };
                let text: Vec<String> = server.channels.iter().filter(|c| c.kind == "text").map(|c| c.id.clone()).collect();
                if text.is_empty() {
                    return;
                }
                let at = self.channel_id.as_ref().and_then(|id| text.iter().position(|c| c == id)).unwrap_or(0);
                let n = text.len();
                let to = if act == Act::Next { (at + 1) % n } else { (at + n - 1) % n };
                self.open_channel(text[to].clone(), cx);
            }
            Act::Noop => {}
        }
        cx.notify();
    }

    pub(super) fn retro_my_name(&self) -> String {
        self.me.name().to_string()
    }

    pub(super) fn retro_online_names(&self) -> Vec<String> {
        let list = self.server_id.as_ref().and_then(|id| self.members.get(id));
        list.map(|m| m.iter().filter(|m| m.id != self.me.id && self.presence_of(&m.id) != "offline").map(|m| m.display_name.clone()).collect()).unwrap_or_default()
    }

    fn retro_in_voice(&self) -> bool {
        self.call.is_some()
    }

    /// The name of the voice room this app is in.
    fn retro_voice_room(&self) -> Option<String> {
        let call = self.call.as_ref()?;
        self.servers.iter().flat_map(|s| s.channels.iter()).find(|c| c.id == call.channel_id).map(|c| c.name.clone())
    }

    fn retro_menus(&self, skin: &str) -> Vec<(String, Vec<Item>)> {
        let voice = self.retro_in_voice();
        if skin == "msn" {
            vec![
                (t("retro.msn.menu.file"), vec![item(t("retro.msn.myPicture"), Act::Noop, false, None), item(t("msnToday.title"), Act::Today, true, None), sep(), item(t("retro.msn.signOut"), Act::SignOut, true, None)]),
                (t("retro.msn.menu.contacts"), vec![item(t("retro.msn.searchContact"), Act::Search, true, None), item(t("retro.msn.showContactList"), Act::Members, true, Some(self.members_open))]),
                (t("retro.msn.menu.actions"), vec![item(t("retro.msn.sendNudge"), Act::Noop, false, None), sep(), item(t("retro.msn.muteMic"), Act::Mute, voice, Some(self.muted)), item(t("retro.msn.leaveCall"), Act::Leave, voice, None)]),
                (t("retro.msn.menu.tools"), vec![item(t("retro.msn.sounds"), Act::Noop, false, None), item(t("retro.msn.options"), Act::Settings, true, None)]),
                (t("retro.msn.menu.help"), vec![item(t("retro.msn.shortcuts"), Act::Shortcuts, true, None)]),
            ]
        } else {
            vec![
                (t("retro.ts.menu.connections"), vec![item(t("retro.ts.disconnect"), Act::Leave, voice, None), sep(), item(t("retro.ts.find"), Act::Search, true, None)]),
                (t("retro.ts.menu.self"), vec![item(t("retro.msn.muteMic"), Act::Mute, voice, Some(self.muted)), item(t("retro.ts.muteSpeakers"), Act::Deafen, voice, Some(self.deafened))]),
                (t("retro.ts.menu.settings"), vec![item(t("retro.msn.options"), Act::Settings, true, None), item(t("retro.ts.playerList"), Act::Members, true, Some(self.members_open))]),
                (t("retro.msn.menu.help"), vec![item(t("retro.msn.shortcuts"), Act::Shortcuts, true, None)]),
            ]
        }
    }

    /// An XP window's title bar: caption buttons on the left in macOS order (each under the real
    /// traffic light that does the same), the icon, the caption.
    fn retro_titlebar(&self, skin: &str, title: String, cx: &mut Context<Self>) -> gpui::Div {
        let btn = |id: &'static str, glyph: &'static str, close: bool| {
            div()
                .id(id)
                .size(px(18.))
                .flex_none()
                .rounded(px(3.))
                .border_1()
                .border_color(gpui::white())
                .bg(if close {
                    linear_gradient(180., linear_color_stop(rgb(0xe8866a), 0.), linear_color_stop(rgb(0xc8401c), 1.))
                } else {
                    linear_gradient(180., linear_color_stop(rgb(0x3c8cff), 0.), linear_color_stop(rgb(0x0848d8), 1.))
                })
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .font_weight(FontWeight::BOLD)
                .text_color(gpui::white())
                .child(glyph)
        };
        let mark = if skin == "msn" {
            div()
                .flex_none()
                .size(px(16.))
                .relative()
                .child(div().absolute().left(px(1.)).top(px(5.)).size(px(8.)).rounded_full().bg(rgb(0x3fae2a)))
                .child(div().absolute().left(px(7.)).top(px(2.)).size(px(8.)).rounded_full().bg(rgb(0x2f7fdc)))
        } else {
            div().flex_none().size(px(16.)).rounded_full().bg(rgb(0x2a5ad8)).border_1().border_color(rgb(0x0a1e6e)).child(div().m(px(3.)).size(px(8.)).rounded_full().bg(rgb(0xd8dce4)))
        };
        div()
            .h(px(28.))
            .w_full()
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(5.))
            .pr(px(6.))
            .child(div().absolute().top_0().left_0().right_0().bottom_0().child(blue_bar(28., [(2., 0x0997ff, 0x0053ee), (9., 0x0053ee, 0x0050ee), (13., 0x0050ee, 0x0066ff), (4., 0x0066ff, 0x0053ee)])))
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .child(btn("xp-close", "×", true).on_click(cx.listener(|_, _, window, _| window.remove_window())))
                    .child(btn("xp-min", "_", false).on_click(cx.listener(|_, _, window, _| window.minimize_window())))
                    .child(btn("xp-max", "□", false).on_click(cx.listener(|_, _, window, _| window.zoom_window()))),
            )
            .child(mark)
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_size(px(12.)).font_weight(FontWeight::BOLD).font_family("Trebuchet MS").text_color(gpui::white()).child(title))
    }

    /// A Win32 menu bar; the open menu's drop-down is deferred so it paints over the window.
    fn retro_menubar(&self, skin: &str, cx: &mut Context<Self>) -> gpui::Div {
        let open = MENU.load(Ordering::Relaxed);
        let mut bar = div().h(px(22.)).w_full().flex_none().flex().px(px(2.)).bg(rgb(TS_FACE)).border_b_1().border_color(rgb(TS_SHADOW)).font_family(TS_FONT).text_size(px(11.)).text_color(gpui::black());
        for (i, (name, items)) in self.retro_menus(skin).into_iter().enumerate() {
            let n = i + 1;
            let mut chars = name.chars();
            let first: String = chars.next().map(|c| c.to_string()).unwrap_or_default();
            let rest: String = chars.collect();
            let mut slot = div().relative().h_full().child(
                div()
                    .id(("xp-menu", n))
                    .h_full()
                    .px(px(7.))
                    .flex()
                    .items_center()
                    .cursor_default()
                    .when(open == n, |d| d.bg(rgb(0x316ac5)).text_color(gpui::white()))
                    .hover(|s| s.bg(rgb(0x316ac5)).text_color(gpui::white()))
                    .child(div().underline().child(first))
                    .child(rest)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let now = MENU.load(Ordering::Relaxed);
                        MENU.store(if now == n { 0 } else { n }, Ordering::Relaxed);
                        cx.notify();
                    })),
            );
            if open == n {
                let mut drop = div().absolute().top(px(22.)).left_0().min_w(px(170.)).py(px(2.)).bg(gpui::white()).border_1().border_color(rgb(TS_SHADOW)).flex().flex_col().occlude();
                for (j, it) in items.into_iter().enumerate() {
                    if it.label.is_empty() {
                        drop = drop.child(div().h(px(1.)).mx(px(2.)).my(px(2.)).bg(rgb(TS_SHADOW)));
                        continue;
                    }
                    let act = it.act;
                    let on = it.on;
                    drop = drop.child(
                        div()
                            .id(("xp-item", n * 20 + j))
                            .h(px(20.))
                            .pl(px(4.))
                            .pr(px(18.))
                            .flex()
                            .items_center()
                            .whitespace_nowrap()
                            .text_color(if on { gpui::black() } else { rgb(TS_SHADOW).into() })
                            .when(on, |d| d.hover(|s| s.bg(rgb(0x316ac5)).text_color(gpui::white())))
                            .child(div().w(px(18.)).flex_none().child(if it.checked == Some(true) { "✓" } else { "" }))
                            .child(it.label)
                            .when(on, |d| d.on_click(cx.listener(move |this, _, window, cx| this.retro_act(act, window, cx)))),
                    );
                }
                slot = slot.child(gpui::deferred(drop).with_priority(10));
            }
            bar = bar.child(slot);
        }
        bar
    }

    /// TeamSpeak's toolbar (disconnect, mic, speakers, find, player list, settings).
    fn retro_toolbar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let voice = self.retro_in_voice();
        let btn = |id: &'static str, name: &'static str, enabled: bool, pressed: bool, tip: String, act: Act| {
            div()
                .id(id)
                .size(px(26.))
                .flex_none()
                .rounded(px(3.))
                .border_1()
                .border_color(if pressed { rgb(TS_SHADOW) } else { rgba(0) })
                .when(pressed, |d| d.bg(rgb(0xe3e0d0)))
                .flex()
                .items_center()
                .justify_center()
                .when(enabled, |d| d.hover(|s| s.border_color(rgb(0xc1d2ee)).bg(rgb(0xeef2fa))).on_click(cx.listener(move |this, _, window, cx| this.retro_act(act, window, cx))))
                .tooltip(crate::ui::tooltip(tip))
                .child(icon(name, 15., if !enabled { rgb(TS_SHADOW) } else if pressed { rgb(0xcc0000) } else { rgb(0x1d3f8f) }))
        };
        let sep = || div().w(px(1.)).h(px(20.)).mx(px(3.)).flex_none().bg(rgb(TS_SHADOW));
        div()
            .h(px(34.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(1.))
            .px(px(4.))
            .child(btn("ts-disc", "phone-off", voice, false, t("retro.ts.disconnect"), Act::Leave))
            .child(sep())
            .child(btn("ts-mic", if self.muted { "mic-off" } else { "mic" }, voice, self.muted, t("retro.msn.muteMic"), Act::Mute))
            .child(btn("ts-spk", if self.deafened { "headphone-off" } else { "headphones" }, voice, self.deafened, t("retro.ts.muteSpeakers"), Act::Deafen))
            .child(sep())
            .child(btn("ts-find", "search", true, false, t("retro.ts.findShort"), Act::Search))
            .child(btn("ts-players", "users", true, self.members_open, t("retro.ts.playerList"), Act::Members))
            .child(btn("ts-set", "settings", true, false, t("retro.msn.options"), Act::Settings))
    }

    /// TeamSpeak's server info pane over the chat.
    fn retro_info(&self) -> gpui::Div {
        let server = self.server();
        let channel = self.channel();
        let online = self.server_id.as_ref().and_then(|id| self.members.get(id)).map(|m| m.iter().filter(|m| self.presence_of(&m.id) != "offline").count()).unwrap_or(0);
        let total = self.server_id.as_ref().and_then(|id| self.members.get(id)).map(|m| m.len()).unwrap_or(0);
        let voice = self.retro_voice_room().unwrap_or_else(|| t("retro.ts.notConnected"));
        let row = |k: String, v: String| div().flex().gap(px(10.)).child(div().flex_none().w(px(66.)).font_weight(FontWeight::BOLD).child(k)).child(div().min_w_0().whitespace_nowrap().overflow_hidden().child(v));
        div()
            .h(px(128.))
            .flex_none()
            .mx(px(3.))
            .mt(px(2.))
            .mb(px(4.))
            .bg(gpui::white())
            .border_1()
            .border_color(rgb(0x7f9db9))
            .overflow_hidden()
            .px(px(10.))
            .py(px(8.))
            .font_family(TS_FONT)
            .text_size(px(11.))
            .text_color(gpui::black())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pb(px(4.))
                    .mb(px(6.))
                    .border_b_1()
                    .border_color(rgb(0x7f9db9))
                    .text_size(px(14.))
                    .text_color(rgb(TS_NAVY))
                    .font_weight(FontWeight::BOLD)
                    .child(div().size(px(24.)).flex_none().rounded_full().bg(rgb(0x2a5ad8)).border_1().border_color(rgb(0x0a1e6e)))
                    .child(server.map(|s| s.name.clone()).unwrap_or_else(|| t("retro.ts.directMessages"))),
            )
            .children(channel.map(|c| row(t("retro.ts.channel"), c.name.clone())))
            .children(channel.filter(|c| !c.topic.is_empty()).map(|c| row(t("retro.ts.topic"), c.topic.clone())))
            .child(row(t("retro.ts.clients"), format!("{online} / {total}")))
            .child(row(t("retro.ts.nickname"), self.me.name().to_string()))
            .child(row(t("retro.ts.voice"), voice))
    }

    fn retro_statusbar(&self) -> gpui::Div {
        let cell = |text: String| div().px(px(6.)).py(px(1.)).border_1().border_color(rgb(TS_SHADOW)).whitespace_nowrap().overflow_hidden().child(text);
        let time = {
            use chrono::Timelike;
            let n = chrono::Local::now();
            format!("{:02}:{:02}", n.hour(), n.minute())
        };
        let room = self.retro_voice_room();
        div()
            .h(px(22.))
            .w_full()
            .flex_none()
            .flex()
            .gap(px(2.))
            .p(px(2.))
            .bg(rgb(TS_FACE))
            .border_t_1()
            .border_color(rgb(TS_HI))
            .font_family(TS_FONT)
            .text_size(px(11.))
            .text_color(gpui::black())
            .child(
                cell(if self.connected {
                    match &room {
                        Some(r) => tv("retro.ts.connectedTo", &[("room", r)]),
                        None => t("retro.ts.connectedServer"),
                    }
                } else {
                    t("retro.ts.reconnecting")
                })
                .flex_1(),
            )
            .child(cell(self.server().map(|s| s.name.clone()).unwrap_or_else(|| "Hoffle".into())))
            .child(cell("Ping: --".into()))
            .child(cell(time))
    }

    /// A row of the user's servers, in TeamSpeak's toolbar strip beside the tool buttons.
    fn retro_server_strip(&self, cx: &mut Context<Self>) -> gpui::Div {
        let chip = |id: SharedStr, label: String, active: bool| {
            div()
                .id(id)
                .h(px(26.))
                .min_w(px(26.))
                .px(px(6.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(if active { rgb(TS_SHADOW) } else { rgba(0) })
                .when(active, |d| d.bg(rgb(0xe3e0d0)))
                .hover(|s| s.border_color(rgb(0xc1d2ee)).bg(rgb(0xeef2fa)))
                .font_family(TS_FONT)
                .font_weight(FontWeight::BOLD)
                .text_size(px(11.))
                .text_color(rgb(0x1d3f8f))
                .cursor_pointer()
                .child(label)
        };
        let mut strip = div().flex_1().min_w_0().h(px(34.)).flex().items_center().gap(px(2.)).px(px(6.)).overflow_hidden().border_l_1().border_color(rgb(TS_SHADOW));
        let home = self.home;
        strip = strip.child(chip("ts-home".into(), "h".into(), home).on_click(cx.listener(|this, _, _, cx| this.open_home(cx))));
        for s in &self.servers {
            let id = s.id.clone();
            let active = !self.home && self.server_id.as_deref() == Some(s.id.as_str());
            let label = if s.icon.is_empty() { s.name.chars().take(2).collect::<String>().to_uppercase() } else { s.icon.clone() };
            strip = strip.child(chip(format!("ts-srv-{}", s.id).into(), label, active).on_click(cx.listener(move |this, _, _, cx| this.open_server(id.clone(), cx))));
        }
        strip
    }

    /// The window of the active skin. Replaces the usual row of panels.
    pub(super) fn retro_panels(&self, skin: &'static str, window: &Window, cx: &mut Context<Self>, centre: Vec<AnyElement>, members: Option<AnyElement>, side: AnyElement) -> Vec<AnyElement> {
        match skin {
            "winamp" => self.winamp_panels(window, cx, centre, members),
            "teamspeak" => self.teamspeak_panels(window, cx, centre, members),
            _ => self.msn_panels(cx, centre, members, side),
        }
    }

    fn menu_scrim(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        (MENU.load(Ordering::Relaxed) != 0).then(|| {
            gpui::deferred(
                div()
                    .id("xp-scrim")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|_, _, _, cx| {
                        MENU.store(0, Ordering::Relaxed);
                        cx.notify();
                    })),
            )
            .with_priority(5)
            .into_any_element()
        })
    }

    fn msn_panels(&self, cx: &mut Context<Self>, centre: Vec<AnyElement>, members: Option<AnyElement>, side: AnyElement) -> Vec<AnyElement> {
        let body = div().flex_1().min_h_0().w_full().flex().child(side).children(centre).children(members);
        vec![div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.retro_titlebar("msn", t("retro.msn.title"), cx))
            .child(self.retro_menubar("msn", cx))
            .child(body)
            .children(self.menu_scrim(cx))
            .children(msn_today::render(self, cx))
            .into_any_element()]
    }

    fn teamspeak_panels(&self, window: &Window, cx: &mut Context<Self>, centre: Vec<AnyElement>, members: Option<AnyElement>) -> Vec<AnyElement> {
        let sidebar = if self.home { self.render_home_sidebar(window, cx).into_any_element() } else { self.render_sidebar(window, cx).into_any_element() };
        // Every pane is a sunken Windows well inside the grey window.
        let well = |inner: AnyElement| div().flex_1().min_h_0().min_w_0().mx(px(3.)).my(px(2.)).border_1().border_color(rgb(0x7f9db9)).bg(gpui::white()).overflow_hidden().child(inner);
        let mut mid = div().flex_1().min_w_0().h_full().flex().flex_col().child(self.retro_info());
        for c in centre {
            mid = mid.child(well(c));
        }
        let left = div().relative().w(px(270.)).h_full().flex_none().flex().flex_col().child(well(sidebar)).child(self.render_footer(window, cx)).child(self.render_footer_menu(cx)).children(self.render_status_menu(cx)).children(self.render_device_menu(cx));
        let title = format!("TeamSpeak 2{}", self.server().map(|s| format!(" - [{}]", s.name)).unwrap_or_default());
        vec![div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(TS_FACE))
            .border_1()
            .border_color(rgb(0x0831d9))
            .font_family(TS_FONT)
            .text_color(gpui::black())
            .child(self.retro_titlebar("teamspeak", title, cx))
            .child(self.retro_menubar("teamspeak", cx))
            .child(div().w_full().flex_none().flex().child(div().w(px(270.)).flex_none().child(self.retro_toolbar(cx))).child(self.retro_server_strip(cx)))
            .child(div().flex_1().min_h_0().w_full().flex().child(left).child(mid).children(members.map(|m| div().h_full().flex_none().mx(px(3.)).my(px(2.)).border_1().border_color(rgb(0x7f9db9)).bg(gpui::white()).overflow_hidden().child(m))))
            .child(self.retro_statusbar())
            .children(self.menu_scrim(cx))
            .into_any_element()]
    }

    // -------------------------------------------------------------- Winamp

    fn wa_title(&self, label: &str) -> gpui::Div {
        let ridge = || div().flex_1().h(px(6.)).bg(rgb(0x9c8c4a));
        div()
            .h(px(14.))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(4.))
            .bg(linear_gradient(180., linear_color_stop(rgb(0x4a4a5e), 0.), linear_color_stop(rgb(0x26263a), 1.)))
            .border_b_1()
            .border_color(rgb(0x10101a))
            .child(ridge())
            .child(div().flex_none().font_family("Menlo").text_size(px(8.)).text_color(rgb(0xe8e2c6)).child(label.to_string()))
            .child(ridge())
            .child(div().flex().gap(px(2.)).children((0..3).map(|_| div().size(px(8.)).bg(rgb(0x8c8ca0)).border_1().border_color(rgb(0x12121a)))))
    }

    /// A Winamp window: bevelled metal frame around its parts.
    fn wa_window(&self, label: &str, body: impl IntoElement) -> gpui::Div {
        div()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(WA_FACE))
            .border_1()
            .border_color(rgb(WA_EDGE))
            .child(div().absolute().top_0().left_0().right_0().h(px(1.)).bg(rgb(WA_HI)))
            .child(div().absolute().top_0().left_0().bottom_0().w(px(1.)).bg(rgb(WA_HI)))
            .child(div().absolute().bottom_0().left_0().right_0().h(px(1.)).bg(rgb(WA_LO)))
            .child(div().absolute().top_0().right_0().bottom_0().w(px(1.)).bg(rgb(WA_LO)))
            .child(self.wa_title(label))
            .child(body)
    }

    fn wa_clock(&self) -> String {
        use chrono::Timelike;
        let n = chrono::Local::now();
        format!("{:02}:{:02}", n.hour(), n.minute())
    }

    fn wa_main(&self, cx: &mut Context<Self>) -> gpui::Div {
        let in_voice = self.retro_in_voice();
        let live = in_voice && !self.muted;
        let channel = self.channel();
        let marquee = match (self.retro_voice_room(), channel) {
            (Some(room), _) => format!("{} - {} (live)", self.server().map(|s| s.name.clone()).unwrap_or_else(|| "Hoffle".into()), room),
            (None, Some(c)) => {
                let n = self.server().map(|s| s.channels.iter().filter(|c| c.kind == "text").position(|x| x.id == c.id).map(|i| i + 1).unwrap_or(1)).unwrap_or(1);
                format!("{}. #{}{}", n, c.name, if c.topic.is_empty() { String::new() } else { format!(" - {}", c.topic) })
            }
            _ => format!("Hoffle{}", self.server().map(|s| format!(" - {}", s.name)).unwrap_or_default()),
        };
        let (online, total) = self.server_id.as_ref().and_then(|id| self.members.get(id)).map(|m| (m.iter().filter(|m| self.presence_of(&m.id) != "offline").count(), m.len())).unwrap_or((0, 0));
        let metal = |id: &'static str, label: &'static str, tip: String, on: bool, act: Act| {
            div()
                .id(id)
                .h(px(15.))
                .min_w(px(23.))
                .px(px(4.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(180., linear_color_stop(rgb(0xd4d4de), 0.), linear_color_stop(rgb(0x8a8a9c), 1.)))
                .border_1()
                .border_color(rgb(WA_EDGE))
                .text_size(px(9.))
                .font_family("Menlo")
                .text_color(if on { rgb(0x1a1a24) } else { rgb(0x2a2a36) })
                .tooltip(crate::ui::tooltip(tip))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.retro_act(act, window, cx)))
        };
        let lcd = div()
            .w(px(96.))
            .h(px(38.))
            .flex_none()
            .bg(gpui::black())
            .border_1()
            .border_color(rgb(WA_LO))
            .p(px(3.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(div().text_size(px(8.)).text_color(if live { rgb(WA_INK) } else { rgb(WA_DIM) }).child(if live { "▶" } else if in_voice { "❚❚" } else { "■" }))
                    .child(div().font_family("Courier New").font_weight(FontWeight::BOLD).text_size(px(24.)).line_height(px(24.)).text_color(rgb(WA_INK)).child(self.wa_clock())),
            )
            .child(div().flex_1().flex().items_end().gap(px(1.)).children((0..19).map(|i| div().w(px(3.)).h(px(2. + ((i * 7) % 3) as f32)).bg(rgb(0x39b510)))));
        let info = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(div().h(px(14.)).bg(gpui::black()).border_1().border_color(rgb(WA_LO)).px(px(3.)).overflow_hidden().whitespace_nowrap().font_family("Courier New").text_size(px(11.)).text_color(rgb(WA_INK)).child(marquee))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .font_family("Menlo")
                    .text_size(px(7.))
                    .text_color(rgb(WA_INK))
                    .child(div().px(px(3.)).bg(gpui::black()).border_1().border_color(rgb(WA_LO)).child(online.to_string()))
                    .child("kbps")
                    .child(div().px(px(3.)).bg(gpui::black()).border_1().border_color(rgb(WA_LO)).child(total.to_string()))
                    .child("khz")
                    .child(div().text_color(if in_voice { rgb(WA_DIM) } else { rgb(WA_INK) }).child("mono"))
                    .child(div().text_color(if in_voice { rgb(WA_INK) } else { rgb(WA_DIM) }).child("stereo")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(div().flex_1().h(px(8.)).bg(gpui::black()).border_1().border_color(rgb(WA_LO)))
                    .child(div().w(px(24.)).h(px(8.)).bg(gpui::black()).border_1().border_color(rgb(WA_LO)))
                    .child(metal("wa-eq", "EQ", t("retro.winamp.eqTitle"), EQ_OPEN.load(Ordering::Relaxed), Act::Noop).on_click(cx.listener(|_, _, _, cx| {
                        EQ_OPEN.store(!EQ_OPEN.load(Ordering::Relaxed), Ordering::Relaxed);
                        cx.notify();
                    })))
                    .child(metal("wa-pl", "PL", t("retro.winamp.plTitle"), self.members_open, Act::Members)),
            );
        let transport = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(metal("wa-prev", "⏮", t("retro.winamp.prevChan"), false, Act::Prev))
            .child(metal("wa-play", "▶", t("retro.winamp.playUnmute"), false, if self.muted { Act::Mute } else { Act::Noop }))
            .child(metal("wa-pause", "❚❚", t("retro.winamp.pauseMute"), false, if self.muted { Act::Noop } else { Act::Mute }))
            .child(metal("wa-stop", "■", t("retro.winamp.stopLeave"), false, Act::Leave))
            .child(metal("wa-next", "⏭", t("retro.winamp.nextChan"), false, Act::Next))
            .child(metal("wa-eject", "⏏", t("retro.ts.menu.settings"), false, Act::Settings))
            .child(div().ml(px(4.)).font_family("Menlo").text_size(px(7.)).text_color(rgb(0xc8c8d8)).child("SHUFFLE"))
            .child(div().flex_1())
            .child(metal("wa-deaf", if self.deafened { "🔇" } else { "🎧" }, if self.deafened { t("retro.winamp.undeafen") } else { t("retro.winamp.deafen") }, self.deafened, Act::Deafen));
        self.wa_window(
            "WINAMP",
            div()
                .p(px(6.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().flex().gap(px(6.)).child(lcd).child(info))
                .child(div().h(px(8.)).bg(rgb(0x2a2a38)).border_1().border_color(rgb(WA_LO)))
                .child(transport),
        )
        .h(px(102.))
        .flex_none()
    }

    fn wa_eq(&self) -> gpui::Div {
        let labels = ["60", "170", "310", "600", "1K", "3K", "6K", "12K", "14K", "16K"];
        let slider = |label: &str, pre: bool| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .child(
                    div()
                        .relative()
                        .w(px(8.))
                        .h(px(46.))
                        .bg(linear_gradient(180., linear_color_stop(rgb(0x29ce10), 0.), linear_color_stop(rgb(0xce2910), 1.)))
                        .border_1()
                        .border_color(rgb(WA_EDGE))
                        .child(div().absolute().top(px(18.)).left(px(-3.)).w(px(12.)).h(px(8.)).bg(rgb(0xb4b4c8)).border_1().border_color(rgb(WA_EDGE))),
                )
                .child(div().font_family("Menlo").text_size(px(6.)).text_color(rgb(0xc8c8d8)).child(if pre { "PREAMP".to_string() } else { label.to_string() }))
        };
        let mini = |label: &'static str, on: bool| div().h(px(12.)).px(px(4.)).flex().items_center().bg(linear_gradient(180., linear_color_stop(rgb(0xd4d4de), 0.), linear_color_stop(rgb(0x8a8a9c), 1.))).border_1().border_color(rgb(WA_EDGE)).font_family("Menlo").text_size(px(7.)).text_color(if on { rgb(0x00a000) } else { rgb(0x2a2a36) }).child(label);
        self.wa_window(
            "WINAMP EQUALIZER",
            div()
                .p(px(6.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().flex().items_center().gap(px(4.)).child(mini("ON", true)).child(mini("AUTO", false)).child(div().flex_1().h(px(14.)).bg(gpui::black()).border_1().border_color(rgb(WA_LO))).child(mini("PRESETS", false)))
                .child(div().flex().gap(px(6.)).justify_center().child(slider("", true)).children(labels.iter().map(|l| slider(l, false)))),
        )
        .h(px(122.))
        .flex_none()
    }

    fn winamp_panels(&self, window: &Window, cx: &mut Context<Self>, centre: Vec<AnyElement>, members: Option<AnyElement>) -> Vec<AnyElement> {
        let sidebar = if self.home { self.render_home_sidebar(window, cx).into_any_element() } else { self.render_sidebar(window, cx).into_any_element() };
        let playlist = self.wa_window("WINAMP PLAYLIST", div().flex_1().min_h_0().child(sidebar)).flex_1().min_h_0();
        let left = div()
            .relative()
            .w(px(300.))
            .h_full()
            .flex_none()
            .flex()
            .bg(rgb(0x0d0d14))
            .child(self.render_rail(cx))
            .child(div().w(px(240.)).h_full().flex().flex_col().child(self.wa_main(cx)).when(EQ_OPEN.load(Ordering::Relaxed), |d| d.child(self.wa_eq())).child(playlist))
            .child(self.render_footer(window, cx))
            .child(self.render_footer_menu(cx))
            .children(self.render_status_menu(cx))
            .children(self.render_device_menu(cx));
        let mut row = vec![left.into_any_element()];
        let mut it = centre.into_iter();
        if let Some(chat) = it.next() {
            row.push(self.wa_window("WINAMP CHAT", div().flex_1().min_h_0().flex().child(chat)).flex_1().min_w_0().h_full().into_any_element());
        }
        for thread in it {
            row.push(self.wa_window("WINAMP THREAD", div().flex_1().min_h_0().flex().child(thread)).h_full().into_any_element());
        }
        if let Some(m) = members {
            row.push(self.wa_window("WINAMP MEDIA LIBRARY", div().flex_1().min_h_0().flex().child(m)).h_full().flex_none().into_any_element());
        }
        row
    }
}

type SharedStr = gpui::SharedString;

#[allow(dead_code)]
fn unused(_: Hsla, _: &Theme) {}
