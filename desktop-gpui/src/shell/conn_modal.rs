//! components/chat/voice-connection-modal.tsx, voice tab: the mini voice bar's signal button opens
//! a Discord-style card with the ping graph, the stats, the audio delay and the debug panel. The
//! stream tab and the region switch need the stage and the relay, which are not wired here.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb, rgba};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::MONO_FONT;
use crate::ui;

#[derive(Default)]
pub(super) struct ConnModal {
    pub open: bool,
    /// Opened from the stage's latency pill: the card hangs below it instead of above the mini bar.
    pub below: bool,
    sampling: bool,
    debug: bool,
    copied: Option<Instant>,
    /// (ping ms, "h:mm PM"), a sample every 3 s, newest last.
    history: Vec<(u32, String)>,
}

impl Shell {
    pub(super) fn conn_modal_toggle(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.extras.conn;
        m.open = !m.open;
        if m.open && !m.sampling {
            m.sampling = true;
            m.history.clear();
            self.conn_sample();
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let go = this
                    .update(cx, |this, cx| {
                        if !this.extras.conn.open || this.call.is_none() {
                            this.extras.conn.sampling = false;
                            this.extras.conn.open = this.extras.conn.open && this.call.is_some();
                            cx.notify();
                            return false;
                        }
                        this.conn_sample();
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !go {
                    break;
                }
            })
            .detach();
        }
        cx.notify();
    }

    fn conn_sample(&mut self) {
        let ping = crate::voice::PING_MS.load(Ordering::Relaxed);
        if ping == 0 {
            return;
        }
        let time = chrono::Local::now().format("%-I:%M %p").to_string();
        let h = &mut self.extras.conn.history;
        h.push((ping, time));
        if h.len() > 19 {
            h.remove(0);
        }
    }

    pub(super) fn render_conn_modal(&self, below: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = &self.extras.conn;
        if !m.open || m.below != below || self.call.is_none() {
            return None;
        }
        let current = crate::voice::PING_MS.load(Ordering::Relaxed);
        let jitter = crate::voice::JITTER_X10.load(Ordering::Relaxed) as f32 / 10.;
        let loss = crate::voice::LOSS_X10.load(Ordering::Relaxed) as f32 / 10.;
        let avg = if m.history.is_empty() { current } else { (m.history.iter().map(|h| h.0 as f64).sum::<f64>() / m.history.len() as f64).round() as u32 };
        let region = self.call.as_ref().and_then(|c| c.region.clone());
        let node = match region.as_deref() {
            Some("de") => "c-fra02-de-oracle (130.61.25.137)",
            Some(_) => "c-ams08-nl-optiplex (livekit.hoffle.online)",
            None => "c-ams08-f0224067",
        };
        let title = match region.as_deref() {
            Some("de") => t("voice.conn.regionDe"),
            Some(_) => t("voice.conn.regionNl"),
            None => node.to_string(),
        };
        let badge = match region.as_deref() {
            Some("de") => t("voice.conn.oracleCloud"),
            Some(_) => t("voice.conn.homeServer"),
            None => "SFU".to_string(),
        };
        let delay = super::settings::load_mic().delay_ms;
        let ms = |v: u32| if v > 0 { format!("{v} ms") } else { "—".to_string() };
        let stat = |label: String, value: String| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(13.))
                .line_height(px(17.5))
                .child(div().text_color(rgb(0x949ba4)).font_weight(FontWeight::MEDIUM).child(label))
                .child(div().text_color(rgb(0xf2f3f5)).font_weight(FontWeight::BOLD).child(value))
        };

        // The graph: the web's 320x90 viewBox stretched over the card's width (294) and 84px.
        let samples: Vec<u32> = m.history.iter().map(|h| h.0).collect();
        let graph = gpui::canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let sx = f32::from(b.size.width) / 320.;
                let sy = f32::from(b.size.height) / 90.;
                let p = |x: f32, y: f32| gpui::point(b.origin.x + px(x * sx), b.origin.y + px(y * sy));
                let (pad_x, pad_y, gw, gh) = (16f32, 12f32, 320. - 32. - 24., 90. - 24.);
                let mut line = |y: f32, a: f32| {
                    let mut l = gpui::PathBuilder::stroke(px(1.));
                    l.move_to(p(pad_x, y));
                    l.line_to(p(pad_x + gw, y));
                    if let Ok(path) = l.build() {
                        window.paint_path(path, gpui::hsla(0., 0., 1., a));
                    }
                };
                line(pad_y, 0.08);
                line(pad_y + gh / 2., 0.08);
                line(pad_y + gh, 0.12);
                let blurple = rgb(0x5865f2);
                let pts: Vec<(f32, f32)> = samples
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (pad_x + i as f32 * gw / (samples.len().max(2) - 1) as f32, pad_y + gh - (*v as f32).clamp(0., 100.) / 100. * gh))
                    .collect();
                if pts.len() >= 2 {
                    let mut area = gpui::PathBuilder::fill();
                    area.move_to(p(pts[0].0, pts[0].1));
                    for (x, y) in &pts[1..] {
                        area.line_to(p(*x, *y));
                    }
                    area.line_to(p(pad_x + gw, pad_y + gh));
                    area.line_to(p(pad_x, pad_y + gh));
                    area.close();
                    if let Ok(path) = area.build() {
                        window.paint_path(path, gpui::linear_gradient(180., gpui::linear_color_stop(gpui::Rgba { a: 0.38, ..blurple }, 0.), gpui::linear_color_stop(gpui::Rgba { a: 0.02, ..blurple }, 1.)));
                    }
                    let mut l = gpui::PathBuilder::stroke(px(2.));
                    l.move_to(p(pts[0].0, pts[0].1));
                    for (x, y) in &pts[1..] {
                        l.line_to(p(*x, *y));
                    }
                    if let Ok(path) = l.build() {
                        window.paint_path(path, blurple);
                    }
                }
                let (cx_, cy) = pts.last().copied().unwrap_or((pad_x + gw, pad_y + gh / 2.));
                window.paint_quad(gpui::quad(
                    gpui::Bounds { origin: p(cx_ - 3.5, cy - 3.5), size: gpui::size(px(7.), px(7.)) },
                    px(3.5),
                    blurple,
                    px(1.5),
                    gpui::white(),
                    gpui::BorderStyle::default(),
                ));
            },
        )
        .absolute()
        .size_full();
        let y_label = |top: f32, text: &'static str| div().absolute().right(px(6. * 294. / 320.)).top(px(top * 84. / 90.)).text_size(px(9.)).font_family(MONO_FONT).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0x80848e)).child(text);
        let tl = |i: usize| m.history.get(i).map(|h| h.1.clone());
        let n = m.history.len();
        let time_labels = [tl(0), tl(n * 33 / 100), tl(n * 66 / 100), if n > 0 { tl(n - 1) } else { None }];
        let defaults = ["11:47 PM", "11:48 PM", "11:49 PM", "11:50 PM"];

        let button = |id: &'static str, icon: &'static str, label: String, on: bool| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(6.))
                .bg(if on { rgb(0x5865f2) } else { rgb(0x35373c) })
                .text_color(if on { rgb(0xffffff) } else { rgb(0xdbdee1) })
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| if on { s } else { s.bg(rgb(0x3b3e45)).text_color(rgb(0xffffff)) })
                .child(ui::icon(icon, 14., if on { rgb(0xffffff) } else { rgb(0xdbdee1) }))
                .child(label)
        };
        let copied = m.copied.is_some_and(|c| c.elapsed() < Duration::from_secs(2));

        let mut info = div().px(px(16.)).py(px(14.)).flex().flex_col().gap(px(10.)).bg(rgb(0x2b2d31));
        info = info
            .child(
                div().pb(px(4.)).mb(px(8.)).border_b_1().border_color(rgba(0xffffff0d)).child(
                    div()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xffffff))
                                .child(title)
                                .child(div().px(px(6.)).py(px(2.)).rounded(px(4.)).bg(rgba(0xffffff1a)).text_size(px(10.)).font_family(MONO_FONT).font_weight(FontWeight::NORMAL).text_color(rgba(0xffffffb3)).child(badge)),
                        )
                        .child(div().text_size(px(11.)).line_height(px(16.5)).font_family(MONO_FONT).text_color(rgba(0xffffff66)).child(node)),
                ),
            )
            .child(div().flex().flex_col().gap(px(4.)).child(stat(t("voice.conn.avgPing"), ms(avg))).child(stat(t("voice.conn.lastPing"), ms(current))).child(stat(t("voice.conn.packetLoss"), format!("{loss:.1}%"))))
            .child(
                div()
                    .mt(px(2.))
                    .text_size(px(11.5))
                    .line_height(px(16.7))
                    .text_color(rgb(0x949ba4))
                    .child(t("voice.conn.noticeBefore"))
                    .child(div().id("conn-help").text_color(rgb(0x00a8fc)).cursor_pointer().child(t("voice.conn.troubleshootingLink")).on_click(cx.listener(|this, _, _, cx| {
                        this.server_notice(t("voice.conn.troubleshootingAlert").to_string(), cx);
                    })))
                    .child(t("voice.conn.noticeAfter")),
            )
            .child(
                div()
                    .mt(px(2.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(rgba(0x00000033))
                    .border_1()
                    .border_color(rgba(0xffffff0f))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().flex().justify_between().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(0xffffffe6)).child(t("voice.conn.audioDelay")).child(div().font_family(MONO_FONT).font_weight(FontWeight::BOLD).text_color(rgb(0x5865f2)).child(format!("{delay} ms"))))
                    .child(self.conn_slider(delay, cx))
                    .child(div().flex().justify_between().text_size(px(9.)).line_height(px(13.5)).font_family(MONO_FONT).text_color(rgba(0xffffff66)).child(t("voice.conn.liveZero")).child("1000 ms").child("2000 ms")),
            );
        if m.debug {
            let row = |l: String, v: String, green: bool| div().flex().justify_between().text_color(rgb(0x949ba4)).child(l).child(div().text_color(if green { rgb(0x34d399) } else { rgb(0xffffff) }).font_weight(FontWeight::SEMIBOLD).child(v));
            info = info.child(
                div()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(rgba(0x00000059))
                    .border_1()
                    .border_color(rgba(0xffffff14))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .child(row(t("voice.conn.jitter"), format!("{} ms", jitter.round() as u32), false))
                    .child(row(t("voice.conn.protocol"), "LiveKit SFU".into(), false))
                    .child(row(t("voice.conn.codec"), "Opus (48 kHz)".into(), false))
                    .child(row(t("voice.conn.quality"), if current > 250 || loss > 10. { "POOR".into() } else if current > 100 || loss > 3. { "GOOD".into() } else { t("voice.conn.excellent").to_uppercase() }, true)),
            );
        }
        info = info.child(
            div()
                .flex()
                .gap(px(8.))
                .mt(px(4.))
                .child(button("conn-debug", "bug", t("voice.conn.debug"), m.debug).on_click(cx.listener(|this, _, _, cx| {
                    this.extras.conn.debug = !this.extras.conn.debug;
                    cx.notify();
                })))
                .child(button("conn-logs", if copied { "check" } else { "upload" }, if copied { t("voice.conn.logsCopied") } else { t("voice.conn.uploadLogs") }, false).on_click(cx.listener(move |this, _, _, cx| {
                    let ping = crate::voice::PING_MS.load(Ordering::Relaxed);
                    let report = serde_json::json!({
                        "serverNode": node,
                        "timestamp": chrono::Utc::now().to_rfc3339(),
                        "currentPingMs": ping,
                        "avgPingMs": avg,
                        "jitterMs": crate::voice::JITTER_X10.load(Ordering::Relaxed) / 10,
                        "packetLoss": format!("{:.1}%", crate::voice::LOSS_X10.load(Ordering::Relaxed) as f32 / 10.),
                        "audioDelayMs": super::settings::load_mic().delay_ms,
                        "protocol": "LiveKit SFU (WebRTC)",
                        "codec": "Opus 48kHz Stereo",
                    });
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(serde_json::to_string_pretty(&report).unwrap_or_default()));
                    this.extras.conn.copied = Some(Instant::now());
                    cx.notify();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(2050)).await;
                        this.update(cx, |_, cx| cx.notify()).ok();
                    })
                    .detach();
                }))),
        );

        let card = div()
            .id("conn-modal")
            .absolute()
            .when(below, |d| d.top_full().mt(px(8.)).right_0())
            .when(!below, |d| d.bottom_full().mb(px(8.)).left_0())
            .w(px(326.))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(rgb(0x2b2d31))
            .overflow_hidden()
            .border_1()
            .border_color(rgba(0xffffff14))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.65), offset: gpui::point(px(0.), px(12.)), blur_radius: px(40.), spread_radius: px(0.) }])
            .text_color(rgb(0xdbdee1))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt(px(12.))
                    .px(px(16.))
                    .border_b_1()
                    .border_color(rgba(0xffffff14))
                    .child(div().relative().pb(px(8.)).text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(rgb(0xffffff)).child(t("voice.conn.tabVoice")).child(div().absolute().bottom(px(-1.)).left_0().right_0().h(px(2.)).rounded_t(px(2.)).bg(rgb(0x5865f2))))
                    .child(
                        div().id("conn-x").mt(px(-6.)).mr(px(-4.)).p(px(4.)).rounded(px(4.)).cursor_pointer().hover(|s| s.bg(rgba(0xffffff14))).child(ui::icon("x", 16., rgb(0x949ba4))).on_click(cx.listener(|this, _, _, cx| {
                            this.extras.conn.open = false;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .px(px(16.))
                    .pt(px(14.))
                    .pb(px(10.))
                    .bg(rgb(0x232428))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().relative().w_full().h(px(84.)).child(graph).child(y_label(12., "100")).child(y_label(12. + 33. / 2. * 1., "")).child(y_label(12. + 33., "50")).child(y_label(12. + 66., "0")))
                    .child(div().flex().justify_between().px(px(4.)).text_size(px(9.)).line_height(px(13.5)).font_family(MONO_FONT).text_color(rgb(0x80848e)).children(time_labels.into_iter().zip(defaults).map(|(a, d)| a.unwrap_or_else(|| d.to_string())))),
            )
            .child(info)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .pt(px(6.))
                    .pb(px(12.))
                    .px(px(16.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0x23a55a))
                    .child(ui::icon("shield-check", 14., rgb(0x34d399)))
                    .child(t("voice.conn.encrypted")),
            );
        let _ = tv;
        Some(gpui::deferred(card).with_priority(900).into_any_element())
    }

    /// `input[type=range]` 0..2000 step 25 with the web's blurple accent.
    fn conn_slider(&self, delay: u32, cx: &mut Context<Self>) -> AnyElement {
        let share = delay as f32 / 2000.;
        let spot = super::profile_card::spot();
        let blurple = rgb(0x5865f2);
        div()
            .id("conn-delay")
            .relative()
            .w_full()
            .h(px(16.))
            .cursor_pointer()
            .child(div().absolute().left_0().right_0().top(px(5.)).h(px(6.)).rounded_full().bg(rgb(0x4e5058)))
            .child(div().absolute().left_0().top(px(5.)).h(px(6.)).w(gpui::relative(share)).rounded_full().bg(blurple))
            .child(div().absolute().top(px(1.)).left(gpui::relative(share * 0.95)).size(px(14.)).rounded_full().bg(blurple))
            .child(super::profile_card::track(&spot))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                let b = spot.get();
                let s = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width)).clamp(0., 1.);
                let mut m = super::settings::load_mic();
                m.delay_ms = ((s * 2000. / 25.).round() * 25.) as u32;
                super::settings::save_mic(&m);
                if this.settings.is_some() {
                    let v = m.delay_ms;
                    this.change_mic(|m| m.delay_ms = v, cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }
}
