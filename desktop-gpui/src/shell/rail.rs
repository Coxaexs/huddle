//! The far-left rail (app/components/chat/rail.tsx): Hoffle home with the DM badge, servers with
//! their active pill, unread pill, mention count and voice badge, add and explore, then up to four DMs.

use crate::i18n::tv;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ObjectFit, SharedString, div, img, prelude::*, px, rgb};

use super::Shell;
use crate::i18n::t;
use crate::theme::{Theme, css_color};
use crate::ui::{self, icon, rail_badge};

/// Room left at the bottom for the user card, which overlaps the rail and the sidebar.
pub(super) const FOOTER_ROOM: f32 = 70.;

impl Shell {
    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let dm_unread: u32 = self
            .dms
            .iter()
            .map(|d| self.reads.get(&d.channel_id).map_or(0, |r| r.count))
            .sum();

        let mut rail = div()
            .id("rail")
            .w(px(rail_w()))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(13.))
            .pt(px(18.))
            .pb(px(if self.strip_side().is_empty() { FOOTER_ROOM } else { 18. }))
            .map(|d| crate::theme::panel_bg(d, "rail", Theme::rail_bg()))
            // Channels on the right: the rail goes with them and keeps its hairline on its left.
            .when(self.layout_text("channels", "left") == "right", |d| d.border_l_1().border_color(Theme::line()))
            .overflow_y_scroll();

        // Hoffle home (direct messages).
        let home = self.home;
        rail = rail.child(rail_item(
            home,
            false,
            div()
                .id("brand")
                .relative()
                .size(px(tile()))
                .rounded(px(if tile() < 44. { 0. } else { 16. }))
                .bg(Theme::lavender_soft())
                .border_1()
                .border_color(gpui::rgba(0xa78bfa4d))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(24.))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(Theme::lavender())
                .cursor_pointer()
                .hover(|s| s.bg(Theme::lavender_muted()))
                .when(wa_skin(), |d| d.bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(0x6d6d82), 0.), gpui::linear_color_stop(gpui::rgb(0x34343f), 1.))).border_color(gpui::rgb(0x0a0a10)).text_color(gpui::rgb(0xc8c8d8)))
                .when(wa_skin() && home, |d| d.border_color(gpui::rgb(0x00e800)))
                .tooltip(ui::tooltip(t("rail.dms")))
                .on_click(cx.listener(|this, _, _, cx| this.open_home(cx)))
                .child("h")
                .when(dm_unread > 0 && !home, |d| d.child(div().absolute().right(px(-2.)).bottom(px(-2.)).child(rail_badge(dm_unread))))
                .into_any_element(),
        ));
        rail = rail.child(divider());

        // Loose servers and folders, in server order (railEntries).
        for entry in super::folders::rail_entries(&self.servers, &self.server_folders) {
            match entry {
                super::folders::RailEntry::Server(server) => rail = rail.child(self.rail_server(server, cx)),
                super::folders::RailEntry::Folder(folder, servers) => {
                    let drawn = if self.open_folders.contains(&folder.id) { servers.iter().map(|s| self.rail_server(s, cx)).collect() } else { Vec::new() };
                    rail = rail.child(self.render_rail_folder(&folder, &servers, drawn, cx));
                }
            }
        }

        rail = rail.children(self.render_remote_servers(cx));
        rail = rail
            .child(rail_item(
                false,
                false,
                square_button("add-server", t("rail.createServer"))
                    .text_size(px(24.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(Theme::muted())
                    .child("+")
                    // The rail's + opens the directory on Create.
                    .on_click(cx.listener(|this, _, window, cx| this.open_directory(super::directory::DirTab::Create, window, cx)))
                    .into_any_element(),
            ))
            .child(rail_item(
                false,
                false,
                square_button("explore", t("rail.explore"))
                    .child(icon("compass", 16., Theme::muted()))
                    .on_click(cx.listener(|this, _, window, cx| this.open_directory(super::directory::DirTab::Discover, window, cx)))
                    .into_any_element(),
            ));

        let mut dms: Vec<_> = self.dms.iter().filter(|d| !d.hidden).collect();
        dms.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.last_at.cmp(&a.last_at)));
        // The second divider stays under Explore even with no DMs to list.
        rail = rail.child(divider());
        for dm in dms.into_iter().take(4) {
            let count = self.reads.get(&dm.channel_id).map_or(0, |r| r.count);
            let status = self.presence_of(&dm.user.id);
            let in_call = self.rooms.get(&dm.channel_id).is_some_and(|r| !r.is_empty());
            let open = dm.channel_id.clone();
            let title = if count > 0 { tv("chat.rail.dmNewTitle", &[("name", &(dm.user.name()).to_string()), ("count", &(count).to_string())]) } else { dm.user.name().to_string() };
            let active = self.home && self.channel_id.as_deref() == Some(dm.channel_id.as_str());
            let group = dm.group.is_some();
            rail = rail.child(rail_item(
                active,
                false,
                div()
                    .id(SharedString::from(format!("dm-{}", dm.channel_id)))
                    .relative()
                    .size(px(tile()))
                    .cursor_pointer()
                    .tooltip(ui::tooltip(title))
                    .child(ui::avatar(self.picture(&dm.user.avatar_url), &dm.user.avatar, &dm.user.color, dm.user.name(), tile()))
                    // A group has no presence of its own.
                    .when(!group, |d| d.child(div().absolute().right_0().bottom_0().child(ui::rail_presence_dot(&status, 10., rgb(0x0f0d18)))))
                    .when(in_call, |d| d.child(div().absolute().top_0().right_0().size(px(10.)).rounded_full().bg(Theme::mint())))
                    .when(count > 0, |d| d.child(div().absolute().right(px(-2.)).bottom(px(-2.)).child(rail_badge(count))))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_dm(open.clone(), cx)))
                    .into_any_element(),
            ));
        }
        rail
    }

    /// One server on the rail (also inside an open folder).
    fn rail_server(&self, server: &crate::model::Server, cx: &mut Context<Self>) -> AnyElement {
            let active = !self.home && self.server_id.as_deref() == Some(&server.id);
            let unread = !active && server.channels.iter().any(|c| self.reads.get(&c.id).is_some_and(|r| r.unread));
            let mentions: u32 = server.channels.iter().map(|c| self.reads.get(&c.id).map_or(0, |r| r.mentions)).sum();
            let occupied: Vec<String> = server
                .channels
                .iter()
                .filter(|c| c.is_voice() && self.rooms.get(&c.id).is_some_and(|r| !r.is_empty()))
                .map(|c| {
                    let people: Vec<&str> = self.rooms[&c.id].iter().map(|p| p.name()).collect();
                    format!("🔊 {}: {}", c.name, people.join(", "))
                })
                .collect();
            let color = css_color(&server.color).unwrap_or(Theme::lavender().into());
            let id = server.id.clone();
            let picture = self.picture(&server.icon_url);
            let lettered = picture.is_none();
            let face: AnyElement = match picture {
                Some(url) => img(crate::ui::square(url)).size(px(tile() - 2.)).rounded(px(if tile() < 44. { 0. } else { 14. })).object_fit(ObjectFit::Cover).into_any_element(),
                None => div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(if active { Theme::ink() } else { Theme::muted() })
                    .child(if server.icon.trim().is_empty() { initials(&server.name) } else { server.icon.clone() })
                    .into_any_element(),
            };
            let title = if occupied.is_empty() { server.name.clone() } else { format!("{}\n{}", server.name, occupied.join("\n")) };
            let mark = div()
                .id(SharedString::from(format!("server-{}", server.id)))
                .relative()
                .size(px(tile()))
                .rounded(px(if tile() < 44. { 0. } else { 16. }))
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                // redesign.css "neutral tiles": a lettered tile is ink at 7% (lavender at 22% when open),
                // its colour comes only from a picture.
                .when(active && lettered, |d| d.bg(gpui::Hsla::from(Theme::lavender()).opacity(0.22)).border_color(gpui::rgba(0xa78bfa73)))
                .when(active && !lettered, |d| d.bg(color).border_color(gpui::rgba(0xa78bfa73)))
                .when(!active && lettered, |d| d.bg(Theme::ink_faint()).border_color(gpui::transparent_black()).hover(|s| s.rounded(px(12.))))
                .when(!active && !lettered, |d| d.bg(Theme::ink_faint()).border_color(gpui::transparent_black()).hover(|s| s.bg(Theme::lavender()).rounded(px(12.))))
                .when(wa_skin(), |d| d.bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(0x6d6d82), 0.), gpui::linear_color_stop(gpui::rgb(0x34343f), 1.))).border_color(gpui::rgb(0x0a0a10)).text_color(gpui::rgb(0xc8c8d8)))
                .when(wa_skin() && active, |d| d.border_color(gpui::rgb(0x00e800)).text_color(gpui::rgb(0x00e800)))
                .tooltip(ui::tooltip(title))
                .child(face)
                .when(mentions > 0, |d| d.child(div().absolute().right(px(-2.)).bottom(px(-2.)).child(rail_badge(mentions))))
                .when(!occupied.is_empty(), |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(-2.))
                            .top(px(28.))
                            .size(px(18.))
                            .rounded_full()
                            .bg(Theme::voice_badge())
                            .border_2()
                            .border_color(Theme::panel())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("volume-2", 11., gpui::white())),
                    )
                })
                .on_mouse_down(gpui::MouseButton::Right, {
                    let id = id.clone();
                    cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_notify_menu(super::notify_menu::NotifyTarget::Server(id.clone()), e.position, cx);
                    })
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_server(id.clone(), cx)));
            // Dragging servers: onto the middle merges into a folder, onto the top moves it there.
            let hint = self.server_drop_hint.as_ref().filter(|h| h.id == server.id).map(|h| h.merge);
            let dragged = super::folders::DraggedServer {
                id: server.id.clone(),
                face: self.picture(&server.icon_url),
                label: if server.icon.trim().is_empty() { initials(&server.name) } else { server.icon.clone() },
                color: css_color(&server.color).unwrap_or(Theme::lavender().into()),
            };
            let (target, target2) = (server.id.clone(), server.id.clone());
            let mark = mark
                .when(hint == Some(true), |d| d.rounded(px(12.)).shadow(vec![gpui::BoxShadow { color: Theme::lavender().into(), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(3.) }]))
                .on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                .on_drag_move::<super::folders::DraggedServer>(cx.listener(move |this, e: &gpui::DragMoveEvent<super::folders::DraggedServer>, _, cx| this.server_drag_move(&target, e, cx)))
                .on_drop(cx.listener(move |this, d: &super::folders::DraggedServer, _, cx| this.drop_server_on(d.id.clone(), target2.clone(), cx)));
            div()
                .relative()
                .child(rail_item(active, unread, mark.into_any_element()))
                // `.rail-item.drop-before::before`: a 3px line above, 18% in from each side.
                .when(hint == Some(false), |d| d.child(div().absolute().top(px(-5.)).left(px(11.)).right(px(11.)).h(px(3.)).rounded(px(2.)).bg(Theme::lavender())))
                .into_any_element()
    }

    /// "online", "idle", "dnd" or "offline", from the hub's presence and the member's chosen status.
    pub(super) fn presence_of(&self, user_id: &str) -> String {
        // Your own dot follows your own choice (presenceOf in use-shell-voice.ts): invisible stays
        // invisible to you.
        if user_id == self.me.id {
            return if self.connected { self.my_status() } else { "offline".into() };
        }
        if !self.online.contains(user_id) {
            return "offline".into();
        }
        let chosen = self
            .members
            .values()
            .flat_map(|m| m.iter())
            .find(|m| m.id == user_id)
            .map(|m| m.status.clone())
            .unwrap_or_default();
        match chosen.as_str() {
            "idle" | "dnd" => chosen,
            "invisible" => "offline".into(),
            _ => "online".into(),
        }
    }
}

/// One rail slot: the 60px-wide row with the active pill (4×24) or the unread pill (4×8) at its edge.
fn rail_item(active: bool, unread: bool, child: AnyElement) -> impl IntoElement {
    div()
        .relative()
        .w(px(rail_w()))
        .flex()
        .justify_center()
        .flex_none()
        .when(active || unread, |d| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(if active { 10. } else { 18. }))
                    .w(px(4.))
                    .h(px(if active { 24. } else { 8. }))
                    .rounded_r(px(4.))
                    .bg(if active { Theme::lavender() } else { Theme::ink() }),
            )
        })
        .child(child)
}

/// Classic Winamp (retro.rs) narrows the rail to 40px and squares its 30px tiles.
fn tile() -> f32 {
    if crate::theme::retro_skin() == Some("winamp") { 30. } else { 44. }
}

fn rail_w() -> f32 {
    if crate::theme::retro_skin() == Some("winamp") { 40. } else { 60. }
}

fn divider() -> impl IntoElement {
    div().w(px(32.)).h(px(1.)).flex_none().bg(Theme::divider())
}

fn square_button(id: &'static str, title: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(tile()))
        .rounded(px(if tile() < 44. { 0. } else { 16. }))
        .bg(Theme::ink_faint())
        .border_1()
        .border_color(gpui::transparent_black())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(Theme::lavender_soft()))
        .when(wa_skin(), |d| d.bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(0x6d6d82), 0.), gpui::linear_color_stop(gpui::rgb(0x34343f), 1.))).border_color(gpui::rgb(0x0a0a10)).text_color(gpui::rgb(0xc8c8d8)))
        .tooltip(ui::tooltip(title))
}

fn wa_skin() -> bool {
    crate::theme::retro_skin() == Some("winamp")
}

fn initials(name: &str) -> String {
    let letters: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase();
    if letters.is_empty() { "SV".into() } else { letters }
}
