//! Channels as a strip along the top or bottom of the window (Customize → Layout → Channels, the web's
//! `data-chan="top|bottom"` in layout-custom.css): the server name as a small card, the channels as one
//! scrolling row of tabs, the mini player and call bars, and the account card at the end.

use crate::i18n::{Upper, t};
use crate::model::Channel;
use crate::theme::{DISPLAY_FONT, Theme};
use crate::ui::{self, icon};
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

use super::Shell;

impl Shell {
    /// "top" or "bottom" while the channels are a strip (server view, Full or Simple), else "".
    pub(super) fn strip_side(&self) -> &'static str {
        if self.home || crate::theme::retro_skin().is_some() {
            return "";
        }
        match self.layout_text("channels", "left").as_str() {
            "top" => "top",
            "bottom" => "bottom",
            _ => "",
        }
    }

    /// Where a menu over the account card sits: (left, right, top, bottom). `left` and `right` are the
    /// offsets from that side of the rail+sidebar group; in the strip it hangs off the card at the end.
    pub(super) fn menu_spot(&self, left: f32, right: f32, bottom: f32) -> (Option<f32>, Option<f32>, Option<f32>, Option<f32>) {
        match self.strip_side() {
            "top" => (None, Some(10.), Some(60.), None),
            "bottom" => (None, Some(10.), None, Some(60.)),
            _ if self.layout_text("channels", "left") == "right" => (None, Some(right), None, Some(bottom)),
            _ => (Some(left), None, None, Some(bottom)),
        }
    }

    fn strip_chip(&self, channel: &Channel, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let voice = channel.is_voice();
        let connected = voice && self.call.as_ref().is_some_and(|c| c.channel_id == channel.id);
        let selected = !voice && self.channel_id.as_deref() == Some(&channel.id) && self.stage.is_none();
        let unread = !selected && !voice && self.reads.get(&channel.id).is_some_and(|r| r.unread);
        let mentions = if voice { 0 } else { self.reads.get(&channel.id).map_or(0, |r| r.mentions) };
        let seats: Vec<crate::model::VoiceParticipant> = if voice { self.rooms.get(&channel.id).cloned().unwrap_or_default() } else { Vec::new() };
        let people = 0usize;
        let weight = if selected || unread { FontWeight::BOLD } else { FontWeight::SEMIBOLD };
        let name_w = f32::from(ui::text_width(window, &channel.name, weight, 13.)).ceil().min(180.) + 2.;
        let extra = if mentions > 0 && !selected { 26. } else { 0. } + if people > 0 { 26. } else { 0. };
        let id = channel.id.clone();
        let text = channel.is_text() || channel.kind == "forum";
        let base = self.client.base().to_string();
        let server_id = channel.server_id.clone();
        let chip = div()
            .id(SharedString::from(format!("strip-{}", channel.id)))
            .flex_none()
            .h(px(34.))
            .w(px(name_w + 20. + 16. + 8. + extra))
            .px(px(10.))
            .rounded(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .line_height(px(19.5))
            .when(selected || connected, |d| d.bg(Theme::lavender_soft()))
            .when(selected, |d| d.text_color(Theme::lavender()).font_weight(FontWeight::BOLD))
            .when(!selected, |d| {
                d.text_color(if unread { Theme::ink() } else { Theme::quiet() })
                    .font_weight(weight)
                    .hover(|s| s.bg(Theme::hover()).text_color(Theme::ink()))
            })
            .child(icon(channel.icon(), 16., if selected { Theme::lavender() } else if connected { Theme::mint() } else { Theme::quiet() }))
            .child(div().flex_none().whitespace_nowrap().child(channel.name.clone()))
            .when(people > 0, |d| d.child(div().flex_none().px(px(6.)).h(px(18.)).rounded(px(9.)).bg(gpui::rgba(0x4ade8026)).text_color(Theme::mint()).text_size(px(10.)).font_weight(FontWeight::BOLD).flex().items_center().child(people.to_string())))
            .when(mentions > 0 && !selected, |d| d.child(ui::rail_badge(mentions)))
            .on_mouse_down(gpui::MouseButton::Right, {
                let id = channel.id.clone();
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_notify_menu(super::notify_menu::NotifyTarget::Channel(id.clone()), e.position, cx);
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if voice {
                    this.open_stage(id.clone(), window, cx);
                } else if text {
                    this.open_channel(id.clone(), cx);
                } else {
                    cx.open_url(&format!("{base}?server={server_id}"));
                }
            }));
        if seats.is_empty() {
            return chip.into_any_element();
        }
        // A room's people show as a row of faces beside it (`.voice-room-wrapper` in the strip).
        let mut faces = div().flex_none().max_w(px(160.)).overflow_hidden().flex().items_center().gap(px(2.));
        for person in &seats {
            let identity = format!("{}|{}", person.id, person.connection_id);
            let speaking = self.call.as_ref().is_some_and(|c| c.speaking.contains(&identity));
            let picture = self.picture(&person.avatar_url);
            let person_id = person.id.clone();
            faces = faces.child(
                div()
                    .id(SharedString::from(format!("strip-seat-{}", person.connection_id)))
                    .flex_none()
                    .rounded_full()
                    .border_2()
                    .border_color(if speaking { gpui::rgba(0x10b981cc) } else { gpui::rgba(0x00000000) })
                    .tooltip(ui::tooltip(person.name().to_string()))
                    .child(ui::avatar(picture, &person.avatar, &person.color, person.name(), 24.))
                    .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_user_menu(person_id.clone(), e.position, cx);
                    })),
            );
        }
        div().flex_none().flex().items_center().gap(px(2.)).child(chip).child(faces).into_any_element()
    }

    /// The strip itself, with the account card and its menus at the end.
    pub(super) fn render_channel_strip(&self, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let top = self.strip_side() == "top";
        let Some(server) = self.server() else {
            return div().into_any_element();
        };
        // `.space-header` as a card: the name over up to two lines, the chevron, Invite.
        let card = div()
            .id("strip-server")
            .flex_none()
            .max_w(px(196.))
            .min_h(px(40.))
            .pl(px(10.))
            .pr(px(2.))
            .py(px(4.))
            .rounded(px(12.))
            .border_1()
            .border_color(Theme::line())
            .bg(gpui::Hsla::from(Theme::ink()).opacity(0.04))
            .flex()
            .items_center()
            .gap(px(2.))
            .cursor_pointer()
            .tooltip(ui::tooltip(t("sidebar.serverMenu")))
            .child(
                div()
                    .min_w_0()
                    .max_h(px(33.))
                    .overflow_hidden()
                    .font_family(DISPLAY_FONT)
                    .text_size(px(13.5))
                    .line_height(px(16.2))
                    .font_weight(FontWeight::BOLD)
                    .text_color(Theme::ink())
                    .child(server.name.clone()),
            )
            .child(div().flex_none().size(px(26.)).flex().items_center().justify_center().child(icon("chevron-down", 14., Theme::muted())))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_server_menu(cx)));
        let invite = self.can_invite().then(|| {
            div()
                .id("strip-invite")
                .flex_none()
                .size(px(26.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(Theme::hover()))
                .tooltip(ui::tooltip(t("sidebar.menu.createInvite")))
                .child(icon("user-plus", 14., Theme::quiet()))
                .on_click(cx.listener(|this, _, window, cx| this.open_invite(None, window, cx)))
        });
        let mut nav = div().id("strip-nav").flex_1().min_w_0().flex().items_center().gap(px(4.)).overflow_x_scroll();
        let mut categories = server.categories.clone();
        categories.sort_by_key(|c| c.position);
        let mut channels: Vec<&Channel> = server.channels.iter().collect();
        channels.sort_by_key(|c| c.position);
        if !self.layout_hides("events") {
            nav = nav.child(div().flex_none().w(px(150.)).child(self.render_events_chip(cx)));
        }
        for channel in channels.iter().filter(|c| c.category_id.is_none()) {
            nav = nav.child(self.strip_chip(channel, window, cx));
        }
        for category in &categories {
            // `.category-head`: a hairline and the name before its channels.
            nav = nav.child(
                div()
                    .flex_none()
                    .ml(px(8.))
                    .pl(px(8.))
                    .border_l_1()
                    .border_color(Theme::line())
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(Theme::muted())
                    .whitespace_nowrap()
                    .child(category.name.upper()),
            );
            for channel in channels.iter().filter(|c| c.category_id.as_deref() == Some(&category.id)) {
                nav = nav.child(self.strip_chip(channel, window, cx));
            }
        }
        let side_menu = self.layout_text("channels", "left");
        let _ = side_menu;
        div()
            .relative()
            .w_full()
            .flex_none()
            .min_h(px(52.))
            .px(px(10.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .bg(crate::theme::glass("side").unwrap_or(Theme::panel()))
            .when(top, |d| d.border_b_1())
            .when(!top, |d| d.border_t_1())
            .border_color(Theme::line())
            .child(card.children(invite))
            .child(nav)
            .children(self.render_game_server(window, cx).map(|m| div().flex_none().w(px(240.)).child(m)))
            .children(self.render_mini_music_bar(window, cx).map(|m| div().flex_none().w(px(240.)).child(m)))
            .children(self.render_mini_voice_bar(window, cx).map(|m| div().flex_none().w(px(240.)).child(m)))
            .child(self.render_footer(window, cx))
            .child(self.render_footer_menu(cx))
            .children(self.render_status_menu(cx))
            .children(self.render_device_menu(cx))
            .into_any_element()
    }
}
