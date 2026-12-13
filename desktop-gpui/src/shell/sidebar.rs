//! The channel sidebar (app/components/chat/shell/panels.tsx, full mode) and the user card
//! (`.discord-user-footer`) that sits over the bottom of the rail and the sidebar.

use crate::i18n::tv;
use crate::i18n::Upper;
use gpui::{AnyElement, AppContext as _, Context, FontWeight, IntoElement, SharedString, div, prelude::*, px, rgb, linear_gradient, linear_color_stop};

use super::Shell;
use crate::model::{Channel, VoiceParticipant};
use crate::i18n::t;
use crate::theme::{DISPLAY_FONT, Theme};
use crate::ui::{self, card_shadow, icon};

static WA_TRACK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Shell {
    pub(super) fn render_sidebar(&self, window: &gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(server) = self.server() else {
            return sidebar_frame().into_any_element();
        };

        // `.space-header`: a 48px row over a hairline. `.discord-space-trigger` (the whole row up to the
        // invite button) opens the server menu: the space's kind (globe or sparkles), its name (15px
        // Fraunces bold, cut with an ellipsis) and a chevron.
        let can_invite = self.can_invite();
        let header = div()
            .relative()
            .flex_none()
            .when(crate::theme::retro_skin() == Some("msn"), |d| d.mt(px(62.)))
            .h(px(48.))
            .pl(px(16.))
            .pr(px(12.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(Theme::line())
            // msn.css `.space-header`: the sky gradient, "PUBLIC SPACE" over the name.
            .when(crate::theme::retro_skin() == Some("msn"), |d| {
                d.border_color(rgb(0x9ab8e0)).bg(linear_gradient(180., linear_color_stop(rgb(0xe9f2fc), 0.), linear_color_stop(rgb(0xbcd4f1), 1.))).child(
                    div().absolute().top(px(5.)).left(px(16.)).text_size(px(11.)).line_height(px(13.)).text_color(rgb(0x595959)).font_family("Tahoma").child(t(if server.is_public { "sidebar.publicSpace" } else { "sidebar.privateSpace" })),
                )
            })
            .child(
                div()
                    .id("server-menu")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .tooltip(ui::tooltip(t("sidebar.serverMenu")))
                    .when(crate::theme::retro_skin() != Some("msn"), |d| d.child(icon(if server.is_public { "globe" } else { "sparkles" }, 15., Theme::muted())))
                    .when(crate::theme::retro_skin() == Some("msn"), |d| d.pt(px(14.)))
                    .child(crate::theme::style_title(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family(if crate::theme::retro_skin() == Some("msn") { "Tahoma" } else { DISPLAY_FONT })
                            .text_size(px(if crate::theme::retro_skin() == Some("msn") { 14. } else { 15. }))
                            .line_height(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if crate::theme::retro_skin() == Some("msn") { gpui::Hsla::from(rgb(0x000000)) } else { Theme::ink().into() }),
                        if crate::theme::retro_skin() == Some("winamp") { format!("Playlist: {}", server.name) } else { server.name.clone() },
                        true,
                    ))
                    .child(div().flex_none().child(icon("chevron-down", 16., Theme::muted())))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_server_menu(cx))),
            )
            // Create invite, for those who may (canCreateServerInvites).
            .when(can_invite, |d| {
                d.child(
                    div()
                        .id("header-invite")
                        .flex_none()
                        .size(px(34.))
                        .rounded(px(10.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::hover()))
                        .tooltip(ui::tooltip(t("sidebar.menu.createInvite")))
                        .child(icon("user-plus", 17., Theme::quiet()))
                        .on_click(cx.listener(|this, _, window, cx| this.open_invite(None, window, cx))),
                )
            });

        if self.simple() {
            return sidebar_frame()
                .pb(px(super::rail::FOOTER_ROOM))
                .child(header)
                .child(self.render_simple_rooms(server, window, cx))
                .children(self.render_mini_music_bar(window, cx))
                .children(self.render_game_server(window, cx))
                .children(self.render_mini_voice_bar(window, cx))
                .into_any_element();
        }
        let mut nav = div()
            .id("channel-nav")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(4.))
            .px(px(10.))
            .pb(px(20.))
            // TeamSpeak 2: the tree hangs from a dotted line under the server (retro.rs).
            .when(crate::theme::retro_skin() == Some("teamspeak"), |d| d.ml(px(13.)).pl(px(4.)).pr(px(4.)).border_l_1().border_dashed().border_color(rgb(0xa0a0a0)))
            // Winamp's playlist: a black well with green lines, numbered 1., 2., ... (winamp.css `.channel-nav`).
            .when(crate::theme::retro_skin() == Some("winamp"), |d| d.mx(px(6.)).px(px(0.)).bg(gpui::black()).border_1().border_t_0().border_color(rgb(0x0a0a10)))
            .flex()
            .flex_col()
            .gap(px(2.));
        WA_TRACK.store(0, std::sync::atomic::Ordering::Relaxed);

        let manage = self.my_permissions() & (1 << 1) != 0;
        // `.server-banner-header`: inside the list (it scrolls away with the channels), 120px tall, the
        // picture covering it; Customize → Show → Banner switches it off.
        if let Some(url) = server.banner_url.as_deref().filter(|u| !u.is_empty() && !self.layout_hides("banner") && crate::theme::retro_skin() != Some("winamp")) {
            nav = nav.child(div().flex_none().w_full().h(px(120.)).mt(px(6.)).mb(px(-4.)).rounded(px(14.)).overflow_hidden().child(gpui::img(self.client.absolute(url)).size_full().object_fit(gpui::ObjectFit::Cover)));
        }
        nav = nav
            // Measured: the label's text box is 109–127 and the events chip starts at 134.
            .child(
                div()
                    .flex_none()
                    .pt(px(16.))
                    .pb(px(5.))
                    .pl(px(8.))
                    .pr(px(7.))
                    .h(px(39.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::muted())
                    .child(crate::theme::label(t("sidebar.channels")))
                    // `.section-actions`: add a category, and the five-kind "+".
                    .when(manage, |d| {
                        let soft = rgb(0xa09ca4);
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .id("add-category")
                                        .px(px(4.))
                                        .py(px(2.))
                                        .flex()
                                        .items_center()
                                        .gap(px(1.))
                                        .cursor_pointer()
                                        .tooltip(ui::tooltip(t("sidebar.addCategory")))
                                        .child(icon("chevron-down", 14., soft))
                                        .child(icon("plus", 14., soft))
                                        .on_click(cx.listener(|this, _, window, cx| this.prompt_add_category(window, cx))),
                                )
                                .child(
                                    div()
                                        .relative()
                                        .child(
                                            div()
                                                .id("create-channel")
                                                .px(px(4.))
                                                .py(px(2.))
                                                .cursor_pointer()
                                                .tooltip(ui::tooltip(t("sidebar.createChannel")))
                                                .child(icon("plus", 14., soft))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.kind_menu = if this.kind_menu == Some(None) { None } else { Some(None) };
                                                    cx.notify();
                                                })),
                                        )
                                        .children((self.kind_menu == Some(None)).then(|| self.render_kind_menu(None, cx))),
                                ),
                        )
                    }),
            )
            .children((!self.layout_hides("events")).then(|| self.render_events_chip(cx)));

        let mut categories = server.categories.clone();
        categories.sort_by_key(|c| c.position);
        let mut channels: Vec<&Channel> = server.channels.iter().collect();
        channels.sort_by_key(|c| c.position);

        for channel in channels.iter().filter(|c| c.category_id.is_none()) {
            nav = nav.child(self.render_channel(channel, window, cx));
        }
        for category in &categories {
            let members: Vec<&&Channel> = channels.iter().filter(|c| c.category_id.as_deref() == Some(&category.id)).collect();
            let collapsed = self.collapsed.contains(&category.id);
            let id = category.id.clone();
            let (rid, rname) = (category.id.clone(), category.name.clone());
            let (pid, did, dname) = (category.id.clone(), category.id.clone(), category.name.clone());
            let menu_here = self.kind_menu.as_ref().is_some_and(|m| m.as_deref() == Some(category.id.as_str()));
            let actions = manage.then(|| {
                let btn = |id: String, label: &'static str| {
                    div()
                        .id(SharedString::from(id))
                        .px(px(5.))
                        .py(px(2.))
                        .rounded(px(6.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .text_color(Theme::muted())
                        .cursor_pointer()
                        .hover(|s| s.text_color(Theme::ink()).bg(Theme::lavender_soft()))
                        .child(label)
                };
                div()
                    .ml_auto()
                    .flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .relative()
                            .child(btn(format!("cat-add-{}", category.id), "+").tooltip(ui::tooltip(t("sidebar.addChannelHere"))).on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let here = Some(pid.clone());
                                this.kind_menu = if this.kind_menu.as_ref() == Some(&here) { None } else { Some(here) };
                                cx.notify();
                            })))
                            .children(menu_here.then(|| self.render_kind_menu(Some(category.id.clone()), cx))),
                    )
                    .child(btn(format!("cat-del-{}", category.id), "×").tooltip(ui::tooltip(t("sidebar.deleteCategory"))).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.confirm_delete_category(did.clone(), dname.clone(), cx);
                    })))
            });
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("cat-{}", category.id)))
                    .flex_none()
                    .pt(px(7.))
                    .min_h(px(30.))
                    .pl(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(manage, |d| {
                        d.on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.prompt_rename_category(rid.clone(), rname.clone(), window, cx);
                        }))
                    })
                    .cursor_pointer()
                    .text_color(Theme::muted())
                    .hover(|s| s.text_color(Theme::ink()))
                    .child(
                        div()
                            .flex_none()
                            .size(px(14.))
                            .when(collapsed, |d| d.child(icon("chevron-right", 14., Theme::muted())))
                            .when(!collapsed, |d| d.child(icon("chevron-down", 14., Theme::muted()))),
                    )
                    // `.category-toggle span`: wraps inside what the actions leave (177px less 4px
                    // padding each side, the caret and its 6px gap).
                    .child(div().ml(px(6.)).flex_none().child(ui::tracked(window, &category.name.upper(), 11., FontWeight::BOLD, 0.66, 16.5, if manage { 149. } else { 185. })))
                    .children(actions)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed.remove(&id) {
                            this.collapsed.insert(id.clone());
                        }
                        cx.notify();
                    }))
                    // categoryDropProps(): dropped on the category, a channel goes last in it.
                    .when(manage, |d| {
                        let cat = category.id.clone();
                        d.drag_over::<DraggedChannel>(|s, _, _, _| s.text_color(Theme::ink()).bg(Theme::hover()))
                            .on_drop(cx.listener(move |this, dragged: &DraggedChannel, _, cx| this.drop_channel(dragged.id.clone(), Some(cat.clone()), None, cx)))
                    }),
            );
            if !collapsed {
                for channel in members {
                    nav = nav.child(self.render_channel(channel, window, cx));
                }
            }
        }

        // `aside.sidebar` keeps 70px under the list for the user card; the list scrolls above it.
        sidebar_frame()
            .pb(px(super::rail::FOOTER_ROOM))
            .child(header)
            .children(self.render_widget_area("sidebar-top", window, cx))
            .child(nav)
            .children(self.render_widget_area("sidebar-bottom", window, cx))
            .children(self.render_mini_music_bar(window, cx))
                .children(self.render_game_server(window, cx))
                .children(self.render_mini_voice_bar(window, cx))
            .into_any_element()
    }

    /// renderKindMenu(): the five kinds to make, under the "+" that opened it.
    fn render_kind_menu(&self, category: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        let mut menu = div()
            .id("kind-menu")
            .absolute()
            .top(px(24.))
            .right_0()
            .w(px(200.))
            .p(px(6.))
            .rounded(px(12.))
            .bg(Theme::paper())
            .border_1()
            .border_color(Theme::line())
            .shadow(vec![
                gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.55), offset: gpui::point(px(0.), px(20.)), blur_radius: px(50.), spread_radius: px(0.) },
                gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.4), offset: gpui::point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(0.) },
            ])
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.kind_menu = None;
                cx.notify();
            }));
        for (kind, _, glyph, ..) in super::channel_tools::CHANNEL_KINDS {
            let label = super::channel_tools::kind_label(kind);
            let category = category.clone();
            menu = menu.child(
                div()
                    .id(SharedString::from(format!("kind-{kind}")))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.5))
                    // A 14px icon inside the 1.2 line box: rows come out 33.8px.
                    .line_height(px(17.8))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::ink())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::lavender_soft()).text_color(Theme::lavender()))
                    .child(icon(glyph, 14., Theme::ink()))
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.prompt_create_channel(kind, category.clone(), window, cx);
                    })),
            );
        }
        gpui::deferred(menu).with_priority(3).into_any_element()
    }

    fn render_channel(&self, channel: &Channel, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        if channel.is_voice() {
            let room = self.render_voice_room(channel, window, cx);
            if !self.can_move_voice_members() {
                return room;
            }
            // A moderator drops a seat from another room here (onDragOver/onDrop in chat-shell-renderers.tsx):
            // not onto the room they are already in.
            let target = channel.id.clone();
            let here: Vec<String> = self.rooms.get(&channel.id).map(|v| v.iter().map(|p| p.id.clone()).collect()).unwrap_or_default();
            let ok = {
                let here = here.clone();
                move |d: &DraggedVoiceMember| !here.contains(&d.id)
            };
            return div()
                .drag_over::<DraggedVoiceMember>(move |s, d, _, _| if ok(d) { s.bg(gpui::Hsla::from(Theme::lavender()).opacity(0.14)).rounded(px(12.)) } else { s })
                .on_drop(cx.listener(move |this, d: &DraggedVoiceMember, _, cx| {
                    if !here.contains(&d.id) {
                        this.move_member(d.id.clone(), target.clone(), cx);
                    }
                }))
                .child(room)
                .into_any_element();
        }
        // Under a voice room's stage no text channel is the one open.
        let selected = self.channel_id.as_deref() == Some(&channel.id) && self.stage.is_none();
        let unread = !selected && self.reads.get(&channel.id).is_some_and(|r| r.unread);
        let mentions = self.reads.get(&channel.id).map_or(0, |r| r.mentions);
        let id = channel.id.clone();
        let text = channel.is_text() || channel.kind == "forum";
        let base = self.client.base().to_string();
        let server_id = channel.server_id.clone();
        let simple = self.simple();
        let ts = crate::theme::retro_skin() == Some("teamspeak");
        let wa = crate::theme::retro_skin() == Some("winamp");
        let track = if wa { WA_TRACK.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 2 } else { 0 };
        let cyber = crate::theme::active_theme() == "cyberpunk";
        let mc = crate::theme::active_theme() == "minecraft";
        div()
            .id(SharedString::from(format!("channel-{}", channel.id)))
            .relative()
            // Simple: in a crowded list Chrome shrinks these rows down to their text line while the
            // labels and talk-room cards keep their size; past that the list is cut off.
            .when(!simple, |d| d.flex_none())
            .when(simple, |d| d.flex_shrink().min_h(px(21.75)))
            .h(px(if simple { 36.4 } else { 38. }))
            .px(px(10.))
            .mx(px(1.))
            .rounded(px(12.))
            .flex()
            .items_center()
            .gap(px(9.))
            .cursor_pointer()
            .text_size(px(if simple { 14.5 } else { 13. }))
            .line_height(px(if simple { 21.75 } else { 19.5 }))
            .when(selected, |d| d.bg(Theme::lavender_soft()).text_color(Theme::lavender()).font_weight(FontWeight::BOLD))
            // The theme CSS's own selected row (gradient wash, edge, text colour, italic).
            .when_some(crate::theme::selected_row().filter(|_| selected && !ts), |d, (bg, edge, w, text, radius, italic)| {
                d.bg(bg).rounded(px(radius)).when_some(text, |d, c| d.text_color(c)).when(italic, |d| d.italic()).child(div().absolute().inset_0().rounded(px(radius)).border_l(px(w)).border_color(edge))
            })
            // `.channel.selected` (redesign.css): a 2px accent edge on its left, in every mode.
            .when(selected && !ts && !cyber && !mc && crate::theme::selected_row().is_none(), |d| d.child(div().absolute().inset_0().rounded(px(12.)).border_l_2().border_color(Theme::lavender())))
            // cyberpunk.css `.channel.selected`: a solid yellow block, square, dark text (the cut corner is not drawn).
            .when(selected && cyber, |d| d.rounded(px(0.)).bg(gpui::rgb(0xfcee0a)).text_color(gpui::rgb(0x07070b)))
            // The clip-path's cut corner: a triangle in the sidebar's colour over the block's bottom-right.
            .when(selected && cyber, |d| {
                let bg = Theme::panel();
                d.child(gpui::canvas(|_, _, _| (), move |b, _, window, _| {
                    let (r, bt) = (b.right(), b.bottom());
                    let mut path = gpui::PathBuilder::fill();
                    path.move_to(gpui::point(r, bt - b.size.height * 0.4));
                    path.line_to(gpui::point(r, bt));
                    path.line_to(gpui::point(r - px(10.), bt));
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, bg);
                    }
                }).absolute().inset_0())
            })
            // minecraft.css `.channel.selected`: the hotbar slot, a white ring inside a black one on 45% black.
            .when(selected && mc, |d| {
                d.rounded(px(0.)).bg(gpui::hsla(0., 0., 0., 0.45)).text_color(gpui::white()).child(div().absolute().inset_0().border_2().border_color(gpui::white()).child(div().size_full().border_2().border_color(gpui::black())))
            })
            .when(!selected, |d| {
                // Simple marks unread rooms (`has-unread`) with the pill alone.
                d.text_color(if unread && !simple { Theme::ink() } else { Theme::quiet() })
                    .font_weight(if unread && !simple { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                    .hover(|s| s.bg(Theme::hover()).text_color(Theme::ink()))
            })
            // TeamSpeak 2's channel tree: 20px Tahoma rows, the open one in selection blue (retro.rs).
            .when(ts, |d| {
                d.h(px(20.)).px(px(4.)).mx(px(0.)).rounded(px(0.)).gap(px(5.)).font_family("Tahoma").text_size(px(11.)).line_height(px(18.)).font_weight(FontWeight::NORMAL).text_color(if selected { gpui::white() } else { gpui::black() }).when(selected, |d| d.bg(rgb(0x316ac5))).hover(|s| s.bg(rgb(0xe8eefa)))
            })
            // msn.css `.channel`: 2px corners, 12px black; the open one in the selection gradient.
            .when(crate::theme::retro_skin() == Some("msn"), |d| {
                d.rounded(px(2.)).h(px(22.)).px(px(6.)).mx(px(0.)).gap(px(6.)).font_family("Tahoma").text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::NORMAL).text_color(gpui::black()).border_1().border_color(gpui::transparent_black())
                    .when(selected, |d| d.bg(linear_gradient(180., linear_color_stop(rgb(0xdcebfc), 0.), linear_color_stop(rgb(0xc1dbfa), 1.))).border_color(rgb(0x7da2ce)).font_weight(FontWeight::SEMIBOLD))
                    .hover(|s| s.bg(linear_gradient(180., linear_color_stop(rgb(0xf2f8fe), 0.), linear_color_stop(rgb(0xd9ebfc), 1.))).border_color(rgb(0xb8d6fb)))
            })
            // Winamp's playlist lines: 19px, green, the open one in selection blue.
            .when(wa, |d| {
                d.h(px(19.)).px(px(8.)).mx(px(0.)).rounded(px(0.)).gap(px(5.)).text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::NORMAL).text_color(if selected { gpui::white() } else { gpui::Hsla::from(rgb(0x00e800)) }).when(selected, |d| d.bg(rgb(0x0000c6))).hover(|s| s.bg(rgb(0x0a0a2e)))
            })
            .when(unread, |d| {
                d.child(
                    // Centred on the row, which may have shrunk.
                    div().absolute().left(px(-11.)).top_0().bottom_0().flex().items_center().child(div().w(px(4.)).h(px(8.)).rounded_r(px(4.)).bg(Theme::ink())),
                )
            })
            // Simple hides the channel's kind icon and lock.
            .when(wa, |d| d.child(format!("{track}.")))
            .when(!simple && !wa, |d| d.child(icon(channel.icon(), if ts { 14. } else { 16. }, if ts { if selected { gpui::white() } else { gpui::Hsla::from(rgb(0x1d5fb0)) } } else if selected && cyber { gpui::Hsla::from(rgb(0x07070b)) } else if selected && mc { gpui::Hsla::from(gpui::white()) } else if selected { gpui::Hsla::from(Theme::lavender()) } else { gpui::Hsla::from(Theme::quiet()) })))
            .child(div().flex_1().min_w_0().truncate().child(channel.name.clone()))
            .when(channel.private && !simple, |d| d.child(icon("lock", 12., Theme::quiet())))
            .when(mentions > 0 && !selected, |d| d.child(ui::rail_badge(mentions)))
            // `.channel-invite`: hidden until the row is hovered (55%), full on its own hover.
            .when(!simple && self.can_invite(), |d| {
                let target = channel.id.clone();
                d.group("channel-row").child(
                    div()
                        .id(SharedString::from(format!("channel-invite-{}", channel.id)))
                        .flex_none()
                        .px(px(2.))
                        .when(mentions > 0 && !selected, |d| d.ml(px(-5.)))
                        .opacity(0.)
                        .group_hover("channel-row", |s| s.opacity(0.55))
                        .hover(|s| s.opacity(1.))
                        .tooltip(ui::tooltip(t("chat.renderer.createInvite").to_string()))
                        .child(icon("user-plus", 14., Theme::muted()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.open_invite(Some(target.clone()), window, cx);
                        })),
                )
            })
            .on_mouse_down(gpui::MouseButton::Right, {
                let id = channel.id.clone();
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_notify_menu(super::notify_menu::NotifyTarget::Channel(id.clone()), e.position, cx);
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if text {
                    this.open_channel(id.clone(), cx);
                } else {
                    // Forums and the other richer kinds are not native yet: hand over to the web app.
                    cx.open_url(&format!("{base}?server={server_id}"));
                }
            }))
            .map(|row| self.arrangeable(row, channel, cx))
            .into_any_element()
    }

    fn render_voice_room(&self, channel: &Channel, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let people: &[VoiceParticipant] = self.rooms.get(&channel.id).map(|v| v.as_slice()).unwrap_or(&[]);
        let connected = self.call.as_ref().is_some_and(|c| c.channel_id == channel.id);
        let id = channel.id.clone();
        let title = if channel.topic.is_empty() { channel.name.clone() } else { format!("{} — {}", channel.name, channel.topic) };
        let row = div()
            .id(SharedString::from(format!("room-{}", channel.id)))
            .flex_none()
            .h(px(38.))
            .px(px(10.))
            .mx(px(1.))
            .rounded(px(12.))
            .flex()
            .items_center()
            .gap(px(13.))
            .cursor_pointer()
            .text_size(px(13.))
            .line_height(px(19.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(Theme::quiet())
            .hover(|s| s.bg(Theme::hover()).text_color(Theme::ink()))
            .when(connected, |d| d.bg(Theme::lavender_soft()))
            .tooltip(ui::tooltip(title.clone()))
            .on_mouse_down(gpui::MouseButton::Right, {
                let id = channel.id.clone();
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_notify_menu(super::notify_menu::NotifyTarget::Channel(id.clone()), e.position, cx);
                })
            })
            .child(icon(channel.icon(), 16., if connected { Theme::mint() } else { Theme::quiet() }))
            .child(div().flex_1().min_w_0().truncate().when(connected, |d| d.text_color(Theme::lavender_light())).child(channel.name.clone()))
            .when(connected, |d| {
                d.child(
                    div()
                        .px(px(6.))
                        .h(px(18.))
                        .rounded(px(9.))
                        .bg(gpui::rgba(0x4ade8026))
                        .text_color(Theme::mint())
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .flex()
                        .items_center()
                        .child(if people.is_empty() { "connected".to_string() } else { tv("chat.renderer.activeCount", &[("count", &(people.len()).to_string())]) }),
                )
            })
            .when(!connected && !people.is_empty(), |d| {
                d.child(
                    div()
                        .px(px(5.))
                        .h(px(18.))
                        .rounded(px(4.))
                        .bg(Theme::live_bg())
                        .text_color(Theme::live_fg())
                        .text_size(px(8.))
                        .font_weight(FontWeight::BLACK)
                        .flex()
                        .items_center()
                        .child(t("voiceStage.live")),
                )
            })
            .on_mouse_down(gpui::MouseButton::Right, {
                let id = channel.id.clone();
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_notify_menu(super::notify_menu::NotifyTarget::Channel(id.clone()), e.position, cx);
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| this.open_stage(id.clone(), window, cx)));
        let row = self.arrangeable(row, channel, cx);

        if connected {
            // `.voice-room-wrapper.voice-active-contour`: the joined room as a card, its name in the
            // light accent (wrapping), "N active" in green, the seats under it.
            let room = div()
                .id(SharedString::from(format!("room-{}", channel.id)))
                .flex_none()
                .min_h(px(38.))
                .px(px(4.))
                .py(px(2.))
                .rounded(px(12.))
                .flex()
                .items_center()
                .gap(px(9.))
                .cursor_pointer()
                .text_size(px(13.))
                .line_height(px(19.5))
                .font_weight(FontWeight::SEMIBOLD)
                .tooltip(ui::tooltip(title.clone()))
                .child(icon(channel.icon(), 16., gpui::rgb(0x9a96a0)))
                .child(div().flex_1().min_w_0().text_color(gpui::rgb(0xc4b5fd)).child(channel.name.clone()))
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(6.))
                        .bg(gpui::rgba(0x10b98126))
                        .border_1()
                        .border_color(gpui::rgba(0x10b9814d))
                        .text_size(px(10.))
                        .line_height(px(15.))
                        .text_color(gpui::rgb(0x34d399))
                        .child(tv("chat.renderer.activeCount", &[("count", &(people.len().max(1)).to_string())])),
                )
                // `.channel-delete` (the hover-only ×) keeps its 17px even unseen.
                .when(self.can_arrange_channels(), |d| d.child(div().flex_none().w(px(17.))))
                .on_click({
                    let id = channel.id.clone();
                    cx.listener(move |this, _, window, cx| this.open_stage(id.clone(), window, cx))
                });
            let mut seats = div().flex().flex_col().pt(px(3.)).pb(px(7.)).pl(px(6.));
            for person in people {
                seats = seats.child(self.render_voice_member(person, true, 28., window, cx));
            }
            return div()
                .flex_none()
                .mx(px(7.))
                .my(px(4.))
                .p(px(8.))
                .rounded(px(12.))
                .bg(gpui::rgba(0x252040e0))
                .border_1()
                .border_color(gpui::rgba(0xffffff12))
                .shadow(vec![
                    gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: gpui::point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(0.) },
                    gpui::BoxShadow { color: gpui::rgba(0x10b98133).into(), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(1.) },
                ])
                .child(room)
                .child(seats)
                .children(if people.is_empty() { None } else { self.render_watch_party_row(&channel.id, cx) })
                .into_any_element();
        }
        let _ = &row;
        let mut wrapper = div().flex().flex_col().flex_none().child(row);
        if !people.is_empty() {
            // Measured: the first seat sits 3px under the room, the next channel 8px under the last seat.
            let mut list = div().flex().flex_col().pt(px(3.)).pb(px(8.)).pl(px(36.)).pr(px(1.));
            for person in people {
                list = list.child(self.render_voice_member(person, connected, 33., window, cx));
            }
            wrapper = wrapper.child(list).children(self.render_watch_party_row(&channel.id, cx));
        }
        wrapper.into_any_element()
    }

    fn render_voice_member(&self, person: &VoiceParticipant, in_this_room: bool, height: f32, window: &gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let identity = format!("{}|{}", person.id, person.connection_id);
        let speaking = in_this_room && self.call.as_ref().is_some_and(|c| c.speaking.contains(&identity));
        let me = self.connection_id.as_deref() == Some(person.connection_id.as_str());
        let elapsed = ((self.hub_now() - person.joined_at) / 1000.).max(0.) as u64;
        let picture = self.picture(&person.avatar_url);
        let person_id = person.id.clone();
        let draggable = self.can_move_voice_members() && !person.id.starts_with("bot:");
        let dragged = DraggedVoiceMember { id: person.id.clone(), name: person.name().to_string() };
        div()
            .id(SharedString::from(format!("seat-{}", person.connection_id)))
            // `.voice-member.draggable-member`: a moderator can drag a person onto another voice room.
            .when(draggable, |d| d.cursor(gpui::CursorStyle::OpenHand).on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone())))
            // Right click: the music bot's own menu, anyone else's user menu.
            .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if person_id == "bot:music" {
                    this.open_bot_menu(super::bot_menu::BotKind::Music, e.position, cx);
                } else {
                    this.open_user_menu(person_id.clone(), e.position, cx);
                }
            }))
            .h(px(height))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(12.))
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if speaking { Theme::ink() } else { Theme::quiet() })
            .child(
                div()
                    .rounded_full()
                    .border_2()
                    .border_color(if speaking { gpui::rgba(0x10b981cc) } else { gpui::rgba(0x00000000) })
                    .child(ui::avatar(picture, &person.avatar, &person.color, person.name(), 24.)),
            )
            .child({
                // StyledName for everyone but you ("You" is plain), then " (speaking)".
                let style = if me { None } else { self.name_style(&person.id) };
                let shown = if me { crate::i18n::t("chat.overlay.you") } else { person.name().to_string() };
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .child(crate::names::styled_name(&shown, style.as_ref(), 12., FontWeight::SEMIBOLD, if speaking { Theme::ink().into() } else { Theme::quiet().into() }, window, cx))
                    .when(speaking, |d| d.child(t("chat.renderer.speakingSuffix")))
            })
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .text_color(Theme::quiet())
                    .child(duration(elapsed)),
            )
            .child(div().flex_1())
            .when(person.screen_stream_id.is_some(), |d| {
                d.child(
                    div()
                        .px(px(5.))
                        .h(px(16.))
                        .rounded(px(4.))
                        .bg(Theme::badge())
                        .text_color(gpui::white())
                        .text_size(px(8.))
                        .font_weight(FontWeight::BLACK)
                        .flex()
                        .items_center()
                        .child(t("chat.renderer.live")),
                )
            })
            .when(person.bot, |d| d.child(icon("audio-lines", 14., Theme::mint())))
            .when(speaking && !person.bot, |d| d.child(icon("mic", 14., Theme::mint())))
            .when(person.deafened && !person.bot, |d| d.child(icon("headphone-off", 14., Theme::badge())))
            .when(person.muted && !person.deafened && !person.bot && !speaking, |d| d.child(icon("mic-off", 14., Theme::badge())))
    }

    /// `.discord-user-footer`: avatar, name, status, then mic, headphones and settings.
    pub(super) fn render_footer(&self, window: &gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        // user-footer.tsx: your custom status, else your presence (also while in a call).
        let presence = self.my_status();
        let status = self.my_custom_status().unwrap_or_else(|| t(&format!("presence.{presence}")));
        // `.user-footer-presence-dot`: your chosen presence (grey while not connected).
        let dot_color = if self.connected { super::status_menu::presence_color(&presence) } else { Theme::muted() };
        let control = |id: &'static str, name: &'static str, off: bool| {
            div()
                .id(id)
                .h(px(32.))
                .px(px(3.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(Theme::hover()))
                .child(icon(name, 18., if off { Theme::badge() } else { Theme::muted() }))
        };
        // Built before the closures below borrow `cx`.
        let footer_name = match crate::names::NameStyle::from_profile(self.me.profile_style.as_ref()) {
            Some(style) => crate::names::styled_name(self.me.name(), Some(&style), 13., FontWeight::EXTRA_BOLD, Theme::ink().into(), window, cx),
            None => ui::fit(window, self.me.name(), FontWeight::EXTRA_BOLD, 13., px(if self.simple() { 170. } else { 96. })).into_any_element(),
        };
        // `.user-footer-chevron`: its own button beside the mic / headphones one.
        let chevron = |id: &'static str, which: &'static str, label: &'static str| {
            div()
                .id(id)
                .h(px(32.))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(icon("chevron-down", 12., Theme::muted()))
                .tooltip(ui::tooltip(t(label)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_device_menu(which, cx);
                }))
        };
        // The nameplate behind your card (cosmetics on, a plate picked).
        let plate = (!self.me.disabled_modules.iter().any(|m| m == "cosmetics") && crate::cosmetics::has_nameplate(&self.me.nameplate)).then(|| crate::cosmetics::nameplate_image(&self.me.nameplate, 156., 42., window.scale_factor())).flatten().map(|image| gpui::img(gpui::ImageSource::Render(image)).absolute().top_0().left_0().size_full().object_fit(gpui::ObjectFit::Fill).into_any_element());
        let plated = plate.is_some();
        let plate_text = |c: gpui::Hsla| if plated { gpui::white() } else { c };
        div()
            .when(self.strip_side().is_empty(), |d| {
                d.absolute().bottom(px(8.)).when(self.layout_text("channels", "left") == "right", |d| d.right(px(8.))).when(self.layout_text("channels", "left") != "right", |d| d.left(px(8.)))
            })
            .when(!self.strip_side().is_empty(), |d| d.relative().flex_none())
            .w(px(if self.strip_side().is_empty() { 284. } else { 230. }))
            .h(px(54.))
            // TeamSpeak 2: a raised grey strip across the foot of the channel tree (retro.rs).
            .when(crate::theme::retro_skin() == Some("teamspeak"), |d| d.left(px(3.)).bottom(px(2.)).w(px(264.)))
            .when(crate::theme::retro_skin() == Some("winamp"), |d| d.left(px(44.)).bottom(px(6.)).w(px(268.)))
            // MSN: your own card sits at the top of the contact list, as in Messenger (retro.rs).
            .when(crate::theme::retro_skin() == Some("msn"), |d| d.top(px(8.)).left(px(68.)).w(px(224.)))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(if matches!(crate::theme::retro_skin(), Some("teamspeak" | "msn")) { 0. } else { 16. }))
            .bg(if crate::theme::retro_skin() == Some("msn") { gpui::Hsla::from(gpui::rgba(0xffffff66)) } else { Theme::card().into() })
            .border_1()
            .border_color(if crate::theme::retro_skin() == Some("msn") { gpui::Hsla::from(gpui::rgba(0x00000000)) } else { Theme::line().into() })
            .when(crate::theme::retro_skin() != Some("msn"), |d| d.shadow(card_shadow()))
            .flex()
            .items_center()
            .gap(px(8.))
            // `.user-footer-profile`: avatar and name open the status menu.
            .child(
                div()
                    .id("footer-profile")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(10.))
                    // `.user-footer-profile:hover`: lavender at 8% (black at 5% under light).
                    .hover(|s| s.bg(if crate::theme::active_base() == "light" { gpui::hsla(0., 0., 0., 0.05) } else { gpui::Hsla::from(Theme::lavender()).opacity(0.08) }))
                    .cursor_pointer()
                    // `.user-footer-profile.has-nameplate`: the plate behind the card, 4px 8px, 10px corners.
                    .when(plated, |d| d.relative().overflow_hidden().px(px(2.)))
                    .children(plate)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_status_menu(cx)))
                    // `title`: the name and what it says under it.
                    .tooltip(ui::tooltip(format!("{} · {}", self.me.name(), status)))
                    .child(
                div()
                    .relative()
                    .ml(px(6.))
                    .child(crate::cosmetics::decorate(ui::avatar_with(self.picture(&self.me.avatar_url), &self.me.avatar, &self.me.color, self.me.name(), 32., 16., FontWeight::BOLD, Theme::ink().into()), if self.me.disabled_modules.iter().any(|m| m == "cosmetics") { "" } else { self.me.avatar_frame.as_str() }, 32.))
                    .child(
                        div()
                            .absolute()
                            .right(px(-1.))
                            .bottom(px(-1.))
                            .child(div().size(px(10.)).rounded_full().bg(dot_color).border_2().border_color(rgb(0x16131f))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        // `.user-footer-name` is 96px here; the ellipsis is measured at its 800 weight.
                        div()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_size(px(13.))
                            .line_height(px(15.6))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(plate_text(Theme::ink().into()))
                            .child(footer_name),
                    )
                    // `.streamer-badge` (StreamerModeBadge): its own row while Streamer Mode is on.
                    .when(super::settings::streamer_active(), |d| {
                        d.child(
                            div()
                                .id("streamer-badge")
                                // A column's item stretches: the pill is the column's width.
                                .w_full()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded_full()
                                .bg(rgb(0x8e44ad))
                                .text_size(px(10.))
                                .line_height(px(12.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui::white())
                                .whitespace_nowrap()
                                .tooltip(ui::tooltip(t("privacy.streamerDesc")))
                                .child(t("streamer.badge")),
                        )
                    })
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .line_height(px(13.2))
                            .text_color(plate_text(Theme::muted().into()))
                            .child(status),
                    ),
            ),
            )
            // Simple keeps only the settings button here (the call has its own buttons).
            .when(!self.simple(), |d| {
                d.child(
                    control("mic", if self.muted { "mic-off" } else { "mic" }, self.muted)
                        .child(chevron("mic-chevron", "mic", "footer.inputOptions"))
                        .tooltip(ui::tooltip(t(if self.muted { "footer.unmute" } else { "footer.mute" })))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))),
                )
                .child(
                    control("deafen", if self.deafened { "headphone-off" } else { "headphones" }, self.deafened)
                        .child(chevron("deafen-chevron", "speaker", "footer.outputOptions"))
                        .tooltip(ui::tooltip(t(if self.deafened { "footer.undeafen" } else { "footer.deafen" })))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_deafen(cx))),
                )
            })
            .child(
                control("settings", "settings", false)
                    .tooltip(ui::tooltip(t("footer.userSettings")))
                    .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx))),
            )
    }
}

impl Shell {
    /// The Simple interface (users.ui_mode = "simple"; HOFFLE_UI_MODE overrides it for tests).
    pub(super) fn simple(&self) -> bool {
        match std::env::var("HOFFLE_UI_MODE").ok().as_deref() {
            Some(mode) => mode == "simple",
            None => self.me.ui_mode.as_deref() == Some("simple"),
        }
    }

    /// SimpleRooms (panels.tsx): every room in two plain lists, Chat and Talk.
    fn render_simple_rooms(&self, server: &crate::model::Server, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let mut categories = server.categories.clone();
        categories.sort_by_key(|c| c.position);
        let mut channels: Vec<&Channel> = server.channels.iter().collect();
        channels.sort_by_key(|c| c.position);
        let mut all: Vec<&Channel> = channels.iter().filter(|c| c.category_id.is_none()).copied().collect();
        for category in &categories {
            all.extend(channels.iter().filter(|c| c.category_id.as_deref() == Some(&category.id)).copied());
        }
        let muted: gpui::Hsla = Theme::muted().into();
        let label = |icon_name: &'static str, text: String, first: bool| {
            div()
                .flex_none()
                .mt(px(if first { 4. } else { 12. }))
                .mx(px(4.))
                .mb(px(4.))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.5))
                .line_height(px(18.75))
                .text_color(muted)
                .child(icon(icon_name, 16., muted))
                .child(text)
        };
        let mut nav = div().id("simple-rooms").flex_1().min_h_0().overflow_y_scroll().pt(px(4.)).px(px(10.)).pb(px(10.)).flex().flex_col().gap(px(3.));
        let chat: Vec<&Channel> = all.iter().filter(|c| !c.is_voice()).copied().collect();
        let talk: Vec<&Channel> = all.iter().filter(|c| c.is_voice()).copied().collect();
        if !chat.is_empty() {
            nav = nav.child(label("message-circle", t("simple.chat"), true));
            for channel in chat {
                nav = nav.child(self.render_channel(channel, window, cx));
            }
        }
        if !talk.is_empty() {
            nav = nav.child(label("mic", t("simple.talk"), false));
            for channel in talk {
                nav = nav.child(self.render_talk_room(channel, cx));
            }
        }
        nav.into_any_element()
    }

    /// A voice room as a card: its name, who is in it, and Join (or "· empty").
    fn render_talk_room(&self, channel: &Channel, cx: &mut Context<Self>) -> AnyElement {
        let people: &[VoiceParticipant] = self.rooms.get(&channel.id).map(|v| v.as_slice()).unwrap_or(&[]);
        let here = self.call.as_ref().is_some_and(|c| c.channel_id == channel.id);
        let live = !people.is_empty();
        let ink: gpui::Hsla = Theme::ink().into();
        let go_ink = crate::theme::mix(Theme::mint(), 0.75, Theme::ink());
        let id = channel.id.clone();
        let mut faces = div().flex().items_center();
        for (n, person) in people.iter().take(5).enumerate() {
            faces = faces.child(
                div()
                    .when(n > 0, |d| d.ml(px(-7.)))
                    .size(px(26.))
                    .rounded_full()
                    .border_2()
                    .border_color(Theme::panel())
                    .child(ui::avatar_with(self.picture(&person.avatar_url), &person.avatar, &person.color, person.name(), 22., 10., FontWeight::NORMAL, Theme::ink().into())),
            );
        }
        if people.len() > 5 {
            faces = faces.child(div().ml(px(5.)).text_size(px(11.5)).text_color(Theme::muted()).child(format!("+{}", people.len() - 5)));
        }
        div()
            .id(SharedString::from(format!("talk-{}", channel.id)))
            .flex_none()
            .mt(px(3.))
            .px(px(11.))
            .py(px(9.))
            .rounded(px(10.))
            .border_1()
            .border_color(if here { go_ink } else if live { ink.opacity(0.24) } else { Theme::line().into() })
            .flex()
            .flex_col()
            .gap(px(7.))
            .cursor_pointer()
            .hover(|s| s.bg(ink.opacity(0.05)))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .text_size(px(14.5))
                    .line_height(px(21.75))
                    .text_color(if live || here { ink } else { Theme::muted().into() })
                    .child(channel.name.clone())
                    .when(!live, |d| d.child(div().text_size(px(12.)).text_color(Theme::muted()).child(format!(" · {}", t("simple.empty"))))),
            )
            .when(live || here, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(faces)
                        .child(
                                div()
                                    .px(px(11.))
                                    .py(px(3.))
                                    .rounded_full()
                                    .bg(gpui::Hsla::from(Theme::mint()).opacity(0.2))
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .text_color(go_ink)
                                    .child(t(if here { "simple.here" } else { "simple.join" })),
                            ),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| this.open_stage(id.clone(), window, cx)))
            .into_any_element()
    }
}

/// `VoiceDuration`: 8:04, or 1:02:03 past an hour.
pub(super) fn duration(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}


/// A channel being dragged to a new place (channelDragProps): its preview is the row, faded as the
/// browser draws a dragged element.
#[derive(Clone)]
pub(super) struct DraggedVoiceMember {
    id: String,
    name: String,
}

impl gpui::Render for DraggedVoiceMember {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px(px(10.)).py(px(4.)).rounded(px(8.)).bg(Theme::hover()).opacity(0.85).text_size(px(12.)).text_color(Theme::ink()).child(self.name.clone())
    }
}

impl Shell {
    /// canModerate: moving someone between voice rooms (menus.tsx moveMember needs MODERATE).
    fn can_move_voice_members(&self) -> bool {
        !self.home && self.my_permissions() & super::member_actions::bits::MODERATE != 0
    }
}

#[derive(Clone)]
pub(super) struct DraggedChannel {
    id: String,
    name: String,
    icon: &'static str,
}

impl gpui::Render for DraggedChannel {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(38.))
            .w(px(222.))
            .px(px(10.))
            .rounded(px(12.))
            .bg(Theme::hover())
            .opacity(0.7)
            .flex()
            .items_center()
            .gap(px(9.))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(Theme::ink())
            .child(icon(self.icon, 16., Theme::quiet()))
            .child(self.name.clone())
    }
}

impl Shell {
    fn can_arrange_channels(&self) -> bool {
        self.my_permissions() & (1 << 1) != 0
    }

    /// Makes a row draggable and a drop target: dropped on, the channel goes before it.
    fn arrangeable(&self, row: gpui::Stateful<gpui::Div>, channel: &Channel, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        if !self.can_arrange_channels() {
            return row;
        }
        let dragged = DraggedChannel { id: channel.id.clone(), name: channel.name.clone(), icon: channel.icon() };
        let (target, category) = (channel.id.clone(), channel.category_id.clone());
        let me = channel.id.clone();
        row.on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
            .drag_over::<DraggedChannel>(move |s, d, _, _| if d.id == me { s } else { s.border_t_2().border_color(Theme::lavender()) })
            .on_drop(cx.listener(move |this, d: &DraggedChannel, _, cx| this.drop_channel(d.id.clone(), category.clone(), Some(target.clone()), cx)))
    }

    /// dropChannel(): the channel into `category` (before `before`, or last), every position renumbered.
    fn drop_channel(&mut self, dragged: String, category: Option<String>, before: Option<String>, cx: &mut Context<Self>) {
        if before.as_deref() == Some(dragged.as_str()) {
            return;
        }
        let Some(server) = self.server().cloned() else { return };
        let Some(moved) = server.channels.iter().find(|c| c.id == dragged).cloned() else { return };
        let mut lists: std::collections::BTreeMap<Option<String>, Vec<Channel>> = Default::default();
        for c in server.channels.iter().filter(|c| c.id != dragged) {
            lists.entry(c.category_id.clone()).or_default().push(c.clone());
        }
        for list in lists.values_mut() {
            list.sort_by_key(|c| c.position);
        }
        let target = lists.entry(category.clone()).or_default();
        let at = before.as_ref().and_then(|b| target.iter().position(|c| &c.id == b));
        let mut moved = moved;
        moved.category_id = category.clone();
        match at {
            Some(i) => target.insert(i, moved),
            None => target.push(moved),
        }
        let payload: Vec<serde_json::Value> = lists
            .iter()
            .flat_map(|(cat, list)| list.iter().enumerate().map(move |(n, c)| serde_json::json!({ "id": c.id, "categoryId": cat, "position": n })))
            .collect();
        let body = serde_json::json!({ "serverId": server.id, "channels": payload });
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post("/api/channels/reorder", body) }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => this.load_servers(cx),
                    Err(e) => this.set_notice(if e.to_string().is_empty() { "Could not reorder.".to_string() } else { e.to_string() }, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// `aside.sidebar` in the redesign (redesign.css): the panel colour with a 10px top-left corner and a
/// hairline along its top and left, against the rail's darker ground.
pub(super) fn sidebar_frame() -> gpui::Div {
    div()
        // The retro skins give the channel list a wider window of its own (retro.rs).
        .w(px(match crate::theme::retro_skin() { Some("winamp") => 274., Some("teamspeak") => 262., _ => 240. }))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .overflow_hidden()
        .map(|d| crate::theme::panel_bg(d, "side", Theme::panel()))
        .rounded_tl(px(10.))
        .border_t_1()
        .border_l_1()
        .border_color(Theme::line())
}
