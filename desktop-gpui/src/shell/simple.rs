//! The pieces only the Simple interface draws (app/components/chat/shell/simple-parts.tsx, easy.css):
//! the header's faces, Invite and "More", and Hoffy's one-at-a-time tips above the message box.

use gpui::{AnyElement, Context, FontWeight, Hsla, SharedString, div, prelude::*, px};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::{DISPLAY_FONT, Theme};
use crate::ui::{self, icon};

/// Where the tips you have dismissed are counted (the web keeps `huddle-simple-tips` in localStorage).
fn tips_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("simple-tips"))
}

pub(super) fn load_tips_seen() -> usize {
    tips_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}


impl Shell {
    /// chat-header.tsx with `simpleHeader`: the channel's name, a few online faces (they open the
    /// member list), Invite for those allowed, mentions only while some are unread, and "More".
    pub(super) fn render_simple_header(&self, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let channel = self.channel();
        let name = channel.map(|c| c.name.clone()).unwrap_or_default();
        let kind_icon = channel.map(|c| c.icon()).unwrap_or("hash");
        let online: Vec<&crate::model::Member> = self
            .server_id
            .as_ref()
            .and_then(|s| self.members.get(s))
            .map(|all| all.iter().filter(|m| self.presence_of(&m.id) != "offline").collect())
            .unwrap_or_default();
        let chat_bg: Hsla = Theme::chat_bg().into();
        let ink: Hsla = Theme::ink().into();
        // GPUI collapses these nested rows, so their widths are worked out here: 26px faces
        // overlapping by 6, Invite's 12px padding, 15px icon and 5px gap around its label.
        let shown = online.len().min(3) as f32;
        let faces_w = if shown > 0. { 26. + (shown - 1.) * 20. } else { 0. };
        let invite_w = if self.can_invite() { 12. * 2. + 2. + 15. + 5. + f32::from(ui::text_width(window, &t("simple.invite"), FontWeight::NORMAL, 12.5)) } else { 0. };
        let left_w = faces_w + invite_w + if faces_w > 0. && invite_w > 0. { 8. } else { 0. };
        let mut faces = div()
            .id("simple-faces")
            .flex_none()
            .w(px(faces_w))
            .flex()
            .items_center()
            .cursor_pointer()
            .tooltip(ui::tooltip(t("simple.whoIsHere")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.members_open = !this.members_open;
                cx.notify();
            }));
        for (n, member) in online.iter().take(3).enumerate() {
            faces = faces.child(
                div()
                    .when(n > 0, |d| d.ml(px(-6.)))
                    .size(px(26.))
                    .flex_none()
                    .rounded_full()
                    .border_2()
                    .border_color(chat_bg)
                    // <Avatar size={22}>: a 10px regular letter in ink when there is no picture.
                    .child(ui::avatar_with(self.picture(&member.avatar_url), &member.avatar, &member.color, member.name(), 22., 10., FontWeight::NORMAL, Theme::ink().into())),
            );
        }
        let mentions: u32 = self.reads.values().map(|r| r.mentions).sum();
        // `.header-actions` in Simple (CSS order): the faces and Invite, the tabletop dock (D&D on),
        // Help, 2nd Screen, Mentions while some are unread, then "More".
        let mut right = div().flex_1().min_w_0().flex().items_center().justify_end().gap(px(3.));
        let mut left_part = div().flex_none().w(px(left_w)).flex().items_center().gap(px(8.));
        if !online.is_empty() {
            left_part = left_part.child(faces);
        }
        if self.can_invite() {
            left_part = left_part.child(
                div()
                    .id("simple-invite")
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(12.))
                    .py(px(5.))
                    .rounded_full()
                    .border_1()
                    .border_color(ink.opacity(0.24))
                    .text_size(px(12.5))
                    .line_height(px(18.75))
                    .text_color(ink)
                    .cursor_pointer()
                    .hover(|s| s.bg(ink.opacity(0.06)))
                    .child(icon("user-plus", 15., ink))
                    .child(t("simple.invite"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_invite(None, window, cx))),
            );
        }
        right = right.child(left_part);
        if !self.me.disabled_modules.iter().any(|m| m == "dnd") {
            right = right.child(self.render_tabletop_dock_button(cx));
        }
        right = right
            .child(super::chat::header_button("circle-question-mark", "help.title", false).on_click(cx.listener(|this, _, window, cx| this.open_help(window, cx))))
            .child(super::chat::header_button("monitor", "tb.header.secondScreen", false).on_click(cx.listener(|this, _, _, cx| this.open_second_screen(cx))));
        if mentions > 0 {
            right = right.child(
                div()
                    .relative()
                    .child(super::chat::header_button("at-sign", "header.mentions", self.panels.open == Some(super::side_panels::Panel::Mentions)).on_click(
                        cx.listener(|this, _, _, cx| this.toggle_panel(super::side_panels::Panel::Mentions, cx)),
                    ))
                    .child(div().absolute().right(px(-2.)).top(px(-2.)).child(ui::rail_badge(mentions))),
            );
        }
        right = right.child(self.render_header_more(cx));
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
            .child(icon(kind_icon, 20., if crate::theme::active_base() == "light" { gpui::rgb(0x747f8d) } else { gpui::rgb(0xa39fa7) }))
            .child(
                div()
                    .flex_none()
                    .font_family(DISPLAY_FONT)
                    .text_size(px(16.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::ink())
                    .child(name),
            )
            .child(right)
            .into_any_element()
    }

    /// `.header-more` and its menu: on a desktop in Simple it lists search, mentions and the member list.
    pub(super) fn render_header_more(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.header_more;
        let muted: Hsla = Theme::quiet().into();
        let button = div()
            .id("header-more")
            .size(px(34.))
            .rounded(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .opacity(0.85)
            .when(open, |d| d.bg(Theme::lavender_soft()))
            .hover(|s| s.bg(Theme::hover()))
            .tooltip(ui::tooltip(t("header.more")))
            .child(icon("ellipsis", 18., if open { Theme::ink().into() } else { muted }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.header_more = !this.header_more;
                cx.notify();
            }));
        let mut wrap = div().flex_none().relative().child(button);
        if open {
            let item = |id: &'static str, glyph: &'static str, label: String| {
                div()
                    .id(id)
                    .min_h(px(46.))
                    .px(px(12.))
                    .rounded(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .text_size(px(15.))
                    .line_height(px(22.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::ink())
                    .cursor_pointer()
                    .hover(|s| s.bg(Hsla::from(Theme::lavender()).opacity(0.16)))
                    .child(icon(glyph, 18., Theme::ink()))
                    .child(label)
            };
            let mut menu = div()
                .id("header-more-menu")
                .absolute()
                .top(px(40.))
                .right_0()
                .min_w(px(210.))
                .p(px(6.))
                .rounded(px(14.))
                .border_1()
                .border_color(Theme::line())
                .bg(Theme::panel())
                .shadow(vec![gpui::BoxShadow {
                    color: gpui::hsla(0., 0., 0., 0.45),
                    offset: gpui::point(px(0.), px(14.)),
                    blur_radius: px(40.),
                    spread_radius: px(0.),
                }])
                .flex()
                .flex_col()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.header_more = false;
                    cx.notify();
                }));
            if !self.simple() {
                // Full: the menu lists only what Customize → Buttons moved out of the bar.
                let (_, moved) = self.layout_toolbar("header");
                let own_notes = self.home && self.channel_id.as_ref().and_then(|c| self.dm(c)).is_some_and(|d| d.user.id == self.me.id);
                if !self.home && moved.contains("search") {
                    menu = menu.child(item("more-search", "search", t("header.searchMessages")).on_click(cx.listener(|this, _, window, cx| {
                        this.header_more = false;
                        this.toggle_search(window, cx);
                    })));
                }
                if moved.contains("mentions") {
                    menu = menu.child(item("more-mentions", "at-sign", t("header.mentions")).on_click(cx.listener(|this, _, _, cx| {
                        this.header_more = false;
                        this.toggle_panel(super::side_panels::Panel::Mentions, cx);
                    })));
                }
                if moved.contains("members") && !own_notes {
                    menu = menu.child(item("more-members", "users", t("header.toggleMemberList")).on_click(cx.listener(|this, _, _, cx| {
                        this.header_more = false;
                        this.members_open = !this.members_open;
                        cx.notify();
                    })));
                }
                if !self.home && self.can_invite() && moved.contains("invite") {
                    menu = menu.child(item("more-invite", "user-plus", t("simple.invite")).on_click(cx.listener(|this, _, window, cx| {
                        this.header_more = false;
                        this.open_invite(None, window, cx);
                    })));
                }
                if moved.contains("secondScreen") {
                    menu = menu.child(item("more-second", "monitor", t("tb.header.secondScreen")).on_click(cx.listener(|this, _, _, cx| {
                        this.header_more = false;
                        this.open_second_screen(cx);
                    })));
                }
                if moved.contains("pins") {
                    menu = menu.child(item("more-pins", "pin", t("header.pinnedMessages")).on_click(cx.listener(|this, _, _, cx| {
                        this.header_more = false;
                        this.toggle_panel(super::side_panels::Panel::Pins, cx);
                    })));
                }
                if moved.contains("saved") {
                    menu = menu.child(item("more-saved", "bookmark", t("header.savedMessages")).on_click(cx.listener(|this, _, _, cx| {
                        this.header_more = false;
                        this.toggle_panel(super::side_panels::Panel::Saved, cx);
                    })));
                }
                if moved.contains("achievements") && !self.me.disabled_modules.iter().any(|m| m == "achievements") {
                    menu = menu.child(item("more-achievements", "award", t("header.achievements")).on_click(cx.listener(|this, _, _, cx| {
                        this.header_more = false;
                        this.open_achievements(cx);
                    })));
                }
                if moved.contains("help") {
                    menu = menu.child(item("more-help", "circle-question-mark", t("help.title")).on_click(cx.listener(|this, _, window, cx| {
                        this.header_more = false;
                        this.open_help(window, cx);
                    })));
                }
            } else {
            if !self.home {
                menu = menu.child(item("more-search", "search", t("header.searchMessages")).on_click(cx.listener(|this, _, window, cx| {
                    this.header_more = false;
                    this.toggle_search(window, cx);
                })));
            }
            menu = menu.child(item("more-mentions", "at-sign", t("header.mentions")).on_click(cx.listener(|this, _, _, cx| {
                this.header_more = false;
                this.toggle_panel(super::side_panels::Panel::Mentions, cx);
            })));
            menu = menu.child(item("more-members", "users", t("header.toggleMemberList")).on_click(cx.listener(|this, _, _, cx| {
                this.header_more = false;
                this.members_open = !this.members_open;
                cx.notify();
            })));
            }
            wrap = wrap.child(gpui::deferred(menu).with_priority(1));
        }
        wrap.into_any_element()
    }

    /// SimpleTips: Hoffy and one tip at a time; "Got it" moves on and each shows once.
    pub(super) fn render_simple_tip(&self, panel: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.simple() || self.home || self.channel_id.is_none() {
            return None;
        }
        let in_room = self.call.as_ref().map(|c| c.channel_id.clone());
        let live_room = self.server().and_then(|server| {
            server
                .channels
                .iter()
                .find(|c| Some(&c.id) != in_room.as_ref() && self.rooms.get(&c.id).is_some_and(|seats| seats.iter().any(|s| !s.bot)))
                .map(|c| c.name.clone())
        });
        let mut tips: Vec<(&'static str, String)> = vec![
            ("arrow-left", match &live_room {
                Some(room) => tv("simple.tip.talkLive", &[("room", room)]),
                None => t("simple.tip.talk"),
            }),
            ("arrow-down", t("simple.tip.picture")),
        ];
        if self.can_invite() {
            tips.push(("arrow-up-right", t("simple.tip.invite")));
        }
        tips.push(("arrow-down-left", t("simple.tip.you")));
        let seen = self.tips_seen;
        let (arrow, text) = tips.get(seen)?.clone();
        let total = tips.len();
        let ink: Hsla = Theme::ink().into();
        let bg = crate::theme::mix(Theme::lavender(), 0.14, Theme::chat_bg());
        Some(
            div()
                .flex_none()
                // `margin: 0 16px`; from 1100px wide, at most 880px across, centred.
                .mx(px(16_f32.max((panel - 880.) / 2.)))
                .mb(px(10.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(10.))
                .bg(bg)
                .flex()
                .items_start()
                .gap(px(10.))
                .child(div().flex_none().size(px(44.)).child(self.hoffy("simple-tip", "happy", "point", 44., super::hoffy_motion::Motion::Idle, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().mt(px(2.)).text_size(px(13.5)).line_height(px(20.25)).text_color(ink).child(text))
                        .child(
                            div()
                                .mt(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(12.5))
                                .line_height(px(18.75))
                                .text_color(ink.opacity(0.85))
                                .child(icon(arrow, 14., ink.opacity(0.85)))
                                .child(tv("simple.tipCount", &[("n", &(seen + 1).to_string()), ("total", &total.to_string())]))
                                .child("·")
                                .child(
                                    div()
                                        .id("tip-got-it")
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .underline()
                                        .cursor_pointer()
                                        .child(SharedString::from(t("simple.gotIt")))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.tips_seen += 1;
                                            if let Some(path) = tips_path() {
                                                let _ = std::fs::write(path, this.tips_seen.to_string());
                                            }
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

impl Shell {
    /// SimpleCallButtons: big buttons with words under them. In the sidebar's call card: Mute,
    /// Camera, Share, Leave in four columns; on the stage (520px, five columns) Activities too.
    pub(super) fn render_simple_call_buttons(&self, on_stage: bool, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = Theme::ink().into();
        let red = gpui::rgb(0xe5484d);
        let (font, line, pad_top, pad_x, pad_bottom) = if on_stage { (12.5, 15., 11., 4., 9.) } else { (11.5, 13.8, 9., 2., 7.) };
        let button = |id: &'static str, glyph: &'static str, label: String, color: Hsla| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .pt(px(pad_top))
                .px(px(pad_x))
                .pb(px(pad_bottom))
                .rounded(px(10.))
                .border_1()
                .border_color(Theme::line())
                .text_size(px(font))
                .line_height(px(line))
                .text_color(color)
                .cursor_pointer()
                .hover(|s| s.bg(ink.opacity(0.06)))
                .child(icon(glyph, 20., color))
                .child(div().whitespace_nowrap().when(on_stage, |d| d.max_w_full().overflow_hidden().text_ellipsis()).child(label))
        };
        let muted = self.muted;
        let mut row = div()
            .flex()
            .gap(px(if on_stage { 8. } else { 6. }))
            .child(
                button("simple-mute", if muted { "mic-off" } else { "mic" }, t(if muted { "simple.unmute" } else { "simple.mute" }), if muted { Theme::coral().into() } else { ink })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))),
            )
            .child(button("simple-camera", "video", t("simple.camera"), ink).on_click(cx.listener(|this, _, _, cx| this.toggle_camera(cx))))
            .child(button("simple-share", "monitor", t("simple.share"), ink).on_click(cx.listener(|this, _, _, cx| this.toggle_screen(false, cx))));
        if on_stage {
            row = row.child(button("simple-activities", "gamepad-2", t("simple.activities"), ink).on_click(cx.listener(|this, _, _, cx| this.set_notice("Activities are not in this app yet.", cx))));
        }
        row = row.child(
            button("simple-leave", "phone-off", t("simple.leave"), red.into())
                .bg(Hsla::from(red).opacity(0.16))
                .border_color(gpui::transparent_black())
                .on_click(cx.listener(|this, _, _, cx| this.leave_voice(cx))),
        );
        if on_stage {
            let width = 520f32.min(f32::from(window.viewport_size().width) - 32.);
            div().flex_none().w(px(width)).p(px(8.)).child(row).into_any_element()
        } else {
            div().flex_none().w_full().pt(px(4.)).px(px(10.)).pb(px(10.)).child(row).into_any_element()
        }
    }
}
