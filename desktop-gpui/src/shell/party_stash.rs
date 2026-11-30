//! The party stash (components/party-stash-panel.tsx, lib/party-stash.ts): a server's shared coin
//! pouch with an even split, the loot list and the quest log, kept by the D&D integration
//! (/api/integrations/dnd/stash) and pushed to everyone by the hub's `dnd-stash`.

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{Upper, t, tv};
use crate::input::{Look, TextInput};
use crate::theme::Theme;
use crate::ui;

const COINS: [&str; 5] = ["pp", "gp", "ep", "sp", "cp"];

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Coins,
    Loot,
    Quests,
}

pub(super) struct PartyStash {
    server_id: String,
    channel_id: Option<String>,
    tab: Tab,
    state: Value,
    coins: [Entity<TextInput>; 5],
    split: Entity<TextInput>,
    split_notice: Option<String>,
    saving: bool,
    item_name: Entity<TextInput>,
    item_qty: Entity<TextInput>,
    item_holder: Entity<TextInput>,
    item_notes: Entity<TextInput>,
    item_attune: bool,
    quest_title: Entity<TextInput>,
    quest_giver: Entity<TextInput>,
    quest_notes: Entity<TextInput>,
}

type Purse = [u64; 5];

fn purse_of(v: &Value) -> Purse {
    let mut p = [0; 5];
    for (i, k) in COINS.iter().enumerate() {
        p[i] = v[*k].as_u64().unwrap_or(0);
    }
    p
}

/// totalGpValue(): copper over a hundred, to two places.
fn total_gp(p: &Purse) -> f64 {
    let copper = p[0] * 1000 + p[1] * 100 + p[2] * 50 + p[3] * 10 + p[4];
    (copper as f64 / 100. * 100.).round() / 100.
}

/// splitCurrency(): even shares that keep every copper (the rest stays as copper).
fn split(c: &Purse, count: u64) -> (Purse, Purse) {
    let n = count.clamp(1, 20);
    let (pp_each, pp_rem) = (c[0] / n, c[0] % n);
    let avail_gp = c[1] + pp_rem * 10;
    let (gp_each, gp_rem) = (avail_gp / n, avail_gp % n);
    let (ep_each, ep_rem) = (c[2] / n, c[2] % n);
    let avail_sp = c[3] + gp_rem * 10 + ep_rem * 5;
    let (sp_each, sp_rem) = (avail_sp / n, avail_sp % n);
    let avail_cp = c[4] + sp_rem * 10;
    ([pp_each, gp_each, ep_each, sp_each, avail_cp / n], [0, 0, 0, 0, avail_cp % n])
}

/// formatCoins(): "3 gp, 5 sp", or "0 cp".
fn format_coins(p: &Purse) -> String {
    let parts: Vec<String> = COINS.iter().enumerate().filter(|(i, _)| p[*i] > 0).map(|(i, k)| format!("{} {k}", p[i])).collect();
    if parts.is_empty() { "0 cp".into() } else { parts.join(", ") }
}

/// A whole number from a field, never below `least` (Math.max(least, Math.floor(Number(v) || 0))).
fn number(input: &Entity<TextInput>, least: u64, cx: &gpui::App) -> u64 {
    input.read(cx).text().trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.).map(|v| v.floor() as u64).unwrap_or(0).max(least)
}

impl Shell {
    /// The dock's Party Stash.
    pub(super) fn open_party_stash(&mut self, cx: &mut Context<Self>) {
        let Some(server_id) = self.server_id.clone() else { return };
        let field = |placeholder: String, size: f32, line: f32, cx: &mut Context<Self>| {
            cx.new(|cx| {
                TextInput::new(placeholder, cx).look(Look { size, line_height: line, height: line, color: Theme::ink().into(), placeholder: Hsla::from(Theme::ink()).opacity(0.5) })
            })
        };
        let coins = [
            field(String::new(), 14., 20., cx),
            field(String::new(), 14., 20., cx),
            field(String::new(), 14., 20., cx),
            field(String::new(), 14., 20., cx),
            field(String::new(), 14., 20., cx),
        ];
        for c in &coins {
            c.update(cx, |i, cx| i.set_text("0", cx));
        }
        let split = field(String::new(), 12., 16., cx);
        split.update(cx, |i, cx| i.set_text("4", cx));
        let item_qty = field(t("stash.qty"), 12., 16., cx);
        item_qty.update(cx, |i, cx| i.set_text("1", cx));
        self.party_stash = Some(PartyStash {
            server_id: server_id.clone(),
            channel_id: self.channel_id.clone(),
            tab: Tab::Coins,
            state: json!({ "currency": {}, "items": [], "quests": [] }),
            coins,
            split,
            split_notice: None,
            saving: false,
            item_name: field(t("stash.itemName"), 12., 16., cx),
            item_qty,
            item_holder: field(t("stash.holder"), 12., 16., cx),
            item_notes: field(t("stash.notes"), 12., 16., cx),
            item_attune: false,
            quest_title: field(t("stash.questTitle"), 12., 16., cx),
            quest_giver: field(t("stash.questGiver"), 12., 16., cx),
            quest_notes: field(t("stash.notes"), 12., 16., cx),
        });
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let path = format!("/api/integrations/dnd/stash?serverId={server_id}");
            let reply = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
            this.update(cx, |this, cx| {
                match reply {
                    Ok(reply) => this.stash_state(reply["state"].clone(), cx),
                    Err(e) => crate::trace(format!("stash: {e:#}")),
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The hub's `dnd-stash`: someone changed this server's stash.
    pub(super) fn on_dnd_stash(&mut self, value: &Value, cx: &mut Context<Self>) {
        let mine = self.party_stash.as_ref().is_some_and(|s| value["serverId"].as_str() == Some(s.server_id.as_str()));
        if mine && !value["state"].is_null() {
            self.stash_state(value["state"].clone(), cx);
        }
    }

    fn stash_state(&mut self, state: Value, cx: &mut Context<Self>) {
        let Some(s) = self.party_stash.as_mut() else { return };
        let purse = purse_of(&state["currency"]);
        for (i, c) in s.coins.iter().enumerate() {
            c.update(cx, |input, cx| input.set_text(purse[i].to_string(), cx));
        }
        s.state = state;
        cx.notify();
    }

    /// postAction(): the change, then the stash as the server has it; `then` sees the reply.
    fn stash_post(&mut self, payload: Value, then: Option<Box<dyn FnOnce(&mut Self, &Value, &mut Context<Self>)>>, cx: &mut Context<Self>) {
        let Some(s) = self.party_stash.as_mut() else { return };
        s.saving = true;
        let mut body = payload;
        body["serverId"] = json!(s.server_id);
        if let Some(c) = &s.channel_id {
            body["channelId"] = json!(c);
        }
        let client = self.client.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/integrations/dnd/stash", body) }).await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.party_stash.as_mut() {
                    s.saving = false;
                }
                match reply {
                    Ok(reply) => {
                        this.stash_state(reply["state"].clone(), cx);
                        if let Some(then) = then {
                            then(this, &reply, cx);
                        }
                    }
                    Err(e) => this.set_notice(format!("{e:#}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn stash_draft(&self, cx: &gpui::App) -> Purse {
        let Some(s) = self.party_stash.as_ref() else { return [0; 5] };
        let mut p = [0; 5];
        for (i, c) in s.coins.iter().enumerate() {
            p[i] = number(c, 0, cx);
        }
        p
    }

    fn stash_currency(p: &Purse) -> Value {
        json!({ "pp": p[0], "gp": p[1], "ep": p[2], "sp": p[3], "cp": p[4] })
    }

    pub(super) fn render_party_stash(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.party_stash.as_ref()?;
        let ink: Hsla = Theme::ink().into();
        let line: Hsla = Theme::line().into();
        let lavender: Hsla = Theme::lavender().into();
        let amber = rgb(0xfbbf24);
        let vw = f32::from(window.viewport_size().width);
        let vh = f32::from(window.viewport_size().height);
        let field = |input: &Entity<TextInput>| {
            div().min_w_0().px(px(10.)).py(px(6.)).rounded(px(4.)).border_1().border_color(line).child(input.clone())
        };
        let primary = |id: &'static str, label: String, enabled: bool| {
            div()
                .id(id)
                .flex_none()
                .px(px(12.))
                .py(px(6.))
                .rounded(px(4.))
                .bg(lavender)
                .text_color(gpui::black())
                .font_weight(FontWeight::BOLD)
                .when(!enabled, |d| d.opacity(0.5))
                .when(enabled, |d| d.cursor_pointer())
                .child(label)
        };
        let trash = |id: SharedString| {
            div().id(id).flex_none().p(px(4.)).opacity(0.6).cursor_pointer().hover(|st| st.opacity(1.)).child(ui::icon("trash-2", 14., ink))
        };
        let items = s.state["items"].as_array().cloned().unwrap_or_default();
        let quests = s.state["quests"].as_array().cloned().unwrap_or_default();
        let active_quests = quests.iter().filter(|q| q["status"].as_str() == Some("active")).count();
        let tab = |id: &'static str, glyph: &'static str, label: String, which: Tab| {
            let on = s.tab == which;
            div()
                .id(id)
                .px(px(12.))
                .py(px(6.))
                .rounded_t(px(6.))
                .flex()
                .items_center()
                .gap(px(6.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(on, |d| d.bg(lavender).text_color(gpui::black()))
                .when(!on, |d| d.opacity(0.75).hover(|st| st.opacity(1.)))
                .child(ui::icon(glyph, 13., if on { gpui::black() } else { ink }))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.party_stash.as_mut() {
                        s.tab = which;
                    }
                    cx.notify();
                }))
        };
        let saving = s.saving;
        let body: AnyElement = match s.tab {
            Tab::Coins => {
                let draft = self.stash_draft(cx);
                let count = number(&s.split, 1, cx).min(20);
                let (each, rest) = split(&draft, count);
                let gp = total_gp(&draft);
                let gp_text = if gp.fract() == 0. { format!("{}", gp as i64) } else { format!("{gp}") };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(div().flex().gap(px(8.)).children(COINS.iter().enumerate().map(|(i, coin)| {
                        div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(div().font_weight(FontWeight::BOLD).opacity(0.75).child(coin.upper())).child(field(&s.coins[i]).font_weight(FontWeight::SEMIBOLD))
                    })))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(amber).child(tv("stash.totalValue", &[("gp", &gp_text)])))
                            .child(primary("stash-save", t("stash.saveCoins"), !saving).on_click(cx.listener(move |this, _, _, cx| {
                                if saving {
                                    return;
                                }
                                let draft = this.stash_draft(cx);
                                this.stash_post(json!({ "action": "update-currency", "currency": Self::stash_currency(&draft) }), None, cx);
                            }))),
                    )
                    .child(
                        div()
                            .p(px(12.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(line)
                            .bg(rgba(0x00000026))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(t("stash.splitAcross"))
                                            .child(div().w(px(56.)).child(field(&s.split)))
                                            .child(t("stash.playersUnit")),
                                    )
                                    .child(
                                        div()
                                            .id("stash-split")
                                            .flex_none()
                                            .px(px(12.))
                                            .py(px(6.))
                                            .rounded(px(4.))
                                            .border_1()
                                            .border_color(rgba(0xfbbf2480))
                                            .bg(rgba(0xf59e0b33))
                                            .font_weight(FontWeight::BOLD)
                                            .cursor_pointer()
                                            .hover(|st| st.bg(rgba(0xf59e0b4d)))
                                            .child(t("stash.splitNow"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if saving {
                                                    return;
                                                }
                                                let draft = this.stash_draft(cx);
                                                let count = this.party_stash.as_ref().map(|s| number(&s.split, 1, cx).min(20)).unwrap_or(1);
                                                // Save the pouch first, then split what is saved.
                                                this.stash_post(
                                                    json!({ "action": "update-currency", "currency": Self::stash_currency(&draft) }),
                                                    Some(Box::new(move |this: &mut Self, _: &Value, cx: &mut Context<Self>| {
                                                        this.stash_post(
                                                            json!({ "action": "split-currency", "count": count }),
                                                            Some(Box::new(|this: &mut Self, reply: &Value, _: &mut Context<Self>| {
                                                                if !reply["split"].is_null()
                                                                    && let Some(s) = this.party_stash.as_mut()
                                                                {
                                                                    s.split_notice = Some(tv("stash.splitApplied", &[("share", &format_coins(&purse_of(&reply["split"]["perPlayer"])))]));
                                                                }
                                                            })),
                                                            cx,
                                                        );
                                                    })),
                                                    cx,
                                                );
                                            })),
                                    ),
                            )
                            .child(div().opacity(0.8).child(tv("stash.splitPreview", &[("share", &format_coins(&each)), ("rem", &format_coins(&rest))])))
                            .when_some(s.split_notice.clone(), |d, n| d.child(div().text_color(rgb(0x34d399)).font_weight(FontWeight::SEMIBOLD).child(n))),
                    )
                    .into_any_element()
            }
            Tab::Loot => {
                let ready = !saving && !s.item_name.read(cx).text().trim().is_empty();
                let attune = s.item_attune;
                let half = || div().flex_1().min_w_0();
                let mut list = div().flex().flex_col().gap(px(6.));
                for (n, item) in items.iter().enumerate() {
                    let id = item["id"].as_str().unwrap_or("").to_string();
                    let qty = item["qty"].as_u64().unwrap_or(1);
                    let sub: Vec<&str> = [item["holder"].as_str(), item["notes"].as_str()].into_iter().flatten().filter(|v| !v.is_empty()).collect();
                    list = list.child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap(px(8.))
                            .p(px(8.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(line)
                            .child(
                                div()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(format!("{}{}", if qty > 1 { format!("{qty}× ") } else { String::new() }, item["name"].as_str().unwrap_or("")))
                                            .when(item["attunement"].as_bool().unwrap_or(false), |d| {
                                                d.child(div().ml(px(6.)).px(px(4.)).rounded(px(4.)).bg(rgba(0xa855f733)).text_color(rgb(0xd8b4fe)).text_size(px(10.)).child(t("stash.attunement")))
                                            }),
                                    )
                                    .when(!sub.is_empty(), |d| d.child(div().opacity(0.7).text_size(px(11.)).child(sub.join(" · ")))),
                            )
                            .child(trash(SharedString::from(format!("stash-item-del-{n}"))).on_click(cx.listener(move |this, _, _, cx| {
                                this.stash_post(json!({ "action": "remove-item", "itemId": id }), None, cx);
                            }))),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(field(&s.item_name))
                            .child(div().flex().gap(px(8.)).child(half().child(field(&s.item_qty))).child(half().child(field(&s.item_holder))))
                            .child(field(&s.item_notes))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .id("stash-attune")
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .cursor_pointer()
                                            .child(super::server_settings::checkbox(attune, false))
                                            .child(t("stash.attunement"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(s) = this.party_stash.as_mut() {
                                                    s.item_attune = !s.item_attune;
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(primary("stash-add-item", t("stash.addItem"), ready).on_click(cx.listener(move |this, _, _, cx| {
                                        let Some(s) = this.party_stash.as_ref() else { return };
                                        let name = s.item_name.read(cx).text().trim().to_string();
                                        if name.is_empty() || s.saving {
                                            return;
                                        }
                                        let holder = s.item_holder.read(cx).text().trim().to_string();
                                        let notes = s.item_notes.read(cx).text().trim().to_string();
                                        let mut item = json!({ "name": name, "qty": number(&s.item_qty, 1, cx), "attunement": s.item_attune });
                                        if !holder.is_empty() {
                                            item["holder"] = json!(holder);
                                        }
                                        if !notes.is_empty() {
                                            item["notes"] = json!(notes);
                                        }
                                        this.stash_post(
                                            json!({ "action": "add-item", "item": item }),
                                            Some(Box::new(|this: &mut Self, _: &Value, cx: &mut Context<Self>| {
                                                if let Some(s) = this.party_stash.as_mut() {
                                                    for f in [&s.item_name, &s.item_holder, &s.item_notes] {
                                                        f.update(cx, |i, cx| i.clear(cx));
                                                    }
                                                    s.item_qty.update(cx, |i, cx| i.set_text("1", cx));
                                                    s.item_attune = false;
                                                }
                                            })),
                                            cx,
                                        );
                                    }))),
                            ),
                    )
                    .child(if items.is_empty() {
                        div().py(px(16.)).opacity(0.6).flex().justify_center().child(t("stash.emptyLoot")).into_any_element()
                    } else {
                        list.into_any_element()
                    })
                    .into_any_element()
            }
            Tab::Quests => {
                let ready = !saving && !s.quest_title.read(cx).text().trim().is_empty();
                let mut list = div().flex().flex_col().gap(px(6.));
                for (n, quest) in quests.iter().enumerate() {
                    let id = quest["id"].as_str().unwrap_or("").to_string();
                    let status = quest["status"].as_str().unwrap_or("active").to_string();
                    let sub: Vec<&str> = [quest["giver"].as_str(), quest["notes"].as_str()].into_iter().flatten().filter(|v| !v.is_empty()).collect();
                    let next = match status.as_str() {
                        "active" => "completed",
                        "completed" => "failed",
                        _ => "active",
                    };
                    let (status_id, del_id) = (id.clone(), id);
                    list = list.child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap(px(8.))
                            .p(px(8.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(line)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(div().when(status == "completed", |d| d.line_through().opacity(0.7)).child(quest["title"].as_str().unwrap_or("").to_string()))
                                            // The status <select>: each click steps to the next.
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!("stash-quest-status-{n}")))
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(3.))
                                                    .px(px(6.))
                                                    .py(px(2.))
                                                    .rounded(px(4.))
                                                    .border_1()
                                                    .border_color(line)
                                                    .bg(Theme::paper())
                                                    .text_size(px(10.))
                                                    .font_weight(FontWeight::NORMAL)
                                                    .cursor_pointer()
                                                    .child(t(&format!("stash.status.{status}")))
                                                    .child(ui::icon("chevron-down", 10., ink))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.stash_post(json!({ "action": "update-quest", "questId": status_id, "quest": { "status": next } }), None, cx);
                                                    })),
                                            ),
                                    )
                                    .when(!sub.is_empty(), |d| d.child(div().opacity(0.7).text_size(px(11.)).child(sub.join(" · ")))),
                            )
                            .child(trash(SharedString::from(format!("stash-quest-del-{n}"))).on_click(cx.listener(move |this, _, _, cx| {
                                this.stash_post(json!({ "action": "remove-quest", "questId": del_id }), None, cx);
                            }))),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(field(&s.quest_title))
                            .child(
                                div().flex().gap(px(8.)).child(div().flex_1().min_w_0().child(field(&s.quest_giver))).child(primary("stash-add-quest", t("stash.addQuest"), ready).on_click(cx.listener(|this, _, _, cx| {
                                    let Some(s) = this.party_stash.as_ref() else { return };
                                    let title = s.quest_title.read(cx).text().trim().to_string();
                                    if title.is_empty() || s.saving {
                                        return;
                                    }
                                    let giver = s.quest_giver.read(cx).text().trim().to_string();
                                    let notes = s.quest_notes.read(cx).text().trim().to_string();
                                    let mut quest = json!({ "title": title, "status": "active" });
                                    if !giver.is_empty() {
                                        quest["giver"] = json!(giver);
                                    }
                                    if !notes.is_empty() {
                                        quest["notes"] = json!(notes);
                                    }
                                    this.stash_post(
                                        json!({ "action": "add-quest", "quest": quest }),
                                        Some(Box::new(|this: &mut Self, _: &Value, cx: &mut Context<Self>| {
                                            if let Some(s) = this.party_stash.as_mut() {
                                                for f in [&s.quest_title, &s.quest_giver, &s.quest_notes] {
                                                    f.update(cx, |i, cx| i.clear(cx));
                                                }
                                            }
                                        })),
                                        cx,
                                    );
                                }))),
                            )
                            .child(field(&s.quest_notes)),
                    )
                    .child(if quests.is_empty() {
                        div().py(px(16.)).opacity(0.6).flex().justify_center().child(t("stash.emptyQuests")).into_any_element()
                    } else {
                        list.into_any_element()
                    })
                    .into_any_element()
            }
        };
        Some(
            div()
                .id("stash-backdrop")
                .absolute()
                .inset_0()
                .p(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::hsla(0., 0., 0., 0.6))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.party_stash = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("stash")
                        .w(px((vw - 32.).min(576.)))
                        .max_h(px(vh * 0.85))
                        .flex()
                        .flex_col()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(line)
                        .bg(Theme::panel())
                        .text_color(ink)
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: gpui::point(px(0.), px(25.)), blur_radius: px(50.), spread_radius: px(-12.) }])
                        .overflow_hidden()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px(px(16.))
                                .py(px(12.))
                                .border_b_1()
                                .border_color(line)
                                .child(div().flex().items_center().gap(px(8.)).text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(ui::icon("coins", 16., amber)).child(t("stash.title")))
                                .child(
                                    div()
                                        .id("stash-close")
                                        .p(px(4.))
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .hover(|st| st.bg(rgba(0xffffff1a)))
                                        .tooltip(ui::tooltip(t("dialog.close")))
                                        .child(ui::icon("x", 16., ink))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.party_stash = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .gap(px(4.))
                                .px(px(16.))
                                .pt(px(8.))
                                .border_b_1()
                                .border_color(line)
                                .text_size(px(12.))
                                .child(tab("stash-tab-coins", "coins", t("stash.tab.coins"), Tab::Coins))
                                .child(tab("stash-tab-loot", "package", format!("{} ({})", t("stash.tab.loot"), items.len()), Tab::Loot))
                                .child(tab("stash-tab-quests", "scroll-text", format!("{} ({})", t("stash.tab.quests"), active_quests), Tab::Quests)),
                        )
                        .child(div().id("stash-body").flex_1().min_h_0().overflow_y_scroll().p(px(16.)).text_size(px(12.)).line_height(px(16.)).child(body)),
                )
                .into_any_element(),
        )
    }
}
