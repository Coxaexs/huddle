//! MSN Today (msn-today.tsx): the little window Messenger opened at sign-in. Native keeps the
//! greeting, who is online, the tip and the "show at start" switch; the unread and upcoming lists
//! come from the web's own calls and are not fetched here yet.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AnyElement, Context, FontWeight, IntoElement, linear_color_stop, linear_gradient, prelude::*, px, rgb, div};

use super::Shell;

/// What the window lists, gathered from the shell (retro.rs).
pub struct Data {
    pub name: String,
    pub online: Vec<String>,
    /// (label, new, for you)
    pub waiting: Vec<(String, u32, u32)>,
    /// (title, when)
    pub upcoming: Vec<(String, String)>,
    /// (title - artist, room)
    pub playing: Vec<(String, String)>,
}
use crate::i18n::{t, tv};

static OPEN: AtomicBool = AtomicBool::new(false);

pub fn open() {
    OPEN.store(true, Ordering::Relaxed);
}

fn path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("msn-today.json"))
}

/// (the day it last opened by itself, "show at start" switched off), as `huddle-msn-today` and
/// `huddle-msn-today-off` keep them on the web.
fn saved() -> (String, bool) {
    let v: serde_json::Value = path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    (v["day"].as_str().unwrap_or_default().to_string(), v["off"].as_bool().unwrap_or(false))
}

fn save(day: &str, off: bool) {
    if let Some(p) = path() {
        let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
        let _ = std::fs::write(p, serde_json::json!({ "day": day, "off": off }).to_string());
    }
}

/// shouldShowMsnToday(): once a day at sign-in, unless switched off. Test runs (a forced theme or
/// a screenshot run) neither open it by themselves nor write the saved state.
pub fn auto_open() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::Relaxed) || std::env::var_os("HOFFLE_THEME").is_some() || std::env::var_os("GPUI_SNAPSHOT").is_some() {
        return;
    }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (day, off) = saved();
    if !off && day != today {
        save(&today, false);
        open();
    }
}

pub fn render(d: &Data, cx: &mut Context<Shell>) -> Option<AnyElement> {
    if !OPEN.load(Ordering::Relaxed) {
        return None;
    }
    use chrono::Datelike;
    use chrono::Timelike;
    let now = chrono::Local::now();
    let h = now.hour();
    let greet = t(if h < 5 { "msnToday.greeting.late" } else if h < 12 { "msnToday.greeting.morning" } else if h < 18 { "msnToday.greeting.afternoon" } else { "msnToday.greeting.evening" });
    let heading = |text: String| div().pb(px(2.)).mb(px(4.)).border_b_1().border_color(rgb(0xc8d3e6)).text_size(px(13.)).text_color(rgb(0x1a4a9a)).child(text);
    let line = |left: String, right: String| div().flex().justify_between().gap(px(8.)).child(div().min_w_0().truncate().text_color(rgb(0x0b4fb8)).child(left)).child(div().flex_none().text_color(rgb(0x555555)).child(right));
    let people = if d.online.is_empty() {
        div().child(t("msnToday.noneOnline"))
    } else {
        div().child(if d.online.len() == 1 { t("msnToday.onlineSingle") } else { tv("msnToday.onlinePlural", &[("count", &d.online.len().to_string())]) }).child(div().mt(px(4.)).flex().flex_wrap().gap(px(6.)).children(d.online.iter().take(12).map(|n| div().px(px(6.)).py(px(2.)).rounded(px(3.)).bg(rgb(0xe6eefb)).border_1().border_color(rgb(0xc8d3e6)).child(n.clone()))))
    };
    let waiting = if d.waiting.is_empty() {
        div().child(t("msnToday.caughtUp"))
    } else {
        div().flex().flex_col().children(d.waiting.iter().take(6).map(|(l, n, m)| line(l.clone(), format!("{}{}", tv("msnToday.newCount", &[("count", &n.to_string())]), if *m > 0 { tv("msnToday.forYouCount", &[("count", &m.to_string())]) } else { String::new() }))))
    };
    let upcoming = if d.upcoming.is_empty() { div().child(t("msnToday.nothingScheduled")) } else { div().flex().flex_col().children(d.upcoming.iter().take(4).map(|(a, b)| line(a.clone(), b.clone()))) };
    let tip = t(&format!("msnToday.tip.{}", (now.ordinal() % 10) + 1));
    let panel = div()
        .id("msn-today")
        .w(px(520.))
        .flex()
        .flex_col()
        .bg(rgb(0xf4f7fd))
        .border_1()
        .border_color(rgb(0x0831d9))
        .rounded(px(6.))
        .overflow_hidden()
        .font_family("Tahoma")
        .text_size(px(12.))
        .text_color(gpui::black())
        .occlude()
        .child(
            div()
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .bg(linear_gradient(180., linear_color_stop(rgb(0x0997ff), 0.), linear_color_stop(rgb(0x0053ee), 1.)))
                .text_color(gpui::white())
                .font_weight(FontWeight::BOLD)
                .child(div().flex_1().child(t("msnToday.title")))
                .child(
                    div()
                        .id("msn-today-x")
                        .size(px(18.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(gpui::white())
                        .bg(rgb(0xc8401c))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child("×")
                        .on_click(cx.listener(|_, _, _, cx| {
                            OPEN.store(false, Ordering::Relaxed);
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .px(px(14.))
                .py(px(10.))
                .flex()
                .items_center()
                .justify_between()
                .bg(linear_gradient(180., linear_color_stop(rgb(0xdfeafb), 0.), linear_color_stop(rgb(0xf4f7fd), 1.)))
                .child(
                    div()
                        .child(div().text_size(px(17.)).font_weight(FontWeight::BOLD).text_color(rgb(0x1a3a7a)).child(format!("{greet}, {}!", d.name)))
                        .child(div().text_size(px(11.)).text_color(rgb(0x555555)).child(format!("{:02}.{:02}.{}", now.day(), now.month(), now.year()))),
                )
                .child(div().px(px(10.)).py(px(3.)).rounded(px(3.)).bg(rgb(0xf47a20)).text_color(gpui::white()).font_weight(FontWeight::BOLD).italic().child("Hoffle")),
        )
        .child(
            div()
                .px(px(14.))
                .py(px(8.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(div().child(heading(t("msnToday.contacts"))).child(people))
                .child(div().flex().gap(px(16.)).child(div().flex_1().min_w_0().child(heading(t("msnToday.waiting"))).child(waiting)).child(div().flex_1().min_w_0().child(heading(t("msnToday.comingUp"))).child(upcoming)))
                .when(!d.playing.is_empty(), |p| p.child(div().child(heading(t("msnToday.playingNow"))).child(div().flex().flex_col().children(d.playing.iter().take(4).map(|(a, r)| line(a.clone(), tv("msnToday.inRoom", &[("room", r)])))))))
                .child(div().child(heading(t("msnToday.didYouKnow"))).child(div().p(px(8.)).bg(rgb(0xfff8d8)).border_1().border_color(rgb(0xe0d49a)).child(tip))),
        )
        .child(
            div()
                .h(px(40.))
                .px(px(14.))
                .flex()
                .items_center()
                .justify_between()
                .bg(rgb(0xece9d8))
                .child(
                    div()
                        .id("msn-today-start")
                        .cursor_pointer()
                        .child(format!("{} {}", if saved().1 { "☐" } else { "☑" }, t("msnToday.showAtStart")))
                        .on_click(cx.listener(|_, _, _, cx| {
                            let (day, off) = saved();
                            if std::env::var_os("HOFFLE_THEME").is_none() {
                                save(&day, !off);
                            }
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("msn-today-close")
                        .px(px(18.))
                        .py(px(3.))
                        .bg(gpui::white())
                        .border_1()
                        .border_color(rgb(0x003c74))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .child(t("common.close"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            OPEN.store(false, Ordering::Relaxed);
                            cx.notify();
                        })),
                ),
        );
    // Over the whole window, its title bar too.
    Some(gpui::deferred(div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().bg(gpui::hsla(0., 0., 0., 0.25)).child(panel)).with_priority(20).into_any_element())
}
