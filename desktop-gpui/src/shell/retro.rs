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
#[path = "msn_extras.rs"]
mod msn_extras;
pub(in crate::shell) use msn_extras::{apply_message_font, square_picture};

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
    Nudge,
    Sounds,
    Picture,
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
            Act::Nudge => {
                // sendNudge: a message carrying {nudge:true}, at most once every 10 seconds.
                static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
                let Some(channel) = self.channel_id.clone() else { return };
                {
                    let mut last = LAST.lock().unwrap();
                    if last.is_some_and(|at| at.elapsed().as_secs() < 10) {
                        return;
                    }
                    *last = Some(std::time::Instant::now());
                }
                let client = self.client.clone();
                cx.spawn(async move |this, cx| {
                    let result = cx.background_executor().spawn(async move { client.send_payload(&channel, "sent a nudge!", serde_json::json!({ "nudge": true })) }).await;
                    this.update(cx, |this, cx| {
                        match result {
                            Ok(message) => {
                                crate::sounds::msn("nudge");
                                Shell::retro_shake(cx);
                                this.add_message(message, cx);
                            }
                            Err(err) => this.status = Some(format!("Not sent: {err}").into()),
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
            Act::Picture => msn_extras::open_picture(),
            Act::Sounds => msn_extras::SOUNDS_OPEN.store(true, Ordering::Relaxed),
            Act::Noop => {}
        }
        cx.notify();
    }

    /// What MSN Today lists: who is on, what waits, what is coming up and what plays.
    fn retro_today(&self) -> msn_today::Data {
        let mut waiting: Vec<(String, u32, u32)> = Vec::new();
        for dm in &self.dms {
            if let Some(r) = self.reads.get(&dm.channel_id).filter(|r| r.count > 0) {
                waiting.push((dm.group.as_ref().map(|g| g.name.clone()).unwrap_or_else(|| dm.user.name().to_string()), r.count, r.mentions));
            }
        }
        for s in &self.servers {
            for c in &s.channels {
                if let Some(r) = self.reads.get(&c.id).filter(|r| r.unread) {
                    waiting.push((format!("#{} · {}", c.name, s.name), r.count.max(1), r.mentions));
                }
            }
        }
        let week = chrono::Utc::now() + chrono::Duration::days(7);
        let mut upcoming: Vec<(chrono::DateTime<chrono::Utc>, String)> = self
            .events
            .values()
            .flatten()
            .filter_map(|e| {
                let at = chrono::DateTime::parse_from_rfc3339(e["startsAt"].as_str()?).ok()?.with_timezone(&chrono::Utc);
                (at >= chrono::Utc::now() - chrono::Duration::hours(1) && at <= week).then(|| (at, e["title"].as_str().unwrap_or_default().to_string()))
            })
            .collect();
        upcoming.sort();
        let upcoming = upcoming.into_iter().map(|(at, title)| (title, at.with_timezone(&chrono::Local).format("%a %H:%M").to_string())).collect();
        let mut playing = Vec::new();
        for s in &self.servers {
            for c in s.channels.iter().filter(|c| c.kind == "voice") {
                if let Some(r) = self.room_player(&c.id).filter(|r| r.track.is_some()) {
                    let t = r.track.unwrap();
                    playing.push((if t.artist.is_empty() { t.title } else { format!("{} - {}", t.title, t.artist) }, c.name.clone()));
                }
            }
        }
        msn_today::Data { name: self.me.name().to_string(), online: self.retro_online_names(), waiting, upcoming, playing }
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
                (t("retro.msn.menu.file"), vec![item(t("retro.msn.myPicture"), Act::Picture, true, None), item(t("msnToday.title"), Act::Today, true, None), sep(), item(t("retro.msn.signOut"), Act::SignOut, true, None)]),
                (t("retro.msn.menu.contacts"), vec![item(t("retro.msn.searchContact"), Act::Search, true, None), item(t("retro.msn.showContactList"), Act::Members, true, Some(self.members_open))]),
                (t("retro.msn.menu.actions"), vec![item(t("retro.msn.sendNudge"), Act::Nudge, self.channel_id.is_some(), None), sep(), item(t("retro.msn.muteMic"), Act::Mute, voice, Some(self.muted)), item(t("retro.msn.leaveCall"), Act::Leave, voice, None)]),
                (t("retro.msn.menu.tools"), vec![item(t("retro.msn.sounds"), Act::Sounds, true, None), item(t("retro.msn.options"), Act::Settings, true, None)]),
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
        let row = |k: String, v: String| div().flex().h(px(15.)).flex_none().line_height(px(15.)).gap(px(10.)).child(div().flex_none().w(px(66.)).font_weight(FontWeight::BOLD).child(k)).child(div().min_w_0().whitespace_nowrap().overflow_hidden().child(v));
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
            .child(cell({
                let ms = crate::voice::PING_MS.load(Ordering::Relaxed);
                if room.is_some() && ms > 0 { format!("Ping: {ms} ms") } else { "Ping: --".into() }
            }))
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
            _ => self.msn_panels(window, cx, centre, members, side),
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

    fn msn_panels(&self, window: &Window, cx: &mut Context<Self>, centre: Vec<AnyElement>, members: Option<AnyElement>, side: AnyElement) -> Vec<AnyElement> {
        msn_today::auto_open();
        msn_extras::dev_hooks(cx);
        // HOFFLE_DEV_MSN_TODAY=1: opens MSN Today at start.
        static DEV_TODAY: AtomicBool = AtomicBool::new(false);
        if std::env::var_os("HOFFLE_DEV_MSN_TODAY").is_some() && !DEV_TODAY.swap(true, Ordering::Relaxed) {
            msn_today::open();
        }
        // The contact list gets Messenger's "What's New" box and the banner strip under it.
        let members = members.map(|m| div().w(px(250.)).h_full().flex_none().flex().flex_col().child(div().flex_1().min_h_0().flex().child(m)).child(self.msn_whats_new()).child(self.msn_ad(cx)).into_any_element());
        let body = div().flex_1().min_h_0().w_full().flex().child(side).children(centre).children(members);
        let (dx, dy) = Self::shake_offset();
        vec![div()
            .relative()
            .left(px(dx))
            .top(px(dy))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.retro_titlebar("msn", t("retro.msn.title"), cx))
            .child(self.retro_menubar("msn", cx))
            .child(body)
            .children(self.menu_scrim(cx))
            .children(self.msn_toasts(cx))
            .children(self.msn_sounds_dialog(cx))
            .children(self.msn_dialogs(window, cx))
            .children(self.wink_overlay())
            .children(msn_today::render(&self.retro_today(), cx))
            .into_any_element()]
    }

    /// MsnWhatsNew: what contacts changed (nothing to list natively yet, so its empty line).
    fn msn_whats_new(&self) -> gpui::Div {
        div().flex_none().mx(px(10.)).mb(px(8.)).border_1().border_color(rgb(0x9fb3dc)).bg(rgb(0xf4f8fe)).child(div().h(px(20.)).px(px(8.)).flex().items_center().bg(linear_gradient(180., linear_color_stop(rgb(0xe3ecfa), 0.), linear_color_stop(rgb(0xc8d9f3), 1.))).font_family("Tahoma").font_weight(FontWeight::BOLD).text_size(px(11.)).text_color(rgb(0x0f3a82)).child("▾ What's New")).child(div().p(px(8.)).font_family("Tahoma").text_size(px(11.)).text_color(rgb(0x444444)).child("When your contacts change their personal message, picture or name, you'll see it here."))
    }

    /// MsnAdBanner: the strip pinned under every contact list; clicking it opens contact search.
    fn msn_ad(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let figure = |left: f32, c: u32| div().absolute().left(px(left)).bottom(px(3.)).w(px(12.)).h(px(17.)).bg(rgb(c)).rounded_t(px(6.));
        div()
            .id("msn-ad")
            .flex_none()
            .w_full()
            .px(px(8.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xeef3fb), 1.)))
            .border_t_1()
            .border_color(rgb(0x9fb3dc))
            .font_family("Tahoma")
            .text_size(px(11.))
            .child(div().relative().flex_none().w(px(44.)).h(px(36.)).border_1().border_color(rgb(0x8ea7d6)).bg(linear_gradient(135., linear_color_stop(rgb(0x7fb2ef), 0.), linear_color_stop(rgb(0x2e6ac4), 1.))).child(figure(8., 0x5ec43a)).child(figure(22., 0x3b8de0)))
            .child(div().flex().flex_col().child(div().font_weight(FontWeight::BOLD).text_color(rgb(0x0f3a82)).child("Invite your friends to Hoffle!")).child(div().text_color(rgb(0x0033cc)).underline().child("Click here to add a contact")))
            .on_click(cx.listener(|this, _, window, cx| this.open_user_search(window, cx)))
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
            .child(div().flex_none().font_family(WA_TITLE_FONT).text_size(px(8.)).line_height(px(14.)).text_color(rgb(0xe8e2c6)).child(label.to_string()))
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

    /// The room whose music the player shows: the call's room, else a voice room here that plays.
    fn wa_room(&self) -> Option<crate::shell::music_player::Room> {
        let id = self.call.as_ref().map(|c| c.channel_id.clone()).or_else(|| {
            self.server().and_then(|s| s.channels.iter().find(|c| c.kind == "voice" && self.players.get(&c.id).is_some_and(|p| !p["track"].is_null())).map(|c| c.id.clone()))
        })?;
        self.room_player(&id)
    }

    /// Re-renders once a second while a Winamp or TeamSpeak window is up (its clocks).
    fn retro_tick(&self, cx: &mut Context<Self>) {
        if TICK.swap(true, Ordering::Relaxed) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1000)).await;
            this.update(cx, |_, cx| {
                TICK.store(false, Ordering::Relaxed);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn wa_main(&self, cx: &mut Context<Self>) -> gpui::Div {
        use gpui::{Animation, AnimationExt};
        let in_voice = self.retro_in_voice();
        let room = self.wa_room();
        let track = room.as_ref().and_then(|r| r.track.as_ref());
        let playing = room.as_ref().is_some_and(|r| r.track.is_some() && !r.paused);
        let live = playing || (in_voice && !self.muted);
        let channel = self.channel();
        let n = self.server().map(|s| channel.and_then(|c| s.channels.iter().filter(|c| c.kind == "text").position(|x| x.id == c.id)).map(|i| i + 1).unwrap_or(1)).unwrap_or(1);
        let mmss = |s: f64| format!("{:02}:{:02}", (s / 60.) as u32, (s % 60.) as u32);
        let marquee = if let Some(t) = track {
            format!("{}. {}{}{}", n, if t.artist.is_empty() { String::new() } else { format!("{} - ", t.artist) }, t.title, t.duration.map(|d| format!(" ({})", mmss(d))).unwrap_or_default())
        } else {
            match (self.retro_voice_room(), channel) {
                (Some(room), _) => format!("{} - {} (live)", self.server().map(|s| s.name.clone()).unwrap_or_else(|| "Hoffle".into()), room),
                (None, Some(c)) => format!("{}. #{}{}", n, c.name, if c.topic.is_empty() { String::new() } else { format!(" - {}", c.topic) }),
                _ => format!("Hoffle{}", self.server().map(|s| format!(" - {}", s.name)).unwrap_or_default()),
            }
        };
        let (elapsed, progress) = match (&room, track) {
            (Some(r), Some(t)) => (mmss(r.position_ms / 1000.), t.duration.map(|d| (r.position_ms / 1000. / d).clamp(0., 1.)).unwrap_or(0.)),
            _ => {
                use chrono::Timelike;
                let n = chrono::Local::now();
                (format!("{:02}:{:02}", n.hour(), n.minute()), 0.)
            }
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
                .font_family(WA_TITLE_FONT)
                .text_color(if on { rgb(0x007000) } else { rgb(0x2a2a36) })
                .tooltip(crate::ui::tooltip(tip))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.retro_act(act, window, cx)))
        };
        // The analyser: sixteen rows from green to red; pretend bars while the room plays.
        let bars = div().absolute().left(px(4.)).right(px(4.)).bottom(px(3.)).h(px(16.)).flex().items_end().gap(px(1.)).children((0..19usize).map(|i| {
            let bar = div().flex_1().bg(linear_gradient(0., linear_color_stop(rgb(0x18a018), 0.), linear_color_stop(rgb(0xe8e800), 0.75)));
            if playing {
                let phase = (i * 173 % 700) as f32 / 700.;
                bar.h(px(2.))
                    .with_animation(("wa-bar", i), Animation::new(std::time::Duration::from_millis(420 + (i as u64 * 97) % 300)).repeat(), move |b, d| b.h(px(2. + 14. * ((d + phase) * std::f32::consts::PI).sin().abs())))
                    .into_any_element()
            } else {
                bar.h(px(1.)).into_any_element()
            }
        }));
        let lcd = div()
            .relative()
            .w(px(96.))
            .h(px(44.))
            .flex_none()
            .bg(gpui::black())
            .border_1()
            .border_color(rgb(WA_EDGE))
            .overflow_hidden()
            .child(div().absolute().left(px(5.)).top(px(4.)).text_size(px(9.)).text_color(if live { rgb(WA_INK) } else { rgb(0x2a4a2a) }).child(if live { "▶" } else if in_voice { "❚❚" } else { "■" }))
            .child(div().absolute().right(px(6.)).top(px(-3.)).font_family(WA_LCD_FONT).text_size(px(26.)).line_height(px(26.)).text_color(rgb(WA_INK)).child(elapsed))
            .child(bars);
        // `.wa-marquee span`: "title *** title ***" scrolling left by half its width every 22 seconds.
        let marquee_text = format!("{marquee} *** {marquee} *** ");
        let half = marquee_text.chars().count() as f32 * 3.2;
        let marquee_box = div().relative().h(px(16.)).bg(gpui::black()).border_1().border_color(rgb(WA_EDGE)).overflow_hidden().child(
            div()
                .id("wa-marquee")
                .absolute()
                .top_0()
                .whitespace_nowrap()
                .font_family(WA_LCD_FONT)
                .text_size(px(16.))
                .line_height(px(15.))
                .text_color(rgb(WA_INK))
                .child(marquee_text)
                .with_animation("wa-marquee", Animation::new(std::time::Duration::from_secs(22)).repeat(), move |d, delta| d.left(px(4. - delta * half))),
        );
        let info = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(marquee_box)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .font_family(WA_TITLE_FONT)
                    .text_size(px(7.))
                    .text_color(rgb(WA_INK))
                    .child(div().px(px(3.)).bg(gpui::black()).border_1().border_color(rgb(WA_EDGE)).child(online.to_string()))
                    .child("kbps")
                    .child(div().px(px(3.)).bg(gpui::black()).border_1().border_color(rgb(WA_EDGE)).child(total.to_string()))
                    .child("khz")
                    .child(div().text_color(if in_voice { rgb(0x2a4a2a) } else { rgb(WA_INK) }).child("mono"))
                    .child(div().text_color(if in_voice { rgb(WA_INK) } else { rgb(0x2a4a2a) }).child("stereo")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(div().flex_1().h(px(8.)).bg(gpui::black()).border_1().border_color(rgb(WA_EDGE)))
                    .child(div().w(px(24.)).h(px(8.)).bg(gpui::black()).border_1().border_color(rgb(WA_EDGE)))
                    .child(metal("wa-eq", "EQ", t("retro.winamp.eqTitle"), EQ_OPEN.load(Ordering::Relaxed), Act::Noop).on_click(cx.listener(|_, _, _, cx| {
                        EQ_OPEN.store(!EQ_OPEN.load(Ordering::Relaxed), Ordering::Relaxed);
                        cx.notify();
                    })))
                    .child(metal("wa-pl", "PL", t("retro.winamp.plTitle"), self.members_open, Act::Members)),
            );
        let seek = div()
            .h(px(10.))
            .flex_none()
            .bg(rgb(0x2a2a38))
            .border_1()
            .border_color(rgb(WA_EDGE))
            .flex()
            .items_center()
            .child(div().w(gpui::relative(progress as f32 * 0.9)).flex_none())
            .child(div().w(px(28.)).h(px(8.)).flex_none().bg(linear_gradient(180., linear_color_stop(rgb(0xd4d4de), 0.), linear_color_stop(rgb(0x8a8a9c), 1.))).border_1().border_color(rgb(WA_EDGE)));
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
            .child(div().ml(px(4.)).font_family(WA_TITLE_FONT).text_size(px(7.)).text_color(rgb(0xc8c8d8)).child("SHUFFLE"))
            .child(div().flex_1())
            .child(metal("wa-deaf", if self.deafened { "🔇" } else { "🎧" }, if self.deafened { t("retro.winamp.undeafen") } else { t("retro.winamp.deafen") }, self.deafened, Act::Deafen));
        self.wa_window("WINAMP", div().p(px(6.)).flex().flex_col().gap(px(4.)).child(div().flex().gap(px(6.)).child(lcd).child(info)).child(seek).child(transport)).h(px(110.)).flex_none()
    }

    fn wa_eq(&self, cx: &mut Context<Self>) -> gpui::Div {
        let eq = EQ.lock().unwrap();
        let (on, preamp, bands, preset, menu) = (eq.on, eq.preamp, eq.bands, eq.preset, eq.menu);
        drop(eq);
        const H: f32 = 46.;
        // 25 one-dB cells per slider: pressing or dragging over a cell sets that level.
        let slider = |ix: usize, label: &str| {
            let value = if ix == 0 { preamp } else { bands[ix - 1] };
            let knob_top = (12. - value) / 24. * (H - 8.);
            let mut cells = div().absolute().top_0().left(px(-4.)).w(px(16.)).h_full().flex().flex_col();
            for c in 0..25usize {
                let db = 12. - c as f32;
                cells = cells.child(
                    div()
                        .id(("wa-cell", ix * 100 + c))
                        .w_full()
                        .flex_1()
                        .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |_, _, _, cx| {
                            eq_set(ix, db);
                            cx.notify();
                        }))
                        .on_mouse_move(cx.listener(move |_, e: &gpui::MouseMoveEvent, _, cx| {
                            if e.pressed_button == Some(gpui::MouseButton::Left) {
                                eq_set(ix, db);
                                cx.notify();
                            }
                        })),
                );
            }
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .child(
                    div()
                        .relative()
                        .w(px(8.))
                        .h(px(H))
                        .bg(linear_gradient(180., linear_color_stop(if on { rgb(0xce2910) } else { rgb(0x5a3a3a) }, 0.), linear_color_stop(if on { rgb(0x29ce10) } else { rgb(0x3a5a3a) }, 1.)))
                        .border_1()
                        .border_color(rgb(WA_EDGE))
                        .child(div().absolute().top(px(knob_top)).left(px(-3.)).w(px(12.)).h(px(8.)).bg(rgb(0xb4b4c8)).border_1().border_color(rgb(WA_EDGE)))
                        .child(cells),
                )
                .child(div().font_family(WA_TITLE_FONT).text_size(px(6.)).text_color(rgb(0xc8c8d8)).child(label.to_string()))
        };
        let mini = |id: &'static str, label: &'static str, lit: bool| {
            div().id(id).h(px(12.)).px(px(4.)).flex().items_center().bg(linear_gradient(180., linear_color_stop(rgb(0xd4d4de), 0.), linear_color_stop(rgb(0x8a8a9c), 1.))).border_1().border_color(rgb(WA_EDGE)).font_family(WA_TITLE_FONT).text_size(px(7.)).text_color(if lit { rgb(0x007000) } else { rgb(0x2a2a36) }).cursor_pointer().child(label)
        };
        // The curve: a line between the ten levels.
        let graph = div().relative().flex_1().h(px(14.)).bg(gpui::black()).border_1().border_color(rgb(WA_EDGE)).overflow_hidden().child(div().absolute().left_0().right_0().top(px(6.)).h(px(1.)).bg(rgb(0x2a4a2a))).children(bands.iter().enumerate().map(|(i, b)| div().absolute().left(px(4. + i as f32 * 11.)).top(px(6. - b / 12. * 5.)).size(px(2.)).bg(rgb(WA_INK))));
        let mut presets = div().absolute().top(px(14.)).right_0().w(px(170.)).max_h(px(190.)).overflow_hidden().bg(gpui::white()).border_1().border_color(rgb(TS_SHADOW)).flex().flex_col().font_family("Tahoma").text_size(px(11.)).text_color(gpui::black()).occlude();
        if menu {
            presets = presets.child(div().id("wa-flat").px(px(6.)).h(px(18.)).flex().items_center().hover(|s| s.bg(rgb(0x316ac5)).text_color(gpui::white())).child(t("retro.winamp.resetFlat")).on_click(cx.listener(|_, _, _, cx| {
                eq_flat();
                cx.notify();
            })));
            for (k, (name, _)) in EQ_PRESETS.iter().enumerate() {
                presets = presets.child(div().id(("wa-preset", k)).px(px(6.)).h(px(18.)).flex().items_center().hover(|s| s.bg(rgb(0x316ac5)).text_color(gpui::white())).child(format!("{}{}", if preset == Some(*name) { "✓ " } else { "   " }, name)).on_click(cx.listener(move |_, _, _, cx| {
                    eq_preset(k);
                    cx.notify();
                })));
            }
        }
        self.wa_window(
            "WINAMP EQUALIZER",
            div()
                .p(px(6.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(mini("wa-on", "ON", on).on_click(cx.listener(|_, _, _, cx| {
                            let mut e = EQ.lock().unwrap();
                            e.on = !e.on;
                            cx.notify();
                        })))
                        .child(mini("wa-auto", "AUTO", false))
                        .child(graph)
                        .child(mini("wa-presets", "PRESETS", menu).on_click(cx.listener(|_, _, _, cx| {
                            let mut e = EQ.lock().unwrap();
                            e.menu = !e.menu;
                            cx.notify();
                        })))
                        .children(menu.then(|| gpui::deferred(presets).with_priority(8))),
                )
                .child(div().flex().gap(px(6.)).justify_center().child(slider(0, "PREAMP")).children(EQ_LABELS.iter().enumerate().map(|(i, l)| slider(i + 1, l)))),
        )
        .h(px(122.))
        .flex_none()
    }

    fn winamp_panels(&self, window: &Window, cx: &mut Context<Self>, centre: Vec<AnyElement>, members: Option<AnyElement>) -> Vec<AnyElement> {
        self.retro_tick(cx);
        let sidebar = if self.home { self.render_home_sidebar(window, cx).into_any_element() } else { self.render_sidebar(window, cx).into_any_element() };
        let playlist = self.wa_window("WINAMP PLAYLIST", div().flex_1().min_h_0().child(sidebar)).flex_1().min_h_0();
        let left = div()
            .relative()
            .w(px(316.))
            .h_full()
            .flex_none()
            .flex()
            .bg(rgb(0x0d0d14))
            .child(self.render_rail(cx))
            .child(div().w(px(276.)).h_full().flex().flex_col().child(self.wa_main(cx)).when(EQ_OPEN.load(Ordering::Relaxed), |d| d.child(self.wa_eq(cx))).child(playlist))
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

static TICK: AtomicBool = AtomicBool::new(false);

const WA_TITLE_FONT: &str = "Silkscreen";
const WA_LCD_FONT: &str = "VT323";
const EQ_LABELS: [&str; 10] = ["60", "170", "310", "600", "1K", "3K", "6K", "12K", "14K", "16K"];

struct EqState {
    on: bool,
    preamp: f32,
    bands: [f32; 10],
    preset: Option<&'static str>,
    menu: bool,
}

/// This computer's own equalizer setting (winamp-eq-store.ts). Only the sliders are native so far:
/// nothing filters the music yet.
static EQ: std::sync::Mutex<EqState> = std::sync::Mutex::new(EqState { on: true, preamp: 0., bands: [0.; 10], preset: None, menu: false });

/// Winamp's own presets (lib/winamp-eq.ts): slider steps 1..64, 33 the middle.
const EQ_PRESETS: [(&str, [u8; 10]); 17] = [
    ("Classical", [33, 33, 33, 33, 33, 33, 20, 20, 20, 16]),
    ("Club", [33, 33, 38, 42, 42, 42, 38, 33, 33, 33]),
    ("Dance", [48, 44, 36, 32, 32, 22, 20, 20, 32, 32]),
    ("Full Bass", [48, 48, 48, 42, 35, 25, 18, 15, 14, 14]),
    ("Full Bass & Treble", [44, 42, 33, 20, 24, 35, 46, 50, 52, 52]),
    ("Full Treble", [16, 16, 16, 25, 37, 50, 58, 58, 58, 60]),
    ("Laptop Speakers / Headphone", [40, 50, 41, 26, 28, 35, 40, 48, 53, 56]),
    ("Large Hall", [49, 49, 42, 42, 33, 24, 24, 24, 33, 33]),
    ("Live", [24, 33, 39, 41, 42, 42, 39, 37, 37, 36]),
    ("Party", [44, 44, 33, 33, 33, 33, 33, 33, 44, 44]),
    ("Pop", [29, 40, 44, 45, 41, 30, 28, 28, 29, 29]),
    ("Reggae", [33, 33, 31, 22, 33, 43, 43, 33, 33, 33]),
    ("Rock", [45, 40, 23, 19, 26, 39, 47, 50, 50, 50]),
    ("Ska", [28, 24, 25, 31, 39, 42, 47, 48, 50, 48]),
    ("Soft", [40, 35, 30, 28, 30, 39, 46, 48, 50, 52]),
    ("Soft Rock", [39, 39, 36, 31, 25, 23, 26, 31, 37, 47]),
    ("Techno", [45, 42, 33, 23, 24, 33, 45, 48, 48, 47]),
];

/// A slider set by hand (ix 0 = the preamp), with Winamp's little detent in the middle.
fn eq_set(ix: usize, db: f32) {
    let mut e = EQ.lock().unwrap();
    let db = if db.abs() < 0.75 { 0. } else { db };
    if ix == 0 {
        e.preamp = db;
    } else {
        e.bands[ix - 1] = db;
    }
    e.preset = None;
}

fn eq_flat() {
    let mut e = EQ.lock().unwrap();
    e.preamp = 0.;
    e.bands = [0.; 10];
    e.preset = None;
    e.menu = false;
}

fn eq_preset(k: usize) {
    let mut e = EQ.lock().unwrap();
    let (name, steps) = EQ_PRESETS[k];
    e.on = true;
    e.preamp = 0.;
    for (b, s) in e.bands.iter_mut().zip(steps) {
        *b = ((s as f32 - 33.) * 12. / 31. * 10.).round() / 10.;
    }
    e.preset = Some(name);
    e.menu = false;
}

type SharedStr = gpui::SharedString;

#[allow(dead_code)]
fn unused(_: Hsla, _: &Theme) {}
