//! The conversation card (`.chat-panel`): header, messages (app/components/chat/shell/message-row.tsx)
//! and the composer (`.composer`).

use std::rc::Rc;

use gpui::{AnyElement, App, Context, FontWeight, IntoElement, ObjectFit, SharedString, div, list, prelude::*, px};
use serde_json::Value;

use super::Shell;
use crate::model::{self, Message};
use crate::rich;
use crate::i18n::{t, tv};
use crate::theme::{DISPLAY_FONT, MONO_FONT, Theme};
use crate::ui::{self, icon};

/// `.messages` padding is 36px 47.2px 8px, with `scrollbar-gutter: stable` keeping a 15px scrollbar
/// lane on the right; each `article.message` adds an 8px margin and 10px padding on both sides; its
/// grid is the avatar, a 13px gap and the body (433.6px at 1180 wide).
const GUTTER: f32 = 15.;

impl Shell {
    /// `.messages` side padding (globals.css): clamp(22px, 4vw, 54px); clamp(18px, 3vw, 40px) from
    /// 761 to 1120px wide; clamp(40px, 5vw, 72px) from 1400px. In Simple from 1100px wide (easy.css):
    /// clamp(22px, 4vw, 54px), or more to keep the conversation in an 880px column in the middle.
    pub(super) fn messages_pad(&self, window: &gpui::Window) -> f32 {
        let vw = f32::from(window.viewport_size().width);
        if self.simple() && vw >= 1100. {
            return (vw * 0.04).clamp(22., 54.).max((f32::from(self.chat_panel_width(window)) - 2. - 880.) / 2.);
        }
        if vw >= 1400. {
            (vw * 0.05).clamp(40., 72.)
        } else if (761. ..=1120.).contains(&vw) {
            (vw * 0.03).clamp(18., 40.)
        } else {
            (vw * 0.04).clamp(22., 54.)
        }
    }

    /// Where a message's content starts: the list padding, the article's 8px margin and 10px padding.
    pub(super) fn row_left(&self, window: &gpui::Window) -> f32 {
        self.messages_pad(window) + 8. + 10.
    }

    /// The same on the right, plus the 15px scrollbar lane.
    pub(super) fn row_right(&self, window: &gpui::Window) -> f32 {
        self.messages_pad(window) + 8. + 10. + GUTTER
    }

    pub(super) fn render_chat_panel(&self, window: &gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        // `.chat-panel` (redesign.css): flush from the top to the bottom edge, a hairline on its top, left
        // and right, no corners and no shadow.
        // HOFFLE_DEV_DROP_OVERLAY=1 draws it without a drag, to look at.
        let dropping = (self.file_drag && cx.has_active_drag()) || (self.channel_id.is_some() && std::env::var_os("HOFFLE_DEV_DROP_OVERLAY").is_some());
        div().flex_1().min_w_0().h_full().flex().flex_col().child(
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            // `.chat-dice-overlay`: rolls in this channel tumble over the panel (the stage has its own).
            .when(self.stage.is_none(), |d| d.children(self.dice_area()))
            // onChannelDragOver / onChannelDrop: files dropped on the conversation are attached.
            .when(self.channel_id.is_some(), |d| {
                d.on_drag_move::<gpui::ExternalPaths>(cx.listener(|this, e: &gpui::DragMoveEvent<gpui::ExternalPaths>, _, cx| {
                    let over = e.bounds.contains(&e.event.position);
                    if this.file_drag != over {
                        this.file_drag = over;
                        cx.notify();
                    }
                }))
                .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                    this.file_drag = false;
                    this.accept_paths(paths.paths().to_vec(), cx);
                }))
            })
            .map(|d| crate::theme::panel_bg(d, "chat", Theme::chat_bg()))
            .border_t_1()
            .border_l_1()
            .border_r_1()
            .border_color(Theme::line())
            .overflow_hidden()
            .child(self.render_header(window, cx))
            .children(self.channel_id.clone().filter(|_| self.home).and_then(|c| self.render_dm_call_panel(&c, cx)))
            .children(self.render_search(window, cx))
            .map(|d| match self.render_stage_body(window, cx) {
                Some(stage) => d.child(stage),
                // A forum's posts are its top-level messages: the board takes the list's place.
                None if self.is_forum() => d.child(self.render_forum_board(window, cx))
                    .children(self.render_notice(cx))
                    .child(self.render_composer(window, cx)),
                None if crate::theme::retro_skin() == Some("msn") && self.channel_id.is_some() => d
                    .child(div().relative().flex_1().min_h_0().flex().flex_col().mr(px(118.)).children(self.msn_background(f32::from(self.chat_panel_width(window)) - 120., f32::from(window.viewport_size().height) - 170., window)).child(self.render_messages(window, cx)))
                    .children(self.render_notice(cx))
                    .child(self.render_composer(window, cx))
                    .children(self.msn_dp_column(cx)),
                None => d.child(self.render_messages(window, cx))
                    .children(self.render_notice(cx))
                    .children(self.render_simple_tip(f32::from(self.chat_panel_width(window)) - 2., cx))
                    .child(self.render_composer(window, cx)),
            })
            // `.drop-overlay`: a dashed lavender frame 8px inside the card, the hint in its middle.
            .when(dropping, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .m(px(8.))
                        .rounded(px(16.))
                        .border_2()
                        .border_dashed()
                        .border_color(Theme::lavender())
                        .bg(gpui::Hsla::from(Theme::lavender()).opacity(0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .px(px(18.))
                                .py(px(12.))
                                .rounded(px(12.))
                                .bg(Theme::lavender())
                                .text_color(Theme::on_accent())
                                .text_size(px(16.))
                                .line_height(px(24.))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(t("chat.main.dropToAttach")),
                        ),
                )
            }))
    }

    fn render_header(&self, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(dm) = self.channel_id.as_ref().and_then(|c| self.dm(c)) {
            return self.render_dm_header(dm.clone(), window, cx).into_any_element();
        }
        if self.simple() && !self.home && self.stage.is_none() {
            return self.render_simple_header(window, cx);
        }
        // In a voice room's stage: its speaker icon and name, "· N in call", and the stage controls.
        let staged = self.stage.as_ref().and_then(|s| self.channel_by_id(&s.channel_id));
        let channel = staged.or(self.channel());
        let name = channel.map(|c| c.name.clone()).unwrap_or_default();
        // An empty topic shows nothing (chat-header.tsx: `activeChannel?.topic?.trim() || ""`).
        let topic = match self.stage_subtitle() {
            Some(line) => line,
            None => channel
                .map(|c| c.topic.trim().to_string())
                .unwrap_or_default(),
        };
        let kind_icon = if staged.is_some() { "volume-2" } else { channel.map(|c| c.icon()).unwrap_or("hash") };
        let simple = self.simple();
        // `.header-actions` (flex 1 1 0, right-aligned, 3px apart), in their CSS order: the tabletop
        // dock (D&D on, in a server), 2nd Screen, Mentions, Pins, Saved, Achievements (module on), the
        // member list, Help, then the search box. Invite starts in the overflow menu (TOOLBARS).
        let module_on = |key: &str| !self.me.disabled_modules.iter().any(|m| m == key);
        let dock = !simple && !self.home && module_on("dnd");
        let mut tools: Vec<(&'static str, &'static str)> = Vec::new();
        if !simple {
            // Following is for announcement channels (chat-header.tsx); its button sits first.
            if !self.home && staged.is_none() && channel.is_some_and(|c| c.kind == "announcement") {
                tools.push(("megaphone", "header.followChannel"));
            }
            tools.push(("monitor", "tb.header.secondScreen"));
            tools.push(("at-sign", "header.mentions"));
            tools.push(("pin", "header.pinnedMessages"));
            tools.push(("bookmark", "header.savedMessages"));
            if module_on("achievements") {
                tools.push(("award", "header.achievements"));
            }
            tools.push(("users", "header.toggleMemberList"));
            tools.push(("circle-question-mark", "help.title"));
        }
        // Customize → Buttons: the header's order, the hidden ones go to the ⋯ menu; Invite (hidden by
        // default) comes in when it is switched on. Show → Topic hides the topic line.
        let (tb_order, tb_hidden) = self.layout_toolbar("header");
        let topic = if self.layout_hides("topic") { String::new() } else { topic };
        let tool_id = |name: &str| match name {
            "user-plus" => "invite",
            "monitor" => "secondScreen",
            "at-sign" => "mentions",
            "pin" => "pins",
            "bookmark" => "saved",
            "award" => "achievements",
            "users" => "members",
            "circle-question-mark" => "help",
            _ => "",
        };
        if !simple && !self.home && self.can_invite() {
            tools.insert(0, ("user-plus", "simple.invite"));
        }
        let more_moved = !simple && (tb_hidden.contains("search") || tools.iter().any(|(n, _)| tb_hidden.contains(tool_id(n))));
        tools.retain(|(n, _)| simple || !tb_hidden.contains(tool_id(n)));
        tools.sort_by_key(|(n, _)| tb_order.iter().position(|o| o == tool_id(n)).map_or(0, |p| p + 1));
        // How the row shares out: the heading keeps its width (flex 0 0 auto), the actions take what
        // is left; their 34px buttons give way down to their 18px icons and then spill left over the
        // topic. The dock and the search box keep their size.
        let heading_w = |name: &str, topic: &str| {
            f32::from(ui::text_width_in(window, DISPLAY_FONT, name, FontWeight::SEMIBOLD, 16.))
                + 14.
                + f32::from(ui::text_width(window, topic, FontWeight(450.), 13.))
        };
        let content = f32::from(self.chat_panel_width(window)) - 2. - 16. - 12.;
        let room = (content - 20. - 11. - heading_w(&name, &topic) - 11.).max(0.);
        let fixed = if dock { 34. + 3. } else { 0. } + if simple { 0. } else { 148. + 3. } + if more_moved { 34. + 3. } else { 0. };
        let count = tools.len() as f32;
        let natural = fixed + count * 34. + (count - 1.).max(0.) * 3.;
        let button_w = if count > 0. { (34. - (natural - room).max(0.) / count).clamp(18., 34.) } else { 34. };

        let mut right = div().flex_1().min_w_0().flex().items_center().justify_end().gap(px(3.)).children(self.render_stage_controls(cx));
        right = right.children(self.render_widget_area("header", window, cx));
        if dock {
            right = right.child(self.render_tabletop_dock_button(cx));
        }
        for (name, title) in tools {
            let active = match name {
                "at-sign" => self.panels.open == Some(super::side_panels::Panel::Mentions),
                "pin" => self.panels.open == Some(super::side_panels::Panel::Pins),
                "bookmark" => self.panels.open == Some(super::side_panels::Panel::Saved),
                "users" => self.members_open,
                _ => false,
            };
            right = right.child(header_button(name, title, active).w(px(button_w)).on_click(cx.listener(move |this, _, window, cx| match name {
                "monitor" => this.open_second_screen(cx),
                "award" => this.open_achievements(cx),
                "at-sign" => this.toggle_panel(super::side_panels::Panel::Mentions, cx),
                "megaphone" => {
                    if let Some((id, name)) = this.channel().map(|c| (c.id.clone(), c.name.clone())) {
                        this.open_follow(id, name, cx);
                    }
                }
                "pin" => this.toggle_panel(super::side_panels::Panel::Pins, cx),
                "bookmark" => this.toggle_panel(super::side_panels::Panel::Saved, cx),
                "users" => {
                    this.members_open = !this.members_open;
                    cx.notify();
                }
                "circle-question-mark" => this.open_help(window, cx),
                "user-plus" => this.open_invite(None, window, cx),
                _ => {}
            })));
        }
        if simple {
            right = right.child(self.render_header_more(cx));
        } else {
            right = right.child(self.render_header_search(window, cx));
            if more_moved {
                right = right.child(self.render_header_more(cx));
            }
        }
        // TeamSpeak 2: the channel name sits in a raised tab on a 26px grey strip (retro.rs).
        let ts = crate::theme::retro_skin() == Some("teamspeak");
        let zombie = crate::theme::active_theme() == "zombie";
        div()
            .relative()
            .h(px(if ts { 26. } else { 48. }))
            .flex_none()
            .pl(px(16.))
            .pr(px(12.))
            .border_b_1()
            .border_color(Theme::line())
            .when(ts, |d| d.pl(px(2.)).pr(px(4.)).bg(gpui::rgb(0xece9d8)).border_color(gpui::rgb(0x919b9c)))
            // zombie.css `.chat-header`: no hairline, hazard tape in its place.
            .when(zombie, |d| d.border_color(gpui::transparent_black()).child(crate::theme::hazard_tape()))
            .when(crate::theme::active_theme() == "dark-academia", |d| d.border_color(gpui::transparent_black()).child(crate::theme::gilt_rule()))
            .when(crate::theme::active_theme() == "minecraft", |d| d.border_b(px(3.)).border_color(gpui::black()).child(crate::theme::mc_header(2400.)))
            .flex()
            .items_center()
            .gap(px(11.))
            // `.big-hash`: #a39fa7 (#747f8d under light).
            .when(!ts, |d| d.child(icon(kind_icon, 20., if crate::theme::active_base() == "light" { gpui::rgb(0x747f8d) } else { gpui::rgb(0xa39fa7) })))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .when(ts, |d| d.h(px(22.)).mt(px(4.)).px(px(10.)).bg(gpui::white()).border_1().border_b_0().border_color(gpui::rgb(0x919b9c)).rounded_t(px(3.)).child(div().absolute().top(px(-1.)).left(px(-1.)).right(px(-1.)).h(px(2.)).bg(gpui::rgb(0xffc83c))))
                    .child(crate::theme::style_title(
                        div()
                            .flex_none()
                            .font_family(DISPLAY_FONT)
                            .text_size(px(16.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::ink())
                            .when(ts, |d| d.font_family("Tahoma").text_size(px(11.)).line_height(px(20.)).font_weight(FontWeight::NORMAL).text_color(gpui::black())),
                        name,
                        false,
                    ))
                    .when(!topic.is_empty(), |d| {
                        // `.channel-heading > span`: the theme's topic rules (uppercase, face, colour).
                        let (up, font, color) = crate::theme::topic_rules();
                        let topic = if up && !ts { crate::i18n::Upper::upper(&topic) } else { topic };
                        d.child(div().flex_none().text_size(px(13.)).line_height(px(17.33)).font_weight(FontWeight(450.)).text_color(Theme::quiet()).when(!ts, |d| d.when_some(font, |d, f| d.font_family(f)).when_some(color, |d, c| d.text_color(c))).when(ts, |d| d.font_family("Tahoma").text_size(px(11.)).line_height(px(20.)).text_color(gpui::rgb(0x555555))).child(topic))
                    }),
            )
            .child(right)
            .into_any_element()
    }

    /// `.header-search-box`: 148×28 (220 while typing), the box's own placeholder names the server; a
    /// search icon, or × to clear and close once there is a query or the panel is open.
    fn render_header_search(&self, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let focused = gpui::Focusable::focus_handle(&self.header_search, cx).is_focused(window);
        let busy = !self.header_search.read(cx).text().is_empty() || self.panels.search.is_some();
        let ink: gpui::Hsla = Theme::ink().into();
        let lavender: gpui::Hsla = Theme::lavender().into();
        div()
            .id("header-search")
            .flex_none()
            .w(px(if focused { 220. } else { 148. }))
            .h(px(28.))
            .pl(px(10.))
            .pr(px(8.))
            .rounded(px(6.))
            .bg(ink.opacity(if focused { 0.10 } else { 0.07 }))
            .border_1()
            .border_color(if focused { lavender.opacity(0.55) } else { Theme::line().into() })
            .flex()
            .items_center()
            .gap(px(4.))
            // The input's own focus outline (2px lavender) inside the box.
            .child(div().flex_1().min_w_0().when(focused, |d| d.rounded(px(2.)).shadow(vec![gpui::BoxShadow { color: lavender.opacity(0.85), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.) }])).child(self.header_search.clone()))
            .child(if busy {
                div()
                    .id("header-search-clear")
                    .flex_none()
                    .cursor_pointer()
                    .child(icon("x", 14., Theme::muted()))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.panels.search.is_some() {
                            this.toggle_search(window, cx);
                        } else {
                            this.header_search.update(cx, |input, cx| input.clear(cx));
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            } else {
                div().flex_none().child(icon("search", 14., Theme::muted())).into_any_element()
            })
            .into_any_element()
    }

    /// chat-header.tsx in a DM: @ (a note in your own chat), "Just you and …", keep-on-top and the
    /// two call buttons, then the narrower tool buttons.
    fn render_dm_header(&self, dm: crate::model::DmConversation, window: &gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mine = dm.user.id == self.me.id;
        let group = dm.group.clone();
        let subtitle = if mine {
            t("header.dmNotes")
        } else if let Some(g) = &group {
            crate::i18n::tc("header.dmGroupMembers", g.members.len() as i64, &[])
        } else {
            // The web's heading shows no topic for a 1:1 DM (chat-header.tsx: only a group or your notes have one).
            String::new()
        };
        // In the call: Call View. A call going on without you: Join Call. Otherwise the two starts.
        let in_call = self.dm_call_here(&dm.channel_id);
        let ongoing = !in_call && self.rooms.get(&dm.channel_id).is_some_and(|p| !p.is_empty()) && self.call.as_ref().is_none_or(|c| c.channel_id != dm.channel_id);
        let labels: Vec<String> = if mine {
            Vec::new()
        } else if group.is_some() {
            // A group: Keep on top, Add, and the icon-only Rename and Leave.
            vec![t(if dm.pinned { "header.pinned" } else { "header.pin" }), t("header.add"), String::new(), String::new()]
        } else if in_call {
            vec![t(if dm.pinned { "header.pinned" } else { "header.pin" }), t("header.callView")]
        } else if ongoing {
            vec![t(if dm.pinned { "header.pinned" } else { "header.pin" }), t("header.joinCall")]
        } else {
            vec![t(if dm.pinned { "header.pinned" } else { "header.pin" }), t("header.startCall"), t("header.videoCall")]
        };
        // Chrome's flexbox outcome in the redesigned 48px row (numbers measured in Chrome): the
        // heading keeps its width (flex 0 0 auto); the actions take what is left and shrink inside
        // in proportion to their natural widths: the call buttons (8 apart) down to their longest
        // words, the tools from 34 down to their 18px icons; the search box keeps 148. What still
        // does not fit spills to the left over the heading.
        let measure = |text: &str, weight: FontWeight| ui::text_width(window, text, weight, 13.);
        let chrome = 2. + 26. + 15. + 6.;
        let name = if mine { String::new() } else { dm.user.name().to_string() };
        let name_natural = if name.is_empty() { px(0.) } else { ui::text_width_in(window, DISPLAY_FONT, &name, FontWeight::SEMIBOLD, 16.) };
        let topic_w = ui::text_width(window, &subtitle, FontWeight(450.), 13.);
        let mut natural = Vec::new();
        let mut least = Vec::new();
        for label in &labels {
            if label.is_empty() {
                // An icon alone: padding, border and the icon, no gap.
                natural.push(px(2. + 26. + 15.));
                least.push(px(2. + 26. + 15.));
                continue;
            }
            natural.push(measure(label, FontWeight::BOLD) + px(chrome));
            let longest = label.split_whitespace().map(|w| measure(w, FontWeight::BOLD)).fold(px(0.), |a, b| a.max(b));
            least.push(longest + px(chrome));
        }
        let gaps = px(8. * labels.len().saturating_sub(1) as f32);
        let calls_natural = natural.iter().fold(px(0.), |a, b| a + *b) + gaps;
        let calls_least = least.iter().fold(px(0.), |a, b| a + *b) + gaps;
        let heading = name_natural + px(if name.is_empty() || subtitle.is_empty() { 0. } else { 14. }) + topic_w + self.e2ee_badge_width(window, &dm.channel_id);
        let content = self.chat_panel_width(window) - px(2.) - px(16.) - px(12.);
        let room = (content - px(22.) - px(11.) - heading - px(11.)).max(px(0.));
        // 2nd Screen, Mentions, Pins, Saved, Achievements (module on), the member list (not in your
        // notes), Help.
        let achievements = !self.me.disabled_modules.iter().any(|m| m == "achievements");
        let tool_count = 5 + usize::from(achievements) + usize::from(!mine);
        let has_calls = !labels.is_empty();
        let items = tool_count + usize::from(has_calls) + 1;
        let mut wants = Vec::new();
        let mut floors = Vec::new();
        if has_calls {
            wants.push(calls_natural);
            // The call buttons keep their natural widths (flex-shrink 0 in the web's header): what
            // does not fit spills left over the heading.
            floors.push(calls_natural);
        }
        for _ in 0..tool_count {
            wants.push(px(34.));
            floors.push(px(18.));
        }
        let inside = ui::css_shrink(&wants, &floors, room - px(148.) - px(3. * (items - 1) as f32));
        let tool_w = *inside.last().unwrap_or(&px(34.));
        let calls_w = if has_calls { inside[0] } else { px(0.) };
        let widths: Vec<gpui::Pixels> = std::iter::once(px(0.)).chain(ui::css_shrink(&natural, &least, calls_w - gaps)).collect();
        let call_button = |id: &'static str, glyph: &'static str, label: String, width: gpui::Pixels| {
            div()
                .id(id)
                .flex_none()
                .w(width)
                .px(px(13.))
                .py(px(7.))
                .rounded(px(10.))
                .bg(gpui::rgba(0x1a1628d1))
                .border_1()
                .border_color(Theme::line())
                .flex()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(Theme::lavender_soft()))
                .text_size(px(13.))
                .line_height(px(19.5))
                .font_weight(FontWeight::BOLD)
                .text_color(Theme::ink())
                .child({
                    // Inside a narrowed button Chrome shrinks the icon and the words together, in
                    // proportion to their widths (the icon too: an svg may shrink), then wraps.
                    let room = f32::from(width) - 28. - 6.;
                    let text = if label.is_empty() { 0. } else { f32::from(measure(&label, FontWeight::BOLD)) };
                    let over = (15. + text - room).max(0.);
                    let glyph_w = if label.is_empty() || over <= 0. { 15. } else { (15. - over * 15. / (15. + text)).max(0.) };
                    let text_w = if over <= 0. { text } else { room - glyph_w };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(glyph, glyph_w, Theme::ink()))
                        // A hair of slack: GPUI's line breaking must keep what fits in Chrome on one line.
                        .when(!label.is_empty(), |d| d.child(div().flex_none().w(px(text_w + 1.5)).text_center().when(over <= 0., |d| d.whitespace_nowrap()).child(label)))
                })
        };
        let mut tools: Vec<(&'static str, &'static str)> = vec![("monitor", "tb.header.secondScreen"), ("at-sign", "header.mentions"), ("pin", "header.pinnedMessages"), ("bookmark", "header.savedMessages")];
        if achievements {
            tools.push(("award", "header.achievements"));
        }
        if !mine {
            tools.push(("users", "header.toggleMemberList"));
        }
        tools.push(("circle-question-mark", "help.title"));
        let mut right = div().flex_1().min_w_0().flex().items_center().justify_end().gap(px(3.));
        right = right.when(!mine, |right| right.child({

                let (pinned, pin_channel) = (dm.pinned, dm.channel_id.clone());
                let is_group = group.is_some();
                let d = div().flex_none().flex().items_center().gap(px(8.)).child(
                    call_button("dm-pin", "arrow-up-to-line", labels[0].clone(), widths[1])
                        .tooltip(ui::tooltip(t(match (is_group, pinned) {
                            (true, true) => "header.unpinGroup",
                            (true, false) => "header.pinGroup",
                            (false, true) => "header.unpinConversation",
                            (false, false) => "header.pinConversation",
                        })))
                        .on_click(cx.listener(move |this, _, _, cx| this.pin_dm(pin_channel.clone(), !pinned, cx))),
                );
                let room = dm.channel_id.clone();
                if is_group {
                    let (add, rename, leave) = (room.clone(), room.clone(), room);
                    d.child(call_button("dm-group-add", "user-plus", labels[1].clone(), widths[2]).tooltip(ui::tooltip(t("header.addFriendsToGroup"))).on_click(cx.listener(move |this, _, window, cx| this.open_group_dialog(Some(add.clone()), window, cx))))
                        .child(call_button("dm-group-rename", "pencil", String::new(), widths[3]).tooltip(ui::tooltip(t("header.renameGroup"))).on_click(cx.listener(move |this, _, window, cx| this.rename_group(rename.clone(), window, cx))))
                        .child(call_button("dm-group-leave", "log-out", String::new(), widths[4]).tooltip(ui::tooltip(t("header.leaveGroup"))).on_click(cx.listener(move |this, _, _, cx| this.confirm_leave_group(leave.clone(), cx))))
                } else if in_call {
                    d.child(call_button("dm-callview", "maximize-2", labels[1].clone(), widths[2]).tooltip(ui::tooltip(t("header.openFullCallView"))).on_click(cx.listener(move |this, _, window, cx| this.open_stage(room.clone(), window, cx))))
                } else if ongoing {
                    // `.dm-join-call-btn`: green.
                    d.child(
                        call_button("dm-join", "phone-call", labels[1].clone(), widths[2])
                            .bg(gpui::rgb(0x22c55e))
                            .border_color(gpui::rgb(0x22c55e))
                            .hover(|s| s.bg(gpui::rgb(0x16a34a)))
                            .tooltip(ui::tooltip(t("header.joinOngoingCall")))
                            .on_click(cx.listener(move |this, _, _, cx| this.join_dm_room(room.clone(), cx))),
                    )
                } else {
                    let video_room = room.clone();
                    d.child(call_button("dm-call", "phone-call", labels[1].clone(), widths[2]).tooltip(ui::tooltip(t("header.startVoiceCall"))).on_click(cx.listener(move |this, _, _, cx| this.start_dm_call(room.clone(), false, cx))))
                        .child(call_button("dm-video", "video", labels[2].clone(), widths[3]).tooltip(ui::tooltip(t("header.startVideoCall"))).on_click(cx.listener(move |this, _, _, cx| this.start_dm_call(video_room.clone(), true, cx))))
                }
            }));
        for (name, title) in tools {
            let active = match name {
                "at-sign" => self.panels.open == Some(super::side_panels::Panel::Mentions),
                "pin" => self.panels.open == Some(super::side_panels::Panel::Pins),
                "bookmark" => self.panels.open == Some(super::side_panels::Panel::Saved),
                "users" => self.members_open,
                _ => false,
            };
            right = right.child(header_button(name, title, active).w(tool_w).on_click(cx.listener(move |this, _, window, cx| match name {
                "monitor" => this.open_second_screen(cx),
                "award" => this.open_achievements(cx),
                "at-sign" => this.toggle_panel(super::side_panels::Panel::Mentions, cx),
                "pin" => this.toggle_panel(super::side_panels::Panel::Pins, cx),
                "bookmark" => this.toggle_panel(super::side_panels::Panel::Saved, cx),
                "users" => {
                    this.members_open = !this.members_open;
                    cx.notify();
                }
                "circle-question-mark" => this.open_help(window, cx),
                _ => {}
            })));
        }
        right = right.child(self.render_header_search(window, cx));
        // The other person's picture in the hash's place (your notes keep the note icon).
        let face: AnyElement = if mine {
            icon("sticky-note", 20., gpui::rgb(0xa39fa7)).into_any_element()
        } else if group.is_some() {
            icon("users", 20., gpui::rgb(0xa39fa7)).into_any_element()
        } else {
            ui::avatar(self.picture(&dm.user.avatar_url), &dm.user.avatar, &dm.user.color, dm.user.name(), 22.)
        };
        div()
            .h(px(48.))
            .flex_none()
            .pl(px(16.))
            .pr(px(12.))
            .border_b_1()
            .border_color(Theme::line())
            .flex()
            .items_center()
            .gap(px(11.))
            .child(div().flex_none().size(px(22.)).flex().items_center().justify_center().child(face))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .when(!name.is_empty(), |d| {
                        d.child(div().flex_none().whitespace_nowrap().font_family(DISPLAY_FONT).text_size(px(16.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child(name.clone()))
                    })
                    .when(!subtitle.is_empty(), |d| d.child(div().flex_none().whitespace_nowrap().text_size(px(13.)).line_height(px(17.33)).font_weight(FontWeight(450.)).text_color(Theme::quiet()).child(subtitle.clone())))
                    .children(self.render_e2ee_badge(&dm.channel_id, cx).map(|b| div().ml(px(if subtitle.is_empty() { -6. } else { 0. })).child(b))),
            )
            .child(right)
    }

    fn render_messages(&self, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        // emojiMap: the last opened server's custom emoji (the web keeps them while in DMs too).
        crate::markdown::set_emojis(
            self.server_id
                .as_ref()
                .and_then(|s| self.emojis.get(s))
                .map(|list| list.iter().map(|e| (e.name.clone(), self.client.absolute(&e.url))).collect::<Vec<_>>())
                .unwrap_or_default(),
        );
        crate::markdown::set_channels(
            self.server()
                .map(|s| s.channels.iter().map(|c| (c.name.clone(), c.id.clone())).collect::<Vec<_>>())
                .unwrap_or_default(),
        );
        let loading = self.channel_id.as_ref().is_some_and(|c| self.loading.contains(c) && !self.messages.contains_key(c));
        if loading {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(Theme::muted())
                .child("Loading messages…")
                .into_any_element();
        }
        // Appearance → Customize → Chat backdrop.
        let backdrop = crate::theme::load_customize().backdrop;
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when(crate::theme::retro_skin() == Some("winamp"), |d| d.bg(gpui::black()).mx(px(6.)).mt(px(4.)).border_1().border_color(gpui::rgb(0x0a0a10)))
            .when(backdrop == "aurora", |d| {
                let lav = gpui::Hsla::from(Theme::lavender());
                let css = format!(
                    "radial-gradient(circle at 82% 8%, {}, rgba(0, 0, 0, 0) 38%), radial-gradient(circle at 12% 88%, rgba(66, 211, 155, 0.17), rgba(0, 0, 0, 0) 36%), linear-gradient(135deg, {}, rgba(61, 186, 140, 0.05))",
                    rgba_css(lav.opacity(0.22)),
                    rgba_css(lav.opacity(0.06))
                );
                d.child(ui::css_background(ui::css_static(css), 0.))
            })
            .when(backdrop == "dots", |d| {
                let dot = gpui::Hsla::from(Theme::muted()).opacity(0.2);
                d.child(
                    gpui::canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let mut y = bounds.top() + px(9.);
                            while y < bounds.bottom() {
                                let mut x = bounds.left() + px(9.);
                                while x < bounds.right() {
                                    window.paint_quad(gpui::fill(gpui::Bounds::new(gpui::point(x - px(0.7), y - px(0.7)), gpui::size(px(1.4), px(1.4))), dot).corner_radii(px(0.7)));
                                    x += px(18.);
                                }
                                y += px(18.);
                            }
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
            })
            // Where link players may show (drawn first, so they know it before the rows do).
            .children(self.players_area())
            .map(|d| {
                // Nothing said here yet: the intro on its own (message-list.tsx shows it whenever the
                // start of the history is loaded).
                let empty = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).is_some_and(|l| l.is_empty());
                match self.channel_id.clone().filter(|_| empty) {
                    Some(channel_id) => d.child(div().flex_1().child(self.render_intro(&channel_id, self.row_left(window), cx))),
                    None => d.child(list(self.list.current(), cx.processor(|this, ix: usize, window, cx| this.render_message(ix, window, cx))).flex_1()),
                }
            })
            .children(self.render_unread_bar(cx))
            .into_any_element()
    }

    fn render_message(&mut self, ix: usize, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let (row_left, row_right) = (self.row_left(window), self.row_right(window));
        // TeamSpeak 2 shows the chat as IRC lines: "<17:06> Name:" over the text (retro.rs).
        let irc = crate::theme::retro_skin() == Some("teamspeak");
        // msn.css: "(17:19) Alice says:" over the text, indented 12px, 12px black.
        let msn = crate::theme::retro_skin() == Some("msn");
        // Classic Winamp: playlist-style lines, white names and bracketed green times.
        let wa = crate::theme::retro_skin() == Some("winamp");
        let Some(list) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)) else {
            return div().into_any_element();
        };
        let Some(message) = list.get(ix) else { return div().into_any_element() };
        let prev = ix.checked_sub(1).and_then(|i| list.get(i));
        let day = day_label(prev, message);
        let continuation = day.is_none() && prev.is_some_and(|p| continues(p, message));
        let mentions_me = super::mentions(&message.text, &self.me.username);
        let author = message.user_id.as_ref().and_then(|id| self.member(id));
        // In a DM the author is one of its two people: their current name and picture.
        let dm_author = message.user_id.as_ref().and_then(|id| {
            let dm = self.channel_id.as_ref().and_then(|c| self.dm(c))?;
            if *id == dm.user.id { Some(dm.user.clone()) } else if *id == self.me.id { Some(self.me.clone()) } else { None }
        });

        let mut body = div().flex_1().min_w_0().flex().flex_col();
        if let Some(command) = &message.command_text {
            // `.command-invocation`: 18px line plus 2px under it.
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .pb(px(2.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(Theme::muted())
                    .child(div().text_color(Theme::lavender()).child("↩"))
                    .child(div().font_weight(FontWeight::MEDIUM).child(message.command_by.clone().unwrap_or_else(|| t("message.someone"))))
                    .child(t("message.commandUsed"))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .rounded(px(5.))
                            .font_family(MONO_FONT)
                            .text_size(px(11.5))
                            .line_height(px(17.25))
                            .child(command.clone()),
                    ),
            );
        }
        if let Some(reply) = &message.reply_preview {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pb(px(2.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(Theme::muted())
                    .child(div().text_color(Theme::lavender()).child("↩"))
                    .child(div().font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(reply.author.clone()))
                    // `.reply-snippet`: one line, at most 340px, at 85%.
                    .child(div().min_w_0().max_w(px(340.)).truncate().opacity(0.85).child(reply.text.clone())),
            );
        }
        if !continuation {
            // roleColorFor: the colour of their highest role here that has one.
            let held = |m: &crate::model::Member, server: &crate::model::Server| -> Vec<String> {
                m.role_ids.get(&server.id).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
            };
            let top_role = |want_icon: bool| -> Option<crate::model::Role> {
                let (m, server) = (author?, self.server()?);
                let ids = held(m, server);
                server
                    .roles
                    .iter()
                    .filter(|r| ids.contains(&r.id) && (!want_icon || r.icon.as_deref().is_some_and(|i| !i.is_empty())))
                    .max_by_key(|r| r.position)
                    .cloned()
            };
            let name_color: gpui::Hsla = top_role(false)
                .and_then(|r| crate::theme::css_color(&r.color))
                .unwrap_or_else(|| Theme::ink().into());
            // /ic: a message spoken in character shows the character's name in its colour.
            let ic = message.payload.as_ref().and_then(|p| p.get("ic")).filter(|v| v["name"].as_str().is_some_and(|n| !n.is_empty()));
            let name_color: gpui::Hsla = ic.and_then(|v| v["color"].as_str()).and_then(crate::theme::css_color).unwrap_or(name_color);
            let name_color: gpui::Hsla = if wa { gpui::white() } else { name_color };
            let role_icon = top_role(true).and_then(|r| r.icon);
            // A Discord post's tag, a followed channel's NEWS, or BOT.
            let payload = message.payload.as_ref();
            let tag: Option<(String, gpui::Hsla, gpui::Hsla)> =
                if payload.and_then(|p| p.pointer("/bridge/platform")).and_then(|v| v.as_str()) == Some("discord") {
                    Some(("DISCORD".into(), gpui::rgb(0x5865f2).into(), gpui::white()))
                } else if payload.and_then(|p| p.get("followedFrom")).is_some_and(|v| !v.is_null()) {
                    Some((t("message.followedTag"), Theme::lavender().into(), Theme::lavender_light().into()))
                } else if message.bot {
                    Some(("BOT".into(), Theme::lavender_soft().into(), Theme::lavender_light().into()))
                } else {
                    None
                };
            // `.clickable-name` when they are someone we know.
            let name_target = message
                .user_id
                .clone()
                .filter(|id| author.is_some() || dm_author.is_some() || *id == self.me.id)
                .map(|id| (id, super::profile_card::spot()));
            let account_name = author
                .map(|a| a.name().to_string())
                .or(dm_author.as_ref().map(|u| u.name().to_string()))
                .unwrap_or_else(|| message.author.clone());
            let ic_name = ic.and_then(|v| v["name"].as_str()).map(str::to_string);
            let display = ic_name.clone().unwrap_or_else(|| account_name.clone());
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(irc, |d| d.gap(px(3.)).child(div().text_size(px(11.)).line_height(px(18.)).text_color(gpui::rgb(0x555555)).child(format!("<{}>", model::client_time(&message.created_at)))))
                    .when(msn, |d| d.gap(px(4.)).child(div().text_size(px(12.)).line_height(px(18.)).text_color(gpui::rgb(0x595959)).child(format!("({})", model::client_time(&message.created_at)))))
                    .child(
                        // The name's line is 24px; a styled name's own box can be taller and hangs over it.
                        div()
                            .id(SharedString::from(format!("nm-{}", message.id)))
                            .relative()
                            .when_some(name_target.clone(), |d, (id, spot)| {
                                let menu_id = id.clone();
                                d.cursor_pointer()
                                    .child(super::profile_card::track(&spot))
                                    .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.open_user_menu(menu_id.clone(), e.position, cx);
                                    }))
                                    .on_click(cx.listener(move |this, _, window, cx| this.open_profile(&id, spot.get(), window, cx)))
                            })
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(name_color)
                            .when(irc, |d| d.h(px(18.)).text_size(px(11.)).line_height(px(18.)))
                            .when(msn, |d| d.h(px(18.)).text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::NORMAL))
                            .child({
                                let style = message.user_id.as_ref().filter(|_| ic_name.is_none()).and_then(|id| self.name_style(id));
                                crate::names::styled_name(&display, style.as_ref(), if irc { 11. } else if msn { 12. } else { 16. }, if msn { FontWeight::NORMAL } else { FontWeight::BOLD }, if irc { gpui::rgb(0x0a246a).into() } else if msn { gpui::rgb(0x595959).into() } else { name_color }, window, cx)
                            }),
                    )
                    .when(irc, |d| d.child(div().text_size(px(11.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(gpui::rgb(0x0a246a)).child(":")))
                    .when(msn, |d| d.child(div().text_size(px(12.)).line_height(px(18.)).text_color(gpui::rgb(0x595959)).child("says:")))
                    // `.bot-tag` IC and the account's own name beside the character's.
                    .when(ic_name.is_some(), |d| {
                        d.child(div().px(px(5.)).py(px(3.)).rounded(px(4.)).bg(Theme::lavender_soft()).text_color(Theme::lavender_light()).text_size(px(8.)).line_height(px(12.)).font_weight(FontWeight::BLACK).child("IC"))
                            .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(gpui::Hsla::from(Theme::ink()).opacity(0.6)).child(format!("({account_name})")))
                    })
                    // RoleIcon: the top role with an icon, 16px, 4px further in.
                    .when_some(role_icon, |d, icon| {
                        let glyph = if icon.starts_with("http") || icon.starts_with('/') {
                            gpui::img(self.client.absolute(&icon)).size(px(16.)).object_fit(ObjectFit::Contain).into_any_element()
                        } else {
                            div().text_size(px(14.)).line_height(px(14.)).child(icon).into_any_element()
                        };
                        d.child(div().ml(px(4.)).size(px(16.)).flex().items_center().justify_center().child(glyph))
                    })
                    // `.owner-crown`: the server owner gets a small amber crown (not in DMs).
                    .when(!self.home && message.user_id.is_some() && self.server().and_then(|s| s.owner_id.as_deref()) == message.user_id.as_deref(), |d| {
                        d.child(div().flex().items_center().child(ui::icon("crown", 13., gpui::rgb(0xf59e0b))))
                    })
                    // PrideBadges mini, 1px low in the meta line.
                    .children(author.and_then(|a| super::profile_editor::pride_mini(&a.pride_badges, window.scale_factor())).map(|b| div().mt(px(2.)).child(b)))
                    .when_some(tag, |d, (label, bg, fg)| {
                        d.child(
                            div()
                                .px(px(5.))
                                .py(px(3.))
                                .rounded(px(4.))
                                .bg(bg)
                                .text_color(fg)
                                .text_size(px(8.))
                                .line_height(px(12.))
                                .font_weight(FontWeight::BLACK)
                                .child(label),
                        )
                    })
                    // `.tts-tag`: sent with /tts (read aloud to the channel).
                    .when(payload.and_then(|p| p.get("tts")).is_some_and(|v| !v.is_null() && v.as_bool() != Some(false) && v.as_str() != Some("") && v.as_i64() != Some(0)), |d| {
                        let lav: gpui::Hsla = Theme::lavender().into();
                        d.child(
                            div()
                                .id(SharedString::from(format!("tts-{}", message.id)))
                                .flex()
                                .items_center()
                                .gap(px(3.))
                                .px(px(5.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(lav.opacity(0.14))
                                .text_color(lav)
                                .text_size(px(8.))
                                .line_height(px(12.))
                                .font_weight(FontWeight::BLACK)
                                .tooltip(ui::tooltip(t("message.ttsNotice")))
                                .child(ui::icon("volume-2", 12., lav))
                                .child("TTS"),
                        )
                    })
                    // `.silent-tag`: sent with @silent (nobody was notified).
                    .when(payload.and_then(|p| p.get("silent")).is_some_and(|v| !v.is_null() && v.as_bool() != Some(false) && v.as_str() != Some("") && v.as_i64() != Some(0)), |d| {
                        d.child(div().id(SharedString::from(format!("silent-{}", message.id))).flex().items_center().tooltip(ui::tooltip(t("message.silentNotice"))).child(ui::icon("bell-off", 12., Theme::ink())))
                    })
                    .when(!irc && !msn, |d| d.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(if wa { gpui::Hsla::from(gpui::rgb(0x00a000)) } else { Theme::muted().into() })
                            .child(if wa { format!("[{}]", model::client_time(&message.created_at)) } else { model::client_time(&message.created_at) }),
                    ))
                    // `.edited-tag`, beside the time.
                    .when(message.edited_at.is_some(), |d| {
                        d.child(self.edited_tag(&message.id, cx))
                    }),
            );
        }
        let editing = self.editing.as_ref().filter(|(id, _, _)| *id == message.id).map(|(_, editor, _)| editor.clone());
        if let Some(editor) = editing {
            // message-parts.tsx: the text in a textarea in its place, and the hint under it.
            body = body.child(
                div()
                    .mt(px(1.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(Theme::paper())
                    .border_1()
                    .border_color(Theme::line())
                    // The focus ring: `box-shadow: 0 0 0 3px` lavender at 32%.
                    .shadow(vec![gpui::BoxShadow { color: gpui::Hsla::from(Theme::lavender()).opacity(0.32), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(3.) }])
                    .child(editor),
            );
            body = body.child(div().mt(px(3.)).text_size(px(11.)).line_height(px(16.5)).text_color(Theme::muted()).child(t("chat.edit.hint")));
        } else if let Some(card) = self.render_forwarded(message, self.text_column_width(window), window, cx) {
            body = body.child(card);
        } else if !message.text.is_empty()
            && (message.kind.as_deref() == Some("ai") || !super::cards::replaces_text(message))
            // A message that is only a picture's link shows just the picture.
            && !(crate::markdown::is_image_url(message.text.trim()) && !message.text.trim().contains(char::is_whitespace))
        {
            let revealed = self.revealed.contains(&message.id);
            let weak = cx.weak_entity();
            let id = message.id.clone();
            let on_spoiler: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| {
                weak.update(cx, |this, cx| this.reveal(id.clone(), cx)).ok();
            });
            // An /ask answer sits inside its card, 30px narrower (the card's padding and edges).
            let in_ai = message.kind.as_deref() == Some("ai");
            let text_width = self.text_column_width(window) - if in_ai { px(32.) } else { px(0.) };
            // Message paragraphs have a 1px top margin.
            // `--chat-font-size` (Settings → Accessibility), with the paragraph's 1.55 leading.
            let chat_font = if irc || msn { 12. } else if wa { 13. } else { self.access.chat_font_size as f32 };
            let text = div()
                .pt(px(1.))
                .text_size(px(chat_font))
                .line_height(px(if msn { 16.8 } else { chat_font * 1.55 }))
                .text_color(Theme::ink())
                .when(msn, |d| d.pl(px(12.)).text_color(gpui::black()))
                .child({
                    let (font, size) = rich::ui_font(chat_font);
                    let weak = cx.weak_entity();
                    let on_channel: Rc<dyn Fn(String, &mut App)> = Rc::new(move |id, cx| {
                        weak.update(cx, |this, cx| this.open_channel(id, cx)).ok();
                    });
                    let wrap = rich::Wrap { on_channel: Some(on_channel), window, width: text_width, font, size };
                    if message.e2ee.as_deref() == Some("undecryptable") {
                        // `.inline-flex gap-1.5 text-xs italic text-muted py-0.5` with the lock at 75%.
                        div().flex().items_center().gap(px(6.)).py(px(2.)).text_size(px(12.)).line_height(px(18.)).italic().text_color(Theme::muted()).child(ui::icon("lock", 12., gpui::Hsla::from(Theme::muted()).opacity(0.75))).child(message.text.clone()).into_any_element()
                    } else {
                        rich::message_body(&message.id, &message.text, &self.me.username, revealed, on_spoiler, Some(&wrap)).into_any_element()
                    }
                });
            body = body.child(if in_ai { self.render_ai_card(message, text.into_any_element()) } else { text.into_any_element() });
            if message.edited_at.is_some() && continuation {
                body = body.child(self.edited_tag(&message.id, cx));
            }
        }
        if let Some(translation) = self.render_translation(&message.id, cx) {
            let chat_font = self.access.chat_font_size as f32;
            body = body.child(div().text_size(px(chat_font)).line_height(px(chat_font * 1.55)).text_color(Theme::ink()).child(translation));
        }
        if let Some(card) = self.render_poll(message, f32::from(self.text_column_width(window)), window, cx) {
            body = body.child(card);
        }
        if let Some(card) = self.render_game(message, f32::from(self.text_column_width(window)), window, cx) {
            body = body.child(card);
        }
        if let Some(card) = self.render_listen_card(message, f32::from(self.text_column_width(window)), cx).or_else(|| self.render_play_card(message, f32::from(self.text_column_width(window)), cx)) {
            body = body.child(card);
        }
        if let Some(card) = self.render_voice(message, f32::from(self.text_column_width(window)), window, cx) {
            body = body.child(card);
        }
        if let Some(card) = self.render_music_card(message, f32::from(self.text_column_width(window)), window, cx) {
            body = body.child(card);
        }
        if let Some(card) = self.render_card(message, window, cx) {
            body = body.child(card);
        }
        if message.kind.as_deref() == Some("lyricsnow")
            && let Some(card) = self.render_lyrics_card(message, self.text_column_width(window), window, cx)
        {
            body = body.child(card);
        }
        if message.kind.as_deref() == Some("dnd")
            && let Some(card) = self.render_roll_card(message, cx)
        {
            body = body.child(card);
        }
        if message.kind.as_deref() == Some("dnd")
            && let Some(card) = self.render_dnd_card(message, f32::from(self.text_column_width(window)), cx)
        {
            body = body.child(card);
        }
        if message.kind.as_deref() == Some("dnd")
            && let Some(card) = self.render_dnd_roll(message, cx)
        {
            body = body.child(card);
        }
        // `.bot-action`: a bot's link as a small button.
        if let Some(link) = message.link.clone().filter(|l| !l.is_empty()) {
            let paper = gpui::Rgba::from(Theme::paper());
            let light = 0.2126 * paper.r + 0.7152 * paper.g + 0.0722 * paper.b > 0.5;
            let accent_hi = if light { crate::theme::mix(Theme::lavender(), 0.8, gpui::black()) } else { crate::theme::mix(Theme::lavender(), 0.6, gpui::white()) };
            let lavender: gpui::Hsla = Theme::lavender().into();
            body = body.child(
                div().flex().child(
                    div()
                        .id(SharedString::from(format!("bot-action-{}", message.id)))
                        .mt(px(9.))
                        .px(px(11.))
                        .py(px(8.))
                        .rounded(px(9.))
                        .bg(Theme::lavender_soft())
                        .border_1()
                        .border_color(lavender.opacity(0.35))
                        .hover(move |s| s.border_color(lavender))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(10.))
                        .line_height(px(15.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(accent_hi)
                        .cursor_pointer()
                        .child(message.action_label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| "Open".into()))
                        .child("↗")
                        .on_click(move |_, _, cx| cx.open_url(&link)),
                ),
            );
        }
        let column = f32::from(self.text_column_width(window));
        // message-row.tsx: the body (with its link previews), then invite cards, then attachments.
        if !matches!(message.kind.as_deref(), Some("play" | "listen" | "jam")) {
            body = body.children(self.render_link_extras(message, column, window, cx));
        }
        body = body.children(self.render_invite_cards(message, column, cx));
        body = body.children(self.render_theme_share(message, column, cx));
        body = body.children(self.render_attachments(message, column, window, cx));
        if !message.reactions.is_empty() {
            body = body.child(self.render_reactions(message, cx));
        }
        body = body.children(self.render_thread_link(message, cx));

        // teamspeak.css: 20px avatars with 2px corners; winamp.css: square ones.
        let skin = crate::theme::retro_skin();
        let av = if skin == Some("teamspeak") { 20. } else { 36. };
        let gutter: AnyElement = if continuation {
            div().w(px(av)).flex_none().into_any_element()
        } else {
            let picture = author
                .and_then(|a| a.picture())
                .map(str::to_string)
                .or(dm_author.as_ref().and_then(|u| u.avatar_url.clone()))
                .or(message.avatar_url.clone());
            // /ic: the character's portrait takes the avatar's place.
            let picture = message.payload.as_ref().and_then(|p| p.pointer("/ic/portraitUrl")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string).or(picture);
            let face = if message.bot {
                // `.bot-avatar`: the bot's glyph on the soft accent, light accent text.
                div()
                    .size(px(36.))
                    .flex_none()
                    .rounded_full()
                    .bg(Theme::lavender_soft())
                    .text_color(Theme::lavender_light())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(message.avatar.clone())
                    .into_any_element()
            } else {
                let glyph = author.map(|a| a.avatar.clone()).or(dm_author.as_ref().map(|u| u.avatar.clone())).unwrap_or(message.avatar.clone());
                let color = author.map(|a| a.color.clone()).or(dm_author.as_ref().map(|u| u.color.clone())).unwrap_or(message.color.clone());
                let frame = message.user_id.as_ref().map(|id| self.avatar_frame(id)).unwrap_or_default();
                match skin {
                    Some(s @ ("winamp" | "teamspeak")) => crate::cosmetics::decorate(super::members::retro::square_picture(picture.map(|p| self.client.absolute(&p)), &glyph, &color, &message.author, av, if s == "winamp" { 14. } else { 10. }, if s == "winamp" { 0. } else { 2. }), &frame, av),
                    _ => crate::cosmetics::decorate(ui::avatar(picture.map(|p| self.client.absolute(&p)), &glyph, &color, &message.author, 36.), &frame, 36.),
                }
            };
            // The avatar opens their card too.
            match message.user_id.clone().filter(|id| author.is_some() || dm_author.is_some() || *id == self.me.id) {
                Some(id) => {
                    let spot = super::profile_card::spot();
                    div()
                        .id(SharedString::from(format!("av-{}", message.id)))
                        .relative()
                        .flex_none()
                        .cursor_pointer()
                        .child(face)
                        .child(super::profile_card::track(&spot))
                        .on_mouse_down(gpui::MouseButton::Right, {
                            let id = id.clone();
                            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.open_user_menu(id.clone(), e.position, cx);
                            })
                        })
                        .on_click(cx.listener(move |this, _, window, cx| this.open_profile(&id, spot.get(), window, cx)))
                        .into_any_element()
                }
                None => div().flex_none().child(face).into_any_element(),
            }
        };
        // msn.css: no avatar column in a conversation window.
        let gutter: AnyElement = if msn { div().w(px(0.)).into_any_element() } else { gutter };

        // `article.message`: 1px margins; 7px padding at a group start, 1px on a continuation; a new
        // day is a 40px top margin with the label drawn in it; the list adds 36px above the first
        // message and 8px below the last.
        let last = ix + 1 == list.len();
        // Appearance → Customize → Message spacing: compact 5px, cozy 7px, roomy 15px.
        let spacing = crate::theme::load_customize().spacing;
        // Simple (easy.css): every message, continuations too, gets 10px above and below.
        let pad = if self.simple() { 10. } else if continuation { 1. } else if spacing == "compact" { 5. } else if spacing == "roomy" { 15. } else { 7. };
        // The list's padding and the article's margin sit outside the card that lights up on hover.
        let group = SharedString::from(format!("msg-{}", message.id));
        // Development: HOFFLE_DEV_HOVER=1 draws the last message as hovered (screenshots get no mouse).
        let forced = last && std::env::var_os("HOFFLE_DEV_HOVER").is_some();
        let article = div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .w_full()
            .px(px(10.))
            .py(px(pad))
            .rounded(px(14.))
            .flex()
            .gap(px(13.))
            .hover(|s| s.bg(Theme::card()))
            .when(forced, |d| d.bg(Theme::card()))
            // `.jump-flash`: a blue edge and a fading blue wash after a jump.
            .when_some(self.flash_color(&message.id), |d, wash| d.bg(wash).border_l(px(3.)).border_color(gpui::rgb(0x5865f2)))
            .when(mentions_me, |d| d.bg(gpui::rgba(0xa78bfa14)).border_l_2().border_color(Theme::lavender()))
            .child(gutter)
            .child(body)
            .child(self.render_actions(message, &group, forced, cx))
            .on_mouse_down(gpui::MouseButton::Right, {
                let id = message.id.clone();
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    // A bot's own menu first (bot-menu.tsx), else the message menu.
                    this.message_right_click(id.clone(), event.position, cx);
                })
            });
        // `.system-message` (pins, people joining or leaving a group) and the Nudge / winkie lines
        // take the article's place.
        let line = super::system_message::nudge_or_wink(message);
        let system = line.is_some() || message.kind.as_deref().is_some_and(|k| k.starts_with("system-"));
        let article: AnyElement = if line.is_some() {
            self.render_nudge_line(message, cx)
        } else if system {
            self.render_system_message(message, window, cx)
        } else {
            article.into_any_element()
        };
        // Articles have 8px side margins; a system line has none.
        let side = if system { 18. } else { 10. };
        let row = div()
            .w_full()
            .pl(px(row_left - side))
            .pr(px(row_right - side))
            .child(article);
        let gap = |h: f32| div().flex_none().h(px(h));
        let mut column = div().w_full().flex().flex_col();
        let channel_id = self.channel_id.clone().unwrap_or_default();
        let has_more = self.has_more.get(&channel_id).copied().unwrap_or(true);
        if ix == 0 && !has_more {
            column = column.child(self.render_intro(&channel_id, row_left, cx));
            // With no day line under it, the first message's card starts 32px under the pill.
            if day.is_none() {
                column = column.child(gap(25.));
            }
        } else if ix == 0 {
            // `.messages` padding-top.
            column = column.child(gap(36.));
        }
        if self.new_from.get(&channel_id).is_some_and(|&n| n > 0 && ix + n == list.len()) {
            column = column.child(new_divider(row_left, row_right));
        }
        // Articles have 1px margins that collapse into one between neighbours; a new day's article
        // has 40px instead, with the date drawn 32px above it (refresh.css `[data-day]::before`):
        // a 20px line, the rules running in from each edge to 96px short of the middle.
        if let Some(label) = day {
            let width = f32::from(self.chat_panel_width(window)) - 2. - row_left - row_right;
            let rule = (width / 2. - 96.).max(0.);
            column = column.child(
                div().h(px(40.)).pt(px(8.)).pl(px(row_left)).pr(px(row_right)).child(
                    div()
                        .relative()
                        .h(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().absolute().left_0().top(px(9.5)).w(px(rule)).h(px(1.)).bg(Theme::line()))
                        .child(div().absolute().right_0().top(px(9.5)).w(px(rule)).h(px(1.)).bg(Theme::line()))
                        .child(div().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(Theme::muted()).child(label)),
                ),
            );
        } else {
            // Neighbouring margins collapse into the larger one.
            let margin = prev.map_or(0., super::system_message::row_margin).max(super::system_message::row_margin(message));
            column = column.child(gap(margin));
        }
        column = column.child(row);
        if last {
            // The last margin and `.messages` padding-bottom.
            column = column.child(gap(super::system_message::row_margin(message) + 8.));
        }
        column.into_any_element()
    }

    /// `.message-actions`: floats over the top-right of a hovered message — quick reactions, this
    /// server's own emoji (up to four), add reaction, reply, and edit on your own messages.
    fn render_actions(&self, message: &Message, group: &SharedString, forced: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let picking = self.picker.as_ref().is_some_and(|p| matches!(&p.target, super::PickerTarget::Reaction { message_id, .. } if *message_id == message.id));
        let quick: Vec<String> = if self.me.quick_reactions.is_empty() {
            ["👍", "❤️", "😂"].iter().map(|s| s.to_string()).collect()
        } else {
            self.me.quick_reactions.clone()
        };
        // `.message-actions button`; quick reactions use the softer `.quick-react-outline-btn` hover.
        let button = |id: String, quick: bool| {
            div()
                .id(SharedString::from(id))
                .px(px(6.))
                .py(px(4.))
                .rounded(px(if quick { 6. } else { 8. }))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(Theme::muted())
                .when(quick, |d| d.hover(|s| s.bg(gpui::rgba(0xffffff14))))
                .when(!quick, |d| d.hover(|s| s.bg(gpui::rgba(0x5865f233)).text_color(gpui::rgb(0xc9cdfb))))
        };
        let mut bar = div()
            .absolute()
            .top(px(-25.))
            .right(px(24.))
            .p(px(2.))
            .gap(px(2.))
            .flex()
            .items_center()
            .rounded(px(10.))
            .bg(Theme::panel())
            .border_1()
            .border_color(gpui::rgba(0xa78bfa33))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: gpui::point(px(0.), px(4.)), blur_radius: px(16.), spread_radius: px(0.) }])
            // `.reaction-picker-active` keeps it up while its picker is open.
            .when(!forced && !picking, |d| d.invisible())
            .group_hover(group.clone(), |s| s.visible());
        for emoji in quick {
            let (id, e) = (message.id.clone(), emoji.clone());
            bar = bar.child(
                button(format!("qr-{}-{emoji}", message.id), true)
                    .tooltip(ui::tooltip(format!("React {emoji} · Shift-click to remove")))
                    .child(ui::outline_emoji(&emoji, 14.))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_reaction(id.clone(), e.clone(), cx))),
            );
        }
        if !self.home
            && let Some(list) = self.server_id.as_ref().and_then(|s| self.emojis.get(s))
        {
            for emoji in list.iter().take(4) {
                let (id, code) = (message.id.clone(), format!(":{}:", emoji.name));
                bar = bar.child(
                    button(format!("ce-{}-{}", message.id, emoji.id), false)
                        .tooltip(ui::tooltip(format!("React {code} · Shift-click to remove")))
                        .child(gpui::img(self.client.absolute(&emoji.url)).size(px(18.)).object_fit(ObjectFit::Contain))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_reaction(id.clone(), code.clone(), cx))),
                );
            }
        }
        // The picker opens beside this button, so keep where it was drawn.
        let at = std::rc::Rc::new(std::cell::Cell::new(gpui::Point::default()));
        bar = bar.child({
            let (id, seen) = (message.id.clone(), at.clone());
            button(format!("add-{}", message.id), false)
                .tooltip(ui::tooltip(t("message.addReaction")))
                // `.add-reaction-action-btn.active` while its picker is open.
                .when(picking, |d| d.bg(gpui::rgba(0x5865f24d)))
                .child(icon("smile-plus", 16., if picking { gpui::rgb(0x5865f2) } else { Theme::muted() }))
                .child(
                    gpui::canvas(move |bounds, _, _| at.set(bounds.origin), |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                )
                .relative()
                .on_click(cx.listener(move |this, _, window, cx| this.open_reaction_picker(id.clone(), seen.get(), window, cx)))
        });
        let (id, author) = (message.id.clone(), message.author.clone());
        bar = bar.child(
            button(format!("reply-{}", message.id), false)
                .tooltip(ui::tooltip(t("message.reply")))
                .child(icon("reply", 16., Theme::muted()))
                .on_click(cx.listener(move |this, _, window, cx| this.start_reply(id.clone(), author.clone(), window, cx))),
        );
        let mine = message.user_id.as_deref() == Some(self.me.id.as_str());
        if mine && !message.bot {
            let (id, text) = (message.id.clone(), message.text.clone());
            bar = bar.child(
                button(format!("edit-{}", message.id), false)
                    .tooltip(ui::tooltip(t("message.edit")))
                    .child(icon("pencil", 16., Theme::muted()))
                    .on_click(cx.listener(move |this, _, window, cx| this.start_edit(id.clone(), text.clone(), window, cx))),
            );
        }
        // Holding Shift adds: bookmark, reply in thread, forward, quick vote, pin, report.
        if self.shift_held {
            let saved = self.saved.contains(&message.id);
            let id = message.id.clone();
            bar = bar.child(
                button(format!("sv-{}", message.id), false)
                    .tooltip(ui::tooltip(t(if saved { "message.removeBookmark" } else { "message.bookmark" })))
                    .child(icon(if saved { "bookmark-check" } else { "bookmark" }, 16., Theme::muted()))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_saved(id.clone(), cx))),
            );
            bar = bar
                .child({
                    let m = message.clone();
                    button(format!("th-{}", message.id), false)
                        .tooltip(ui::tooltip(t("message.replyInThread")))
                        .child(icon("message-square", 16., Theme::muted()))
                        .on_click(cx.listener(move |this, _, window, cx| this.open_thread(m.clone(), window, cx)))
                })
                .child({
                    let m = message.clone();
                    button(format!("fw-{}", message.id), false)
                        .tooltip(ui::tooltip(t("message.forward")))
                        .child(icon("forward", 16., Theme::muted()))
                        .on_click(cx.listener(move |this, _, window, cx| this.open_forward(&m, window, cx)))
                })
                .child(button(format!("qv-{}", message.id), false).tooltip(ui::tooltip(t("message.quickVote"))).child(icon("vote", 16., Theme::muted())));
            if self.can_pin() {
                let m = message.clone();
                bar = bar.child(
                    button(format!("pn-{}", message.id), false)
                        .tooltip(ui::tooltip(t(if message.pinned { "message.unpinMessage" } else { "message.pinMessage" })))
                        .child(icon("pin", 16., Theme::muted()))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_pin(m.clone(), cx))),
                );
            }
            if !mine && !message.bot {
                let id = message.id.clone();
                bar = bar.child(
                    button(format!("rp-{}", message.id), false)
                        .tooltip(ui::tooltip(t("message.report")))
                        .child(icon("shield-alert", 16., Theme::muted()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let text = if this.home { t("report.dmConfirm") } else { "Report this message to the server moderators?".into() };
                            this.confirm = Some(super::context_menu::Confirm {
                                title: t("menu.reportMessage"),
                                text,
                                ok: t("menu.reportMessage"),
                                cancel: t("common.cancel"),
                                action: super::context_menu::ConfirmAction::Report(id.clone()),
                            });
                            cx.notify();
                        })),
                );
            }
        }
        // canDelete (message-row.tsx): yours, a bot's reply to you, a site admin, or MODERATE here.
        let moderate = !self.home && self.my_permissions() & (1 << 2) != 0;
        if mine || message.sender_id.as_deref() == Some(self.me.id.as_str()) || self.me.is_admin || moderate {
            let id = message.id.clone();
            bar = bar.child(
                button(format!("delete-{}", message.id), false)
                    .tooltip(ui::tooltip(t("message.delete")))
                    .child(icon("trash-2", 16., Theme::muted()))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                        if event.modifiers().shift {
                            this.delete_message(id.clone(), cx);
                        } else {
                            this.confirm = Some(super::context_menu::Confirm {
                                title: t("message.deleteConfirmTitle"),
                                text: t("message.deleteConfirmText"),
                                ok: t("common.delete"),
                                cancel: t("common.cancel"),
                                action: super::context_menu::ConfirmAction::Delete(id.clone()),
                            });
                            cx.notify();
                        }
                    })),
            );
        }
        bar
    }

    /// MessageReactions: one pill per emoji (yours lit), then the add button.
    fn render_reactions(&self, message: &Message, cx: &mut Context<Self>) -> impl IntoElement {
        let custom = |name: &str| {
            let name = name.trim_matches(':');
            self.server_id.as_ref().and_then(|s| self.emojis.get(s)).and_then(|l| l.iter().find(|e| e.name == name)).map(|e| self.client.absolute(&e.url))
        };
        let mut row = div().flex().flex_wrap().gap(px(5.)).mt(px(6.));
        for reaction in &message.reactions {
            let (id, e) = (message.id.clone(), reaction.emoji.clone());
            let spot = super::profile_card::spot();
            let lavender: gpui::Hsla = Theme::lavender().into();
            row = row.child(
                div()
                    .id(SharedString::from(format!("rx-{}-{}", message.id, reaction.emoji)))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .border_1()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(13.))
                    .line_height(px(18.2))
                    .cursor_pointer()
                    .when(reaction.mine, |d| {
                        d.border_color(lavender.opacity(0.7)).bg(lavender.opacity(0.18)).shadow(vec![gpui::BoxShadow {
                            color: lavender.opacity(0.25),
                            offset: gpui::point(px(0.), px(0.)),
                            blur_radius: px(8.),
                            spread_radius: px(0.),
                        }])
                    })
                    .when(!reaction.mine, |d| d.border_color(Theme::line()).bg(Theme::panel()).hover(|s| s.bg(gpui::rgb(0x251f3b)).border_color(gpui::rgb(0x3b3259))))
                    .child(match custom(&reaction.emoji) {
                        Some(url) => gpui::img(url).size(px(16.)).object_fit(ObjectFit::Contain).into_any_element(),
                        None => ui::outline_emoji(&reaction.emoji, 14.),
                    })
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if reaction.mine { gpui::white().into() } else { gpui::Hsla::from(Theme::muted()) })
                            .child(reaction.count.to_string()),
                    )
                    .child(super::profile_card::track(&spot))
                    .relative()
                    .on_mouse_down(gpui::MouseButton::Right, {
                        let (id, e, spot) = (message.id.clone(), reaction.emoji.clone(), spot.clone());
                        cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.open_reaction_viewer(id.clone(), e.clone(), spot.get(), cx);
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_reaction(id.clone(), e.clone(), cx))),
            );
        }
        let add_spot = super::profile_card::spot();
        let add_id = message.id.clone();
        row.child(
            div()
                .id(SharedString::from(format!("rx-add-{}", message.id)))
                .px(px(8.))
                .py(px(2.))
                .rounded(px(6.))
                .border_1()
                .border_color(Theme::line())
                .bg(Theme::panel())
                .flex()
                .items_center()
                .cursor_pointer()
                .tooltip(ui::tooltip(t("chat.reactions.addQuickHint")))
                .child(icon("smile-plus", 14., Theme::muted()))
                .relative()
                .child(super::profile_card::track(&add_spot))
                .on_click(cx.listener(move |this, _, window, cx| this.open_reaction_picker(add_id.clone(), add_spot.get().origin, window, cx))),
        )
    }

    /// `.channel-intro`: Hoffy waving, then the pill that says where the conversation begins.
    fn render_intro(&self, channel_id: &str, row_left: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let (glyph, text) = match self.dm(channel_id) {
            Some(dm) if dm.user.id == self.me.id => ("sticky-note", t("intro.selfDmBanner")),
            Some(dm) if dm.group.is_some() => ("at-sign", tv("intro.groupDmBanner", &[("name", &dm.group.as_ref().map(|g| g.name.clone()).unwrap_or_default())])),
            Some(dm) => ("at-sign", tv("intro.dmBanner", &[("name", &dm.user.name())])),
            None => {
                let channel = self.channel();
                let name = channel.map(|c| c.name.clone()).unwrap_or_default();
                let topic = channel.map(|c| c.topic.clone()).unwrap_or_default();
                ("hash", if topic.is_empty() { tv("intro.welcomeChannel", &[("channel", &name)]) } else { tv("intro.welcomeChannelTopic", &[("channel", &name), ("topic", &topic)]) })
            }
        };
        // Measured: Hoffy's top is 40px under the list's top, the first day line 12px under the pill.
        div()
            .pl(px(row_left - 24.))
            .flex()
            .flex_col()
            .items_start()
            .child(div().flex_none().h(px(40.)))
            // A sized box, so the row's height is right before the picture has loaded.
            .child(div().flex_none().size(px(64.)).child(self.hoffy("intro", "happy", "wave", 64., super::hoffy_motion::Motion::Wave, cx)))
            .child(div().h(px(5.)))
            .child(
                div()
                    .ml(px(6.))
                    .px(px(16.))
                    .py(px(8.))
                    .rounded(px(16.))
                    .bg(Theme::card())
                    .border_1()
                    .border_color(gpui::rgba(0xa78bfa1f))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(glyph, 13., Theme::lavender()))
                    .child(div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child(text)),
            )
            // The first day line follows 26px under the pill (it is not centred in its 40px there).
            .child(div().flex_none().h(px(6.)))
    }

    /// The conversation card's outer width: the window less the rail and sidebar, and less the
    /// members panel when it shows.
    /// The right edge of a message's card, in window coordinates.
    pub(super) fn article_right(&self, window: &gpui::Window) -> f32 {
        299. + f32::from(self.chat_panel_width(window)) - (self.row_right(window) - 10.)
    }

    pub(super) fn chat_panel_width(&self, window: &gpui::Window) -> gpui::Pixels {
        let members = self.members_open && (!self.home || self.channel_id.is_some()) && self.stage.is_none();
        // An open thread sits right against the chat, 420px wide.
        let thread = if self.thread.is_some() { px(super::thread::THREAD_WIDTH) } else { px(0.) };
        // The panel is flush to the window's right edge when nothing sits beside it.
        window.bounds().size.width - px(300.) - thread - if members { px(250.) } else { px(0.) }
    }

    /// Width of a message's text column: 434px when the conversation card is 630px wide.
    fn text_column_width(&self, window: &gpui::Window) -> gpui::Pixels {
        (self.chat_panel_width(window) - px(2.) - px(self.row_left(window)) - px(self.row_right(window)) - px(36.) - px(13.)).max(px(120.))
    }

    /// Rich cards by message kind. Only the now-playing card is native so far.
    fn render_card(&self, message: &Message, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        match message.kind.as_deref()? {
            "nowplaying" => {
                if let Some(live) = self.render_now_playing_live(message, window, cx) {
                    return Some(live);
                }
                let payload = message.payload.as_ref();
                let label = payload.and_then(|p| p.get("label")).and_then(Value::as_str).unwrap_or("").to_string();
                let track = payload.and_then(|p| p.get("trackId")).and_then(Value::as_str);
                let room = payload.and_then(|p| p.get("voiceChannelId")).and_then(Value::as_str);
                let playing = room
                    .and_then(|r| self.players.get(r))
                    .and_then(|p| p.pointer("/track/id"))
                    .and_then(Value::as_str)
                    .is_some_and(|id| Some(id) == track);
                // now-playing.tsx: a card for a track that is over says whether the room moved on.
                let room_has_track = room.and_then(|r| self.players.get(r)).and_then(|p| p.get("track")).is_some_and(|t| !t.is_null());
                let finished = if room_has_track { t("music.np.finishedMovedOn") } else { t("music.np.finished") };
                let (title, sub) = if playing {
                    (label, "Playing now in the voice room.".to_string())
                } else if label.is_empty() {
                    (t("music.np.trackFinished"), finished.to_string())
                } else {
                    (label, finished.clone())
                };
                Some(
                    div()
                        .mt(px(8.))
                        // `.now-playing { max-width: 520px }` (reached in Simple's wider column).
                        .max_w(px(520.))
                        .p(px(14.))
                        .rounded(px(16.))
                        .bg(gpui::rgba(0xffffff0a))
                        .border_1()
                        .border_color(gpui::rgba(0xffffff1f))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_size(px(13.))
                                .line_height(px(19.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(Theme::muted())
                                .child(ui::fit(window, &title, FontWeight::BOLD, 13., self.text_column_width(window).min(px(520.)) - px(30.))),
                        )
                        .child(div().text_size(px(16.)).line_height(px(24.8)).text_color(Theme::ink()).child(sub))
                        .into_any_element(),
                )
            }
            _ => None,
        }
    }

    pub(super) fn render_attachments(&self, message: &Message, column: f32, window: &mut gpui::Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let pictures: Vec<String> = message.image.iter().chain(message.images.iter()).cloned().collect();
        if pictures.len() > 1 {
            out.push(self.render_gallery(message, &pictures, column, window, cx));
        } else {
            for (n, url) in pictures.iter().enumerate() {
                out.push(self.render_image(message, n, url, column, window, cx));
            }
        }
        for (n, file) in message.files.iter().enumerate() {
            out.push(self.render_file_card(message, n, file, column, cx));
        }
        out
    }

    fn render_composer(&self, window: &gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typing = self
            .channel_id
            .as_ref()
            .and_then(|c| self.typing.get(c))
            .filter(|l| !l.is_empty())
            .map(|l| match l.as_slice() {
                [one] => tv("chat.typing", &[("name", &(one.1).to_string())]),
                [a, b] => tv("composer.typingTwo", &[("name1", &(a.1).to_string()), ("name2", &(b.1).to_string())]),
                _ => tv("composer.typingMany", &[("count", &l.len().to_string())]),
            });
        let msn = crate::theme::retro_skin() == Some("msn") && self.channel_id.is_some();
        // winamp.css: the composer is a black bar with square metal buttons.
        let wa = crate::theme::retro_skin() == Some("winamp");
        let metal = |d: gpui::Stateful<gpui::Div>| d.rounded(px(0.)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(0x6d6d82), 0.), gpui::linear_color_stop(gpui::rgb(0x34343f), 1.))).border_1().border_color(gpui::rgb(0x0a0a10));
        let note = typing.or(self.status.as_ref().map(|s| s.to_string())).unwrap_or_else(|| if msn { self.msn_last_received() } else { String::new() });
        // Simple has no voice-message button: the paper plane shows even when empty.
        let simple = self.simple();
        let empty = self.composer.read(cx).is_empty() && self.pending_files.is_empty() && !simple;
        let recording = self.is_recording();
        let small = |name: &'static str, title: String| {
            div()
                .id(name)
                .size(px(28.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(Theme::hover()))
                .when(wa, |d| d.rounded(px(0.)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(0x6d6d82), 0.), gpui::linear_color_stop(gpui::rgb(0x34343f), 1.))).border_1().border_color(gpui::rgb(0x0a0a10)))
                .tooltip(ui::tooltip(title))
                .child(icon(name, 18., Theme::quiet()))
        };
        let reply_bar = self.reply_to.as_ref().map(|(_, author)| {
            div()
                .mb(px(6.))
                .px(px(12.))
                .py(px(6.))
                .rounded(px(10.))
                .bg(Theme::lavender_soft())
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(13.))
                .line_height(px(24.))
                .text_color(Theme::ink())
                .child(tv("composer.replyingTo", &[("author", &(author).to_string())]))
                .child(
                    div()
                        .id("cancel-reply")
                        .px(px(4.))
                        .cursor_pointer()
                        .text_color(Theme::muted())
                        .hover(|s| s.text_color(Theme::ink()))
                        .tooltip(ui::tooltip(t("composer.cancelReply")))
                        .child("×")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reply_to = None;
                            cx.notify();
                        })),
                )
        });
        // Customize → Buttons: the composer's tools in their order; the ones switched off wait in the ^ menu.
        let (tb_order, tb_hidden) = self.layout_toolbar("composer");
        let mut bar_tools: Vec<(usize, AnyElement)> = Vec::new();
        let at = |id: &str| tb_order.iter().position(|o| o == id).unwrap_or(0);
        if simple || !tb_hidden.contains("emoji") {
            bar_tools.push((at("emoji"), (

                        div()
                            .id("smile")
                            .group("composer-emoji")
                            // Simple: `padding: 4px 6px` around the 18px face, 30 by 26.
                            .w(px(if simple { 30. } else { 28. }))
                            .h(px(if simple { 26. } else { 28. }))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui::Hsla::from(Theme::ink()).opacity(0.1)))
                            .tooltip(ui::tooltip(t("composer.openEmojiPicker")))
                            .child(icon("smile", 18., Theme::quiet()).group_hover("composer-emoji", |s| s.text_color(Theme::lavender())))
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_composer_picker(window, cx)))
            ).into_any_element()));
        }
        if !simple && !tb_hidden.contains("gif") {
            bar_tools.push((at("gif"), (

                        div()
                            .id("gif")
                            .w(px(28.))
                            .h(px(27.))
                            .px(px(7.))
                            .rounded(px(10.))
                            .bg(Theme::lavender_soft())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(Theme::lavender())
                            .cursor_pointer()
                            .tooltip(ui::tooltip("GIFs"))
                            .child("GIF")
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_gif_picker(window, cx)))
            ).into_any_element()));
        }
        if !simple {
            let on = |id: &str| !tb_hidden.contains(id);
            let tool = |id: &'static str, glyph: &'static str, tip: String| {
                div().id(id).size(px(28.)).rounded(px(6.)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(gpui::Hsla::from(Theme::ink()).opacity(0.1))).tooltip(ui::tooltip(tip)).child(icon(glyph, 18., Theme::quiet()))
            };
            if on("format") {
                bar_tools.push((at("format"), tool("tb-format", "type", t("composer.textFormatting")).on_click(cx.listener(|this, _, window, cx| {
                    this.format_open = !this.format_open;
                    window.focus(&gpui::Focusable::focus_handle(&this.composer, cx));
                    cx.notify();
                })).into_any_element()));
            }
            if on("poll") {
                bar_tools.push((at("poll"), tool("tb-poll", "vote", t("composer.createPoll")).on_click(cx.listener(|this, _, window, cx| this.open_poll_dialog(window, cx))).into_any_element()));
            }
            if on("games") {
                bar_tools.push((at("games"), tool("tb-games", "gamepad-2", t("composer.playGames")).on_click(cx.listener(|this, _, _, cx| {
                    this.games_open = !this.games_open;
                    cx.notify();
                })).into_any_element()));
            }
            if on("commands") {
                bar_tools.push((at("commands"), div().id("tb-slash").w(px(28.)).h(px(27.)).px(px(7.)).rounded(px(10.)).bg(Theme::lavender_soft()).flex().items_center().justify_center().text_size(px(13.)).font_family(crate::theme::MONO_FONT).font_weight(FontWeight::BOLD).text_color(Theme::lavender()).cursor_pointer().tooltip(ui::tooltip(t("composer.slashCommands"))).child("/").on_click(cx.listener(|this, _, window, cx| {
                    this.composer.update(cx, |c, cx| c.set_value("/", cx));
                    window.focus(&gpui::Focusable::focus_handle(&this.composer, cx));
                    this.on_composer_changed(cx);
                    cx.notify();
                })).into_any_element()));
            }
            // Not a movable button: only while /ic mode is on, so it can be turned off; /ic turns it on.
            if let Some(pill) = self.ic_pill(cx) {
                bar_tools.push((at("commands"), pill));
            }
        }
        bar_tools.sort_by_key(|(i, _)| *i);
        let bar_tools: Vec<AnyElement> = bar_tools.into_iter().map(|(_, e)| e).collect();
        let vw = f32::from(window.viewport_size().width);
        // `.composer-wrap` sides: clamp(18px, 3vw, 36px); clamp(32px, 4vw, 64px) from 1400px wide.
        let side = if vw >= 1400. { (vw * 0.04).clamp(32., 64.) } else { (vw * 0.03).clamp(18., 36.) };
        // Simple from 1100px wide: `.composer-wrap { max-width: 952px; margin-inline: auto }`.
        let column = simple && vw >= 1100.;
        div()
            .flex_none()
            .when(msn, |d| d.mr(px(118.)))
            .when(column, |d| d.w_full().max_w(px(952.)).mx_auto())
            .pt(px(8.))
            .px(px(side))
            .pb(px(25.))
            // The composer's padding is clamp(18px, 3vw, 36px) each side.
            .children(self.render_gif_picker(f32::from(self.chat_panel_width(window)) - 2. - 2. * side, window, cx))
            .children(self.render_format_menu(cx))
            .children(self.render_games_picker(cx))
            .children(self.render_staged(cx))
            .children(self.render_slash(cx))
            .children(self.render_song_suggest(cx))
            .children(reply_bar)
            .when(msn, |d| d.child(self.msn_format_bar(cx)))
            .child(
                div()
                    .relative()
                    .children(self.render_composer_menu(cx))
                    .min_h(px(52.))
                    .pl(px(7.))
                    .pr(px(6.))
                    .py(px(5.))
                    .rounded(px(if msn { 3. } else if wa { 0. } else { crate::theme::composer_look().1 }))
                    .bg(if wa { gpui::Hsla::from(gpui::black()) } else { crate::theme::glass("composer").unwrap_or(Theme::card()).into() })
                    .border_1()
                    .border_color(if wa { gpui::Hsla::from(gpui::rgb(0x0a0a10)) } else { crate::theme::composer_look().0.into() })
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::hsla(0., 0., 0., if msn { 0. } else { 0.28 }),
                        offset: gpui::point(px(0.), px(4.)),
                        blur_radius: px(20.),
                        spread_radius: px(0.),
                    }])
                    .flex()
                    .items_center()
                    .gap(px(if simple { 5. } else { 4. }))
                    // While recording, the bar takes the row (VoiceRecordingBar).
                    .when(recording, |d| d.child(self.render_recording_bar(cx)))
                    .when(!recording, |d| d
                    .child(
                        div()
                            .id("attach")
                            .size(px(34.))
                            .flex_none()
                            .rounded(px(10.))
                            .when(wa, |d| d.rounded(px(0.)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(0x6d6d82), 0.), gpui::linear_color_stop(gpui::rgb(0x34343f), 1.))).border_1().border_color(gpui::rgb(0x0a0a10)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(20.))
                            .text_color(Theme::quiet())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::hover()).text_color(Theme::ink()))
                            .tooltip(ui::tooltip(t(if simple { "simple.sendPicture" } else { "composer.attachFiles" })))
                            .child(if simple { icon("image", 19., Theme::quiet()).into_any_element() } else { "+".into_any_element() })
                            .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                    )
                    .children(self.render_invite_buttons(cx))
                    // The textarea: 9px 10px padding, growing to 40% of the window.
                    .child(div().flex_1().min_w_0().px(px(10.)).py(px(9.)).child(self.composer.clone()))
                    // More tools; Simple shows it too (`.composer-more-mobile-btn`, 30 by 26 there).
                    .map(|d| {
                        let open = self.composer_menu;
                        let button = small(if open { "chevron-down" } else { "chevron-up" }, if simple { t("composer.moreOptions") } else { t("composer.moreTools") });
                        let button = if simple { button.w(px(30.)).h(px(26.)).rounded(px(6.)) } else { button };
                        d.child(button.on_click(cx.listener(|this, _, _, cx| {
                            this.composer_menu = !this.composer_menu;
                            cx.notify();
                        })))
                    })
                    .children(bar_tools)
                    .child(
                        div()
                            .id("send")
                            .size(px(32.))
                            .rounded(px(if wa { 0. } else { 12. }))
                            .bg(if wa { gpui::Hsla::from(gpui::rgb(0x00e800)) } else { Theme::send().into() })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .tooltip(ui::tooltip(if empty { t("chat.voiceMsg.record") } else { t("composer.sendMessage") }))
                            // `.send-button`: the paper plane in dark ink; the mic in white.
                            .child(if empty { icon("mic", 16., gpui::white()) } else { icon("send", 15., gpui::rgb(0x15121f)) })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // The mic: an empty composer records a voice message instead.
                                if empty { this.start_recording(cx) } else { this.send_composer(cx) }
                            })),
                    )),
            )
            .child(
                div()
                    .h(px(0.))
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .left(px(10.))
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .text_color(Theme::muted())
                            .child(note),
                    ),
            )
    }

    /// Who wrote a message, as this server knows them (nickname, server avatar). In DMs there is no
    /// server, so messages show the account's own name.
    pub(super) fn member(&self, user_id: &str) -> Option<&crate::model::Member> {
        if self.home {
            return None;
        }
        let server = self.server_id.as_ref()?;
        self.members.get(server)?.iter().find(|m| m.id == user_id)
    }
}

pub(super) fn header_button(name: &'static str, title: &'static str, active: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(name)
        .size(px(34.))
        .rounded(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |d| d.bg(Theme::lavender_soft()))
        .hover(|s| s.bg(Theme::hover()))
        .tooltip(ui::tooltip(t(title)))
        .child(icon(name, 18., if active { Theme::lavender() } else { Theme::quiet() }))
}

/// message-row.tsx: same author (or same bot), under 7 minutes apart, not a reply, no rich card, and
/// a command answer only groups when it comes from a bot.
fn continues(prev: &Message, next: &Message) -> bool {
    let same_author = prev.bot == next.bot
        && if next.bot { prev.author == next.author } else { prev.user_id.is_some() && prev.user_id == next.user_id };
    let close = match (model::parse_time(&prev.created_at), model::parse_time(&next.created_at)) {
        (Some(a), Some(b)) => (b - a).num_milliseconds() < 7 * 60 * 1000,
        _ => true,
    };
    let plain = |m: &Message| m.kind.as_deref().is_none_or(|k| k == "voice");
    same_author && close && next.reply_preview.is_none() && (next.command_text.is_none() || next.bot) && plain(next) && plain(prev)
}

/// dayDividerLabel() in app/lib/chat/format.ts: nothing within a day; the first message loaded gets a
/// line only when it is not from today; "Today" and "Yesterday" in the app's language
/// (message.today / message.yesterday); otherwise the browser locale's long date, with the year only
/// for other years.
fn day_label(prev: Option<&Message>, message: &Message) -> Option<String> {
    let when = model::parse_time(&message.created_at)?.with_timezone(&chrono::Local);
    let day = when.date_naive();
    let today = chrono::Local::now().date_naive();
    match prev {
        Some(prev) => {
            let before = model::parse_time(&prev.created_at)?.with_timezone(&chrono::Local).date_naive();
            if before == day {
                return None;
            }
        }
        None if day == today => return None,
        None => {}
    }
    Some(if day == today {
        t("message.today")
    } else if Some(day) == today.pred_opt() {
        t("message.yesterday")
    } else {
        model::long_date(&when, chrono::Datelike::year(&day) != chrono::Datelike::year(&today))
    })
}

/// `.unread-divider`: a rose line with the "New" badge at its right end.
fn new_divider(row_left: f32, row_right: f32) -> impl IntoElement {
    let rose = gpui::rgb(0xf43f5e);
    div()
        .h(px(24.))
        .pl(px(row_left - 2.))
        .pr(px(row_right - 2.))
        .relative()
        .flex()
        .items_center()
        .child(div().flex_1().h(px(1.)).bg(rose))
        .child(
            div()
                .absolute()
                .right(px(row_right - 2.))
                .top(px(4.))
                .px(px(6.4))
                .h(px(16.))
                .rounded(px(4.))
                .bg(rose)
                .flex()
                .items_center()
                .text_size(px(10.4))
                .font_weight(FontWeight::BOLD)
                .text_color(gpui::white())
                .child("NEW"),
        )
}

/// A colour as CSS `rgba(...)`, for building backgrounds.
fn rgba_css(c: gpui::Hsla) -> String {
    let r = gpui::Rgba::from(c);
    format!("rgba({}, {}, {}, {})", (r.r * 255.).round(), (r.g * 255.).round(), (r.b * 255.).round(), r.a)
}
