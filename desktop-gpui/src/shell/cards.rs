//! Bot cards that take the place of a message's text: LyricsNow (components/lyrics-now.tsx) and
//! the /ask answer (components/ai-answer-card.tsx).

use crate::i18n::t;
use crate::i18n::Upper;
use gpui::{AnyElement, Context, FontWeight, Hsla, Pixels, SharedString, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::model::Message;
use crate::theme::{Theme, mix};
use crate::ui;

/// Kinds whose card shows instead of the message's own text.
pub fn replaces_text(message: &Message) -> bool {
    match message.kind.as_deref() {
        Some("lyricsnow") => message.payload.as_ref().and_then(|p| p.get("lines")).is_some_and(|l| l.is_array()),
        Some("ai") => true,
        Some("poll") => message.payload.as_ref().and_then(|p| p.get("pollId")).is_some(),
        Some("game") => message.payload.as_ref().and_then(|p| p.get("game")).is_some(),
        Some(k @ ("play" | "listen" | "jam")) => message.payload.as_ref().and_then(|p| p.get(k)).is_some(),
        Some("voice") => message.audio.as_ref().is_some_and(|a| !a.is_empty()),
        Some(k) if super::music_cards::KINDS.contains(&k) => message.payload.is_some(),
        // DndCard stands in for the text.
        Some("dnd") => message.payload.is_some(),
        _ => false,
    }
}

fn timestamp(seconds: f64) -> String {
    let whole = seconds.max(0.).floor() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

impl Shell {
    /// `.lyrics-now`: header (note in a lavender circle, "Lyrics now", track — artist, expand), the
    /// lines with their times (260px, scrolling), "Lyrics from LRCLIB".
    pub(super) fn render_lyrics_card(&self, message: &Message, width: Pixels, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let payload = message.payload.as_ref()?;
        let lines = payload.get("lines")?.as_array()?;
        let track = match payload.get("track") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Object(o)) => o.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
            _ => String::new(),
        };
        let artist = payload.get("artist").and_then(Value::as_str).unwrap_or_default().to_string();
        let subtitle = [track.as_str(), artist.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" — ");
        let loose = payload.get("loose").and_then(Value::as_bool).unwrap_or(false);
        let musixmatch = payload.get("source").and_then(Value::as_str) == Some("musixmatch");
        let source_url = payload.get("sourceUrl").and_then(Value::as_str).filter(|u| {
            if musixmatch { u.starts_with("https://www.musixmatch.com/") } else { u.starts_with("https://lrclib.net/") }
        });
        let link = source_url.map(str::to_string).unwrap_or_else(|| if musixmatch { "https://www.musixmatch.com/".into() } else { "https://lrclib.net/".into() });
        let muted: Hsla = Theme::muted().into();

        // Live: you are in that voice room and it is playing this very song (message-row.tsx `live`).
        let room = payload.get("voiceChannelId").and_then(Value::as_str).map(str::to_string);
        let track_id = payload.get("trackId").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()));
        let in_room = room.as_ref().is_some_and(|r| self.call.as_ref().is_some_and(|c| &c.channel_id == r));
        let state = if in_room { room.as_ref().and_then(|r| self.room_player(r)) } else { None };
        let live = state.as_ref().and_then(|s| s.track.as_ref()).is_some_and(|tr| Some(&tr.id) == track_id.as_ref());
        let playing = live && !lines.is_empty();
        let key = format!("lyricsOffset:{}", track_id.clone().unwrap_or_else(|| format!("{artist}|{track}")));
        let offset = self.np.offset(&key);
        let show_all = self.np.show_all.contains(&message.id);
        if playing && state.as_ref().is_some_and(|s| !s.paused) {
            self.music_tick(cx);
        }
        // The window of lines: five around the one being sung, or the whole song.
        let (first, last, current) = if playing {
            let seconds = state.as_ref().map(|s| s.position_ms).unwrap_or(0.) / 1000. + offset;
            let mut current = 0;
            for (n, line) in lines.iter().enumerate() {
                if line.get("at").and_then(Value::as_f64).unwrap_or(0.) <= seconds {
                    current = n;
                } else {
                    break;
                }
            }
            if show_all { (0, lines.len(), Some(current)) } else { (current.saturating_sub(2), (current + 3).min(lines.len()), Some(current)) }
        } else {
            (0, lines.len(), None)
        };

        // The header row shrinks like Chrome's flexbox: the note circle gives way to a long title.
        let inner = f32::from(width) - 30. - 2.;
        let text_natural = f32::from(ui::text_width(window, &subtitle, FontWeight::NORMAL, 12.8)).max(f32::from(ui::text_width(window, &t("music.lyrics.title"), FontWeight::BOLD, 13.)));
        let shrunk = ui::css_shrink(&[px(30.), px(text_natural)], &[px(16.), px(0.)], px(inner - 30. - 20.));
        let icon_w = shrunk[0];

        let mut rows = div().id(SharedString::from(format!("lyrics-{}", message.id))).max_h(px(260.)).overflow_y_scroll().flex().flex_col().gap(px(2.));
        for (n, line) in lines.iter().enumerate().skip(first).take(last - first) {
            let at = line.get("at").and_then(Value::as_f64).unwrap_or(0.);
            let text = line.get("line").and_then(Value::as_str).unwrap_or_default().to_string();
            let active = match current {
                Some(c) => c == n,
                None => line.get("active").and_then(Value::as_bool).unwrap_or(false),
            };
            let row = div()
                .id(SharedString::from(format!("lyric-{}-{n}", message.id)))
                .flex_none()
                .flex()
                .gap(px(8.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(6.))
                .border_l(px(2.))
                .border_color(if active { Theme::lavender().into() } else { gpui::transparent_black() })
                .when(active, |d| d.bg(Hsla::from(Theme::lavender()).opacity(0.12)).font_weight(FontWeight::BOLD))
                .text_size(px(12.))
                .line_height(px(16.2))
                .text_color(if active { Theme::ink().into() } else { muted })
                .child(div().flex_none().w(px(38.)).opacity(0.65).child(timestamp(at)))
                .child(div().flex_1().min_w_0().child(text));
            // While the song plays a line is a button: click it to jump there.
            rows = rows.child(if let (true, Some(room)) = (playing, room.clone()) {
                row.cursor_pointer()
                    .when(!active, |d| d.hover(|s| s.text_color(Theme::ink()).bg(Hsla::from(Theme::lavender()).opacity(0.08))))
                    .tooltip(ui::tooltip(crate::i18n::tv("music.lyrics.playFromTitle", &[("time", &timestamp(at))])))
                    .on_click(cx.listener(move |this, _, _, _| {
                        let ms = ((at - offset) * 1000.).round().max(0.);
                        this.hub.send(json!({ "t": "player", "channelId": room, "action": { "name": "seek", "positionMs": ms } }));
                    }))
                    .into_any_element()
            } else {
                row.into_any_element()
            });
        }
        let mut card = div()
            .mt(px(8.))
            .w(width)
            .max_w(px(560.))
            .px(px(15.))
            .py(px(13.))
            .rounded(px(14.))
            .border_1()
            .border_color(Hsla::from(Theme::lavender()).opacity(0.33))
            .bg(gpui::linear_gradient(
                135.,
                gpui::linear_color_stop(mix(Theme::lavender(), 0.10, Theme::panel()), 0.),
                gpui::linear_color_stop(Theme::panel(), 1.),
            ))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.094), offset: gpui::point(px(0.), px(14.)), blur_radius: px(34.), spread_radius: px(0.) }])
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_none()
                            .w(icon_w)
                            .h(px(30.))
                            .rounded_full()
                            .bg(Theme::lavender())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon("music-2", 16., rgb(0x15121f))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(13.)).line_height(px(19.5)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(t("music.lyrics.title")))
                            .when(!subtitle.is_empty(), |d| {
                                d.child(
                                    div()
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_size(px(12.8))
                                        .line_height(px(19.2))
                                        .text_color(muted)
                                        .child(ui::fit(window, &subtitle, FontWeight::NORMAL, 12.8, shrunk[1])),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .size(px(30.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgba(0xffffff12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon("maximize-2", 15., muted)),
                    ),
            );
        let banner = |text: String| div().mt(px(6.)).px(px(8.)).py(px(6.)).rounded(px(6.)).bg(rgba(0xffbe3c24)).text_size(px(12.)).line_height(px(16.8)).text_color(Theme::ink()).child(text);
        if loose {
            let sample: String = lines.iter().take(2).filter_map(|l| l.get("line").and_then(Value::as_str)).map(|l| format!(" \u{201c}{l}\u{201d}")).collect::<Vec<_>>().join(" /");
            let hint = format!("{}{sample}", t("music.lyrics.looseHint"));
            let fix_room = room.clone();
            card = card.child(
                banner(hint).when(live, |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("lyrics-fix-{}", message.id)))
                            .ml(px(4.))
                            .underline()
                            .cursor_pointer()
                            .child(t("music.lyrics.pickRightOne"))
                            .on_click(cx.listener(move |this, _, _, cx| this.open_music_player(fix_room.clone(), cx))),
                    )
                }),
            );
        } else if let Some(length) = payload.get("versionLength").and_then(Value::as_f64).filter(|l| *l > 0.) {
            card = card.child(banner(crate::i18n::tv("music.lyrics.versionDrift", &[("duration", &timestamp(length))])));
        }
        // `.lyrics-now-lines` follows the notice with the header's 10px margin gone: the web has none.
        card = card.child(rows);
        if !lines.is_empty() {
            card = card.child(
                div()
                    .id(SharedString::from(format!("lyrics-src-{}", message.id)))
                    .mt(px(8.))
                    .flex()
                    .text_size(px(11.))
                    .line_height(px(15.4))
                    .text_color(muted)
                    .child(format!("{}\u{00A0}", t("music.lyrics.fromPrefix")))
                    .child(div().underline().cursor_pointer().child(if musixmatch { "Musixmatch" } else { "LRCLIB" }))
                    .on_click(move |_, _, cx| cx.open_url(&link)),
            );
        }
        if live && !lines.is_empty() {
            let sbtn = |id: String, label: String, tip: String| div().id(SharedString::from(id)).flex_none().whitespace_nowrap().px(px(8.)).py(px(2.)).rounded(px(6.)).border_1().border_color(Theme::ink()).cursor_pointer().tooltip(ui::tooltip(tip)).child(label);
            let mid = message.id.clone();
            let nudge = |id: String, label: &'static str, tip: String, delta: f64, key: String, cx: &mut Context<Self>| {
                sbtn(id, label.to_string(), tip).on_click(cx.listener(move |this, _, _, cx| {
                    this.np.nudge(&key, delta);
                    cx.notify();
                }))
            };
            let mut bar = div()
                .mt(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(Hsla::from(Theme::ink()).opacity(0.9))
                .child(nudge(format!("lyr-later-{mid}"), "\u{2212}1s", t("music.lyrics.laterTitle"), -1., key.clone(), cx))
                .child(div().min_w(px(52.)).flex_none().whitespace_nowrap().flex().justify_center().child(if offset != 0. { format!("{}{}s", if offset > 0. { "+" } else { "" }, offset) } else { t("music.lyrics.inSync") }))
                .child(nudge(format!("lyr-earlier-{mid}"), "+1s", t("music.lyrics.earlierTitle"), 1., key.clone(), cx));
            if offset != 0. {
                bar = bar.child(nudge(format!("lyr-reset-{mid}"), "", t("music.lyrics.resetTitle"), 0., key.clone(), cx).child(t("music.lyrics.reset")));
            }
            let fix_room = room.clone();
            bar = bar.child(sbtn(format!("lyr-wrong-{mid}"), t("music.lyrics.wrong"), t("music.lyrics.wrongTitle")).on_click(cx.listener(move |this, _, _, cx| this.open_music_player(fix_room.clone(), cx))));
            if playing && lines.len() > 5 {
                let id = message.id.clone();
                bar = bar.child(
                    div().ml_auto().child(sbtn(format!("lyr-more-{mid}"), t(if show_all { "music.lyrics.fewerLines" } else { "music.lyrics.wholeSong" }), String::new()).on_click(cx.listener(move |this, _, _, cx| {
                        if !this.np.show_all.remove(&id) {
                            this.np.show_all.insert(id.clone());
                        }
                        cx.notify();
                    }))),
                );
            }
            card = card.child(bar);
        }
        Some(card.into_any_element())
    }

    /// `.ai-card`: the question in lavender with a sparkle, the answer, "Ask a follow-up".
    pub(super) fn render_ai_card(&self, message: &Message, body: AnyElement) -> AnyElement {
        let question = message.payload.as_ref().and_then(|p| p.get("question")).and_then(Value::as_str).unwrap_or_default().to_string();
        div()
            .mt(px(6.))
            .max_w(px(720.))
            .pl(px(14.))
            .pr(px(14.))
            .py(px(10.))
            .rounded(px(10.))
            .border_1()
            .border_l(px(3.))
            .border_color(mix(Theme::lavender(), 0.30, Theme::line()))
            .bg(gpui::linear_gradient(
                145.,
                gpui::linear_color_stop(mix(Theme::lavender(), 0.10, Theme::panel()), 0.),
                gpui::linear_color_stop(Theme::panel(), 0.5),
            ))
            .relative()
            // The thick left edge is all lavender.
            .child(div().absolute().left(px(-3.)).top(px(-1.)).bottom(px(-1.)).w(px(3.)).rounded_l(px(10.)).bg(Theme::lavender()))
            .text_size(px(14.))
            .line_height(px(21.))
            .flex()
            .flex_col()
            .when(!question.is_empty(), |d| {
                d.child(
                    div()
                        .mb(px(6.))
                        .flex()
                        .items_start()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Theme::lavender())
                        .child(div().mt(px(2.)).flex_none().child(ui::icon("sparkles", 14., Theme::lavender())))
                        .child(div().flex_1().min_w_0().child(question)),
                )
            })
            .child(body)
            .child(
                div().mt(px(8.)).flex().flex_wrap().gap(px(6.)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .px(px(10.))
                        .py(px(3.))
                        .rounded_full()
                        .border_1()
                        .border_color(rgba(0xffffff12))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(Theme::lavender())
                        .child(ui::icon("message-square", 13., Theme::lavender()))
                        .child(t("chat.ai.askFollowUp")),
                ),
            )
            .into_any_element()
    }
}

/// The D&D card's accent for a roll: gold on a natural 20, red on a natural 1, else lavender.
fn roll_accent(nat20: bool, nat1: bool) -> Hsla {
    if nat20 {
        rgb(0xd4a017).into()
    } else if nat1 {
        rgb(0xd9534f).into()
    } else {
        Theme::lavender().into()
    }
}

impl Shell {
    /// DndCard's RollCard (components/dnd-card.tsx): the total in a box, what was rolled, each die,
    /// "Roll again".
    pub(super) fn render_roll_card(&self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = message.payload.as_ref()?;
        if p.get("type").and_then(Value::as_str) != Some("roll") || p.get("secret").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        Some(self.render_roll_value(&message.id, p, cx))
    }

    /// RollCard for a roll's payload (also the roller's own copy of a secret roll).
    pub(super) fn render_roll_value(&self, key: &str, p: &Value, cx: &mut Context<Self>) -> AnyElement {
        let dice = p.get("dice").and_then(Value::as_array).cloned().unwrap_or_default();
        let kept_d20: Vec<i64> = dice
            .iter()
            .filter(|d| d.get("sides").and_then(Value::as_i64) == Some(20))
            .flat_map(|d| d.get("rolls").and_then(Value::as_array).cloned().unwrap_or_default())
            .filter(|r| r.get("kept").and_then(Value::as_bool).unwrap_or(true))
            .filter_map(|r| r.get("value").and_then(Value::as_i64))
            .collect();
        let nat20 = kept_d20.contains(&20);
        let nat1 = !nat20 && kept_d20.contains(&1);
        let accent = roll_accent(nat20, nat1);
        let muted: Hsla = Theme::muted().into();
        let total = match p.get("total") {
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let label = p.get("label").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| t("dndExtra.diceRoll"));
        let roller = p.get("roller").and_then(Value::as_str).map(|r| format!(" · {r}")).unwrap_or_default();
        let expression = p.get("expression").and_then(Value::as_str).unwrap_or_default().to_string();
        let mode = p.get("mode").and_then(Value::as_str).filter(|m| !m.is_empty()).map(|m| format!(" · {m}")).unwrap_or_default();
        let modifier = p.get("modifier").and_then(Value::as_i64).unwrap_or(0);

        let die = |text: String, sides: Option<i64>, kept: bool, max: bool, min: bool| {
            let (fg, bg, border): (Hsla, Hsla, Hsla) = if max {
                (rgb(0xc8940f).into(), rgba(0xf5c84233).into(), rgb(0xd4a017).into())
            } else if min {
                (rgb(0xd9534f).into(), rgba(0xd9534f22).into(), rgb(0xd9534f).into())
            } else {
                (Theme::ink().into(), mix(accent, 0.09, Theme::panel()), accent.opacity(0.32))
            };
            div()
                .flex()
                .items_baseline()
                .justify_center()
                .gap(px(3.))
                .min_w(px(34.))
                .px(px(8.))
                .py(px(3.))
                .rounded(px(8.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .text_size(px(15.))
                .line_height(px(23.25))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(fg)
                .when(!kept, |d| d.opacity(0.45).line_through())
                .child(text)
                .when_some(sides, |d, s| d.child(div().text_size(px(10.5)).line_height(px(16.3)).font_weight(FontWeight::BOLD).text_color(muted).child(format!("d{s}"))))
        };
        let mut faces = div().mt(px(6.)).flex().flex_wrap().gap(px(6.));
        for d in &dice {
            let sides = d.get("sides").and_then(Value::as_i64).unwrap_or(0);
            let minus = d.get("sign").and_then(Value::as_i64) == Some(-1);
            for roll in d.get("rolls").and_then(Value::as_array).cloned().unwrap_or_default() {
                let value = roll.get("value").and_then(Value::as_i64).unwrap_or(0);
                let kept = roll.get("kept").and_then(Value::as_bool).unwrap_or(true);
                let text = format!("{}{value}", if minus { "−" } else { "" });
                faces = faces.child(die(text, Some(sides), kept, sides == 20 && kept && value == 20, sides == 20 && kept && value == 1));
            }
        }
        if modifier != 0 {
            let text = if modifier > 0 { format!("+{modifier}") } else { format!("−{}", modifier.abs()) };
            faces = faces.child(die(text, None, true, false, false).text_color(muted));
        }
        let details: Vec<String> = p.get("details").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let mut body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(div().text_size(px(11.)).line_height(px(17.05)).font_weight(FontWeight::EXTRA_BOLD).text_color(Theme::ink()).child(format!("{label}{roller}").upper()))
            .child(div().text_size(px(13.5)).line_height(px(20.9)).text_color(muted).child(format!("{expression}{mode}")));
        if nat20 || nat1 {
            body = body.child(
                div().flex().child(
                    div()
                        .px(px(10.))
                        .py(px(1.))
                        .rounded_full()
                        .bg(accent)
                        .text_size(px(12.))
                        .line_height(px(18.6))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(gpui::white())
                        .child(if nat20 { t("dndCard.nat20").upper() } else { t("dndCard.nat1").upper() }),
                ),
            );
        }
        body = if dice.is_empty() {
            let mut chips = div().mt(px(6.)).flex().flex_wrap().gap(px(6.));
            for detail in details {
                chips = chips.child(
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(7.))
                        .bg(accent.opacity(0.09))
                        .border_1()
                        .border_color(accent.opacity(0.28))
                        .font_family(crate::theme::MONO_FONT)
                        .text_size(px(12.5))
                        .text_color(Theme::ink())
                        .child(detail),
                );
            }
            body.child(chips)
        } else {
            body.child(faces)
        };
        let css = if nat20 {
            "radial-gradient(circle at 100% 0, rgba(212, 160, 23, 0.14), transparent 45%)"
        } else if nat1 {
            "radial-gradient(circle at 100% 0, rgba(217, 83, 79, 0.14), transparent 45%)"
        } else {
            "radial-gradient(circle at 100% 0, rgba(167, 139, 250, 0.14), transparent 45%)"
        };
        div()
                .relative()
                .mt(px(8.))
                .max_w(px(760.))
                .px(px(18.))
                .py(px(16.))
                .rounded(px(14.))
                .bg(Theme::panel())
                .border_1()
                .border_color(mix(accent, 0.34, Theme::line()))
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.08), offset: gpui::point(px(0.), px(10.)), blur_radius: px(30.), spread_radius: px(0.) }])
                .child(ui::css_background(css, 13.))
                // The total and the dice sit in the middle; "Roll again" at the top.
                .flex()
                .gap(px(16.))
                .text_size(px(14.))
                .line_height(px(21.7))
                .child(div().flex_none().flex().items_center().child(
                    div()
                        .flex_none()
                        .min_w(px(76.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(14.))
                        .bg(accent.opacity(0.14))
                        .border_1()
                        .border_color(accent.opacity(0.4))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .child(ui::icon("dices", 18., Theme::ink()))
                        .child(div().font_family(crate::theme::DISPLAY_FONT).text_size(px(34.)).line_height(px(34.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(total)),
                ))
                .child(div().flex_1().min_w_0().flex().flex_col().justify_center().child(body))
                .when(!expression.is_empty(), |d| {
                    // rollCommandFor(): the same dice, keeping advantage, disadvantage or a crit.
                    let mode = p.get("mode").and_then(Value::as_str).unwrap_or("");
                    let extra = if mode.contains("advantage") { if mode.contains("dis") { " dis" } else { " adv" } } else if mode.contains("critical") { " crit" } else { "" };
                    let label = p.get("label").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|l| format!(" {l}")).unwrap_or_default();
                    let verb = p.get("rollCommand").and_then(Value::as_str).unwrap_or("roll");
                    let command = format!("/{verb} {expression}{extra}{label}");
                    d.child(
                        div()
                            .id(SharedString::from(format!("roll-again-{key}")))
                            .cursor_pointer()
                            .hover(move |s| s.bg(accent.opacity(0.12)))
                            .tooltip(ui::tooltip(t("dndExtra.rollAgainTitle")))
                            .on_click(cx.listener(move |this, _, _, cx| this.run_command(command.clone(), cx)))
                            .flex_none()
                            .h(px(31.4))
                            .px(px(11.))
                            .py(px(5.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(Theme::line())
                            .text_size(px(12.5))
                            .line_height(px(19.375))
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::ink())
                            .child(t("dndExtra.rollAgain")),
                    )
                })
                .into_any_element()
    }
}
