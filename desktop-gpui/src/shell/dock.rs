//! The header's tabletop dock (components/tabletop-dock.tsx): a dice button, while the D&D module is on
//! in a server, that opens a small panel of D&D shortcuts: your character, the 2D battlemap, the 3D
//! table, the party stash, the Tavern's VTT and bard music, quick dice, and for a game master the
//! session recap.

use gpui::{AnyElement, Context, FontWeight, Hsla, SharedString, div, prelude::*, px};
use serde_json::json;

use super::Shell;
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui;

impl Shell {
    /// The dice button (`.icon-button`, lavender while its panel is open).
    pub(super) fn render_tabletop_dock_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.dock_at.is_some();
        let spot = super::profile_card::spot();
        div()
            .id("tabletop-dock")
            .relative()
            .flex_none()
            .size(px(34.))
            .rounded(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(open, |d| d.bg(Theme::lavender_soft()))
            .hover(|s| s.bg(Theme::hover()))
            .tooltip(ui::tooltip(t("dock.title")))
            .child(ui::icon("dices", 18., if open { Theme::lavender() } else { Theme::quiet() }))
            .child(super::profile_card::track(&spot))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.dock_at = if this.dock_at.is_some() { None } else { Some(spot.get()) };
                cx.notify();
            }))
            .into_any_element()
    }

    /// openDndCompanion(route): a signed-in link to the Tavern (POST /api/integrations/dnd/sso), or
    /// its login hand-off page when that fails.
    pub(super) fn open_dnd_companion(&mut self, route: &'static str, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let server = self.server_id.clone();
        cx.spawn(async move |_, cx| {
            let fallback = client.absolute(&format!("/dnd-login?next={}", route.replace('/', "%2F")));
            let mut body = json!({ "route": route, "mode": "user" });
            if let Some(server) = server {
                body["serverId"] = json!(server);
            }
            let url = cx
                .background_executor()
                .spawn(async move { client.settings_post("/api/integrations/dnd/sso", body) })
                .await
                .ok()
                .and_then(|v| v["url"].as_str().map(str::to_string))
                .unwrap_or(fallback);
            cx.update(|cx| cx.open_url(&url)).ok();
        })
        .detach();
    }

    fn dock_pick(&mut self, what: &'static str, cx: &mut Context<Self>) {
        self.dock_at = None;
        let in_stage = self.stage.is_some();
        match what {
            // In a call's stage your character sits at the 3D table; elsewhere it is the Tavern's sheet.
            "character" if in_stage => self.open_tabletop(cx),
            "character" => self.open_dnd_companion("/sheet", cx),
            "battlemap" => {
                if self.battlemap.view.is_some() {
                    self.toggle_battlemap();
                } else {
                    self.set_notice("No map is on the table yet.", cx);
                }
            }
            "table" => self.open_tabletop(cx),
            "stash" => self.set_notice("The party stash is not in this app yet; open it on the web.", cx),
            "vtt" => self.open_dnd_companion("/vtt", cx),
            "bard" => self.open_dnd_companion("/bard", cx),
            "recap" => self.run_command("/recap start".into(), cx),
            _ => {}
        }
        cx.notify();
    }

    /// livingRoom.setOpen(true) + setVenue("tabletop"): the room opens over the call's stage.
    fn open_tabletop(&mut self, cx: &mut Context<Self>) {
        if !self.living_room.open {
            self.toggle_living_room(cx);
        }
        self.living_room_venue("tabletop");
    }

    /// The dock's panel: 288px, under the button, right-aligned with it.
    pub(super) fn render_tabletop_dock(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.dock_at?;
        let ink: Hsla = Theme::ink().into();
        let line: Hsla = Theme::line().into();
        let lavender: Hsla = Theme::lavender().into();
        let battlemap_open = self.battlemap.view.is_some() && self.battlemap.shown;
        let tile = |id: &'static str, glyph: &'static str, glyph_color: Hsla, label: String, active: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(8.))
                .border_1()
                .border_color(if active { lavender } else { line })
                .when(active, |d| d.bg(lavender.opacity(0.15)).font_weight(FontWeight::SEMIBOLD))
                .when(!active, |d| d.hover(move |s| s.border_color(lavender)))
                .cursor_pointer()
                .child(ui::icon(glyph, 13., glyph_color))
                .child(div().min_w_0().truncate().child(label))
        };
        let heading = |text: String| {
            div().text_size(px(10.)).line_height(px(16.)).font_weight(FontWeight::BOLD).opacity(0.6).child(crate::i18n::Upper::upper(&text))
        };
        let chip = |id: SharedString, label: String| {
            div()
                .id(id)
                .px(px(8.))
                .py(px(4.))
                .rounded(px(4.))
                .border_1()
                .border_color(line)
                .hover(move |s| s.border_color(lavender))
                .text_size(px(11.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .child(label)
        };
        let quick: [(&str, &'static str); 6] = [
            ("d20", "/roll 1d20"),
            ("2d6", "/roll 2d6"),
            ("d100", "/roll 1d100"),
            ("Adv", "/roll 1d20 adv"),
            ("Dis", "/roll 1d20 dis"),
            ("", "/blindroll 1d20"),
        ];
        // The panel's 1px border, 12px padding and the 6px gap.
        let grid_w = (288. - 2. - 24. - 6.) / 2.;
        let tiles: Vec<AnyElement> = vec![
            tile("dock-character", "user-round", ink, t("dock.myCharacter"), false).on_click(cx.listener(|this, _, _, cx| this.dock_pick("character", cx))).into_any_element(),
            tile("dock-battlemap", "map", ink, t("dock.battlemap2d"), battlemap_open).on_click(cx.listener(|this, _, _, cx| this.dock_pick("battlemap", cx))).into_any_element(),
            tile("dock-table", "box", ink, t("dock.table3d"), false).on_click(cx.listener(|this, _, _, cx| this.dock_pick("table", cx))).into_any_element(),
            tile("dock-stash", "coins", gpui::rgb(0xfbbf24).into(), t("dock.partyStash"), false).on_click(cx.listener(|this, _, _, cx| this.dock_pick("stash", cx))).into_any_element(),
            tile("dock-vtt", "external-link", ink, t("dock.tavernVtt"), false).on_click(cx.listener(|this, _, _, cx| this.dock_pick("vtt", cx))).into_any_element(),
            tile("dock-bard", "music", ink, t("dock.bardMusic"), false).on_click(cx.listener(|this, _, _, cx| this.dock_pick("bard", cx))).into_any_element(),
        ];
        // isServerDm: managing channels makes you the table's game master here.
        let game_master = self.my_permissions() & (1 << 1) != 0;
        let panel = div()
            .id("tabletop-dock-panel")
            .absolute()
            .top(at.bottom() + px(8.))
            .left(at.right() - px(288.))
            .w(px(288.))
            .p(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(line)
            .bg(Theme::panel())
            .text_color(ink)
            .text_size(px(12.))
            .line_height(px(16.))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: gpui::point(px(0.), px(25.)), blur_radius: px(50.), spread_radius: px(-12.) }])
            .occlude()
            .flex()
            .flex_col()
            .gap(px(12.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.dock_at = None;
                cx.notify();
            }))
            .child(div().flex().items_center().gap(px(6.)).font_weight(FontWeight::BOLD).child(ui::icon("dices", 14., lavender)).child(t("dock.title")))
            .child(div().flex().flex_wrap().gap(px(6.)).children(tiles.into_iter().map(|tile| div().w(px(grid_w)).child(tile))))
            .child(
                div().flex().flex_col().gap(px(6.)).child(heading(t("dock.quickDice"))).child(div().flex().flex_wrap().gap(px(4.)).children(quick.into_iter().map(|(label, command)| {
                    let label = if label.is_empty() { t("dock.blindD20") } else { label.to_string() };
                    chip(SharedString::from(format!("dock-roll-{command}")), label).on_click(cx.listener(move |this, _, _, cx| {
                        this.dock_at = None;
                        this.run_command(command.to_string(), cx);
                    }))
                }))),
            )
            .when(game_master, |d| {
                d.child(
                    div()
                        .pt(px(8.))
                        .border_t_1()
                        .border_color(line)
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(heading(t("dock.dmTools")))
                        .child(
                            div().flex().flex_wrap().gap(px(6.)).child(
                                div()
                                    .id("dock-recap")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .px(px(8.))
                                    .py(px(4.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(line)
                                    .hover(move |s| s.border_color(lavender))
                                    .text_size(px(11.))
                                    .cursor_pointer()
                                    .child(ui::icon("scroll-text", 12., ink))
                                    .child(t("dock.sessionRecap"))
                                    .on_click(cx.listener(|this, _, _, cx| this.dock_pick("recap", cx))),
                            ),
                        ),
                )
            });
        Some(panel.into_any_element())
    }

    /// The header's 2nd Screen button (second-screen-launcher.tsx). Pairing another device is not in
    /// this app yet.
    pub(super) fn open_second_screen(&mut self, cx: &mut Context<Self>) {
        self.set_notice("2nd Screen is not in this app yet; open it from Hoffle on the web.", cx);
    }
}
