//! The rest of MSN Messenger (msn-chrome.tsx, theme-css/msn.css): the display pictures beside a
//! conversation, the format toolbar over the typing box, the "Last message received" line, the
//! sign-in toasts, the winks menu, the nudge shake and the Sounds dialog.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, FontWeight, ObjectFit, Window, div, linear_color_stop, linear_gradient, prelude::*, px, rgb};

use super::{Act, Shell};
use crate::i18n::t;
use crate::model::Message;
use crate::ui;

const FONT: &str = "Tahoma";
const LINE: u32 = 0x9fb3dc;

/// Which format-bar popover is open: 0 none, 1 winks.
static POPOVER: AtomicUsize = AtomicUsize::new(0);
/// The Sounds dialog (Tools → Sounds).
pub(super) static SOUNDS_OPEN: AtomicBool = AtomicBool::new(false);
/// When the window last got nudged.
static SHAKE: Mutex<Option<Instant>> = Mutex::new(None);

struct Toast {
    id: u64,
    user: String,
    name: String,
    glyph: String,
    color: String,
    picture: Option<String>,
    at: Instant,
}

#[derive(Default)]
struct Presence {
    seen: Option<HashSet<String>>,
    last_online: HashMap<String, Instant>,
    settled: Option<Instant>,
    next: u64,
    toasts: Vec<Toast>,
}

static PRESENCE: Mutex<Option<Presence>> = Mutex::new(None);

/// A picture in Messenger's square frame (`.msn-dp-image`: 2px corners, cover fit).
pub(in crate::shell) fn square_picture(picture: Option<String>, glyph: &str, color: &str, name: &str, size: f32, font: f32, radius: f32) -> AnyElement {
    let letter = move |glyph: &str, color: &str, name: &str| {
        let bg: gpui::Hsla = crate::theme::css_color(color).unwrap_or(gpui::rgb(0x3a6ea5).into());
        let face = if glyph.trim().is_empty() { name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() } else { glyph.to_string() };
        div().size(px(size)).flex_none().rounded(px(radius)).bg(bg).text_color(gpui::white()).flex().items_center().justify_center().text_size(px(font)).font_weight(FontWeight::BOLD).child(face).into_any_element()
    };
    match picture.filter(|p| !p.is_empty()) {
        Some(url) => {
            let (g, c, n) = (glyph.to_string(), color.to_string(), name.to_string());
            div()
                .size(px(size))
                .flex_none()
                .child(
                    gpui::img(ui::square(url)).size(px(size)).rounded(px(radius)).object_fit(ObjectFit::Cover).with_fallback(move || letter(&g, &c, &n)),
                )
                .into_any_element()
        }
        None => letter(glyph, color, name),
    }
}

fn frame(child: AnyElement, caption_id: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(108.))
                .h(px(108.))
                .p(px(5.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(0x8ea7d6))
                .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xe9eff9), 1.)))
                .overflow_hidden()
                .child(div().size(px(96.)).border_1().border_color(rgb(0xc3d1ea)).child(child)),
        )
        // The little drop-down arrow tab under the picture.
        .child(
            div()
                .id(caption_id)
                .mt(px(-1.))
                .w(px(22.))
                .h(px(11.))
                .rounded_b(px(4.))
                .border_1()
                .border_t_0()
                .border_color(rgb(0x8ea7d6))
                .bg(linear_gradient(180., linear_color_stop(rgb(0xf7f9fe), 0.), linear_color_stop(rgb(0xd4e0f5), 1.)))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(7.))
                .text_color(rgb(0x1b4a92))
                .child("▼"),
        )
}

impl Shell {
    /// MsnDisplayPictures: theirs at the top, yours at the bottom, beside the conversation.
    pub(in crate::shell) fn msn_dp_column(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.channel_id.as_ref()?;
        let them = match self.channel_id.as_deref().and_then(|c| self.dm(c)).filter(|_| self.home) {
            Some(dm) => square_picture(dm.user.avatar_url.clone(), &dm.user.avatar, &dm.user.color, dm.user.name(), 96., 40., 2.),
            None => {
                let server = self.server()?;
                square_picture(server.icon_url.clone(), &server.icon, "#3a6ea5", &server.name, 96., 40., 2.)
            }
        };
        let me = square_picture(self.me.avatar_url.clone(), &self.me.avatar, &self.me.color, self.me.name(), 96., 40., 2.);
        Some(
            div()
                .absolute()
                .top(px(72.))
                .right(px(8.))
                .bottom(px(30.))
                .w(px(108.))
                .flex()
                .flex_col()
                .justify_between()
                .child(frame(them, "msn-dp-them"))
                .child(frame(me, "msn-dp-me").cursor_pointer().on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, window, cx| this.open_settings(window, cx))))
                .into_any_element(),
        )
    }

    /// msnLastReceived: the line under the typing box.
    pub(in crate::shell) fn msn_last_received(&self) -> String {
        let list: &[Message] = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).map(|l| l.as_slice()).unwrap_or(&[]);
        for m in list.iter().rev() {
            if m.user_id.as_deref() == Some(self.me.id.as_str()) || m.created_at.is_empty() {
                continue;
            }
            let Ok(at) = chrono::DateTime::parse_from_rfc3339(&m.created_at) else { continue };
            let at = at.with_timezone(&chrono::Local);
            return format!("Last message received at {} on {}.", at.format("%-I:%M %p"), at.format("%-m/%-d/%Y"));
        }
        "No messages received yet.".to_string()
    }

    /// MsnFormatToolbar: the strip over the typing box.
    pub(in crate::shell) fn msn_format_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let winks_open = POPOVER.load(Ordering::Relaxed) == 1;
        let button = |id: &'static str, icon: &'static str, label: Option<String>, tip: String, on: bool, active: bool| {
            let b = div()
                .id(id)
                .h(px(22.))
                .px(px(5.))
                .gap(px(3.))
                .flex()
                .flex_none()
                .items_center()
                .border_1()
                .rounded(px(2.))
                .font_family(FONT)
                .text_size(px(11.))
                .text_color(rgb(0x000000))
                .border_color(if active { rgb(LINE) } else { rgb(0xeaf1fb) })
                .when(active, |d| d.bg(rgb(0xcfdcf3)))
                .when(!on, |d| d.opacity(0.45))
                .when(on, |d| d.cursor_pointer().hover(|s| s.bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xe6eefb), 1.))).border_color(rgb(LINE))))
                .tooltip(ui::tooltip(tip))
                .child(div().text_size(px(13.)).child(icon));
            match label {
                Some(l) => b.child(l),
                None => b,
            }
        };
        let sep = || div().w(px(1.)).h(px(16.)).mx(px(3.)).bg(rgb(LINE));
        let chan = self.channel_id.is_some();
        let bar = div()
            .id("msn-format-bar")
            .h(px(26.))
            .px(px(4.))
            .gap(px(1.))
            .flex()
            .items_center()
            .overflow_x_hidden()
            .bg(linear_gradient(180., linear_color_stop(rgb(0xf7fafe), 0.), linear_color_stop(rgb(0xe2ecf9), 1.)))
            .border_1()
            .border_b_0()
            .border_color(rgb(LINE))
            .rounded_t(px(3.))
            .child(button("fmt-font", "A", None, "Change the font and color of your messages".into(), false, false))
            .child(button("fmt-fx", "✨", Some("Effects".into()), "Colours, highlights and effects for the selected text".into(), false, false))
            .child(button("fmt-smile", "☺", None, t("msn.emoticons"), true, false).on_click(cx.listener(|this, _, window, cx| this.toggle_composer_picker(window, cx))))
            .child(button("fmt-winks", "😉", Some(t("msn.wink")), t("msn.wink"), chan, winks_open).on_click(cx.listener(|_, _, _, cx| {
                let now = POPOVER.load(Ordering::Relaxed);
                POPOVER.store(if now == 1 { 0 } else { 1 }, Ordering::Relaxed);
                cx.notify();
            })))
            .child(sep())
            .child(button("fmt-voice", "🎤", Some(t("msn.voiceClip")), t("msn.voiceClip"), chan, false).on_click(cx.listener(|this, _, _, cx| this.start_recording(cx))))
            .child(button("fmt-ink", "✎", Some(t("msn.handwriting")), t("msn.handwriting"), false, false))
            .child(button("fmt-bg", "🖼", Some("Backgrounds".into()), "Backgrounds".into(), false, false))
            .child(sep())
            .child(button("fmt-games", "🎲", Some(t("games.title")), t("games.title"), chan, self.games_open).on_click(cx.listener(|this, _, _, cx| {
                this.games_open = !this.games_open;
                cx.notify();
            })))
            .child(button("fmt-nudge", "〰", Some(t("msn.nudge")), t("msn.nudge"), chan, false).on_click(cx.listener(|this, _, window, cx| this.retro_act(Act::Nudge, window, cx))));
        div()
            .relative()
            .flex_none()
            .child(bar)
            .when(winks_open, |d| d.child(gpui::deferred(self.msn_winks_menu(cx)).with_priority(6)))
            .into_any_element()
    }

    /// WinksMenu: every winkie, sent as a message carrying `{wink: id}`.
    fn msn_winks_menu(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let mut grid = div().flex().flex_wrap().gap(px(2.)).p(px(6.));
        for (id, name, emoji) in crate::shell::system_message::WINKS.iter() {
            let (id, name, emoji) = (*id, *name, *emoji);
            grid = grid.child(
                div()
                    .id(gpui::SharedString::from(format!("wink-{id}")))
                    .w(px(84.))
                    .h(px(46.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .rounded(px(2.))
                    .border_1()
                    .border_color(rgb(0xffffff))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xe6eefb)).border_color(rgb(LINE)))
                    .font_family(FONT)
                    .text_size(px(10.))
                    .text_color(rgb(0x0f3a82))
                    .child(div().text_size(px(18.)).child(emoji))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        POPOVER.store(0, Ordering::Relaxed);
                        this.msn_send_wink(id, name, emoji, cx);
                    })),
            );
        }
        div()
            .id("msn-winks-menu")
            .absolute()
            .bottom(px(27.))
            .left(px(60.))
            .w(px(300.))
            .max_h(px(260.))
            .overflow_y_scroll()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0x3f6fb5))
            .rounded(px(3.))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: gpui::point(px(1.), px(2.)), blur_radius: px(8.), spread_radius: px(0.) }])
            .child(grid)
    }

    fn msn_send_wink(&mut self, id: &'static str, name: &'static str, emoji: &'static str, cx: &mut Context<Self>) {
        let Some(channel) = self.channel_id.clone() else { return };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let text = format!("sent a winkie: {emoji} {name}");
            let result = cx.background_executor().spawn(async move { client.send_payload(&channel, &text, serde_json::json!({ "wink": id })) }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(message) => this.add_message(message, cx),
                    Err(err) => this.status = Some(format!("Not sent: {err}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Presence changed: a contact who just came online gets a sign-in toast (MsnSignInToasts).
    pub(in crate::shell) fn msn_presence(&mut self, now: &HashSet<String>, cx: &mut Context<Self>) {
        if crate::theme::retro_skin() != Some("msn") {
            return;
        }
        let mut guard = PRESENCE.lock().unwrap();
        let p = guard.get_or_insert_with(Presence::default);
        let at = Instant::now();
        let Some(seen) = p.seen.take() else {
            p.seen = Some(now.clone());
            for id in now {
                p.last_online.insert(id.clone(), at);
            }
            // Give presence a moment to settle before announcing anyone.
            p.settled = Some(at + Duration::from_secs(4));
            return;
        };
        let arrivals: Vec<String> = now.iter().filter(|id| !seen.contains(*id) && **id != self.me.id && p.last_online.get(*id).is_none_or(|t| at.duration_since(*t) > Duration::from_secs(60))).cloned().collect();
        p.seen = Some(now.clone());
        for id in now {
            p.last_online.insert(id.clone(), at);
        }
        if arrivals.is_empty() || p.settled.is_some_and(|s| at < s) {
            return;
        }
        let mut any = false;
        for id in arrivals {
            let Some(m) = self.member_anywhere(&id) else { continue };
            p.next += 1;
            let toast = Toast { id: p.next, user: id.clone(), name: m.name().to_string(), glyph: m.avatar.clone(), color: m.color.clone(), picture: m.avatar_url.clone(), at };
            p.toasts.push(toast);
            if p.toasts.len() > 3 {
                p.toasts.remove(0);
            }
            any = true;
        }
        drop(guard);
        if any {
            crate::sounds::msn("signin");
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(6100)).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
    }

    /// `.msn-toasts`: the little windows that slid up above the taskbar.
    pub(in crate::shell) fn msn_toasts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut guard = PRESENCE.lock().unwrap();
        let p = guard.as_mut()?;
        p.toasts.retain(|t| t.at.elapsed() < Duration::from_secs(6));
        if p.toasts.is_empty() {
            return None;
        }
        let mut col = div().absolute().right(px(12.)).bottom(px(12.)).flex().flex_col().gap(px(6.));
        for toast in &p.toasts {
            let (tid, user) = (toast.id, toast.user.clone());
            col = col.child(
                div()
                    .w(px(196.))
                    .border_1()
                    .border_color(rgb(0x3f6fb5))
                    .rounded_t(px(4.))
                    .overflow_hidden()
                    .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xc9dcf5), 1.)))
                    .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0.6, 0.6, 0.2, 0.4), offset: gpui::point(px(1.), px(2.)), blur_radius: px(8.), spread_radius: px(0.) }])
                    .font_family(FONT)
                    .child(
                        div()
                            .h(px(19.))
                            .pl(px(6.))
                            .pr(px(3.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .bg(linear_gradient(180., linear_color_stop(rgb(0x5c8fd6), 0.), linear_color_stop(rgb(0x1f58b3), 1.)))
                            .text_color(gpui::white())
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .child("Hoffle Messenger")
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!("toast-x-{tid}")))
                                    .size(px(15.))
                                    .rounded(px(2.))
                                    .border_1()
                                    .border_color(gpui::white())
                                    .bg(linear_gradient(180., linear_color_stop(rgb(0xe98a7a), 0.), linear_color_stop(rgb(0xc9412c), 1.)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .child("×")
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        if let Some(p) = PRESENCE.lock().unwrap().as_mut() {
                                            p.toasts.retain(|t| t.id != tid);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("toast-{tid}")))
                            .min_h(px(78.))
                            .p(px(8.))
                            .gap(px(8.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(12.))
                            .text_color(rgb(0x000000))
                            .child(div().border_1().border_color(rgb(0x8ea7d6)).child(square_picture(toast.picture.clone(), &toast.glyph, &toast.color, &toast.name, 42., 18., 2.)))
                            .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::BOLD).text_color(rgb(0x0f3a82)).child(toast.name.clone())).child("has just signed in."))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = PRESENCE.lock().unwrap().as_mut() {
                                    p.toasts.retain(|t| t.id != tid);
                                }
                                this.open_dm_with(user.clone(), cx);
                            })),
                    ),
            );
        }
        Some(col.into_any_element())
    }

    /// `.app-shell.nudging` (nudge-shake .8s): the window jumps about and settles.
    pub(in crate::shell) fn retro_shake(cx: &mut Context<Self>) {
        if crate::theme::retro_skin() != Some("msn") {
            return;
        }
        *SHAKE.lock().unwrap() = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            for _ in 0..52 {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Where the shake has the window right now.
    pub(in crate::shell) fn shake_offset() -> (f32, f32) {
        const KEYS: [(f32, f32); 11] = [(0., 0.), (-9., 4.), (8., -6.), (-7., -3.), (9., 5.), (-6., 6.), (7., -4.), (-8., 2.), (5., 5.), (-3., -2.), (0., 0.)];
        let Some(at) = *SHAKE.lock().unwrap() else { return (0., 0.) };
        let f = at.elapsed().as_secs_f32() / 0.8;
        if f >= 1. {
            return (0., 0.);
        }
        let i = (f * 10.) as usize;
        let k = f * 10. - i as f32;
        let (a, b) = (KEYS[i], KEYS[i + 1]);
        (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
    }

    /// Tools → Sounds: each Messenger event with a button to hear it.
    pub(in crate::shell) fn msn_sounds_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !SOUNDS_OPEN.load(Ordering::Relaxed) {
            return None;
        }
        const EVENTS: [(&str, &str, &str); 9] = [
            ("message", "Message received", "A contact sends you a message"),
            ("send", "Message sent", "You send a message"),
            ("signin", "Contact signs in", "A contact comes online"),
            ("nudge", "Nudge", "Someone nudges the conversation"),
            ("error", "Error", "Something could not be sent"),
            ("win-error", "Windows error", "The Windows error chord"),
            ("win-ding", "Ding", "The Windows ding"),
            ("win-tada", "Tada", "The Windows tada"),
            ("win-deafen", "Deafen", "You deafen yourself"),
        ];
        let mut list = div().flex().flex_col().gap(px(4.)).p(px(8.));
        for (id, label, hint) in EVENTS {
            let play = match id {
                "win-error" => "winerror",
                "win-ding" => "winding",
                "win-tada" => "wintada",
                "win-deafen" => "windeafen",
                other => other,
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().child(div().font_weight(FontWeight::BOLD).child(label)).child(div().text_size(px(10.)).text_color(rgb(0x666666)).child(hint)))
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("snd-{id}")))
                            .px(px(10.))
                            .h(px(21.))
                            .flex()
                            .items_center()
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgb(0x003c74))
                            .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xece9d8), 1.)))
                            .cursor_pointer()
                            .child("Play")
                            .on_click(move |_, _, _| crate::sounds::msn(play)),
                    ),
            );
        }
        Some(
            gpui::deferred(
                div()
                    .id("msn-sounds-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::hsla(0., 0., 0., 0.35))
                    .on_click(cx.listener(|_, _, _, cx| {
                        SOUNDS_OPEN.store(false, Ordering::Relaxed);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("msn-sounds")
                            .w(px(360.))
                            .border_1()
                            .border_color(rgb(0x0a246a))
                            .bg(rgb(0xece9d8))
                            .font_family(FONT)
                            .text_size(px(11.))
                            .text_color(rgb(0x000000))
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(div().h(px(26.)).px(px(8.)).flex().items_center().bg(linear_gradient(180., linear_color_stop(rgb(0x3a80e0), 0.), linear_color_stop(rgb(0x0a50c8), 1.))).text_color(gpui::white()).font_weight(FontWeight::BOLD).child("Sounds"))
                            .child(list)
                            .child(
                                div().p(px(8.)).flex().justify_end().child(
                                    div()
                                        .id("snd-ok")
                                        .w(px(75.))
                                        .h(px(23.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(rgb(0x003c74))
                                        .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xece9d8), 1.)))
                                        .cursor_pointer()
                                        .child("OK")
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            SOUNDS_OPEN.store(false, Ordering::Relaxed);
                                            cx.notify();
                                        })),
                                ),
                            ),
                    ),
            )
            .with_priority(9)
            .into_any_element(),
        )
    }
}

#[allow(dead_code)]
fn _unused(_: &Window) {}
