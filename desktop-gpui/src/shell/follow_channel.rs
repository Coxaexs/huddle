//! FollowChannelDialog (components/follow-channel-dialog.tsx): follow an announcement channel into
//! a channel of a server you manage, and see or stop the follows you already have
//! (GET/POST/DELETE /api/channels/{id}/follows).

use gpui::{AnyElement, Context, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{Upper, t, tv};
use crate::theme::Theme;
use crate::ui;

struct FollowRow {
    channel_id: String,
    channel_name: String,
    server_name: String,
}

struct Target {
    server_id: String,
    server_name: String,
    channels: Vec<(String, String)>,
}

struct Info {
    follows: Vec<FollowRow>,
    targets: Vec<Target>,
}

pub(super) struct Follow {
    channel_id: String,
    channel_name: String,
    info: Option<Info>,
    server_id: String,
    target_id: String,
    busy: bool,
    error: String,
    done: String,
    /// The select whose list is open: 0 server, 1 channel.
    open_select: Option<u8>,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn parse(data: &Value) -> Info {
    let list = |key: &str| data.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    Info {
        follows: list("follows").iter().map(|f| FollowRow { channel_id: text(f, "channelId"), channel_name: text(f, "channelName"), server_name: text(f, "serverName") }).collect(),
        targets: list("targets")
            .iter()
            .map(|s| Target {
                server_id: text(s, "serverId"),
                server_name: text(s, "serverName"),
                channels: s.get("channels").and_then(Value::as_array).map(|c| c.iter().map(|c| (text(c, "id"), text(c, "name"))).collect()).unwrap_or_default(),
            })
            .collect(),
    }
}

impl Follow {
    pub(super) fn loaded(&self) -> bool {
        self.info.is_some() && !self.target_id.is_empty()
    }

    fn server(&self) -> Option<&Target> {
        self.info.as_ref()?.targets.iter().find(|s| s.server_id == self.server_id)
    }

    /// `setTargetId(server?.channels[0]?.id || "")` whenever the server changes.
    fn first_channel(&mut self) {
        self.target_id = self.server().and_then(|s| s.channels.first().map(|c| c.0.clone())).unwrap_or_default();
    }
}

impl Shell {
    pub(super) fn open_follow(&mut self, channel_id: String, channel_name: String, cx: &mut Context<Self>) {
        self.prompts.follow = Some(Follow {
            channel_id: channel_id.clone(),
            channel_name,
            info: None,
            server_id: String::new(),
            target_id: String::new(),
            busy: false,
            error: String::new(),
            done: String::new(),
            open_select: None,
        });
        self.load_follow(channel_id, cx);
        cx.notify();
    }

    /// `load()`: the follows and where this channel may go.
    fn load_follow(&mut self, channel_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let path = format!("/api/channels/{}/follows", super::edit_history::urlencode(&channel_id));
            let result = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
            this.update(cx, |this, cx| {
                let Some(follow) = this.prompts.follow.as_mut() else { return };
                match result {
                    Ok(data) => {
                        let info = parse(&data);
                        if follow.server_id.is_empty() {
                            follow.server_id = info.targets.first().map(|s| s.server_id.clone()).unwrap_or_default();
                        }
                        follow.info = Some(info);
                        if follow.server().is_none_or(|s| !s.channels.iter().any(|c| c.0 == follow.target_id)) {
                            follow.first_channel();
                        }
                    }
                    Err(error) => follow.error = if error.to_string().is_empty() { t("follow.loadFailed") } else { error.to_string() },
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn submit_follow(&mut self, cx: &mut Context<Self>) {
        let Some(follow) = self.prompts.follow.as_mut() else { return };
        if follow.target_id.is_empty() || follow.busy {
            return;
        }
        follow.busy = true;
        follow.error.clear();
        follow.done.clear();
        let (channel_id, target_id) = (follow.channel_id.clone(), follow.target_id.clone());
        let label = follow.server().map(|s| format!("{} › #{}", s.server_name, s.channels.iter().find(|c| c.0 == target_id).map(|c| c.1.clone()).unwrap_or_default()));
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let path = format!("/api/channels/{}/follows", super::edit_history::urlencode(&channel_id));
            let id = channel_id.clone();
            let result = cx.background_executor().spawn(async move { client.settings_post(&path, json!({ "targetChannelId": target_id })) }).await;
            this.update(cx, |this, cx| {
                let Some(follow) = this.prompts.follow.as_mut() else { return };
                match result {
                    Ok(_) => follow.done = tv("follow.done", &[("channel", &follow.channel_name), ("target", &label.unwrap_or_default())]),
                    Err(error) => follow.error = if error.to_string().is_empty() { t("follow.failed") } else { error.to_string() },
                }
                follow.busy = false;
                this.load_follow(id, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn stop_follow(&mut self, target: String, cx: &mut Context<Self>) {
        let Some(follow) = self.prompts.follow.as_mut() else { return };
        follow.busy = true;
        follow.error.clear();
        let channel_id = follow.channel_id.clone();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let path = format!("/api/channels/{}/follows?target={}", super::edit_history::urlencode(&channel_id), super::edit_history::urlencode(&target));
            let result = cx.background_executor().spawn(async move { client.settings_delete(&path, json!({})) }).await;
            this.update(cx, |this, cx| {
                let Some(follow) = this.prompts.follow.as_mut() else { return };
                if let Err(error) = result {
                    follow.error = if error.to_string().is_empty() { t("follow.failed") } else { error.to_string() };
                }
                follow.busy = false;
                this.load_follow(channel_id, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// A `<select>` as Chrome draws it here: the value and a chevron; the options in a list under it.
    fn follow_select(&self, which: u8, options: Vec<(String, String)>, value: &str, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let open = self.prompts.follow.as_ref().is_some_and(|f| f.open_select == Some(which));
        let ink: Hsla = Theme::ink().into();
        let label = options.iter().find(|(v, _)| v == value).map(|(_, l)| l.clone()).unwrap_or_default();
        let mut out = div().relative().w(px(width)).h(px(34.)).child(
            div()
                .id(SharedString::from(format!("fl-select-{which}")))
                .size_full()
                .px(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .rounded(px(8.))
                .bg(rgb(0x1e1a2e))
                .border_1()
                .border_color(Theme::line())
                .text_size(px(13.))
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
                .cursor_pointer()
                .child(div().min_w_0().truncate().child(label))
                .child(ui::icon("chevron-down", 12., ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.prompts.follow.as_mut() {
                        f.open_select = if f.open_select == Some(which) { None } else { Some(which) };
                        cx.notify();
                    }
                })),
        );
        if open {
            let mut list = div()
                .id(SharedString::from(format!("fl-list-{which}")))
                .absolute()
                .top(px(36.))
                .left_0()
                .min_w(px(width))
                .max_h(px(200.))
                .overflow_y_scroll()
                .p(px(4.))
                .rounded(px(8.))
                .bg(rgb(0x2b2a33))
                .border_1()
                .border_color(rgb(0x5b5b66))
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.) }])
                .flex()
                .flex_col()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.prompts.follow.as_mut().filter(|f| f.open_select == Some(which)) {
                        f.open_select = None;
                        cx.notify();
                    }
                }));
            for (n, (v, l)) in options.into_iter().enumerate() {
                let chosen = v == value;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("fl-opt-{which}-{n}")))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .text_color(ink)
                        .when(chosen, |d| d.bg(rgba(0xffffff1f)))
                        .hover(|s| s.bg(Theme::lavender()).text_color(rgb(0x15121f)))
                        .cursor_pointer()
                        .child(l)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(f) = this.prompts.follow.as_mut() {
                                f.open_select = None;
                                if which == 0 {
                                    f.server_id = v.clone();
                                    f.first_channel();
                                } else {
                                    f.target_id = v.clone();
                                }
                                cx.notify();
                            }
                        })),
                );
            }
            out = out.child(gpui::deferred(list).with_priority(1));
        }
        out.into_any_element()
    }

    pub(super) fn render_follow_channel(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let follow = self.prompts.follow.as_ref()?;
        let muted: Hsla = Theme::muted().into();
        let lavender: Hsla = Theme::lavender().into();
        let close = |this: &mut Shell, cx: &mut Context<Shell>| {
            this.prompts.follow = None;
            cx.notify();
        };

        let header = div()
            .flex()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(36.)).flex_none().rounded(px(10.)).bg(lavender.opacity(0.15)).flex().items_center().justify_center().child(ui::icon("megaphone", 18., lavender)))
                    .child(
                        div()
                            .w(px(358.))
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(tv("follow.title", &[("channel", &follow.channel_name)])))
                            .child(div().mt(px(2.)).text_size(px(12.)).line_height(px(18.)).text_color(rgb(0xa19bb6)).child(t("follow.body"))),
                    ),
            )
            .child(
                div()
                    .id("fl-close")
                    .flex_none()
                    .size(px(24.))
                    .p(px(4.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_color(rgb(0x8b83a7))
                    .hover(|s| s.bg(rgba(0xffffff14)).text_color(gpui::white()))
                    .child(ui::icon("x", 16., rgb(0x8b83a7)))
                    .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
            );

        let note = |text: String, color: Hsla| div().text_size(px(13.)).line_height(px(19.5)).text_color(color).child(text);
        let mut body = div().flex().flex_col().gap(px(12.)).px(px(18.)).pt(px(4.)).pb(px(18.));
        match &follow.info {
            None if follow.error.is_empty() => body = body.child(note(t("follow.loading"), muted)),
            Some(info) if info.targets.is_empty() => body = body.child(note(t("follow.none"), muted)),
            Some(info) => {
                let label = |text: String| div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(muted).child(text);
                let button_w = f32::from(ui::text_width(window, &t("follow.submit"), FontWeight::SEMIBOLD, 13.)) + 32.;
                let select_w = (402. - button_w - 16.) / 2.;
                let servers: Vec<(String, String)> = info.targets.iter().map(|s| (s.server_id.clone(), s.server_name.clone())).collect();
                let channels: Vec<(String, String)> = follow.server().map(|s| s.channels.iter().map(|c| (c.0.clone(), format!("#{}", c.1))).collect()).unwrap_or_default();
                let can = !follow.target_id.is_empty() && !follow.busy;
                let ink: Hsla = rgb(0x15121f).into();
                body = body.child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .child(div().flex().flex_col().gap(px(4.)).child(label(t("follow.server"))).child(self.follow_select(0, servers, &follow.server_id, select_w, cx)))
                        .child(div().flex().flex_col().gap(px(4.)).child(label(t("follow.channel"))).child(self.follow_select(1, channels, &follow.target_id, select_w, cx)))
                        .child(
                            div()
                                .id("fl-submit")
                                .w(px(button_w))
                                .h(px(34.))
                                .flex_none()
                                .rounded(px(8.))
                                .bg(lavender)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(13.))
                                .line_height(px(19.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink)
                                .when(!can, |d| d.opacity(0.5))
                                .when(can, |d| d.cursor_pointer().hover(|s| s.bg(crate::theme::mix(Theme::lavender(), 0.82, gpui::black()))).on_click(cx.listener(|this, _, _, cx| this.submit_follow(cx))))
                                .child(t("follow.submit")),
                        ),
                );
            }
            None => {}
        }
        if !follow.done.is_empty() {
            body = body.child(note(follow.done.clone(), rgb(0x34d399).into()));
        }
        if !follow.error.is_empty() {
            body = body.child(note(follow.error.clone(), rgb(0xf87171).into()));
        }
        if let Some(info) = follow.info.as_ref().filter(|i| !i.follows.is_empty()) {
            let mut list = div().flex().flex_col().gap(px(4.));
            for (n, row) in info.follows.iter().enumerate() {
                let id = row.channel_id.clone();
                let busy = follow.busy;
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .text_color(Theme::ink())
                        .child(format!("{} › #{}", row.server_name, row.channel_name))
                        .child(
                            div()
                                .id(SharedString::from(format!("fl-stop-{n}")))
                                .px(px(9.))
                                .py(px(3.))
                                .rounded(px(7.))
                                .border_1()
                                .border_color(Theme::line())
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(muted)
                                .when(!busy, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(0xf87171)).border_color(rgb(0xf87171))).on_click(cx.listener(move |this, _, _, cx| this.stop_follow(id.clone(), cx))))
                                .when(busy, |d| d.opacity(0.5))
                                .child(t("follow.stop")),
                        ),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().mb(px(6.)).text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::EXTRA_BOLD).text_color(muted).child(t("follow.following").upper()))
                    .child(list),
            );
        }

        Some(
            super::prompts::backdrop("fl-backdrop", 0x000000bf, cx, |this, cx| {
                this.prompts.follow = None;
                cx.notify();
            })
            .child(
                div()
                    .id("fl-card")
                    .w(px(480.))
                    .p(px(20.))
                    .rounded(px(16.))
                    .bg(rgb(0x1e1b2e))
                    .border_1()
                    .border_color(rgba(0xffffff1a))
                    .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.45), offset: gpui::point(px(0.), px(20.)), blur_radius: px(40.), spread_radius: px(0.) }])
                    .text_color(rgb(0xe8e3f5))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(header)
                    .child(body),
            )
            .into_any_element(),
        )
    }
}
