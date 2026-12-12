//! The composer's "More tools" popover (composer.tsx `.mobile-composer-menu-popover`) and the
//! Create a Poll dialog (components/poll-dialog.tsx).

use crate::i18n::tv;
use crate::i18n::Upper;
use gpui::{AnyElement, AppContext as _, Context, Entity, Focusable as _, FontWeight, Hsla, SharedString, Subscription, Window, div, prelude::*, px, relative, rgb, rgba};
use serde_json::json;

use super::Shell;
use crate::i18n::t;
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::Theme;
use crate::ui;

pub(super) struct PollDialog {
    question: Entity<TextInput>,
    options: Vec<Entity<TextInput>>,
    private: bool,
    _subs: Vec<Subscription>,
    /// The When2Meet tab: its days (WEEKDAY_KEYS picked), from and to hour, and which hour
    /// list is open (true: from).
    w2m: bool,
    days: Vec<&'static str>,
    start: u32,
    end: u32,
    hour_menu: Option<bool>,
}

/// WEEKDAY_KEYS in poll-dialog.tsx.
const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// The system's time zone name (Intl's resolvedOptions().timeZone): /etc/localtime's target.
fn time_zone() -> Option<String> {
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let text = target.to_string_lossy().to_string();
    text.split("zoneinfo/").nth(1).map(str::to_string)
}

/// buildHourlySlots(): "17:00" … "22:00", no more than fit the grid.
fn hourly_slots(start: u32, end: u32, max: usize) -> Vec<String> {
    let from = start.min(23);
    let to = end.min(23).max(from);
    (from..=to).take(max).map(|h| format!("{h:02}:00")).collect()
}

/// poll-dialog.tsx's Discord greys.
const CARD: u32 = 0x2b2d31;
const BAR: u32 = 0x1e1f22;
const BLURPLE: u32 = 0x5865f2;

impl Shell {
    /// `.mobile-composer-menu-popover`: above the composer, 8px from its right edge.
    pub(super) fn render_composer_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.composer_menu {
            return None;
        }
        let ink: Hsla = rgb(0xdbdee1).into();
        let lavender: Hsla = Theme::lavender().into();
        let item = |id: &'static str, glyph: AnyElement, label: String| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(12.))
                .py(px(9.))
                .rounded(px(8.))
                .text_size(px(13.5))
                .line_height(px(20.25))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .cursor_pointer()
                .hover(move |s| s.bg(lavender.opacity(0.2)).text_color(gpui::white()))
                .child(glyph)
                .child(label)
        };
        let has_channel = self.channel_id.is_some();
        // Customize → Buttons: Simple lists everything; Full lists what was moved out of the bar.
        let (_, moved) = self.layout_toolbar("composer");
        let simple_menu = self.simple();
        let show = |id: &str| simple_menu || moved.contains(id);
        let menu = div()
            .id("composer-menu")
            .absolute()
            .bottom(relative(1.))
            .mb(px(10.))
            .right(px(8.))
            .min_w(px(190.))
            .p(px(6.))
            .rounded(px(14.))
            .bg(Theme::panel())
            .border_1()
            .border_color(Theme::line())
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.55), offset: gpui::point(px(0.), px(16.)), blur_radius: px(40.), spread_radius: px(0.) }])
            .flex()
            .flex_col()
            .gap(px(3.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.composer_menu = false;
                cx.notify();
            }))
            .when(!simple_menu && moved.contains("emoji"), |d| d.child(item("cm-emoji", ui::icon("smile", 18., lavender).into_any_element(), t("composer.openEmojiPicker")).on_click(cx.listener(|this, _, window, cx| {
                this.composer_menu = false;
                this.toggle_composer_picker(window, cx);
            }))))
            .when(!simple_menu && moved.contains("gif"), |d| d.child(item("cm-gif", div().w(px(18.)).h(px(18.)).flex().items_center().justify_center().text_size(px(10.)).font_weight(FontWeight::BOLD).text_color(lavender).child("GIF").into_any_element(), t("composer.addGif")).on_click(cx.listener(|this, _, window, cx| {
                this.composer_menu = false;
                this.toggle_gif_picker(window, cx);
            }))))
            .when(show("format"), |d| d.child(item("cm-format", ui::icon("type", 18., lavender).into_any_element(), t("composer.textFormatting")).on_click(cx.listener(|this, _, window, cx| {
                this.composer_menu = false;
                this.format_open = !this.format_open;
                window.focus(&this.composer.focus_handle(cx));
                cx.notify();
            }))))
            .when(show("poll"), |d| d.child(item("cm-poll", ui::icon("vote", 18., lavender).into_any_element(), t("composer.createPoll")).on_click(cx.listener(|this, _, window, cx| {
                this.composer_menu = false;
                this.open_poll_dialog(window, cx);
            }))))
            .when(show("games"), |d| d.child(item("cm-games", ui::icon("gamepad-2", 18., lavender).into_any_element(), t("composer.playGames")).when(!has_channel, |d| d.opacity(0.45)).on_click(cx.listener(|this, _, _, cx| {
                this.composer_menu = false;
                this.games_open = !this.games_open;
                cx.notify();
            }))))
            .when(show("commands"), |d| d.child(
                item(
                    "cm-slash",
                    div().w(px(18.)).h(px(18.)).flex().items_center().justify_center().font_family(crate::theme::MONO_FONT).text_size(px(15.)).font_weight(FontWeight::BOLD).text_color(lavender).child("/").into_any_element(),
                    t("composer.slashCommands"),
                )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.composer_menu = false;
                        this.composer.update(cx, |c, cx| c.set_value("/", cx));
                        window.focus(&this.composer.focus_handle(cx));
                        this.on_composer_changed(cx);
                        cx.notify();
                    })),
            ))
            ;
        Some(gpui::deferred(menu).with_priority(2).into_any_element())
    }

    pub(super) fn open_poll_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let look = || Look { size: 14., line_height: 21., height: 21., color: rgb(0xf2f3f5).into(), placeholder: Hsla::from(rgb(0xf2f3f5)).opacity(0.5) };
        let question = cx.new(|cx| TextInput::new(t("poll.questionPlaceholder"), cx).look(look()));
        let options = (1..=2).map(|n| cx.new(|cx| TextInput::new(tv("poll.optionPlaceholder", &[("num", &(n).to_string())]), cx).look(look()))).collect::<Vec<_>>();
        let mut subs = vec![self.poll_sub(&question, window, cx)];
        for o in &options {
            subs.push(self.poll_sub(o, window, cx));
        }
        window.focus(&question.focus_handle(cx));
        self.poll_dialog = Some(PollDialog { question, options, private: false, _subs: subs, w2m: false, days: vec!["fri", "sat", "sun"], start: 17, end: 22, hour_menu: None });
        cx.notify();
    }

    fn poll_sub(&self, input: &Entity<TextInput>, window: &mut Window, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe_in(input, window, |this, _, event, _, cx| {
            match event {
                InputEvent::Escape => this.poll_dialog = None,
                InputEvent::Submit => this.submit_poll(cx),
                InputEvent::Changed => {}
            }
            cx.notify();
        })
    }

    fn poll_values(&self, cx: &Context<Self>) -> Option<(String, Vec<String>, bool)> {
        let d = self.poll_dialog.as_ref()?;
        let question = d.question.read(cx).text().trim().to_string();
        let options: Vec<String> = d.options.iter().map(|o| o.read(cx).text().trim().to_string()).filter(|o| !o.is_empty()).collect();
        Some((question, options, d.private))
    }

    /// The When2Meet grid the builder makes: the picked days in week order (in the app's
    /// language), hourly slots, the time zone.
    fn poll_grid(&self) -> Option<serde_json::Value> {
        let d = self.poll_dialog.as_ref()?;
        let days: Vec<String> = WEEKDAYS.iter().filter(|k| d.days.contains(k)).map(|k| t(&format!("poll.w2m.day.{k}"))).collect();
        let per_day = if days.is_empty() { 24 } else { (96 / days.len()).max(1) };
        let slots = hourly_slots(d.start, d.end, per_day);
        let mut grid = json!({ "days": days, "slots": slots });
        if let Some(tz) = time_zone() {
            grid["timezone"] = json!(tz);
        }
        Some(grid)
    }

    /// A `.poll-kind-tab`'s click: that kind, and the question's placeholder for it.
    fn poll_tab(want: bool, cx: &mut Context<Self>) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            if let Some(d) = this.poll_dialog.as_mut() {
                d.w2m = want;
                d.hour_menu = None;
                let placeholder = t(if want { "poll.w2m.titlePlaceholder" } else { "poll.questionPlaceholder" });
                d.question.update(cx, |i, cx| i.set_placeholder(placeholder, cx));
            }
            cx.notify();
        })
    }

    pub(super) fn poll_dev_w2m(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.poll_dialog.as_mut() {
            d.w2m = true;
            let placeholder = t("poll.w2m.titlePlaceholder");
            d.question.update(cx, |i, cx| i.set_placeholder(placeholder, cx));
        }
    }

    fn poll_ready(&self, cx: &Context<Self>) -> bool {
        let Some(d) = self.poll_dialog.as_ref() else { return false };
        let Some((q, o, _)) = self.poll_values(cx) else { return false };
        if d.w2m { !q.is_empty() && !d.days.is_empty() } else { !q.is_empty() && o.len() >= 2 }
    }

    fn submit_poll(&mut self, cx: &mut Context<Self>) {
        if !self.poll_ready(cx) {
            return;
        }
        let Some((question, options, private)) = self.poll_values(cx) else { return };
        let grid = self.poll_dialog.as_ref().filter(|d| d.w2m).and_then(|_| self.poll_grid());
        let Some(channel) = self.channel_id.clone() else { return };
        self.poll_dialog = None;
        let client = self.client.clone();
        let body = match grid {
            Some(grid) => json!({ "channelId": channel, "question": question, "kind": "when2meet", "grid": grid, "isPrivate": private }),
            None => json!({ "channelId": channel, "question": question, "options": options, "isPrivate": private }),
        };
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/polls", body) }).await;
            this.update(cx, |this, cx| {
                if let Err(e) = result {
                    this.status = Some(if e.to_string().is_empty() { "Failed to create poll".to_string() } else { e.to_string() }.into());
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_poll_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.poll_dialog.as_ref()?;
        let label_color: Hsla = rgb(0xb5bac1).into();
        let label = |text: &str| div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(label_color).child(text.upper());
        let field = |input: &Entity<TextInput>, cx: &Context<Self>| {
            let focused = input.focus_handle(cx).is_focused(window);
            div()
                .h(px(43.))
                .px(px(12.))
                .rounded(px(6.))
                .bg(rgb(BAR))
                .border_1()
                .border_color(if focused { rgb(BLURPLE).into() } else { Hsla::from(gpui::white()).opacity(0.1) })
                .flex()
                .items_center()
                .child(div().flex_1().min_w_0().child(input.clone()))
        };
        let mut options = div().flex().flex_col().gap(px(8.));
        let many = d.options.len() > 2;
        for (n, input) in d.options.iter().enumerate() {
            options = options.child(
                div().flex().items_center().gap(px(8.)).child(field(input, cx).flex_1()).when(many, |r| {
                    r.child(
                        div()
                            .id(SharedString::from(format!("poll-rm-{n}")))
                            .flex_none()
                            .p(px(6.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui::white().opacity(0.08)))
                            .child(ui::icon("trash-2", 16., rgb(0x949ba4)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(d) = this.poll_dialog.as_mut()
                                    && d.options.len() > 2
                                {
                                    d.options.remove(n);
                                }
                                cx.notify();
                            })),
                    )
                }),
            );
        }
        let private = d.private;
        let ok = self.poll_ready(cx);
        let w2m = d.w2m;
        // `.poll-kind-tabs`
        let kind_tab = |id: &'static str, glyph: &'static str, label: String, on: bool| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(if on { gpui::transparent_black() } else { Theme::line().into() })
                .bg(if on { Hsla::from(Theme::lavender()) } else { Hsla::from(gpui::white()).opacity(0.04) })
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { rgb(0x111111).into() } else { Hsla::from(rgb(0xf2f3f5)) })
                .cursor_pointer()
                .child(ui::icon(glyph, 14., if on { rgb(0x111111).into() } else { Hsla::from(rgb(0xf2f3f5)) }))
                .child(label)
        };
        let tabs = div()
            .flex()
            .gap(px(6.))
            .child(kind_tab("poll-tab-standard", "vote", t("poll.mode.standard"), !w2m).on_click(Self::poll_tab(false, cx)))
            .child(kind_tab("poll-tab-w2m", "calendar-clock", t("poll.mode.when2meet"), w2m).on_click(Self::poll_tab(true, cx)));
        // The When2Meet builder: day chips, the from / to hour lists and the hint.
        let hour_field = |id: &'static str, from: bool, value: u32, cx: &mut Context<Self>| {
            let open = d.hour_menu == Some(from);
            let low = if from { 0 } else { d.start };
            div()
                .relative()
                .flex_1()
                .child(
                    div()
                        .id(id)
                        .h(px(43.))
                        .px(px(12.))
                        .rounded(px(6.))
                        .bg(rgb(BAR))
                        .border_1()
                        .border_color(if open { rgb(BLURPLE).into() } else { Hsla::from(gpui::white()).opacity(0.1) })
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(14.))
                        .text_color(rgb(0xf2f3f5))
                        .cursor_pointer()
                        .child(format!("{value:02}:00"))
                        .child(ui::icon("chevron-down", 14., rgb(0x949ba4)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(d) = this.poll_dialog.as_mut() {
                                d.hour_menu = if d.hour_menu == Some(from) { None } else { Some(from) };
                            }
                            cx.notify();
                        })),
                )
                .when(open, |f| {
                    f.child(gpui::deferred(
                        div()
                            .id(SharedString::from(format!("{id}-menu")))
                            .absolute()
                            .top(px(46.))
                            .left_0()
                            .right_0()
                            .max_h(px(200.))
                            .overflow_y_scroll()
                            .rounded(px(6.))
                            .bg(rgb(BAR))
                            .border_1()
                            .border_color(Hsla::from(gpui::white()).opacity(0.1))
                            .py(px(4.))
                            .children((low..24).map(move |h| {
                                div()
                                    .id(SharedString::from(format!("{id}-{h}")))
                                    .px(px(12.))
                                    .py(px(4.))
                                    .text_size(px(14.))
                                    .text_color(rgb(0xf2f3f5))
                                    .when(h == value, |r| r.bg(rgb(BLURPLE)))
                                    .hover(|r| r.bg(Hsla::from(gpui::white()).opacity(0.08)))
                                    .cursor_pointer()
                                    .child(format!("{h:02}:00"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(d) = this.poll_dialog.as_mut() {
                                            if from {
                                                d.start = h;
                                                if d.end < h {
                                                    d.end = h;
                                                }
                                            } else {
                                                d.end = h.max(d.start);
                                            }
                                            d.hour_menu = None;
                                        }
                                        cx.notify();
                                    }))
                            })),
                    ).with_priority(3))
                })
        };
        let builder = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div().flex().flex_col().gap(px(6.)).child(label(&t("poll.w2m.daysLabel"))).child(div().flex().flex_wrap().gap(px(6.)).children(WEEKDAYS.iter().map(|&key| {
                    let on = d.days.contains(&key);
                    div()
                        .id(SharedString::from(format!("w2m-day-{key}")))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_full()
                        .border_1()
                        .border_color(if on { gpui::transparent_black() } else { Hsla::from(gpui::white()).opacity(0.16) })
                        .bg(if on { Hsla::from(Theme::lavender()) } else { Hsla::from(gpui::white()).opacity(0.05) })
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if on { rgb(0x111111) } else { rgb(0xe5e7eb) })
                        .cursor_pointer()
                        .child(t(&format!("poll.w2m.day.{key}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(d) = this.poll_dialog.as_mut() {
                                // toggleDay: the last day stays.
                                if d.days.contains(&key) {
                                    if d.days.len() > 1 {
                                        d.days.retain(|k| *k != key);
                                    }
                                } else {
                                    d.days.push(key);
                                }
                            }
                            cx.notify();
                        }))
                }))),
            )
            .child(
                div()
                    .pt(px(11.))
                    .flex()
                    .gap(px(12.))
                    .child(div().flex_1().flex().flex_col().gap(px(6.)).child(label(&t("poll.w2m.startHour"))).child(hour_field("w2m-start", true, d.start, cx)))
                    .child(div().flex_1().flex().flex_col().gap(px(6.)).child(label(&t("poll.w2m.endHour"))).child(hour_field("w2m-end", false, d.end, cx))),
            )
            .child(div().pt(px(4.)).text_size(px(11.)).line_height(px(16.5)).text_color(rgb(0x99a1af)).child(t("poll.w2m.hint")));
        let footer_button = |id: &'static str, text: String, primary: bool| {
            div()
                .id(id)
                .px(px(18.))
                .py(px(9.))
                .rounded(px(4.))
                .bg(if primary { Theme::lavender() } else { Theme::card() })
                .text_size(px(13.5))
                .line_height(px(20.25))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if primary { rgb(0x15121f).into() } else { Hsla::from(Theme::ink()) })
                .cursor_pointer()
                .child(text)
        };
        let card = div()
            .id("poll-dialog")
            .w(px(520.))
            .rounded(px(12.))
            .bg(rgb(CARD))
            .border_1()
            .border_color(Hsla::from(gpui::white()).opacity(0.1))
            .overflow_hidden()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px(px(20.))
                    .py(px(16.))
                    .bg(rgb(BAR))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().flex().items_center().gap(px(8.)).child(if w2m { ui::icon("calendar-clock", 20., rgb(0x34d399)) } else { ui::icon("vote", 20., rgb(0x7c86ff)) }).child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf2f3f5)).child(t("poll.createTitle"))))
                    .child(div().id("poll-close").cursor_pointer().child(ui::icon("x", 18., rgb(0x949ba4))).on_click(cx.listener(|this, _, _, cx| {
                        this.poll_dialog = None;
                        cx.notify();
                    }))),
            )
            .child(
                div()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(tabs)
                    .child(div().flex().flex_col().gap(px(8.)).child(label(&t("poll.questionLabel"))).child(field(&d.question, cx)))
                    .when(w2m, |b| b.child(builder))
                    .when(!w2m, |b| b.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(label(&t("poll.optionsLabel")))
                            .child(options)
                            .when(d.options.len() < 10, |g| {
                                g.child(
                                    div().flex().child(
                                        div()
                                            .id("poll-add")
                                            .mt(px(4.))
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .px(px(13.))
                                            .py(px(8.))
                                            .rounded(px(6.))
                                            .border_1()
                                            .border_dashed()
                                            .border_color(Hsla::from(gpui::white()).opacity(0.2))
                                            .bg(Hsla::from(gpui::white()).opacity(0.08))
                                            .text_size(px(13.))
                                            .line_height(px(19.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xdbdee1))
                                            .cursor_pointer()
                                            .child(ui::icon("plus", 16., rgb(0xdbdee1)))
                                            .child(t("poll.addOption"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let n = this.poll_dialog.as_ref().map_or(0, |d| d.options.len()) + 1;
                                                let look = Look { size: 14., line_height: 21., height: 21., color: rgb(0xf2f3f5).into(), placeholder: Hsla::from(rgb(0xf2f3f5)).opacity(0.5) };
                                                let input = cx.new(|cx| TextInput::new(tv("poll.optionPlaceholder", &[("num", &(n).to_string())]), cx).look(look));
                                                let sub = this.poll_sub(&input, window, cx);
                                                if let Some(d) = this.poll_dialog.as_mut() {
                                                    d.options.push(input);
                                                    d._subs.push(sub);
                                                }
                                                cx.notify();
                                            })),
                                    ),
                                )
                            }),
                    ))
                    .child(
                        div()
                            .mt(px(8.))
                            .pt(px(12.))
                            .border_t_1()
                            .border_color(Hsla::from(gpui::white()).opacity(0.1))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("poll-private")
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .cursor_pointer()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(0xd1d5dc))
                                    .child(
                                        div()
                                            .size(px(16.))
                                            .rounded(px(3.))
                                            .when(private, |c| c.bg(rgb(0x6366f1)).flex().items_center().justify_center().child(ui::icon("check", 12., gpui::white())))
                                            .when(!private, |c| c.bg(rgb(0x3b3b3b)).border_1().border_color(rgb(0x858585))),
                                    )
                                    .child(div().flex().items_center().gap(px(4.)).child(ui::icon("lock", 12., rgb(0xd1d5dc))).child(t("poll.privateLabel").upper()))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(d) = this.poll_dialog.as_mut() {
                                            d.private = !d.private;
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(div().pl(px(24.)).text_size(px(11.)).line_height(px(16.5)).text_color(rgb(0x99a1af)).child(if private {
                                t("poll.privateHint")
                            } else {
                                t("poll.publicHint")
                            })),
                    ),
            )
            .child(
                div()
                    .px(px(20.))
                    .py(px(14.))
                    .bg(rgb(BAR))
                    .flex()
                    .justify_end()
                    .gap(px(12.))
                    .child(footer_button("poll-cancel", t("dialog.cancel"), false).on_click(cx.listener(|this, _, _, cx| {
                        this.poll_dialog = None;
                        cx.notify();
                    })))
                    .child(footer_button("poll-post", t(if w2m { "poll.w2m.post" } else { "poll.post" }), true).when(ok, |b| b.on_click(cx.listener(|this, _, _, cx| this.submit_poll(cx))))),
            );
        Some(
            div()
                .id("poll-backdrop")
                .absolute()
                .inset_0()
                .p(px(20.))
                .bg(rgba(0x000000bf))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.poll_dialog = None;
                    cx.notify();
                }))
                .child(card)
                .into_any_element(),
        )
    }
}

/// The gradient presets (`[c=from]…[/c=to]`).
const GRADIENTS: [(&str, &str, &str); 6] = [("Sunset", "red", "yellow"), ("Ocean", "cyan", "navy"), ("Candy", "pink", "purple"), ("Lime", "lime", "teal"), ("Fire", "yellow", "red"), ("Grape", "purple", "blue")];
const SWATCHES: [&str; 15] = ["red", "orange", "yellow", "lime", "green", "teal", "cyan", "blue", "navy", "purple", "pink", "brown", "gray", "black", "white"];
const HIGHLIGHTS: [&str; 6] = ["yellow", "green", "blue", "pink", "orange", "purple"];

impl Shell {
    fn wrap_composer(&mut self, open: String, close: String, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |c, cx| c.wrap_selection(&open, &close, cx));
        self.format_open = false;
        window.focus(&self.composer.focus_handle(cx));
        self.on_composer_changed(cx);
        cx.notify();
    }

    /// TextStyleMenu: above the composer, the width of it, scrolling past 380px.
    pub(super) fn render_format_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.format_open {
            return None;
        }
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let heading = |text: &str, first: bool| {
            div().mx(px(2.)).mt(px(if first { 0. } else { 8. })).mb(px(6.)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::BOLD).text_color(muted).child(text.upper())
        };
        let row = || div().flex().flex_wrap().items_center().gap(px(4.));
        let key = std::cell::Cell::new(0usize);
        let button = |content: AnyElement, open: String, close: String| {
            key.set(key.get() + 1);
            div()
                .id(SharedString::from(format!("fmt-{}", key.get())))
                .h(px(30.))
                .min_w(px(30.))
                .px(px(8.))
                .rounded(px(7.))
                .border_1()
                .border_color(gpui::transparent_black())
                .bg(ink.opacity(0.06))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .line_height(px(13.))
                .text_color(ink)
                .cursor_pointer()
                .hover(move |s| s.bg(ink.opacity(0.12)))
                .child(content)
                .on_click(cx.listener(move |this, _, window, cx| this.wrap_composer(open.clone(), close.clone(), window, cx)))
        };
        let tag = |name: &str, arg: Option<&str>| (arg.map_or(format!("[{name}]"), |a| format!("[{name}={a}]")), format!("[/{name}]"));
        let text = |s: &str| div().child(s.to_string()).into_any_element();

        let mut style = row();
        for (content, (open, close)) in [
            (div().font_weight(FontWeight::BOLD).child("B").into_any_element(), ("**".to_string(), "**".to_string())),
            (div().italic().child("I").into_any_element(), ("*".into(), "*".into())),
            (div().underline().child("U").into_any_element(), ("__".into(), "__".into())),
            (div().line_through().child("S").into_any_element(), ("~~".into(), "~~".into())),
            (text("▒"), ("||".into(), "||".into())),
            (div().font_family(crate::theme::MONO_FONT).child("</>").into_any_element(), ("`".into(), "`".into())),
            (div().text_size(px(10.4)).child("-#").into_any_element(), ("-# ".into(), String::new())),
            // The web's inline-grid stacks "x" over the script "2" (the button is a grid).
            (div().flex().flex_col().items_center().child("x").child(div().text_size(px(10.4)).child("2")).into_any_element(), tag("sup", None)),
            (div().flex().flex_col().items_center().child("x").child(div().text_size(px(10.4)).child("2")).into_any_element(), tag("sub", None)),
        ] {
            style = style.child(button(content, open, close));
        }

        let swatch = |id: String, color: Hsla, open: String, close: String| {
            div()
                .id(SharedString::from(id))
                .size(px(24.))
                .rounded_full()
                .border_2()
                .border_color(ink.opacity(0.18))
                .bg(color)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.wrap_composer(open.clone(), close.clone(), window, cx)))
        };
        let color_of = |name: &str, hl: bool| -> Hsla { rgb(crate::markdown::resolve_color(name, hl).unwrap_or(0x888888)).into() };
        let mut colours = row();
        for name in SWATCHES {
            let (open, close) = tag("c", Some(name));
            colours = colours.child(swatch(format!("sw-{name}"), color_of(name, false), open, close));
        }
        // The custom colour: the conic swatch opens a picker (saturation / value square and a hue strip,
        // standing in for Chrome's); the button holds the colour and wraps the selection in it.
        let [hue, sat, val] = self.fmt_hsv;
        let picked = hsv_hex(hue, sat, val);
        colours = colours.child(
            // conic-gradient(red, yellow, lime, cyan, blue, magenta, red), drawn as stripes.
            div()
                .id("sw-custom")
                .size(px(24.))
                .rounded_full()
                .border_2()
                .border_color(if self.fmt_picker { Hsla::from(Theme::lavender()) } else { ink.opacity(0.18) })
                .overflow_hidden()
                .flex()
                .cursor_pointer()
                .tooltip(ui::tooltip(t("chat.textStyle.anyColour")))
                .children([0xe5484d, 0xe2b203, 0x7bc043, 0x05a2c2, 0x3e7bfa, 0xe93d82].map(|c| div().flex_1().bg(rgb(c))))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.fmt_picker = !this.fmt_picker;
                    cx.notify();
                })),
        );
        let (open, close) = tag("c", Some(&format!("#{picked:06x}")));
        colours = colours.child(button(div().font_weight(FontWeight::BOLD).text_color(rgb(picked)).child(format!("#{picked:06x}")).into_any_element(), open, close));
        let picker = self.fmt_picker.then(|| {
            let (sv_spot, hue_spot) = (self.fmt_sv_spot.clone(), self.fmt_hue_spot.clone());
            let (sv_spot2, hue_spot2) = (sv_spot.clone(), hue_spot.clone());
            let pick_sv = move |this: &mut Self, x: f32, y: f32, cx: &mut Context<Self>| {
                let b = sv_spot2.get();
                this.fmt_hsv[1] = ((x - f32::from(b.origin.x)) / f32::from(b.size.width)).clamp(0., 1.);
                this.fmt_hsv[2] = 1. - ((y - f32::from(b.origin.y)) / f32::from(b.size.height)).clamp(0., 1.);
                cx.notify();
            };
            let pick_hue = move |this: &mut Self, x: f32, cx: &mut Context<Self>| {
                let b = hue_spot2.get();
                this.fmt_hsv[0] = ((x - f32::from(b.origin.x)) / f32::from(b.size.width)).clamp(0., 1.) * 359.;
                cx.notify();
            };
            let (pick_sv2, pick_hue2) = (pick_sv.clone(), pick_hue.clone());
            let hue_rgb = hsv_hex(hue, 1., 1.);
            let stops = [0xff0000u32, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
            div()
                .mt(px(8.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .id("fmt-sv")
                        .relative()
                        .w(px(196.))
                        .h(px(110.))
                        .rounded(px(6.))
                        .overflow_hidden()
                        .cursor_crosshair()
                        .child(div().absolute().size_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(rgb(0xffffff), 0.), gpui::linear_color_stop(rgb(hue_rgb), 1.))))
                        .child(div().absolute().size_full().bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgba(0x00000000), 0.), gpui::linear_color_stop(rgb(0x000000), 1.))))
                        .child(div().absolute().left(px(sat * 196. - 6.)).top(px((1. - val) * 110. - 6.)).size(px(12.)).rounded_full().border_2().border_color(gpui::white()).shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(0.)), blur_radius: px(2.), spread_radius: px(0.) }]))
                        .child(super::profile_card::track(&sv_spot))
                        .on_mouse_down(gpui::MouseButton::Left, {
                            let f = pick_sv.clone();
                            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| f(this, f32::from(e.position.x), f32::from(e.position.y), cx))
                        })
                        .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                            if e.pressed_button == Some(gpui::MouseButton::Left) {
                                pick_sv2(this, f32::from(e.position.x), f32::from(e.position.y), cx);
                            }
                        })),
                )
                .child(
                    div()
                        .id("fmt-hue")
                        .relative()
                        .w(px(196.))
                        .h(px(12.))
                        .rounded_full()
                        .overflow_hidden()
                        .cursor_pointer()
                        .flex()
                        .children(stops.windows(2).map(|w| div().flex_1().h_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(rgb(w[0]), 0.), gpui::linear_color_stop(rgb(w[1]), 1.)))))
                        .child(div().absolute().left(px(hue / 359. * 196. - 6.)).top_0().size(px(12.)).rounded_full().border_2().border_color(gpui::white()))
                        .child(super::profile_card::track(&hue_spot))
                        .on_mouse_down(gpui::MouseButton::Left, {
                            let f = pick_hue.clone();
                            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| f(this, f32::from(e.position.x), cx))
                        })
                        .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                            if e.pressed_button == Some(gpui::MouseButton::Left) {
                                pick_hue2(this, f32::from(e.position.x), cx);
                            }
                        })),
                )
        });

        let mut gradients = row();
        for (name, from, to) in GRADIENTS {
            let (a, b) = (crate::markdown::resolve_color(from, false).unwrap_or(0), crate::markdown::resolve_color(to, false).unwrap_or(0));
            let letters: Vec<char> = name.chars().collect();
            let n = letters.len().max(2) - 1;
            let mut word = div().flex().font_weight(FontWeight::BOLD);
            for (i, ch) in letters.iter().enumerate() {
                word = word.child(div().text_color(crate::rich::lerp_color(a, b, i as f32 / n as f32)).child(ch.to_string()));
            }
            gradients = gradients.child(button(word.into_any_element(), format!("[c={from}]"), format!("[/c={to}]")));
        }

        let mut highlights = row();
        // chat.textStyle.highlight ("Vurgu") is the heading; rec.highlight is the recorder's.
        for name in HIGHLIGHTS {
            let (open, close) = tag("a", Some(name));
            highlights = highlights.child(swatch(format!("hl-{name}"), color_of(name, true), open, close));
        }

        // `.text-style-fonts`: two equal columns.
        let mut fonts = div().flex().flex_col().gap(px(4.));
        for pair in crate::markdown::TEXT_FONTS.chunks(2) {
            let mut line = div().flex().gap(px(4.));
            for (id, name, face) in pair {
                let (open, close) = tag("f", Some(id));
                line = line.child(button(div().font_family(*face).child(*name).into_any_element(), open, close).flex_1().min_w_0().justify_start().overflow_hidden());
            }
            fonts = fonts.child(line);
        }

        let mut sizes = row();
        for (name, factor) in crate::markdown::TEXT_SIZES {
            let (open, close) = tag("size", Some(name));
            sizes = sizes.child(button(div().text_size(px(13. * factor)).child(name).into_any_element(), open, close));
        }

        let mut effects = row();
        for (id, name) in crate::markdown::TEXT_EFFECTS.iter().filter(|(id, _)| *id != "sup" && *id != "sub") {
            let (open, close) = tag(id, None);
            let label: AnyElement = if *id == "rainbow" {
                let letters: Vec<char> = name.chars().collect();
                let mut word = div().flex();
                for (i, ch) in letters.iter().enumerate() {
                    word = word.child(div().text_color(crate::rich::rainbow_color(i as f32 / (letters.len() - 1) as f32)).child(ch.to_string()));
                }
                word.into_any_element()
            } else if *id == "caps" {
                text(&name.upper())
            } else {
                text(name)
            };
            effects = effects.child(button(label, open, close));
        }

        let code = |s: &str| div().px(px(3.)).rounded(px(3.)).bg(ink.opacity(0.08)).font_family(crate::theme::MONO_FONT).text_size(px(10.5)).child(s.to_string());
        let hint = div()
            .mx(px(2.))
            .mt(px(10.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .text_size(px(11.))
            .line_height(px(15.4))
            .text_color(muted)
            .child(t("chat.textStyle.hintLead"))
            .child(code("[c=red]hi[/c]"))
            .child(code("[f=comic]hi[/f]"))
            .child(code("[c=pink]hi[/c=blue]"))
            .child(code("[wave]hi[/wave]"))
            .child(t("chat.textStyle.hintTail"));

        Some(
            div()
                .id("text-style-menu")
                .mb(px(8.))
                .max_h(px(380.))
                .overflow_y_scroll()
                .px(px(12.))
                .py(px(10.))
                .rounded(px(16.))
                .border_1()
                .border_color(ink.opacity(0.12))
                .bg(Theme::panel())
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: gpui::point(px(0.), px(24.)), blur_radius: px(60.), spread_radius: px(0.) }])
                .text_size(px(13.))
                .line_height(px(19.5))
                .child(heading(&t("chat.textStyle.style"), true))
                .child(style)
                .child(heading(&t("chat.textStyle.colour"), false))
                .child(colours)
                .children(picker)
                .child(heading(&t("chat.textStyle.gradient"), false))
                .child(gradients)
                .child(heading(&t("chat.textStyle.highlight"), false))
                .child(highlights)
                .child(heading(&t("chat.textStyle.font"), false))
                .child(fonts)
                .child(heading(&t("chat.textStyle.size"), false))
                .child(sizes)
                .child(heading(&t("chat.textStyle.effects"), false))
                .child(effects)
                .child(hint)
                .into_any_element(),
        )
    }
}

/// A colour from hue (0–360), saturation and value (0–1) as 0xRRGGBB.
fn hsv_hex(h: f32, s: f32, v: f32) -> u32 {
    let c = v * s;
    let x = c * (1. - ((h / 60.) % 2. - 1.).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.) as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let byte = |f: f32| ((f + m) * 255.).round().clamp(0., 255.) as u32;
    byte(r) << 16 | byte(g) << 8 | byte(b)
}
