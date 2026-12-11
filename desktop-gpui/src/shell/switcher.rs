//! The quick switcher (components/quick-switcher.tsx, Ctrl+K) and the keyboard shortcuts cheat sheet
//! (components/keyboard-shortcuts-dialog.tsx, Ctrl+/), opened from the keyboard as in
//! use-shell-voice.ts and from the welcome tutorial's "Try it" buttons. Both keep the web's own fixed
//! Discord greys in every theme (globals.css `.quick-switcher-*`, `.shortcuts-dialog-*`).

use crate::i18n::Upper;
use gpui::{AnyElement, Context, Entity, Focusable, FontWeight, Hsla, SharedString, Subscription, Window, div, prelude::*, px, rgb};

use super::Shell;
use crate::i18n::t;
use crate::input::{InputEvent, Look, TextInput};
use crate::ui;

pub(super) struct Switcher {
    pub(super) query: Entity<TextInput>,
    selected: usize,
    _sub: Subscription,
}

#[derive(Clone)]
enum Target {
    /// A channel of a server: its id, the server's, and whether it is a voice room.
    Channel { id: String, server: String, voice: bool },
    Dm(String),
    Server(String),
}

struct Item {
    target: Target,
    name: String,
    icon: &'static str,
    badge: &'static str,
}

fn white(alpha: f32) -> Hsla {
    gpui::hsla(0., 0., 1., alpha)
}

/// The browser's default `<kbd>` inside the switcher's footer: monospace, no box.
fn kbd(text: &str) -> gpui::Div {
    div().font_family("Menlo").text_size(px(11.)).child(text.to_string())
}

impl Shell {
    pub(super) fn toggle_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.switcher.take().is_some() {
            cx.notify();
            return;
        }
        let query = cx.new(|cx| {
            TextInput::new(t("quickSwitcher.placeholder"), cx).look(Look { size: 16., line_height: 20., height: 20., color: rgb(0xf2f3f5).into(), placeholder: rgb(0x87898c).into() })
        });
        let sub = cx.subscribe_in(&query, window, |this, _, event, window, cx| match event {
            InputEvent::Escape => {
                this.switcher = None;
                cx.notify();
            }
            InputEvent::Submit => this.switcher_choose(None, window, cx),
            InputEvent::Changed => {
                if let Some(s) = this.switcher.as_mut() {
                    s.selected = 0;
                }
                cx.notify();
            }
        });
        window.focus(&query.focus_handle(cx));
        self.switcher = Some(Switcher { query, selected: 0, _sub: sub });
        cx.notify();
    }

    /// ↑ / ↓ in the switcher (from the window's key handler, before the box hears them).
    pub(super) fn switcher_step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.switcher_items(cx).len();
        if let Some(s) = self.switcher.as_mut() {
            s.selected = if count == 0 {
                0
            } else if down {
                (s.selected + 1) % count
            } else {
                (s.selected + count - 1) % count
            };
        }
        cx.notify();
    }

    /// Channels of every server, then DMs, then servers whose names hold the query.
    fn switcher_items(&self, cx: &Context<Self>) -> Vec<Item> {
        let Some(s) = self.switcher.as_ref() else { return Vec::new() };
        let q = s.query.read(cx).text().to_lowercase();
        let mut items = Vec::new();
        for server in &self.servers {
            for c in &server.channels {
                if c.name.to_lowercase().contains(&q) {
                    // The switcher marks only "voice" as a voice room; a stage reads as text.
                    let voice_icon = c.kind == "voice";
                    items.push(Item {
                        target: Target::Channel { id: c.id.clone(), server: server.id.clone(), voice: c.is_voice() },
                        name: c.name.clone(),
                        icon: if voice_icon { "volume-2" } else { "hash" },
                        badge: "CHANNEL",
                    });
                }
            }
        }
        for dm in &self.dms {
            if dm.user.display_name.to_lowercase().contains(&q) || dm.user.username.to_lowercase().contains(&q) {
                items.push(Item { target: Target::Dm(dm.channel_id.clone()), name: dm.user.display_name.clone(), icon: "user", badge: "DM" });
            }
        }
        for server in &self.servers {
            if server.name.to_lowercase().contains(&q) {
                items.push(Item { target: Target::Server(server.id.clone()), name: server.name.clone(), icon: "server", badge: "SERVER" });
            }
        }
        items
    }

    /// onSelect: go there, the same way as clicking it, and close.
    fn switcher_choose(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.switcher_items(cx);
        let index = index.or_else(|| self.switcher.as_ref().map(|s| s.selected)).unwrap_or(0);
        let Some(item) = items.into_iter().nth(index) else { return };
        self.switcher = None;
        match item.target {
            Target::Channel { id, server, voice } => {
                if voice {
                    if self.server_id.as_deref() != Some(server.as_str()) || self.home {
                        self.open_server(server, cx);
                    }
                    self.open_stage(id, window, cx);
                } else {
                    self.open_server_channel(server, id, cx);
                }
            }
            Target::Dm(id) => {
                if let Some(dm) = self.dms.iter_mut().find(|d| d.channel_id == id) {
                    dm.hidden = false;
                }
                self.open_dm(id, cx);
            }
            Target::Server(id) => self.open_server(id, cx),
        }
        cx.notify();
    }

    pub(super) fn render_switcher(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.switcher.as_ref()?;
        let items = self.switcher_items(cx);
        let selected = s.selected.min(items.len().saturating_sub(1));
        let rows: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(n, item)| {
                let on = n == selected;
                div()
                    .id(SharedString::from(format!("switcher-{n}")))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .py(px(10.))
                    .px(px(14.))
                    .rounded(px(8.))
                    .when(on, |d| d.bg(white(0.08)))
                    .text_color(if on { rgb(0xffffff) } else { rgb(0xdbdee1) })
                    .cursor_pointer()
                    .child(ui::icon(item.icon, 16., if on { rgb(0xffffff) } else { rgb(0x949ba4) }))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(15.)).font_weight(FontWeight::MEDIUM).child(item.name.clone()))
                    .child(div().text_size(px(10.)).font_weight(FontWeight::BOLD).px(px(6.)).py(px(2.)).rounded(px(4.)).bg(white(0.08)).text_color(rgb(0xb5bac1)).child(item.badge))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.switcher.as_mut()
                            && s.selected != n
                        {
                            s.selected = n;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| this.switcher_choose(Some(n), window, cx)))
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty();
        Some(
            div()
                .id("switcher-backdrop")
                .absolute()
                .inset_0()
                .pt(px(100.))
                .flex()
                .justify_center()
                .items_start()
                .bg(gpui::rgba(0x000000bf))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.switcher = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("switcher-card")
                        .w(px(600.))
                        .max_w_full()
                        .flex()
                        .flex_col()
                        .bg(rgb(0x2b2d31))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(white(0.1))
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(16.)), blur_radius: px(32.), spread_radius: px(0.) }])
                        .overflow_hidden()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .p(px(16.))
                                .bg(rgb(0x1e1f22))
                                .border_b_1()
                                .border_color(white(0.08))
                                .child(ui::icon("search", 18., rgb(0x949ba4)))
                                .child(div().flex_1().min_w_0().child(s.query.clone()))
                                .child(
                                    div()
                                        .id("switcher-close")
                                        .p(px(4.))
                                        .cursor_pointer()
                                        .child(ui::icon("x", 16., rgb(0x949ba4)))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.switcher = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .id("switcher-results")
                                .max_h(px(360.))
                                .overflow_y_scroll()
                                .p(px(8.))
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .children(rows)
                                .when(empty, |d| d.child(div().p(px(24.)).text_center().text_size(px(14.)).text_color(rgb(0x949ba4)).child(t("quickSwitcher.noResults")))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .py(px(10.))
                                .px(px(16.))
                                .bg(rgb(0x1e1f22))
                                .border_t_1()
                                .border_color(white(0.08))
                                .text_size(px(12.))
                                .text_color(rgb(0x949ba4))
                                .child(div().flex().items_center().gap(px(4.)).child(kbd("↑")).child(kbd("↓")).child(t("quickSwitcher.navigate")))
                                .child(div().flex().items_center().gap(px(4.)).child(kbd("↵")).child(t("quickSwitcher.select")))
                                .child(div().flex().items_center().gap(px(4.)).child(kbd("ESC")).child(t("quickSwitcher.close"))),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn toggle_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.shortcuts_open = !self.shortcuts_open;
        cx.notify();
    }

    pub(super) fn render_shortcuts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shortcuts_open {
            return None;
        }
        let groups: [(&str, &str, Vec<(Vec<&str>, &str)>); 3] = [
            (
                "shortcuts.group.nav",
                "command",
                vec![
                    (vec!["Ctrl", "K"], "shortcuts.switcher"),
                    (vec!["Ctrl", "Shift", "K"], "shortcuts.findPeople"),
                    (vec!["Alt", "↑ / ↓"], "shortcuts.prevNext"),
                    (vec!["Ctrl", "/"], "shortcuts.open"),
                    (vec!["ESC"], "shortcuts.close"),
                ],
            ),
            (
                "shortcuts.group.voice",
                "mic",
                vec![
                    (vec!["Ctrl", "Shift", "M"], "shortcuts.mute"),
                    (vec!["Ctrl", "Shift", "D"], "shortcuts.deafen"),
                    (vec!["Ctrl", "Shift", "S"], "shortcuts.screen"),
                    (vec!["Ctrl", "Shift", "V"], "shortcuts.camera"),
                ],
            ),
            (
                "shortcuts.group.chat",
                "message-square",
                vec![
                    (vec!["/"], "shortcuts.slash"),
                    (vec!["↑"], "shortcuts.editLast"),
                    (vec!["Shift", "Enter"], "shortcuts.newLine"),
                    (vec!["Shift", "Delete"], "shortcuts.skipConfirm"),
                ],
            ),
        ];
        let body = groups.into_iter().map(|(title, icon, rows)| {
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xb5bac1))
                        .child(ui::icon(icon, 18., rgb(0xb5bac1)))
                        .child(t(title).upper()),
                )
                .child(div().flex().flex_col().gap(px(6.)).children(rows.into_iter().map(|(keys, what)| {
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .py(px(8.))
                        .px(px(12.))
                        .rounded(px(6.))
                        .bg(gpui::hsla(0., 0., 0., 0.15))
                        .child(div().text_size(px(14.)).text_color(rgb(0xdbdee1)).child(t(what)))
                        .child(div().flex().items_center().gap(px(4.)).children(keys.into_iter().map(|k| {
                            // `.shortcut-keys kbd`
                            div()
                                .bg(rgb(0x1e1f22))
                                .border_1()
                                .border_color(white(0.15))
                                .rounded(px(4.))
                                .py(px(2.))
                                .px(px(7.))
                                .font_family(crate::theme::MONO_FONT)
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf2f3f5))
                                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: gpui::point(px(0.), px(2.)), blur_radius: px(0.), spread_radius: px(0.) }])
                                .child(k)
                        })))
                })))
        });
        Some(
            div()
                .id("shortcuts-backdrop")
                .absolute()
                .inset_0()
                .p(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x000000bf))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_shortcuts(cx)))
                .child(
                    div()
                        .id("shortcuts-card")
                        .w(px(540.))
                        .max_w_full()
                        .flex()
                        .flex_col()
                        .bg(rgb(0x2b2d31))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(white(0.1))
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(16.)), blur_radius: px(32.), spread_radius: px(0.) }])
                        .overflow_hidden()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .py(px(16.))
                                .px(px(20.))
                                .bg(rgb(0x1e1f22))
                                .border_b_1()
                                .border_color(white(0.08))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        // text-indigo-400
                                        .child(ui::icon("command", 20., rgb(0x818cf8)))
                                        .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf2f3f5)).child(t("shortcuts.title"))),
                                )
                                .child(div().id("shortcuts-close").cursor_pointer().child(ui::icon("x", 18., rgb(0x949ba4))).on_click(cx.listener(|this, _, _, cx| this.toggle_shortcuts(cx)))),
                        )
                        .child(div().id("shortcuts-body").p(px(20.)).flex().flex_col().gap(px(20.)).max_h(px(480.)).overflow_y_scroll().children(body)),
                )
                .into_any_element(),
        )
    }
}
