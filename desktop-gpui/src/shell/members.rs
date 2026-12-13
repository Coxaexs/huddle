//! The members panel (`.member-panel`, panels.tsx): search, then online members (34px avatars, a
//! status line) and offline members (28px, dimmed names), and the window layout around it.

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px};

use super::Shell;
use crate::model::Member;
use crate::i18n::{t, tv};
use crate::theme::Theme;
use crate::ui;

// The Matrix rain and starfield backdrops (src/shell/backdrop_fx.rs); declared here so shell/mod.rs stays untouched.
#[path = "backdrop_fx.rs"]
mod backdrop_fx;
// The retro skins: MSN, TeamSpeak 2 and Winamp (src/shell/retro.rs).
#[path = "retro.rs"]
pub(super) mod retro;

impl Shell {
    fn render_members(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        // In a DM the panel lists the conversation's two people.
        let dm_people: Vec<Member>;
        let all: &[Member] = if self.home {
            let Some(dm) = self.channel_id.as_ref().and_then(|c| self.dm(c)) else { return div().into_any_element() };
            let me = &self.me;
            let as_member = |u: &crate::model::User| Member {
                id: u.id.clone(),
                username: u.username.clone(),
                display_name: u.display_name.clone(),
                avatar: u.avatar.clone(),
                avatar_url: u.avatar_url.clone(),
                color: u.color.clone(),
                ..Default::default()
            };
            // Their cosmetics (nameplate, frame, name style) come with their server membership.
            let person = |u: &crate::model::User| self.member_anywhere(&u.id).cloned().unwrap_or_else(|| as_member(u));
            dm_people = match &dm.group {
                // dmMemberList(): a group lists its members (you as yourself).
                Some(group) => group.members.iter().map(|m| if m.id == me.id { person(me) } else { person(m) }).collect(),
                None if dm.user.id == me.id => vec![person(me)],
                None => vec![person(me), person(&dm.user)],
            };
            &dm_people
        } else {
            let Some(server_id) = self.server_id.as_ref() else { return div().into_any_element() };
            self.members.get(server_id).map(|m| m.as_slice()).unwrap_or(&[])
        };
        let (online, offline): (Vec<&Member>, Vec<&Member>) =
            all.iter().partition(|m| self.presence_of(&m.id) != "offline");

        if crate::theme::retro_skin() == Some("msn") {
            return self.msn_contacts(&online, &offline, cx);
        }
        if crate::theme::retro_skin() == Some("winamp") {
            return self.wa_members(&online, &offline, cx);
        }
        let mut list = div()
            .id("members")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(group_label(tv("members.online", &[("count", &online.len().to_string())])))
            .child(div().flex_none().h(px(11.)));
        for member in &online {
            list = list.child(self.render_member(member, true, window, cx));
        }
        list = list
            .child(div().flex_none().h(px(23.)))
            .child(group_label(tv("members.offline", &[("count", &offline.len().to_string())])))
            .child(div().flex_none().h(px(11.)));
        for member in &offline {
            list = list.child(self.render_member(member, false, window, cx));
        }

        div()
            .w(px(250.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .map(|d| crate::theme::panel_bg(d, "members", Theme::panel()))
            // `.member-panel` (redesign.css): a hairline on its top and left, 12px 14px padding; the
            // search box keeps its own 8px top and 12px side margins.
            .border_t_1()
            .when(self.layout_text("members", "right") == "left", |d| d.border_r_1())
            .when(self.layout_text("members", "right") != "left", |d| d.border_l_1())
            .border_color(Theme::line())
            .pt(px(20.))
            .px(px(14.))
            .children(self.render_widget_area("members-top", window, cx))
            .child(
                div()
                    .flex_none()
                    .mx(px(12.))
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(gpui::rgba(0xffffff0a))
                    .border_1()
                    .border_color(gpui::rgba(0xffffff0d))
                    .flex()
                    .items_center()
                    // `text-xs`, `placeholder-white/40` over the panel.
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(gpui::rgb(0x5a5275))
                    .child(t("members.search")),
            )
            .child(div().flex_none().h(px(32.)))
            .child(list)
            .into_any_element()
    }

    fn render_member(&self, member: &Member, online: bool, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = self.name_style(&member.id);
        // Styled names in the list come out at 8px for a 0.92 font (an 8.7px base), as on the web.
        let name = crate::names::styled_name(member.name(), style.as_ref(), if style.is_some() { 8.7 } else { 11. }, if online { FontWeight::BOLD } else { FontWeight::MEDIUM }, if online { Theme::ink().into() } else { Theme::muted().into() }, window, cx);
        let size = if online { 34. } else { 28. };
        let picture = member.picture().map(|p| self.client.absolute(p));
        let status = self.presence_of(&member.id);
        let line = if member.id == self.me.id {
            t("members.hereNow")
        } else {
            member.status_text().unwrap_or_else(|| match status.as_str() {
                "idle" => t("presence.idle"),
                "dnd" => t("presence.dnd"),
                _ => t("presence.online"),
            })
        };
        let face = div()
            .relative()
            .flex_none()
            .when(!online, |d| d.opacity(0.45))
            .child(crate::cosmetics::decorate_grey(
                if online { ui::avatar(picture, &member.avatar, &member.color, member.name(), size) } else { ui::grey_avatar(picture, &member.avatar, &member.color, member.name(), size) },
                &member.avatar_frame,
                size,
                !online,
            ))
            .when(online, |d| {
                d.child(div().absolute().right(px(-2.)).bottom(px(-2.)).child(ui::presence_dot(&status, 17., Theme::panel())))
            });
        // `.member.has-nameplate`: the plate behind the row, 6px side padding, names in white.
        let height = if online { 47. } else { 34. };
        let plate = crate::cosmetics::has_nameplate(&member.nameplate)
            .then(|| crate::cosmetics::nameplate(&member.nameplate, 217., height, window.scale_factor()))
            .flatten();
        let plated = plate.is_some();
        // A click opens their card beside the row.
        let spot = super::profile_card::spot();
        let open = {
            let (id, spot) = (member.id.clone(), spot.clone());
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| this.open_profile(&id, spot.get(), window, cx))
        };
        div()
            .id(SharedString::from(format!("member-{}", member.id)))
            .child(super::profile_card::track(&spot))
            .on_click(open)
            .on_mouse_down(gpui::MouseButton::Right, {
                let id = member.id.clone();
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_user_menu(id.clone(), e.position, cx);
                })
            })
            .relative()
            .flex_none()
            .h(px(height))
            .px(px(if plated { 6. } else { 3. }))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap(px(if plated { 7. } else { 10. }))
            .cursor_pointer()
            .when(!plated, |d| d.hover(|s| s.bg(Theme::hover())))
            .children(plate)
            .child(face)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    // `.member-name-line`: the name, then its pride flags 5px on.
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(11.))
                                    .line_height(px(16.5))
                                    .font_weight(if online { FontWeight::BOLD } else { FontWeight::MEDIUM })
                                    .text_color(if online { Theme::ink() } else { Theme::muted() })
                                    .child(name),
                            )
                            .children(super::profile_editor::pride_mini(&member.pride_badges, window.scale_factor())),
                    )
                    .when(online, |d| {
                        d.child(div().truncate().text_size(px(8.)).line_height(px(12.)).text_color(Theme::muted()).child(line))
                    }),
            )
    }

    pub(super) fn render_footer_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.footer_menu {
            return div().into_any_element();
        }
        div()
            .absolute()
            .when_some(self.menu_spot(160., -40., 70.).0, |d, v| d.left(px(v)))
            .when_some(self.menu_spot(160., -40., 70.).1, |d, v| d.right(px(v)))
            .when_some(self.menu_spot(160., -40., 70.).2, |d, v| d.top(px(v)))
            .when_some(self.menu_spot(160., -40., 70.).3, |d, v| d.bottom(px(v)))
            .w(px(180.))
            .p(px(6.))
            .rounded(px(12.))
            .bg(Theme::card())
            .border_1()
            .border_color(Theme::line())
            .shadow(ui::card_shadow())
            .child(
                div()
                    .id("sign-out")
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .text_size(px(13.))
                    .text_color(Theme::badge())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::hover()))
                    .child(t("auth.signOut"))
                    .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
            )
            .into_any_element()
    }

    /// The display-name style someone picked, from any server's member list we have.
    /// This person as any server we know them from (name style, decorations).
    pub(super) fn member_anywhere(&self, user_id: &str) -> Option<&Member> {
        self.members.values().flat_map(|m| m.iter()).find(|m| m.id == user_id)
    }

    pub(super) fn name_style(&self, user_id: &str) -> Option<crate::names::NameStyle> {
        // Settings → Accessibility → Display Name Styles off: plain names everywhere.
        if !self.access.display_name_styles {
            return None;
        }
        crate::names::NameStyle::from_profile(self.member_anywhere(user_id)?.profile_style.as_ref())
    }

    pub(super) fn avatar_frame(&self, user_id: &str) -> String {
        self.member_anywhere(user_id).map(|m| m.avatar_frame.clone()).unwrap_or_default()
    }

    pub(super) fn sign_out_menu(&mut self, cx: &mut Context<Self>) {
        self.footer_menu = !self.footer_menu;
        cx.notify();
    }
}

fn group_label(text: String) -> impl IntoElement {
    div()
        .flex_none()
        .h(px(15.))
        .px(px(2.))
        .text_size(px(12.))
        .line_height(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(Theme::muted())
        .child(crate::theme::label(text))
}

impl gpui::Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_badge();
        self.players_tick(window);
        self.speech_tick(window, cx);
        self.qa_tick(cx);
        self.welcome_tick(cx);
        self.widgets_tick(cx);
        self.prompts_tick(window, cx);
        self.extras_tick(cx);
        // HOFFLE_DEV_ACTIVITIES=<png>: the activities panel open, and its own picture 10 s later.
        static DEV_ACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(path) = std::env::var("HOFFLE_DEV_ACTIVITIES")
            && self.stage.is_some()
            && !DEV_ACT.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                this.update(cx, |this, cx| {
                    this.activities.open = true;
                    cx.notify();
                })
                .ok();
                cx.background_executor().timer(std::time::Duration::from_secs(10)).await;
                this.update(cx, |this, _| this.dev_activities_shot(&path)).ok();
            })
            .detach();
        }
        // HOFFLE_DEV_WEBSHOTS=<dir>: the activities and battlemap views' own pictures after 12 s.
        static DEV_WEBSHOTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(dir) = std::env::var("HOFFLE_DEV_WEBSHOTS")
            && self.stage.is_some()
            && !DEV_WEBSHOTS.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(12)).await;
                this.update(cx, |this, _| this.dev_web_shots(&dir)).ok();
            })
            .detach();
        }
        self.place_activities(window);
        self.place_battlemap();
        self.place_living_room(window);
        // HOFFLE_DEV_ROLL=<command>: run that slash command once the channel is open (a real roll).
        static DEV_ROLL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(command) = std::env::var("HOFFLE_DEV_ROLL")
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
            && !DEV_ROLL.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.run_command(command, cx);
        }
        // HOFFLE_DEV_LISTEN=<user id>:<name>: start listening along with them.
        static DEV_LISTEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(spec) = std::env::var("HOFFLE_DEV_LISTEN")
            && self.channel_id.is_some()
            && !DEV_LISTEN.swap(true, std::sync::atomic::Ordering::Relaxed)
            && let Some((id, name)) = spec.split_once(':')
        {
            self.start_listen_along(id.to_string(), name.to_string(), cx);
        }
        // HOFFLE_DEV_PLAY_PROMPTS=1: the four play pop-ups, as the hub's `play` events would show them.
        static DEV_PROMPTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if std::env::var_os("HOFFLE_DEV_PLAY_PROMPTS").is_some() && self.channel_id.is_some() && !DEV_PROMPTS.swap(true, std::sync::atomic::Ordering::Relaxed) {
            self.dev_play_prompts(cx);
        }
        self.place_dice();
        self.dice_tick(window, cx);
        self.battlemap_tick(window, cx);
        self.watch_tick(window, cx);
        self.activities_tick(cx);
        self.living_room_tick(cx);
        self.pdf_tick(window, cx);
        // HOFFLE_DEV_CAPTION=<name>:<text>: a caption line as if someone in the room shared it.
        static DEV_CAPTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(spec) = std::env::var("HOFFLE_DEV_CAPTION")
            && let Some(room) = self.stage.as_ref().map(|s| s.channel_id.clone())
            && (self.call.is_some() || std::env::var_os("HOFFLE_DEV_STAGE_ONLY").is_some())
            && !DEV_CAPTION.swap(true, std::sync::atomic::Ordering::Relaxed)
            && let Some((name, text)) = spec.split_once(':')
        {
            self.captions.showing = true;
            let fake = serde_json::json!({ "channelId": room, "connectionId": "dev", "displayName": name, "text": text, "final": true });
            self.on_caption(&fake, cx);
        }
        // HOFFLE_DEV_QA=1: the Q&A panel, once the room's Q&A is live.
        static DEV_QA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if std::env::var_os("HOFFLE_DEV_QA").is_some() && self.qa_available() && !DEV_QA.swap(true, std::sync::atomic::Ordering::Relaxed) {
            self.toggle_qa(window, cx);
        }
        // HOFFLE_DEV_REC=setup|director|char|summary|fake|consent (comma list): the recording UI.
        self.rec_dev(window, cx);
        // HOFFLE_DEV_EMOJI=1: the composer's emoji picker open.
        static DEV_EMOJI: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if std::env::var_os("HOFFLE_DEV_EMOJI").is_some() && self.channel_id.is_some() && !DEV_EMOJI.swap(true, std::sync::atomic::Ordering::Relaxed) {
            self.toggle_composer_picker(window, cx);
        }
        self.dev_tts_log(cx);
        // HOFFLE_DEV_SPEAK=<lang>:<text>: read that aloud once (muted under HOFFLE_DEV_MUTED).
        static DEV_SPEAK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(spec) = std::env::var("HOFFLE_DEV_SPEAK")
            && !DEV_SPEAK.swap(true, std::sync::atomic::Ordering::Relaxed)
            && let Some((lang, text)) = spec.split_once(':')
        {
            let voice = serde_json::json!({ "turkish": "alania2-f1" });
            self.speak(text, lang, &voice, cx);
        }
        self.dev_play(cx);
        // Switching to Simple closes the member list (the header's faces open it), and the
        // composer's placeholder follows the interface.
        let simple = self.simple();
        if simple != self.was_simple {
            self.was_simple = simple;
            if simple {
                self.members_open = false;
            }
            self.refresh_placeholder(cx);
        }
        // Typing goes to the composer unless something else has focus.
        if window.focused(cx).is_none() {
            window.focus(&self.composer.focus_handle(cx));
        }
        // Development: HOFFLE_DEV_EDIT=1 opens the editor on your own last message once it is loaded.
        if std::env::var_os("HOFFLE_DEV_EDIT").is_some() && !self.dev_edit_done {
            let own = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| {
                l.iter().rev().find(|m| m.user_id.as_deref() == Some(self.me.id.as_str())).map(|m| (m.id.clone(), m.text.clone()))
            });
            if let Some((id, text)) = own {
                self.dev_edit_done = true;
                self.start_edit(id, text, window, cx);
            }
        }
        // Development: HOFFLE_DEV_CTX=x,y right-clicks your own last message there once it is loaded.
        if let Some(at) = std::env::var("HOFFLE_DEV_CTX").ok().filter(|_| !self.dev_ctx_done) {
            let own = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| {
                l.iter().rev().find(|m| m.user_id.as_deref() == Some(self.me.id.as_str())).map(|m| m.id.clone())
            });
            let mut xy = at.split(',').filter_map(|v| v.trim().parse::<f32>().ok());
            if let (Some(id), Some(x), Some(y)) = (own, xy.next(), xy.next()) {
                self.dev_ctx_done = true;
                self.ctx_menu = Some(super::context_menu::CtxMenu { message_id: id, at: gpui::point(px(x), px(y)), expanded: false });
            }
        }
        // Development: HOFFLE_DEV_FAKE_VIDEO=camera|screen puts a test picture (Chrome's fake-camera
        // green, 1280x720) up as your own camera or screen once you are in a call.
        if let Ok(kind) = std::env::var("HOFFLE_DEV_FAKE_VIDEO")
            && self.videos.is_empty()
            && self.offered_screens.is_empty()
            && let Some(call) = &self.call
            && let Some(conn) = self.connection_id.clone()
        {
            let _ = call;
            let identity = format!("{}|{}", self.me.id, conn);
            // HOFFLE_DEV_FAKE_VIDEO=offer: a screen share offered, not tuned in to.
            if kind == "offer" {
                self.offered_screens.insert(identity.clone());
            }
            let picture = crate::voice::test_picture(0, 135, 0, 1280, 720);
            let key = (identity, kind == "screen" || kind == "offer");
            self.videos.insert(key.clone(), picture);
            // HOFFLE_DEV_FOCUS=1: that picture focused.
            if std::env::var_os("HOFFLE_DEV_FOCUS").is_some()
                && let Some(stage) = self.stage.as_mut()
            {
                stage.focused = Some(key);
            }
        }
        // HOFFLE_DEV_ROLE_PICKER=<n>: also taps the n-th offered role (0-based) once the picker has loaded.
        if let Some(n) = std::env::var("HOFFLE_DEV_ROLE_PICKER").ok().and_then(|v| v.parse::<usize>().ok()) {
            self.dev_role_picker_tap(n, cx);
        }
        // Development: HOFFLE_DEV_SWITCHER=<query> (or 1) opens the quick switcher once the channels
        // have loaded; HOFFLE_DEV_SHORTCUTS=1 opens the shortcuts list.
        static DEV_SWITCHER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
            && !DEV_SWITCHER.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            if let Ok(q) = std::env::var("HOFFLE_DEV_SWITCHER") {
                self.toggle_switcher(window, cx);
                if q != "1" && let Some(s) = self.switcher.as_ref() {
                    s.query.update(cx, |input, cx| input.set_text(q, cx));
                }
            }
            if std::env::var_os("HOFFLE_DEV_SHORTCUTS").is_some() {
                self.shortcuts_open = true;
            }
            // HOFFLE_DEV_HELP=1: the Help dialog; HOFFLE_DEV_DOCK=x,y,w,h: the dock's panel under a button
            // there; HOFFLE_DEV_SERVER_MENU=1: the server menu.
            if std::env::var_os("HOFFLE_DEV_HELP").is_some() {
                self.open_help(window, cx);
            }
            if let Ok(spot) = std::env::var("HOFFLE_DEV_DOCK") {
                let n: Vec<f32> = spot.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                if let [x, y, w, h] = n.as_slice() {
                    self.dock_at = Some(gpui::Bounds::new(gpui::point(px(*x), px(*y)), gpui::size(px(*w), px(*h))));
                }
            }
            // HOFFLE_DEV_HEADER_SEARCH=<words>: typed into the header's search box.
            if let Ok(words) = std::env::var("HOFFLE_DEV_HEADER_SEARCH") {
                self.header_search.update(cx, |input, cx| input.set_text(words, cx));
                window.focus(&gpui::Focusable::focus_handle(&self.header_search, cx));
                self.header_search_changed(window, cx);
            }
            // HOFFLE_DEV_STASH=coins|loot|quests: the party stash.
            if std::env::var_os("HOFFLE_DEV_STASH").is_some() {
                self.open_party_stash(cx);
            }
            // HOFFLE_DEV_POLL=standard|w2m: the poll dialog on that tab.
            if let Ok(kind) = std::env::var("HOFFLE_DEV_POLL") {
                self.open_poll_dialog(window, cx);
                if kind == "w2m" {
                    Self::poll_dev_w2m(self, cx);
                }
            }
            // HOFFLE_DEV_ADD_ACCOUNT=<username> (+ HOFFLE_DEV_ADD_ACCOUNT_PASS): Add account, filled in and sent.
            if let (Ok(user), Ok(pass)) = (std::env::var("HOFFLE_DEV_ADD_ACCOUNT"), std::env::var("HOFFLE_DEV_ADD_ACCOUNT_PASS")) {
                self.open_add_account(window, cx);
                self.dev_add_account(user, pass, cx);
            }
            // HOFFLE_DEV_DIRECTORY=discover|invite|create: the server directory on that tab.
            if let Ok(tab) = std::env::var("HOFFLE_DEV_DIRECTORY") {
                let tab = match tab.as_str() { "invite" => super::directory::DirTab::Invite, "create" => super::directory::DirTab::Create, _ => super::directory::DirTab::Discover };
                self.open_directory(tab, window, cx);
            }
            // HOFFLE_DEV_S2=1: the 2nd Screen dialog.
            if std::env::var_os("HOFFLE_DEV_S2").is_some() {
                self.open_second_screen(cx);
            }
            // HOFFLE_DEV_ROLE_PICKER=1: Pick your roles. HOFFLE_DEV_WELCOME=1: the welcome gate even for the owner.
            if std::env::var_os("HOFFLE_DEV_ROLE_PICKER").is_some() && self.role_picker.is_none() && !self.dev_role_picker_done {
                self.dev_role_picker_done = true;
                self.open_role_picker(cx);
            }
            if std::env::var_os("HOFFLE_DEV_SERVER_MENU").is_some() {
                self.server_menu = true;
            }
        }
        // Development: HOFFLE_DEV_EDITOR=1 opens Edit Profiles once.
        if std::env::var_os("HOFFLE_DEV_EDITOR").is_some()
            && self.profile_editor.is_none()
            && !self.dev_editor_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_editor_done = true;
            self.open_profile_editor(window, cx);
            // HOFFLE_DEV_EDITOR=<px> also scrolls the right side down that far.
            if let Some(y) = std::env::var("HOFFLE_DEV_EDITOR").ok().and_then(|v| v.parse::<f32>().ok()).filter(|y| *y > 1.) {
                if let Some(e) = self.profile_editor.as_ref() {
                    e.scroll.set_offset(gpui::point(px(0.), px(-y)));
                }
            }
            // HOFFLE_DEV_EDITOR_TAB=about picks a details tab.
            if let (Ok(tab), Some(e)) = (std::env::var("HOFFLE_DEV_EDITOR_TAB"), self.profile_editor.as_mut()) {
                e.details = match tab.as_str() { "about" => "about", "links" => "links", "music" => "music", "css" => "css", _ => "identity" };
            }
            // HOFFLE_DEV_EDITOR_PRIDE=trans,gay picks badges (unsaved) to look at.
            if let (Ok(ids), Some(e)) = (std::env::var("HOFFLE_DEV_EDITOR_PRIDE"), self.profile_editor.as_mut()) {
                e.dev_pride(ids.split(',').map(str::to_string).collect());
            }
        }
        // Development: HOFFLE_DEV_ACH=1 opens the achievement board once.
        if std::env::var_os("HOFFLE_DEV_ACH").is_some()
            && !self.dev_ach_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_ach_done = true;
            self.open_achievements(cx);
        }
        // Development: HOFFLE_DEV_FIND=<query> opens Find people with that typed (empty: just open).
        if let Ok(q) = std::env::var("HOFFLE_DEV_FIND")
            && !self.dev_find_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_find_done = true;
            self.open_user_search(window, cx);
            if !q.is_empty() {
                if let Some(s) = self.user_search.as_ref() {
                    s.query_input().update(cx, |i, cx| i.set_text(q, cx));
                }
                self.dev_find_changed(cx);
            }
        }
        // Development: HOFFLE_DEV_BOTMENU=x,y opens the music bot's menu there once.
        if let Ok(spec) = std::env::var("HOFFLE_DEV_BOTMENU")
            && !self.dev_botmenu_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_botmenu_done = true;
            let n: Vec<f32> = spec.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            if let [x, y] = n[..] {
                self.open_bot_menu(super::bot_menu::BotKind::Music, gpui::point(px(x), px(y)), cx);
            }
        }
        // Development: HOFFLE_DEV_DRAFT=<text> types that into the composer once (never sends).
        if let Ok(text) = std::env::var("HOFFLE_DEV_DRAFT")
            && !self.dev_draft_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_draft_done = true;
            self.composer.update(cx, |c, cx| c.set_value(text, cx));
            self.on_composer_changed(cx);
            // HOFFLE_DEV_DRAFT_DOWN=<n>: the / menu's highlight moved down n rows.
            for _ in 0..std::env::var("HOFFLE_DEV_DRAFT_DOWN").ok().and_then(|v| v.parse::<i32>().ok()).unwrap_or(0) {
                self.slash_move(1, cx);
            }
            // HOFFLE_DEV_DRAFT_RUN=1: submits it (read-only commands only, like /schedule list).
            if std::env::var_os("HOFFLE_DEV_DRAFT_RUN").is_some() {
                self.send_composer(cx);
            }
        }
        // Development: HOFFLE_DEV_SETTINGS=<n> opens Settings on its n-th page.
        if let Ok(n) = std::env::var("HOFFLE_DEV_SETTINGS")
            && self.settings.is_none()
            && !self.dev_settings_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_settings_done = true;
            self.open_settings(window, cx);
            if let Ok(n) = n.parse::<usize>() {
                self.dev_settings_page(n, cx);
            }
            // HOFFLE_DEV_SETTINGS_SCROLL=<px>: the page scrolled that far.
            if let Some(y) = std::env::var("HOFFLE_DEV_SETTINGS_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                self.dev_settings_scroll(y);
            }
        }
        // Development: HOFFLE_DEV_THREAD=1 opens the last message's thread; HOFFLE_DEV_THREAD_SEND=<text>
        // replies there (only in the QA account's own notes DM).
        if std::env::var("HOFFLE_DEV_THREAD").is_ok() && !self.dev_thread_done {
            if let Some(last) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| l.last()).cloned() {
                self.dev_thread_done = true;
                self.open_thread(last, window, cx);
                if let Ok(text) = std::env::var("HOFFLE_DEV_THREAD_SEND")
                    && let Some(thread) = self.thread.as_ref()
                {
                    thread.composer.update(cx, |c, cx| c.set_value(text, cx));
                    self.send_thread_reply(cx);
                }
            }
        }
        // Development: HOFFLE_DEV_FORWARD=1 opens the Forward dialog on the channel's last message;
        // HOFFLE_DEV_FORWARD_PICK=<n> also picks the n-th destination.
        // Development: HOFFLE_DEV_INVITE=CODE,max,uses opens Invite once with that link (no request);
        // HOFFLE_DEV_INVITE_STATE=qr|edit shows the QR code or the link settings.
        if std::env::var("HOFFLE_DEV_INVITE").is_ok()
            && self.invite.is_none()
            && !self.dev_invite_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_invite_done = true;
            self.open_invite(None, window, cx);
            let state = std::env::var("HOFFLE_DEV_INVITE_STATE").unwrap_or_default();
            if let Some(d) = self.invite.as_mut() {
                d.dev_state(&state, window.scale_factor());
            }
        }
        if let Some(room) = self.dev_np_room.clone()
            && let Some(channel) = self.channel_id.clone()
            && self.messages.get(&channel).is_some_and(|m| !m.is_empty() && !m.iter().any(|m| m.id == "dev-np"))
        {
            let at = chrono::Utc::now().to_rfc3339();
            let lines: Vec<serde_json::Value> = (0..8).map(|n| serde_json::json!({ "at": n as f64 * 8., "line": format!("Line number {} of the song", n + 1), "active": false })).collect();
            for (id, kind, payload) in [
                ("dev-np", "nowplaying", serde_json::json!({ "voiceChannelId": room, "trackId": "qa1", "label": "Midnight City" })),
                ("dev-ly", "lyricsnow", serde_json::json!({ "voiceChannelId": room, "trackId": "qa1", "track": "Midnight City", "artist": "M83", "lines": lines, "source": "lrclib" })),
            ] {
                if let Ok(m) = serde_json::from_value::<crate::model::Message>(serde_json::json!({ "id": id, "kind": kind, "author": "Music + Watch", "bot": true, "avatar": "m", "color": "#7c5cbf", "text": "", "createdAt": at, "channelId": channel, "payload": payload })) {
                    self.messages.entry(channel.clone()).or_default().push(m);
                }
            }
        }
        // Development: HOFFLE_DEV_PLAYER=mini|lyrics|queue|… puts a paused made-up song in the room
        // you are in (only here, nothing is sent) and opens the player on that view.
        if let Ok(view) = std::env::var("HOFFLE_DEV_PLAYER")
            && let Some(room) = self.call.as_ref().filter(|c| matches!(c.state, super::CallState::Connected) || std::env::var_os("HOFFLE_DEV_PLAYER_ANY").is_some()).map(|c| c.channel_id.clone())
            && !self.players.get(&room).is_some_and(|p| p["track"]["id"] == "qa1")
        {
            let now = self.hub_now();
            let t = |id: &str, title: &str, artist: &str, dur: f64| serde_json::json!({ "id": id, "title": title, "artist": artist, "thumbnail": null, "duration": dur, "audioUrl": "", "pageUrl": null, "requestedBy": "claude-listener" });
            self.players.insert(room.clone(), serde_json::json!({ "channelId": room, "track": t("qa1", "Midnight City", "M83", 243.), "queue": [t("qa2", "Strobe", "deadmau5", 637.), t("qa3", "Intro", "The xx", 128.)], "history": [], "paused": true, "positionMs": 61000, "updatedAt": now, "volume": 100, "loop": "off" }));
            // HOFFLE_DEV_NP=1: a now-playing card and a lyrics card for that song at the end of the open channel.
            if std::env::var_os("HOFFLE_DEV_NP").is_some() {
                self.dev_np_room = Some(room.clone());
            }
            if false
                && let Some(channel) = self.channel_id.clone()
            {
                let at = chrono::Utc::now().to_rfc3339();
                let lines: Vec<serde_json::Value> = (0..8).map(|n| serde_json::json!({ "at": n as f64 * 8., "line": format!("Line number {} of the song", n + 1), "active": false })).collect();
                for (id, kind, payload) in [
                    ("dev-np", "nowplaying", serde_json::json!({ "voiceChannelId": room, "trackId": "qa1", "label": "Midnight City" })),
                    ("dev-ly", "lyricsnow", serde_json::json!({ "voiceChannelId": room, "trackId": "qa1", "track": "Midnight City", "artist": "M83", "lines": lines, "source": "lrclib" })),
                ] {
                    if let Ok(m) = serde_json::from_value::<crate::model::Message>(serde_json::json!({ "id": id, "kind": kind, "author": "Music + Watch", "bot": true, "avatar": "m", "color": "#7c5cbf", "text": "", "createdAt": at, "channelId": channel, "payload": payload })) {
                        self.messages.entry(channel.clone()).or_default().push(m);
                    }
                }
            }
            if view != "mini" {
                self.open_music_player(Some(room), cx);
                if let Some(p) = self.music_player.as_mut() {
                    p.dev_tab(&view);
                }
                // HOFFLE_DEV_PLAYER_SEARCH=<words> searches for them (a read).
                if let Ok(q) = std::env::var("HOFFLE_DEV_PLAYER_SEARCH") {
                    if let Some(mut p) = self.music_player.take() {
                        p.dev_search(&q, cx);
                        self.music_player = Some(p);
                    }
                    self.player_search_pub(cx);
                }
            }
        }
        // Development: HOFFLE_DEV_PLAYER_SHEET=1 opens "Add to playlist" for the playing song (to look at).
        if self.music_player.as_ref().is_some_and(|p| p.dev_sheet()) && !self.dev_sheet_done {
            self.dev_sheet_done = true;
            self.dev_open_sheet(window, cx);
        }
        // Development: HOFFLE_DEV_KIND_MENU=1 opens the channel list's kind picker; HOFFLE_DEV_CHANNEL_MENU=
        // <channel id>,x,y its right-click menu (both only to look at).
        if !self.dev_kind_done && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c)) {
            self.dev_kind_done = true;
            if std::env::var_os("HOFFLE_DEV_KIND_MENU").is_some() {
                self.kind_menu = Some(None);
            }
            if let Ok(spec) = std::env::var("HOFFLE_DEV_CHANNEL_MENU") {
                let parts: Vec<&str> = spec.split(',').collect();
                if let [id, x, y] = parts.as_slice() {
                    let at = gpui::point(px(x.parse().unwrap_or(100.)), px(y.parse().unwrap_or(100.)));
                    self.open_notify_menu(super::notify_menu::NotifyTarget::Channel(id.to_string()), at, cx);
                }
            }
        }
        // Development: HOFFLE_DEV_SERVER_SETTINGS=<tab> opens server settings on that tab.
        if let Ok(tab) = std::env::var("HOFFLE_DEV_SERVER_SETTINGS")
            && self.server_settings.is_none()
            && !self.dev_ss_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_ss_done = true;
            self.open_server_settings(window, cx);
            // HOFFLE_DEV_SS_ROLE=<n> opens the nth role in the Roles editor.
            if let Some(n) = std::env::var("HOFFLE_DEV_SS_ROLE").ok().and_then(|v| v.parse::<usize>().ok()) {
                self.dev_ss_role(n);
            }
            if let Some(s) = self.server_settings.as_mut() {
                s.tab = Box::leak(tab.into_boxed_str());
                // HOFFLE_DEV_SS_SCROLL=<px> scrolls the page down that far.
                if let Some(y) = std::env::var("HOFFLE_DEV_SS_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                    s.main_scroll.set_offset(gpui::point(px(0.), px(-y)));
                }
            }
        }
        // Development: HOFFLE_DEV_EVENTS=list|form|subscribe opens the Events panel once its list is in.
        static DEV_EVENTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(view) = std::env::var("HOFFLE_DEV_EVENTS")
            && self.server_id.as_ref().is_some_and(|s| self.events.contains_key(s))
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
            && !DEV_EVENTS.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.open_events(cx);
            match view.as_str() {
                "form" => self.dev_events_form(window, cx),
                "subscribe" => self.dev_events_subscribe(cx),
                _ => {}
            }
        }
        // Development: HOFFLE_DEV_COMPOSER=menu|poll opens the composer's More tools or the poll dialog.
        static DEV_COMPOSER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(view) = std::env::var("HOFFLE_DEV_COMPOSER")
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
            && !DEV_COMPOSER.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            if view == "poll" {
                self.open_poll_dialog(window, cx);
            } else if view == "format" {
                self.format_open = true;
                self.fmt_picker = std::env::var_os("HOFFLE_DEV_PICKER_OPEN").is_some();
            } else if view == "games" {
                self.games_open = true;
            } else {
                self.composer_menu = true;
            }
        }
        if !self.me.id.is_empty() {
            self.dev_status_menu(cx);
        }
        // Development: HOFFLE_DEV_JUMP=<message id> jumps to that message in the open channel.
        static DEV_JUMP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        // HOFFLE_DEV_JUMP=<channel id>:<message id> jumps there in another channel.
        if let Ok(spec) = std::env::var("HOFFLE_DEV_JUMP")
            && let Some(open) = self.channel_id.clone()
            && self.messages.contains_key(&open)
            && !self.servers.is_empty()
            && !DEV_JUMP.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            let (channel, id) = match spec.split_once(':') {
                Some((c, m)) => (c.to_string(), m.to_string()),
                None => (open, spec),
            };
            let server = self.servers.iter().find(|s| s.channels.iter().any(|c| c.id == channel)).map(|s| s.id.clone()).or(self.server_id.clone());
            self.jump_to_message(server, channel, id, window, cx);
        }
        // Development: HOFFLE_DEV_PLAY_VOICE=<message id> plays that voice message (muted with HOFFLE_DEV_MUTED).
        static DEV_VOICE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(id) = std::env::var("HOFFLE_DEV_PLAY_VOICE")
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
            && !DEV_VOICE.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.dev_play_voice(id, cx);
        }
        // Development: HOFFLE_DEV_RECORD=<seconds> records a voice message that long and sends it.
        static DEV_RECORD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Some(secs) = std::env::var("HOFFLE_DEV_RECORD").ok().and_then(|v| v.parse::<u64>().ok())
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
            && !DEV_RECORD.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.dev_record(secs, cx);
        }
        // Development: HOFFLE_DEV_CHPERM=<channel id> opens that channel's permissions.
        static DEV_CHPERM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(id) = std::env::var("HOFFLE_DEV_CHPERM")
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
            && !DEV_CHPERM.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.open_channel_permissions(id, window, cx);
        }
        // Development: HOFFLE_DEV_LIGHTBOX=<message id>,<index> opens that message's pictures.
        static DEV_LIGHTBOX: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(spec) = std::env::var("HOFFLE_DEV_LIGHTBOX")
            && let Some(channel) = self.channel_id.clone()
            && let (id, index) = spec.split_once(',').unwrap_or((spec.as_str(), "0"))
            && let Some(m) = self.messages.get(&channel).and_then(|list| list.iter().find(|m| m.id == id)).cloned()
            && !DEV_LIGHTBOX.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            let links: Vec<String> = m.image.iter().chain(m.images.iter()).map(|u| self.client.absolute(u)).collect();
            self.lightbox = Some((links, index.parse().unwrap_or(0)));
        }
        // Development: HOFFLE_DEV_RENAME=1 opens the Rename Server prompt once (only to look at).
        if std::env::var("HOFFLE_DEV_RENAME").is_ok() && self.confirm.is_none() && !self.dev_invite_done
            && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c))
        {
            self.dev_invite_done = true;
            if let Some(server) = self.server().cloned() {
                self.open_rename_server(server.id, server.name, window, cx);
            }
        }
        if std::env::var("HOFFLE_DEV_FORWARD").is_ok() && self.forward.is_none() && !self.dev_forward_done {
            if let Some(last) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| l.last()).cloned() {
                self.dev_forward_done = true;
                self.open_forward(&last, window, cx);
                if let Some(n) = std::env::var("HOFFLE_DEV_FORWARD_PICK").ok().and_then(|v| v.parse::<usize>().ok()) {
                    self.dev_forward_pick(n);
                }
                // HOFFLE_DEV_FORWARD_SEND=1 sends it (use only the QA account's own notes DM, pick 0).
                if std::env::var("HOFFLE_DEV_FORWARD_SEND").is_ok() {
                    self.send_forward(window, cx);
                }
            }
        }
        // HOFFLE_DEV_DROP=<path>[:<path>…]: those files as if dropped on the conversation.
        static DEV_DROP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(spec) = std::env::var("HOFFLE_DEV_DROP")
            && self.channel_id.is_some()
            && !DEV_DROP.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.accept_paths(spec.split(':').map(std::path::PathBuf::from).collect(), cx);
        }
        // HOFFLE_DEV_SEND_FILES=<text>: send what is staged once something is (test copies only).
        static DEV_SEND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(text) = std::env::var("HOFFLE_DEV_SEND_FILES")
            && !self.pending_files.is_empty()
            && let Some(channel) = self.channel_id.clone()
            && !DEV_SEND.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.send_with_files(channel, text, None, cx);
        }
        // HOFFLE_DEV_SHOW_ALT=1: the newest described picture's description shown.
        if std::env::var_os("HOFFLE_DEV_SHOW_ALT").is_some()
            && self.shown_alt.is_none()
            && let Some(m) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| l.iter().rev().find(|m| !m.image_alts.is_empty()))
            && let Some(url) = m.image_alts.keys().next()
        {
            self.shown_alt = Some(format!("img:{}:{}", m.id, self.client.absolute(url)));
        }
        // HOFFLE_DEV_FRIENDS=online|all|pending|blocked|add|menu: the friends view on that tab
        // ("menu": All with the first friend's ⋮ menu open).
        static DEV_FRIENDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(tab) = std::env::var("HOFFLE_DEV_FRIENDS")
            && !self.servers.is_empty()
            && !DEV_FRIENDS.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.open_home(cx);
            self.channel_id = None;
            self.friends_tab = match tab.as_str() {
                "all" | "menu" => super::friends::Tab::All,
                "pending" => super::friends::Tab::Pending,
                "blocked" => super::friends::Tab::Blocked,
                "add" => super::friends::Tab::Add,
                _ => super::friends::Tab::Online,
            };
        }
        // HOFFLE_DEV_ACTIVE=1: the first friend online and playing something, for Active now.
        if std::env::var_os("HOFFLE_DEV_ACTIVE").is_some()
            && let Some(f) = self.friends.friends.first_mut()
            && f.activity.is_none()
        {
            let now = chrono::Utc::now().timestamp_millis();
            f.activity = Some(serde_json::json!({ "kind": "playing", "name": "Minecraft", "details": "Survival", "startedAt": now - 65 * 60_000, "updatedAt": now }));
            let id = f.id.clone();
            self.online.insert(id);
        }
        if std::env::var("HOFFLE_DEV_FRIENDS").as_deref() == Ok("menu") && self.friend_menu.is_none() && let Some(f) = self.friends.friends.first() {
            self.friend_menu = Some(f.id.clone());
        }
        if !self.ach_checks && !self.me.id.is_empty() {
            self.ach_checks = true;
            self.start_achievement_checks(cx);
        }
        self.dev_achievement(cx);
        self.dev_video(cx);
        // HOFFLE_DEV_GROUP_DIALOG=1: the create-a-group dialog, once friends are in.
        static DEV_GROUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if std::env::var_os("HOFFLE_DEV_GROUP_DIALOG").is_some() && !self.friends.friends.is_empty() && !DEV_GROUP.swap(true, std::sync::atomic::Ordering::Relaxed) {
            self.open_group_dialog(None, window, cx);
        }
        // HOFFLE_DEV_DMCALL=place|incoming (test copies): a call placed from the DM opened with
        // HOFFLE_DEV_DM, or one coming in from that person (simulated, nothing is sent).
        static DEV_DMCALL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(how) = std::env::var("HOFFLE_DEV_DMCALL")
            && let Some(channel) = self.channel_id.clone().filter(|c| self.dms.iter().any(|d| &d.channel_id == c))
            && !DEV_DMCALL.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            if how == "incoming" {
                let dm = self.dms.iter().find(|d| d.channel_id == channel).cloned();
                if let Some(dm) = dm {
                    let fake = serde_json::json!({ "channelId": channel, "fromUserId": dm.user.id, "fromDisplayName": dm.user.name(), "fromAvatar": dm.user.avatar, "fromAvatarUrl": dm.user.avatar_url, "action": "call" });
                    self.on_dm_call(&fake, cx);
                }
            } else {
                self.start_dm_call(channel, false, cx);
            }
        }
        // HOFFLE_DEV_SOUNDBOARD=1|more: the stage's soundboard open (or its ⋯ menu).
        static DEV_SB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(which) = std::env::var("HOFFLE_DEV_SOUNDBOARD")
            && self.stage.is_some()
            && !DEV_SB.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            if which == "more" {
                self.soundboard.more = true;
            } else {
                self.soundboard.open = true;
                self.soundboard_load(cx);
            }
        }
        // HOFFLE_DEV_BOARD=<user id prefix>: that member's achievement board.
        static DEV_BOARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(prefix) = std::env::var("HOFFLE_DEV_BOARD")
            && let Some(m) = self.members.values().flat_map(|l| l.iter()).find(|m| m.id.starts_with(&prefix)).cloned()
            && !DEV_BOARD.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.open_achievements_for(Some((m.id.clone(), m.display_name_or_name())), cx);
        }
        // HOFFLE_DEV_PROFILE=<user id prefix>,x,y,w,h: their card, as if clicked there, once the
        // members have loaded.
        static DEV_PROFILE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(spec) = std::env::var("HOFFLE_DEV_PROFILE")
            && !DEV_PROFILE.load(std::sync::atomic::Ordering::Relaxed)
        {
            let mut parts = spec.split(',');
            let prefix = parts.next().unwrap_or_default().to_string();
            let n: Vec<f32> = parts.filter_map(|v| v.trim().parse().ok()).collect();
            let id = self.members.values().flat_map(|m| m.iter()).find(|m| m.id.starts_with(&prefix)).map(|m| m.id.clone());
            if let (Some(id), [x, y, w, h]) = (id, n.as_slice()) {
                DEV_PROFILE.store(true, std::sync::atomic::Ordering::Relaxed);
                let bounds = gpui::Bounds::new(gpui::point(px(*x), px(*y)), gpui::size(px(*w), px(*h)));
                self.open_profile(&id, bounds, window, cx);
            }
        }
        // HOFFLE_DEV_USERMENU=<user id prefix>,x,y: that person's menu, right-clicked there, once the
        // members have loaded.
        static DEV_USERMENU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(spec) = std::env::var("HOFFLE_DEV_USERMENU")
            && !DEV_USERMENU.load(std::sync::atomic::Ordering::Relaxed)
        {
            let mut parts = spec.split(',');
            let prefix = parts.next().unwrap_or_default().to_string();
            let n: Vec<f32> = parts.filter_map(|v| v.trim().parse().ok()).collect();
            let id = self.members.values().flat_map(|m| m.iter()).find(|m| m.id.starts_with(&prefix)).map(|m| m.id.clone());
            if let (Some(id), [x, y]) = (id, n.as_slice()) {
                DEV_USERMENU.store(true, std::sync::atomic::Ordering::Relaxed);
                self.open_user_menu(id, gpui::point(px(*x), px(*y)), cx);
            }
        }
        // Development: HOFFLE_DEV_NOTICE / HOFFLE_DEV_TOAST show that text; HOFFLE_DEV_TRANSLATE puts
        // it under your own last message as a finished translation.
        if !self.dev_extras_done && self.channel_id.as_ref().is_some_and(|c| self.messages.contains_key(c)) {
            self.dev_extras_done = true;
            // HOFFLE_DEV_CHANNEL=<channel id>: open that text channel (in the current server), and
            // HOFFLE_DEV_UNREAD=<n> pretends it had n unread messages.
            if let Ok(channel) = std::env::var("HOFFLE_DEV_CHANNEL") {
                if let Some(n) = std::env::var("HOFFLE_DEV_UNREAD").ok().and_then(|v| v.parse::<u32>().ok()) {
                    self.reads.insert(channel.clone(), crate::model::ReadState { unread: true, count: n, mentions: 0 });
                }
                self.open_channel(channel, cx);
            }
            // HOFFLE_DEV_STAGE=<channel id>: that voice room's stage, joined (empty rooms only).
            if let Ok(room) = std::env::var("HOFFLE_DEV_STAGE") {
                self.open_stage(room, window, cx);
                // HOFFLE_DEV_STAGE_VIEW=table|map: that view.
                if let (Ok(view), Some(stage)) = (std::env::var("HOFFLE_DEV_STAGE_VIEW"), self.stage.as_mut()) {
                    stage.view = match view.as_str() {
                        "table" => "table",
                        "map" => "map",
                        _ => "grid",
                    };
                }
            }
            // HOFFLE_DEV_CHANMENU=<channel id>,x,y
            if let Ok(spec) = std::env::var("HOFFLE_DEV_CHANMENU") {
                let mut parts = spec.split(',');
                let id = parts.next().unwrap_or_default().to_string();
                let n: Vec<f32> = parts.filter_map(|v| v.trim().parse().ok()).collect();
                if let [x, y] = n.as_slice() {
                    self.open_notify_menu(super::notify_menu::NotifyTarget::Channel(id), gpui::point(px(*x), px(*y)), cx);
                }
            }
            if std::env::var_os("HOFFLE_DEV_SERVERMENU").is_some() {
                self.server_menu = true;
            }
            // HOFFLE_DEV_GIF=hoffy | gifs: the media picker on that tab.
            if let Ok(tab) = std::env::var("HOFFLE_DEV_GIF") {
                self.toggle_gif_picker(window, cx);
                if tab == "gifs" {
                    self.dev_gif_tab(cx);
                }
            }
            // HOFFLE_DEV_PANEL=pins | saved | mentions | search:<query>
            if let Ok(which) = std::env::var("HOFFLE_DEV_PANEL") {
                use super::side_panels::Panel;
                match which.split_once(':') {
                    Some(("search", query)) => {
                        self.toggle_search(window, cx);
                        if let Some((input, _)) = self.panels.search.as_ref() {
                            input.update(cx, |i, cx| i.set_text(query.to_string(), cx));
                        }
                        self.run_search_now(query.to_string(), cx);
                    }
                    _ => match which.as_str() {
                        "pins" => self.toggle_panel(Panel::Pins, cx),
                        "saved" => self.toggle_panel(Panel::Saved, cx),
                        "mentions" => self.toggle_panel(Panel::Mentions, cx),
                        _ => {}
                    },
                }
            }
            if let Ok(text) = std::env::var("HOFFLE_DEV_NOTICE") {
                self.notice = Some(text);
            }
            if let Ok(text) = std::env::var("HOFFLE_DEV_TOAST") {
                self.toast(text, cx);
            }
            // HOFFLE_DEV_PICKER=composer, or x,y: the reaction picker for your last message as if
            // its react button were there.
            if let Ok(at) = std::env::var("HOFFLE_DEV_PICKER") {
                if at == "composer" {
                    self.toggle_composer_picker(window, cx);
                } else {
                    let own = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| {
                        l.iter().rev().find(|m| m.user_id.as_deref() == Some(self.me.id.as_str())).map(|m| m.id.clone())
                    });
                    let mut xy = at.split(',').filter_map(|v| v.trim().parse::<f32>().ok());
                    if let (Some(id), Some(x), Some(y)) = (own, xy.next(), xy.next()) {
                        self.open_reaction_picker(id, gpui::point(px(x), px(y)), window, cx);
                    }
                }
            }
            if let Ok(text) = std::env::var("HOFFLE_DEV_TRANSLATE") {
                let own = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| {
                    l.iter().rev().find(|m| m.user_id.as_deref() == Some(self.me.id.as_str())).map(|m| m.id.clone())
                });
                if let Some(id) = own {
                    self.translations.insert(id.clone(), super::context_menu::Translation::Done { text, to: "en".into() });
                    self.refresh_message(&id);
                }
            }
        }
        // HOFFLE_DEV_SCROLL_TO=<message id prefix>: that message at the top of the list, every frame
        // (pages loading above it would move it otherwise).
        if let Ok(prefix) = std::env::var("HOFFLE_DEV_SCROLL_TO") {
            let ix = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| l.iter().position(|m| m.id.starts_with(&prefix)));
            // HOFFLE_DEV_SCROLL_OFFSET=<px>: that far down into it.
            let offset = std::env::var("HOFFLE_DEV_SCROLL_OFFSET").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.);
            if let Some(ix) = ix {
                self.list.scroll_to_offset(ix, offset);
            }
        }
        // HOFFLE_DEV_RV=<message id prefix>,x,y,w,h: who reacted (first reaction), as if from there.
        if let Ok(spec) = std::env::var("HOFFLE_DEV_RV").map(|v| v).ok().filter(|_| self.reaction_viewer.is_none() && !self.dev_rv_done).ok_or(()) {
            let mut parts = spec.split(',');
            let prefix = parts.next().unwrap_or_default().to_string();
            let n: Vec<f32> = parts.filter_map(|v| v.trim().parse().ok()).collect();
            let found = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| l.iter().find(|m| m.id.starts_with(&prefix))).and_then(|m| m.reactions.first().map(|r| (m.id.clone(), r.emoji.clone())));
            if let (Some((id, emoji)), [x, y, w, h]) = (found, n.as_slice()) {
                self.dev_rv_done = true;
                self.open_reaction_viewer(id, emoji, gpui::Bounds::new(gpui::point(px(*x), px(*y)), gpui::size(px(*w), px(*h))), cx);
            }
        }
        let members_open = self.members_open;
        // The composer grows to 40% of the window (`max-height: 40vh`), less its padding.
        let cap = f32::from(window.bounds().size.height) * 0.4 - 18.;
        self.composer.update(cx, |c, _| c.set_max_height(cap));
        if std::mem::take(&mut self.directory_next) {
            self.open_directory(super::directory::DirTab::Discover, window, cx);
        }
        // 2nd Screen's auto-follow: the other screen keeps up with the channel and call here.
        self.second_screen_follow(cx);
        // The header box's placeholder names the server (or the DM) it searches.
        let search_in = tv("chatExtra.searchIn", &[("name", &if self.home { self.channel_id.as_ref().and_then(|c| self.dm(c)).map(|d| d.group.as_ref().map(|g| g.name.clone()).unwrap_or_else(|| d.user.display_name.clone())).unwrap_or_default() } else { self.server().map(|s| s.name.clone()).unwrap_or_default() })]);
        if self.header_search.read(cx).placeholder() != search_in {
            self.header_search.update(cx, |input, cx| input.set_placeholder(search_in, cx));
        }
        // Layout (Customize → Layout): channels and members on either side, as the web's data-chan /
        // data-members grid areas. (Channels as a top / bottom strip are not drawn yet: they stay left.)
        let chan_right = self.layout_text("channels", "left") == "right";
        let mem_left = self.layout_text("members", "right") == "left";
        let strip = self.strip_side();
        let side = if strip.is_empty() {
            div()
                .relative()
                .h_full()
                .flex_none()
                .flex()
                .when(chan_right, |d| d.flex_row_reverse())
                .child(self.render_rail(cx))
                .child(if self.home { self.render_home_sidebar(window, cx).into_any_element() } else { self.render_sidebar(window, cx).into_any_element() })
                .child(self.render_footer(window, cx))
                .child(self.render_footer_menu(cx))
                .children(self.render_status_menu(cx))
                .children(self.render_device_menu(cx))
                .into_any_element()
        } else {
            // Channels as a strip: the rail stays down the left, the strip rides over or under the rest.
            div().h_full().flex_none().child(self.render_rail(cx)).into_any_element()
        };
        let main = if self.home && self.channel_id.is_none() {
            // The friends view sits in the same flush panel as a conversation.
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    div()
                        .size_full()
                        .bg(Theme::chat_bg())
                        .border_t_1()
                        .border_l_1()
                        .border_r_1()
                        .border_color(Theme::line())
                        .overflow_hidden()
                        .child(self.render_friends_view(window, cx)),
                )
                .into_any_element()
        } else {
            self.render_chat_panel(window, cx).into_any_element()
        };
        let thread = self.render_thread(window, cx);
        let members = (members_open && (!self.home || self.channel_id.is_some()) && self.stage.is_none()).then(|| self.render_members(window, cx));
        let mut panels: Vec<AnyElement> = Vec::new();
        let mut centre: Vec<AnyElement> = vec![main];
        centre.extend(thread.into_iter().map(|t| t.into_any_element()));
        if let Some(skin) = crate::theme::retro_skin() {
            // A retro skin lays the window out itself (retro.rs).
            let mut parts = centre.into_iter().collect::<Vec<_>>();
            let _ = &mut parts;
            panels = self.retro_panels(skin, window, cx, parts, members, side);
        } else if !strip.is_empty() {
            // Channels as a strip: the rail down the left, then the strip over or under the panels.
            let mut row: Vec<AnyElement> = Vec::new();
            if mem_left {
                row.extend(members);
                row.extend(centre);
            } else {
                row.extend(centre);
                row.extend(members);
            }
            let body = div().flex_1().min_h_0().w_full().flex().children(row);
            let bar = self.render_channel_strip(window, cx);
            let (bar_top, bar_bottom) = if strip == "top" { (Some(bar), None) } else { (None, Some(bar)) };
            panels.push(side);
            panels.push(div().flex_1().min_w_0().h_full().flex().flex_col().children(bar_top).child(body).children(bar_bottom).into_any_element());
        } else {
        match (chan_right, mem_left) {
            (false, false) => { panels.push(side); panels.extend(centre); panels.extend(members); }
            (false, true) => { panels.push(side); panels.extend(members); panels.extend(centre); }
            (true, false) => { panels.extend(centre); panels.extend(members); panels.push(side); }
            (true, true) => { panels.extend(members); panels.extend(centre); panels.push(side); }
        }
        }
        div()
            .size_full()
            .flex()
            .bg(Theme::rail_bg())
            .text_color(Theme::ink())
            // Customize's tray takes the bottom 280px (`--customize-h`).
            .when(self.widgets_customizing(), |d| d.pb(px(280.)))
            .children(self.render_backdrop_fx(window, cx))
            .children(panels)
            .children(self.wink_overlay(window))
            .children(self.render_panel(window, cx))
            .children(self.render_user_menu(window, cx))
            .children(self.render_group_menu(window, cx))
            .children(self.render_bot_menu(window, cx))
            .children(self.render_user_search(window, cx))
            .children(self.render_achievements(window, cx))
            .children(self.render_profile_editor(window, cx))
            .children(self.render_server_menu(cx))
            .children(self.render_notify_menu(window, cx))
            .children(self.render_folder_menu(window, cx))
            .children(self.render_reaction_viewer(window, cx))
            .children(self.render_profile(window, cx))
            .children(self.render_picker(window, cx))
            .children(self.render_context_menu(window, cx))
            .children(self.render_listen_bar(window, cx))
            .children(self.render_toasts(cx))
            .children(self.render_play_prompts(window, cx))
            .children(self.render_settings(window, cx))
            .children(self.render_customize_bar(window, cx))
            .children(self.render_events(window, cx))
            .children(self.render_poll_dialog(window, cx))
            .children(self.render_recording_modals(window, cx))
            .children(self.render_chperm(window, cx))
            .children(self.render_lightbox(window, cx))
            .children(self.render_video_full(window, cx))
            .children(self.render_confirm(cx))
            .children(self.render_achievement_toast(window, cx))
            .children(self.render_buddy(window, cx))
            .children(self.render_floating_preview(window, cx))
            .children(self.render_incoming_call(cx))
            .children(self.render_forward(window, cx))
            .children(self.render_theme_preview(cx))
            .children(self.render_prompts(window, cx))
            .children(self.render_stage_full(window, cx))
            .children(self.render_group_dialog(window, cx))
            .children(self.render_invite(window, cx))
            .children(self.render_server_settings(window, cx))
            .children(self.render_music_player(window, cx))
            .children(self.render_tabletop_dock(cx))
            .children(self.render_help(window, cx))
            .children(self.render_role_picker(window, cx))
            .children(self.render_welcome_gate(window, cx))
            .children(self.render_second_screen(window, cx))
            .children(self.render_party_stash(window, cx))
            .children(self.render_add_account(window, cx))
            .children(self.render_directory(window, cx))
            .children(self.render_eco_dice())
            .children(self.render_shortcuts(cx))
            .children(self.render_dmove(cx))
            .children(self.render_switcher(cx))
            .children(self.render_tutorial(window, cx))
            .on_modifiers_changed(cx.listener(|this, e: &gpui::ModifiersChangedEvent, _, cx| {
                if this.shift_held != e.modifiers.shift {
                    this.shift_held = e.modifiers.shift;
                    if let Some(list) = this.channel_id.as_ref().and_then(|c| this.messages.get(c)) {
                        this.list.splice(0..list.len(), list.len());
                    }
                    cx.notify();
                }
            }))
            // The menu-bar item's Toggle Mute (desktop.rs).
            .on_action(cx.listener(|this, _: &crate::TrayToggleMute, _, cx| this.toggle_mute(cx)))
            .on_action(cx.listener(|this, _: &crate::TrayPttDown, _, cx| this.set_ptt_held(true, cx)))
            .on_action(cx.listener(|this, _: &crate::TrayPttUp, _, cx| this.set_ptt_held(false, cx)))
            .on_action(cx.listener(|this, _: &crate::TrayWhisperDown, _, cx| this.whisper_key(true, cx)))
            .on_action(cx.listener(|this, _: &crate::TrayWhisperUp, _, cx| this.whisper_key(false, cx)))
            .capture_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                if this.ptt_held && event.keystroke.key == super::settings::load_mic().ptt_key {
                    this.set_ptt_held(false, cx);
                }
                if this.extras.whisper.is_held() && event.keystroke.key == super::settings::load_mic().whisper_key {
                    this.whisper_key(false, cx);
                }
            }))
            // Escape closes the message menu before anything else hears it.
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.note_input(cx)))
            .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                this.note_input(cx);
                let k = &event.keystroke;
                if k.key == "escape" && this.prompts_escape(window, cx) {
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && this.stage_escape(cx) {
                    cx.stop_propagation();
                    return;
                }
                // Esc throws a voice message being recorded away (voice-message.tsx).
                if k.key == "escape" && this.voice_msgs.recording.is_some() {
                    this.cancel_recording(cx);
                    cx.stop_propagation();
                    return;
                }
                let combo = k.unparse();
                let has_modifier = k.modifiers.control || k.modifiers.alt || k.modifiers.platform;
                // The push-to-talk key in Settings: any key at all (not a modifier on its own).
                if this.settings.as_ref().and_then(|s| s.capturing_key) == Some("ptt") {
                    if k.key == "escape" {
                        this.end_key_capture(None, cx);
                    } else if !["shift", "control", "alt", "platform", "function"].contains(&k.key.as_str()) {
                        this.end_key_capture(Some(("ptt", k.key.clone())), cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                // The whisper key in Settings: any key at all; Escape clears it (voice-tab.tsx).
                if this.settings.as_ref().and_then(|s| s.capturing_key) == Some("whisper") {
                    if k.key == "escape" {
                        this.end_key_capture(Some(("whisper", String::new())), cx);
                    } else if !["shift", "control", "alt", "platform", "function"].contains(&k.key.as_str()) {
                        this.end_key_capture(Some(("whisper", k.key.clone())), cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                // The whisper key in a call, in front: held to whisper to the seat picked last.
                if this.call.is_some() && !event.is_held && this.settings.is_none() && !super::settings::load_mic().whisper_key.is_empty() && k.key == super::settings::load_mic().whisper_key && !k.modifiers.control && !k.modifiers.platform && !k.modifiers.alt && !this.typing_in_box(window, cx) {
                    this.whisper_key(true, cx);
                    cx.stop_propagation();
                    return;
                }
                // Push to talk in a call: its key held (a repeat goes on to the box, as on the web).
                if this.call.is_some() && !event.is_held && super::settings::load_mic().input_mode == "ptt" && k.key == super::settings::load_mic().ptt_key {
                    this.set_ptt_held(true, cx);
                    cx.stop_propagation();
                    return;
                }
                // Rebinding a voice key in Settings: the next combination with a modifier.
                if let Some(which) = this.settings.as_ref().and_then(|s| s.capturing_key) {
                    if k.key == "escape" {
                        this.end_key_capture(None, cx);
                    } else if has_modifier && !["shift", "control", "alt", "platform", "function"].contains(&k.key.as_str()) {
                        this.end_key_capture(Some((which, combo)), cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                // The voice keybinds work while in a call.
                if this.call.is_some() && has_modifier {
                    if combo == this.voice_keys.0 {
                        this.toggle_mute(cx);
                        cx.stop_propagation();
                        return;
                    }
                    if combo == this.voice_keys.1 {
                        this.toggle_deafen(cx);
                        cx.stop_propagation();
                        return;
                    }
                }
                // Ctrl+K jumps anywhere, Ctrl+Shift+K finds people, Ctrl+/ lists the shortcuts
                // (use-shell-voice.ts; Cmd on a Mac too).
                if (k.modifiers.control || k.modifiers.platform) && !k.modifiers.alt {
                    if k.key == "k" && !k.modifiers.shift {
                        this.toggle_switcher(window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if k.key == "k" && k.modifiers.shift {
                        if this.user_search.is_some() {
                            this.close_user_search(cx);
                        } else {
                            this.open_user_search(window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if k.key == "/" {
                        this.toggle_shortcuts(cx);
                        cx.stop_propagation();
                        return;
                    }
                }
                if this.switcher.is_some() && (k.key == "up" || k.key == "down") {
                    this.switcher_step(k.key == "down", cx);
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && this.shortcuts_open {
                    this.toggle_shortcuts(cx);
                    cx.stop_propagation();
                    return;
                }
                // `?` outside a text box toggles the shortcuts too (use-shell-voice.ts).
                if k.key_char.as_deref() == Some("?") && !k.modifiers.control && !k.modifiers.platform && window.focused(cx).is_none() {
                    this.toggle_shortcuts(cx);
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && this.directory.is_some() {
                    this.directory = None;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                // Customize's tray: Esc drops a picked-up widget, else closes it.
                if k.key == "escape" && this.widgets_escape(cx) {
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && this.party_stash.is_some() {
                    this.party_stash = None;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && this.second_screen_open {
                    this.second_screen_open = false;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && this.role_picker.is_some() {
                    this.close_role_picker(cx);
                    cx.stop_propagation();
                    return;
                }
                // The Help dialog's own Escape listener.
                if k.key == "escape" && this.help.is_some() {
                    this.close_help(cx);
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && this.dock_at.is_some() {
                    this.dock_at = None;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                // The tutorial's own Escape (a window listener on the web, before anything else).
                if event.keystroke.key == "escape" && this.tutorial.as_ref().is_some_and(|t| !t.folded) {
                    this.close_tutorial(cx);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape" && this.confirm.is_none() && this.settings.is_some() {
                    this.settings = None;
                    cx.notify();
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.ctx_menu.is_some() {
                    this.close_context_menu(cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.notify_menu.is_some() {
                    this.notify_menu = None;
                    cx.notify();
                    cx.stop_propagation();
                } else if this.music_player.as_ref().is_some_and(|p| p.grip.is_some()) && this.player_grip_key(&event.keystroke.key, cx) {
                    // A queue handle with the keyboard: arrows, Home and End move its song.
                    cx.stop_propagation();
                } else if this.music_player.as_ref().is_some_and(|p| event.keystroke.key == "escape" || (event.keystroke.key == "space" && !p.typing(window, cx))) {
                    // The player takes Esc (close) and Space (play / pause) while it is open.
                    if event.keystroke.key == "escape" {
                        if let Some(p) = this.music_player.as_mut().filter(|p| p.sheet.is_some()) {
                            p.sheet = None;
                            cx.notify();
                        } else {
                            this.close_music_player(cx);
                        }
                    } else {
                        this.player_toggle(cx);
                    }
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.confirm.is_none() && this.server_settings.is_some() {
                    this.close_server_settings(cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.invite.is_some() {
                    if let Some(d) = this.invite.as_mut().filter(|d| d.editing_open()) {
                        d.stop_editing();
                        cx.notify();
                    } else {
                        this.close_invite(window, cx);
                    }
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.profile_editor.is_some() {
                    this.request_close_profile(window, cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.achievements.is_some() {
                    this.close_achievements(cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.bot_menu.is_some() {
                    this.bot_menu = None;
                    cx.notify();
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.user_menu.is_some() {
                    this.user_menu = None;
                    cx.notify();
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.profile.is_some() {
                    this.close_profile(cx);
                    cx.stop_propagation();
                }
            }))
    }
}

use gpui::Focusable as _;
