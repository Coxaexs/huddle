//! The D&D widgets (components/widgets/dnd-widgets.tsx): Dice tray, Recent rolls, Initiative, Party,
//! My character, Spell slots, the six compendium lookups and the Party stash. The table (initiative and
//! everyone's characters) is what the hub's `lounge-shared` carries for the voice room you are in.

use super::parts::*;
use super::*;

const DICE: [u32; 7] = [4, 6, 8, 10, 12, 20, 100];
const ABILITIES: [&str; 6] = ["STR", "DEX", "CON", "INT", "WIS", "CHA"];

/// The D&D table of the voice room you are in.
#[derive(Default)]
pub(super) struct Table {
    room: Option<String>,
    initiative: Value,
    characters: Map<String, Value>,
    synced_for: Option<String>,
}

fn lookup_icon(kind: &str) -> &'static str {
    match kind {
        "spell" => "wand-sparkles",
        "monster" => "skull",
        "item" => "shield-half",
        "condition" => "zap",
        "feat" => "medal",
        _ => "book-open",
    }
}

fn lookup_title(kind: &str) -> String {
    t(&format!("widget.dnd{}", match kind {
        "spell" => "Spell",
        "monster" => "Monster",
        "item" => "Item",
        "condition" => "Condition",
        "feat" => "Feat",
        _ => "Class",
    }))
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
}

fn int_text(v: &Value) -> String {
    match v {
        Value::Number(n) => n.as_i64().map(|i| i.to_string()).or_else(|| n.as_f64().map(|f| format!("{f}"))).unwrap_or_default(),
        Value::String(s) => s.clone(),
        _ => String::new(),
    }
}

fn initial(name: &str) -> String {
    name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())
}

fn modifier(score: i64) -> String {
    let m = (score - 10).div_euclid(2);
    if m >= 0 { format!("+{m}") } else { m.to_string() }
}

/// rollMood(): a natural 20 or 1 on a lone d20.
fn roll_mood(roll: &Value) -> &'static str {
    let kept: Vec<i64> = roll["dice"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["sides"].as_i64() == Some(20))
        .flat_map(|d| d["rolls"].as_array().into_iter().flatten().filter(|r| r["kept"].as_bool().unwrap_or(false)).filter_map(|r| r["value"].as_i64()))
        .collect();
    if kept.len() != 1 {
        return "";
    }
    match kept[0] {
        20 => "crit",
        1 => "fail",
        _ => "",
    }
}

/// stepTurn().
fn step_turn(init: &Value, direction: i64) -> Value {
    let count = init["entries"].as_array().map(|a| a.len()).unwrap_or(0) as i64;
    let turn = init["turn"].as_i64().unwrap_or(0);
    let round = init["round"].as_i64().unwrap_or(1);
    let raw = turn + direction;
    let mut next = init.clone();
    if raw >= count {
        next["turn"] = json!(0);
        next["round"] = json!(round + 1);
    } else if raw < 0 {
        next["turn"] = json!(count - 1);
        next["round"] = json!((round - 1).max(1));
    } else {
        next["turn"] = json!(raw);
    }
    next
}

/// totalGpValue().
fn total_gp(currency: &Value) -> f64 {
    let n = |k: &str| currency[k].as_f64().unwrap_or(0.);
    let copper = n("pp") * 1000. + n("gp") * 100. + n("ep") * 50. + n("sp") * 10. + n("cp");
    (copper / 100. * 100.).round() / 100.
}

fn gp_text(v: f64) -> String {
    if v.fract() == 0. { format!("{}", v as i64) } else { format!("{v}") }
}

fn accent(kind: &str) -> Hsla {
    rgb(match kind {
        "monster" => 0xd9534f,
        "spell" => 0x5b8def,
        "item" => 0xd49b2a,
        "class" | "subclass" => 0x9b6bdf,
        "feat" => 0xe0803a,
        _ => return Theme::lavender().into(),
    })
    .into()
}

/// `.xw-hp`: a bar and (when asked) the numbers.
fn hp_bar(c: &Value, numbers: bool, small: bool) -> Option<AnyElement> {
    let hp = c["hp"].as_f64().unwrap_or(0.);
    let max = c["maxHp"].as_f64().unwrap_or(0.);
    if max <= 0. {
        return None;
    }
    let percent = (hp / max * 100.).clamp(0., 100.);
    let fill: Hsla = if percent <= 25. { Theme::coral().into() } else if percent <= 50. { rgb(0xf5c04e).into() } else { Theme::mint().into() };
    let bar = div()
        .when(small, |d| d.flex_none().w(px(32.)))
        .when(!small, |d| d.flex_1().min_w(px(36.)))
        .h(px(5.))
        .rounded_full()
        .overflow_hidden()
        .bg(mix(Theme::ink(), 0.12, gpui::transparent_black()))
        .child(div().h_full().w(gpui::relative((percent / 100.) as f32)).rounded_full().bg(fill));
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .when(small, |d| d.flex_none())
            .when(!small, |d| d.flex_1())
            .child(bar)
            .when(numbers, |d| d.child(div().flex_none().text_size(px(11.)).text_color(Theme::muted()).child(format!("{}/{}", int_text(&c["hp"]), int_text(&c["maxHp"])))))
            .into_any_element(),
    )
}

/// `.xw-chip`.
fn chip(icon: Option<&'static str>, text: String, border: Option<Hsla>) -> AnyElement {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(3.))
        .px(px(6.))
        .py(px(1.))
        .rounded_full()
        .bg(Theme::chat_bg())
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .when_some(border, |d, b| d.border_1().border_color(b))
        .children(icon.map(|i| ui::icon(i, 11., lavender())))
        .child(text)
        .into_any_element()
}

impl Shell {
    // ---- the table ------------------------------------------------------------------------------

    /// What a placed D&D widget needs: the table's state from the hub (asked once per room), the
    /// stash. HOFFLE_DEV_TABLE=<json file> fills the table and the rolls for a screenshot.
    pub(super) fn dnd_widgets_sync(&mut self, cx: &mut Context<Self>) {
        let has = |f: &dyn Fn(&str) -> bool| self.widgets.layout.widgets.iter().any(|w| f(&w.id));
        let wants_table = has(&|id| matches!(id, "dnd-initiative" | "dnd-party" | "dnd-me" | "dnd-slots"));
        let room = self.call.as_ref().map(|c| c.channel_id.clone());
        let mut reset = false;
        if room != self.widgets.table.room {
            self.widgets.table = Table { room: room.clone(), ..Default::default() };
            reset = true;
        }
        if wants_table && let Some(room) = room
            && self.widgets.table.synced_for.as_deref() != Some(room.as_str())
        {
            self.widgets.table.synced_for = Some(room);
            self.hub.send(json!({ "t": "lounge-sync" }));
        }
        if has(&|id| id == "dnd-stash") && let Some(server) = self.server_id.clone().filter(|_| !self.home) {
            if !self.widgets.stash.contains_key(&server) && self.widgets.asking_stash.insert(server.clone()) {
                let client = self.client.clone();
                cx.spawn(async move |this, cx| {
                    let path = format!("/api/integrations/dnd/stash?serverId={server}");
                    let reply = cx.background_executor().spawn(async move { client.get_value(&path) }).await;
                    this.update(cx, |this, cx| {
                        this.widgets.asking_stash.remove(&server);
                        let state = reply.ok().map(|r| r["state"].clone()).filter(|s| s.is_object()).unwrap_or_else(|| json!({ "currency": {}, "items": [], "quests": [] }));
                        this.widgets.stash.insert(server, state);
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
        }
        if (!self.widgets.dev_table || reset) && let Ok(path) = std::env::var("HOFFLE_DEV_TABLE") {
            self.widgets.dev_table = true;
            if let Ok(text) = std::fs::read_to_string(path) && let Ok(v) = serde_json::from_str::<Value>(&text) {
                self.widgets.table.initiative = v["initiative"].clone();
                self.widgets.table.characters = v["characters"].as_object().cloned().unwrap_or_default();
                self.widgets.rolls = v["rolls"].as_array().cloned().unwrap_or_default();
            }
        }
    }

    /// The hub events the widgets follow: the table's shared state, dice and the stash.
    pub(in crate::shell) fn widgets_on_event(&mut self, kind: &str, value: &Value, cx: &mut Context<Self>) {
        match kind {
            "lounge-shared" => {
                if std::env::var_os("HOFFLE_DEV_TABLE").is_some() {
                    return;
                }
                if value["channelId"].as_str() == self.widgets.table.room.as_deref() && self.widgets.table.room.is_some() {
                    match value["key"].as_str() {
                        Some("initiative") => self.widgets.table.initiative = value["value"].clone(),
                        Some("characters") => self.widgets.table.characters = value["value"].as_object().cloned().unwrap_or_default(),
                        _ => return,
                    }
                    cx.notify();
                }
            }
            "lounge-state" => {
                if std::env::var_os("HOFFLE_DEV_TABLE").is_some() {
                    return;
                }
                if value["channelId"].as_str() == self.widgets.table.room.as_deref() && self.widgets.table.room.is_some() && !value["shard"].as_bool().unwrap_or(false) {
                    self.widgets.table.initiative = value["shared"]["initiative"].clone();
                    self.widgets.table.characters = value["shared"]["characters"].as_object().cloned().unwrap_or_default();
                    cx.notify();
                }
            }
            "dice-roll" => {
                if let Some(roll) = value.get("roll").filter(|r| r.is_object()) {
                    let seed = roll["animationSeed"].as_str().map(str::to_string);
                    if seed.is_none() || !self.widgets.rolls.iter().any(|r| r["animationSeed"].as_str().map(str::to_string) == seed) {
                        self.widgets.rolls.insert(0, roll.clone());
                        self.widgets.rolls.truncate(20);
                        cx.notify();
                    }
                }
            }
            "dnd-stash" => {
                if let (Some(server), true) = (value["serverId"].as_str(), value["state"].is_object()) {
                    self.widgets.stash.insert(server.to_string(), value["state"].clone());
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn table_set(&mut self, key: &str, value: Value) {
        match key {
            "initiative" => self.widgets.table.initiative = value.clone(),
            "character" => {
                let me = self.me.id.clone();
                if value.is_null() {
                    self.widgets.table.characters.remove(&me);
                } else {
                    self.widgets.table.characters.insert(me, value.clone());
                }
            }
            _ => {}
        }
        self.hub.send(json!({ "t": "lounge-set", "key": key, "value": value }));
    }

    fn my_character(&self) -> Option<Value> {
        self.widgets.table.characters.get(&self.me.id).cloned()
    }

    fn table_idle(&self, key: &str) -> String {
        if self.call.is_some() { t(key) } else { t("widget.dnd.noTable") }
    }

    // ---- the dispatcher -------------------------------------------------------------------------

    pub(super) fn render_dnd_widget(&self, id: &str, p: &Placement, live: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match id {
            "dnd-dice" => self.render_dnd_dice(p, live, cx),
            "dnd-rolls" => self.render_dnd_rolls(p),
            "dnd-initiative" => self.render_dnd_initiative(p, live, cx),
            "dnd-party" => self.render_dnd_party(p),
            "dnd-me" => self.render_dnd_me(p, live, cx),
            "dnd-slots" => self.render_dnd_slots(p, live, cx),
            "dnd-stash" => self.render_dnd_stash(p, live, cx),
            other => self.render_dnd_lookup(other.strip_prefix("dnd-")?, p, live, cx),
        })
    }

    // ---- Dice tray ------------------------------------------------------------------------------

    fn dice_cmd(&self, uid: &str, sides: u32) -> String {
        let l = self.widgets.local(uid);
        let cmd = if l.secret { "/gmroll" } else { "/roll" };
        format!("{cmd} {}d{sides}{}", l.count.max(1), if sides == 20 && !l.mode.is_empty() { format!(" {}", l.mode) } else { String::new() })
    }

    pub(super) fn dice_custom_submit(&mut self, uid: &str, cx: &mut Context<Self>) {
        let Some(input) = self.widgets.queue.get(uid).cloned() else { return };
        let text = input.read(cx).text().trim().to_string();
        if text.is_empty() {
            return;
        }
        input.update(cx, |i, cx| i.set_text("", cx));
        let cmd = if self.widgets.local(uid).secret { "/gmroll" } else { "/roll" };
        self.run_command(format!("{cmd} {text}"), cx);
    }

    fn render_dnd_dice(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let mine = self.widgets.rolls.iter().find(|r| r["roller"]["id"].as_str() == Some(self.me.id.as_str()));
        let summary = |r: &Value| r["summary"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| int_text(&r["total"]));
        let tile = Tile::icon(None, "dices");
        if size == "small" {
            let (u1, u2) = (uid.to_string(), uid.to_string());
            let right = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(mw_btn(format!("dd-d6-{uid}"), true, false, false, div().child("d6").into_any_element()).when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { let c = this.dice_cmd(&u1, 6); this.run_command(c, cx) }))))
                .child(mw_btn(format!("dd-d20-{uid}"), true, true, false, div().child("d20").into_any_element()).when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { let c = this.dice_cmd(&u2, 20); this.run_command(c, cx) }))))
                .into_any_element();
            return self.mw_shell(Head::new(size, tile, mine.map(summary).unwrap_or_else(|| t("widget.dndDice"))).right(Some(right)), vec![]);
        }
        let last = mine
            .map(|r| tv("widget.dndDice.last", &[("total", &summary(r)), ("expression", r["expression"].as_str().unwrap_or(""))]))
            .unwrap_or_else(|| t("widget.dndDice.desc"));
        let l = self.widgets.local(uid);
        let count = l.count.max(1);
        let mut grid = div().grid().grid_cols(4).gap(px(4.));
        for sides in DICE {
            let u = uid.to_string();
            let main = sides == 20;
            let mut b = mw_btn(format!("dd-{sides}-{uid}"), false, main, false, div().child(format!("d{sides}")).into_any_element()).h(px(34.)).text_size(px(12.5)).font_weight(FontWeight(650.)).w_full();
            if main {
                b = b.col_span(2);
            }
            grid = grid.child(b.when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { let c = this.dice_cmd(&u, sides); this.run_command(c, cx) }))));
        }
        let (u_less, u_more, u_secret, u_adv, u_dis) = (uid.to_string(), uid.to_string(), uid.to_string(), uid.to_string(), uid.to_string());
        let secret = l.secret;
        let mode = l.mode.clone();
        let count_seg = seg(vec![
            seg_cell(format!("dd-less-{uid}"), div().child("−").into_any_element(), false, count <= 1)
                .when(live && count > 1, |d| d.on_click(cx.listener(move |this, _, _, cx| { let l = this.widgets.local_mut(&u_less); l.count = l.count.max(1).saturating_sub(1).max(1); cx.notify(); })))
                .into_any_element(),
            div().px(px(6.)).text_size(px(12.)).child(format!("{count}×")).into_any_element(),
            seg_cell(format!("dd-more-{uid}"), div().child("+").into_any_element(), false, count >= 20)
                .when(live && count < 20, |d| d.on_click(cx.listener(move |this, _, _, cx| { let l = this.widgets.local_mut(&u_more); l.count = (l.count.max(1) + 1).min(20); cx.notify(); })))
                .into_any_element(),
        ]);
        let secret_btn = mw_btn(format!("dd-secret-{uid}"), false, secret, false, ui::icon("eye-off", 12., if secret { Theme::on_accent() } else { Theme::ink() }).into_any_element())
            .tooltip(ui::tooltip("Secret GM roll (/gmroll)"))
            .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { let l = this.widgets.local_mut(&u_secret); l.secret = !l.secret; cx.notify(); })));
        let mode_seg = seg(vec![
            seg_cell(format!("dd-adv-{uid}"), div().child(t("widget.dndDice.adv")).into_any_element(), mode == "adv", false)
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { let l = this.widgets.local_mut(&u_adv); l.mode = if l.mode == "adv" { String::new() } else { "adv".into() }; cx.notify(); })))
                .into_any_element(),
            seg_cell(format!("dd-dis-{uid}"), div().child(t("widget.dndDice.dis")).into_any_element(), mode == "dis", false)
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { let l = this.widgets.local_mut(&u_dis); l.mode = if l.mode == "dis" { String::new() } else { "dis".into() }; cx.notify(); })))
                .into_any_element(),
        ]);
        let row = div().flex().items_center().gap(px(6.)).child(count_seg).child(div().flex_1()).child(secret_btn).child(mode_seg).into_any_element();
        let mut kids = vec![grid.into_any_element(), row];
        if size == "large" {
            kids.push(div().flex().child(input_box("dices", self.widgets.queue.get(uid).cloned(), false)).into_any_element());
        }
        self.mw_shell(Head::new(size, tile, t("widget.dndDice")).sub(last), kids)
    }

    // ---- Recent rolls ---------------------------------------------------------------------------

    fn render_dnd_rolls(&self, p: &Placement) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let rolls = &self.widgets.rolls;
        let latest = rolls.first();
        let tile = Tile::icon(None, "history");
        let name = |r: &Value| r["roller"]["displayName"].as_str().unwrap_or("").to_string();
        let sum = |r: &Value| r["summary"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| int_text(&r["total"]));
        if size == "small" {
            let title = latest.map(|r| format!("{}: {}", name(r), sum(r))).unwrap_or_else(|| t("widget.dndRolls"));
            return self.mw_shell(Head::new(size, tile, title).sub_opt(if latest.is_some() { None } else { Some(t("widget.dndRolls.empty")) }), vec![]);
        }
        let mut rows = Vec::new();
        for (i, r) in rolls.iter().take(if size == "large" { 12 } else { 4 }).enumerate() {
            let mut spec = RowSpec::new(format!("{uid}-roll{i}"), name(r));
            spec.thumb = Some(badge(int_text(&r["total"]), roll_mood(r)));
            spec.subtitle = Some(r["summary"].as_str().filter(|s| !s.is_empty()).or_else(|| r["expression"].as_str()).unwrap_or("").to_string());
            rows.push(spec);
        }
        // Rows are plain here (no click): built without a listener.
        let rows: Vec<AnyElement> = rows.into_iter().map(row_plain).collect();
        let kids = if rows.is_empty() { vec![] } else { vec![list(format!("xw-list-{uid}"), rows)] };
        self.mw_shell(Head::new(size, tile, t("widget.dndRolls")).sub_opt(if rolls.is_empty() { Some(t("widget.dndRolls.empty")) } else { None }), kids)
    }

    // ---- Initiative -----------------------------------------------------------------------------

    fn render_dnd_initiative(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let init = &self.widgets.table.initiative;
        let entries: Vec<Value> = init["entries"].as_array().cloned().unwrap_or_default();
        let has_init = init.is_object() && !entries.is_empty();
        let current = if init.is_object() { entries.get(init["turn"].as_u64().unwrap_or(0) as usize).cloned() } else { None };
        let tile = Tile::icon(None, "swords");
        let tip = |s: &str| ui::tooltip(s.to_string());
        let mut controls = div().flex_none().flex().items_center().gap(px(4.));
        if has_init {
            if !small {
                let u = init.clone();
                controls = controls.child(
                    mw_btn(format!("di-prev-{uid}"), false, false, false, ui::icon("chevron-left", 14., Theme::ink()).into_any_element())
                        .tooltip(tip("Previous turn"))
                        .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { this.table_set("initiative", step_turn(&u, -1)); cx.notify(); }))),
                );
            }
            let u = init.clone();
            controls = controls.child(
                mw_btn(format!("di-next-{uid}"), small, true, false, ui::icon("chevron-right", 15., Theme::on_accent()).into_any_element())
                    .tooltip(ui::tooltip(t("widget.dndInitiative.next")))
                    .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { this.table_set("initiative", step_turn(&u, 1)); cx.notify(); }))),
            );
            if !small {
                controls = controls.child(
                    mw_btn(format!("di-end-{uid}"), false, false, false, ui::icon("trash-2", 13., Theme::ink()).into_any_element())
                        .tooltip(tip("End combat"))
                        .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { this.table_set("initiative", Value::Null); cx.notify(); }))),
                );
            }
        } else if self.call.is_some() {
            controls = controls.child(
                mw_btn(format!("di-roll-{uid}"), small, true, false, ui::icon("dices", 14., Theme::on_accent()).into_any_element())
                    .tooltip(tip("Roll initiative"))
                    .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.run_command("/roll init".into(), cx)))),
            );
        }
        let right = Some(controls.into_any_element());
        let idle = if self.call.is_some() { t("widget.dndInitiative.empty") } else { t("widget.dnd.noTable") };
        let turn_of = |c: &Value| tv("widget.dndInitiative.turn", &[("name", c["name"].as_str().unwrap_or(""))]);
        if small {
            return self.mw_shell(Head::new(size, tile, current.as_ref().map(turn_of).unwrap_or_else(|| t("widget.dndInitiative"))).sub_opt(if current.is_some() { None } else { Some(idle) }).right(right), vec![]);
        }
        let title = if init.is_object() && current.is_some() { tv("widget.dndInitiative.round", &[("round", &int_text(&init["round"]))]) } else { t("widget.dndInitiative") };
        let turn = init["turn"].as_u64().unwrap_or(0) as usize;
        let rows: Vec<AnyElement> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut spec = RowSpec::new(format!("{uid}-i{i}"), e["name"].as_str().unwrap_or("").to_string());
                spec.thumb = Some(badge(int_text(&e["value"]), ""));
                spec.current = i == turn;
                row_plain(spec)
            })
            .collect();
        let kids = if rows.is_empty() { vec![] } else { vec![list(format!("xw-list-{uid}"), rows)] };
        self.mw_shell(Head::new(size, tile, title).sub(current.as_ref().map(turn_of).unwrap_or(idle)).right(right), kids)
    }

    // ---- Party ----------------------------------------------------------------------------------

    fn render_dnd_party(&self, p: &Placement) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let party: Vec<&Value> = self.widgets.table.characters.values().collect();
        let tile = Tile::icon(None, "users");
        let idle = self.table_idle("widget.dndParty.empty");
        if size == "small" {
            let ratio = |c: &&Value| c["hp"].as_f64().unwrap_or(0.) / c["maxHp"].as_f64().filter(|m| *m != 0.).unwrap_or(1.);
            let worst = party.iter().min_by(|a, b| ratio(a).partial_cmp(&ratio(b)).unwrap_or(std::cmp::Ordering::Equal));
            let title = worst.map(|w| w["name"].as_str().unwrap_or("").to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| t("widget.dndParty"));
            return self.mw_shell(Head::new(size, tile, title).sub_opt(if worst.is_some() { None } else { Some(idle) }).right(worst.and_then(|w| hp_bar(w, true, true))), vec![]);
        }
        let rows: Vec<AnyElement> = party
            .iter()
            .take(12)
            .map(|c| {
                let name = c["name"].as_str().unwrap_or("").to_string();
                let top = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .min_w_0()
                    .child(div().truncate().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                    .when(size == "large" && c["ac"].as_f64().unwrap_or(0.) != 0., |d| d.child(chip(Some("shield"), int_text(&c["ac"]), None)));
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(4.))
                    .py(px(3.))
                    .min_w_0()
                    .child(thumb(&self.client, c["portraitUrl"].as_str(), div().child(initial(&name)).into_any_element()))
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(px(3.)).child(top).children(hp_bar(c, true, false)))
                    .into_any_element()
            })
            .collect();
        let kids = if rows.is_empty() { vec![] } else { vec![list(format!("xw-list-{uid}"), rows)] };
        let sub = if party.is_empty() { idle } else { tc("widget.dndParty.count", party.len() as i64, &[]) };
        self.mw_shell(Head::new(size, tile, t("widget.dndParty")).sub(sub), kids)
    }

    // ---- My character ---------------------------------------------------------------------------

    fn render_dnd_me(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let me = self.my_character();
        let icon_px = if small { 13. } else { 18. };
        let _ = icon_px;
        let Some(me) = me else {
            return self.mw_shell(Head::new(size, Tile::icon(None, "shield"), t("widget.dndMe")).sub(if self.call.is_some() { t("widget.dndMe.empty") } else { t("widget.dnd.noTable") }), vec![]);
        };
        let name = me["name"].as_str().unwrap_or("").to_string();
        let tile = Tile { image: me["portraitUrl"].as_str().filter(|s| !s.is_empty()).map(str::to_string), glyph: Glyph::Text(initial(&name)) };
        if small {
            return self.mw_shell(Head::new(size, tile, name).right(hp_bar(&me, true, true)), vec![]);
        }
        let class_line = [me["cls"].as_str().unwrap_or("").to_string(), if me["level"].as_f64().unwrap_or(0.) != 0. { tv("widget.dndMe.level", &[("level", &int_text(&me["level"]))]) } else { String::new() }]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let sheet = mw_btn(format!("dm-sheet-{uid}"), false, false, false, ui::icon("external-link", 13., Theme::ink()).into_any_element())
            .tooltip(ui::tooltip("Open full sheet in Tavern"))
            .when(live, |d| d.on_click(cx.listener(|this, _, _, cx| this.open_dnd_companion("/sheet", cx))))
            .into_any_element();
        let max = me["maxHp"].as_f64().unwrap_or(0.);
        let adjust = |me: &Value, delta: f64| -> Value {
            let cap = if max > 0. { max } else { 9999. };
            let hp = me["hp"].as_f64().unwrap_or(cap);
            let mut next = me.clone();
            next["hp"] = json!((hp + delta).clamp(0., cap) as i64);
            next
        };
        let hp_btn = |id: String, label: AnyElement, delta: f64, cx: &mut Context<Self>| {
            let next = adjust(&me, delta);
            seg_cell(id, label, false, false).tooltip(ui::tooltip(format!("{}{} HP", if delta > 0. { "+" } else { "-" }, delta.abs()))).when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| { this.table_set("character", next.clone()); cx.notify(); }))).into_any_element()
        };
        let mut hp_row = div().flex().items_center().gap(px(6.)).children(hp_bar(&me, true, false));
        if max > 0. {
            hp_row = hp_row.child(seg(vec![
                hp_btn(format!("dm-m5-{uid}"), div().child("−5").into_any_element(), -5., cx),
                hp_btn(format!("dm-m1-{uid}"), ui::icon("minus", 11., Theme::ink()).into_any_element(), -1., cx),
                hp_btn(format!("dm-p1-{uid}"), ui::icon("plus", 11., Theme::ink()).into_any_element(), 1., cx),
                hp_btn(format!("dm-p5-{uid}"), div().child("+5").into_any_element(), 5., cx),
            ]));
        }
        let mut chips = div().flex().flex_wrap().gap(px(4.));
        if max > 0. {
            chips = chips.child(chip(Some("heart"), if me["hp"].is_null() { "0".into() } else { int_text(&me["hp"]) }, None));
        }
        if me["ac"].as_f64().unwrap_or(0.) != 0. {
            chips = chips.child(chip(Some("shield"), int_text(&me["ac"]), None));
        }
        if me["speed"].as_f64().unwrap_or(0.) != 0. {
            chips = chips.child(chip(Some("footprints"), int_text(&me["speed"]), None));
        }
        for cond in me["conditions"].as_array().into_iter().flatten().take(3) {
            chips = chips.child(chip(None, cond.as_str().unwrap_or("").chars().take(3).collect::<String>().to_uppercase(), Some(rgb(0xf59e0b).into())));
        }
        let mut kids = vec![hp_row.into_any_element(), chips.into_any_element()];
        let scores: Vec<i64> = me["abilities"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.) as i64).collect()).unwrap_or_default();
        if size == "large" && scores.iter().any(|s| *s != 0) {
            let mut grid = div().grid().grid_cols(3).gap(px(4.));
            for (i, score) in scores.iter().enumerate().take(6) {
                let m = modifier(*score);
                let command = format!("/roll 1d20{m} {}", ABILITIES[i]);
                grid = grid.child(
                    div()
                        .id(SharedString::from(format!("dm-ab-{uid}-{i}")))
                        .flex()
                        .flex_col()
                        .items_center()
                        .py(px(4.))
                        .rounded(px(8.))
                        .bg(Theme::chat_bg())
                        .cursor_pointer()
                        .tooltip(ui::tooltip(format!("Roll {} check", ABILITIES[i])))
                        .child(div().text_size(px(10.)).line_height(px(11.5)).text_color(Theme::muted()).child(ABILITIES[i]))
                        .child(div().text_size(px(14.)).line_height(px(16.1)).font_weight(FontWeight::BOLD).child(m))
                        .child(div().text_size(px(10.)).line_height(px(11.5)).text_color(Theme::muted()).child(score.to_string()))
                        .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.run_command(command.clone(), cx)))),
                );
            }
            kids.push(grid.into_any_element());
        }
        self.mw_shell(Head::new(size, tile, name).big().sub(class_line).right(Some(sheet)), kids)
    }

    // ---- Spell slots ----------------------------------------------------------------------------

    fn render_dnd_slots(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let me = self.my_character();
        let slots: Vec<i64> = me.as_ref().and_then(|m| m["slots"].as_array()).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.) as i64).collect()).unwrap_or_default();
        let used: Vec<i64> = me.as_ref().and_then(|m| m["used"].as_array()).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.) as i64).collect()).unwrap_or_default();
        let levels: Vec<(usize, i64, i64)> = slots.iter().enumerate().map(|(i, total)| (i, *total, used.get(i).copied().unwrap_or(0).min(*total))).filter(|r| r.1 > 0).collect();
        let left: i64 = levels.iter().map(|r| r.1 - r.2).sum();
        let all: i64 = levels.iter().map(|r| r.1).sum();
        let idle = self.table_idle("widget.dndSlots.empty");
        let line = tv("widget.dndSlots.left", &[("left", &left.to_string()), ("all", &all.to_string())]);
        let tile = Tile::icon(None, "sparkles");
        if size == "small" {
            return self.mw_shell(Head::new(size, tile, if all > 0 { line } else { t("widget.dndSlots") }).sub_opt(if all > 0 { None } else { Some(idle) }), vec![]);
        }
        let mut rows = Vec::new();
        for (level, total, spent) in &levels {
            let mut dots = div().flex().flex_wrap().gap(px(4.));
            for index in 0..*total {
                let avail = index < total - spent;
                let level = *level;
                let dot = div()
                    .id(SharedString::from(format!("ds-{uid}-{level}-{index}")))
                    .size(px(12.))
                    .rounded_full()
                    .when(avail, |d| d.bg(lavender()))
                    .when(!avail, |d| d.border_1().border_color(mix(Theme::ink(), 0.25, gpui::transparent_black())));
                let toggle_me = me.clone();
                dots = dots.child(dot.when(live && toggle_me.is_some(), |d| {
                    d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                        let Some(mut m) = toggle_me.clone() else { return };
                        let mut next: Vec<i64> = (0..9).map(|i| m["used"][i].as_f64().unwrap_or(0.) as i64).collect();
                        let total = m["slots"][level].as_f64().unwrap_or(0.) as i64;
                        next[level] = (next[level] + if avail { 1 } else { -1 }).clamp(0, total);
                        m["used"] = json!(next);
                        this.table_set("character", m);
                        cx.notify();
                    }))
                }));
            }
            rows.push(div().flex().items_center().gap(px(8.)).px(px(4.)).py(px(2.)).child(div().flex_none().w(px(24.)).text_size(px(11.)).text_color(Theme::muted()).child((level + 1).to_string())).child(dots).into_any_element());
        }
        let kids = if rows.is_empty() { vec![] } else { vec![list(format!("xw-list-{uid}"), rows)] };
        self.mw_shell(Head::new(size, tile, t("widget.dndSlots")).sub(if all > 0 { line } else { idle }), kids)
    }

    // ---- Lookups --------------------------------------------------------------------------------

    pub(super) fn lookup_submit(&mut self, uid: &str, kind: String, cx: &mut Context<Self>) {
        let Some(input) = self.widgets.queue.get(uid).cloned() else { return };
        let text = input.read(cx).text().trim().to_string();
        if text.is_empty() {
            return;
        }
        let small = self.widgets.layout.widgets.iter().find(|w| w.uid == uid).is_some_and(|w| w.size == "small");
        if small && kind != "condition" {
            input.update(cx, |i, cx| i.set_text("", cx));
            self.run_command(format!("/{kind} {text}"), cx);
            return;
        }
        let l = self.widgets.local_mut(uid);
        l.looking = true;
        l.error = None;
        let client = self.client.clone();
        let uid = uid.to_string();
        let channel = self.channel_id.clone();
        cx.spawn(async move |this, cx| {
            let body = json!({ "kind": kind, "query": text, "channelId": channel });
            let asked = text.clone();
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/integrations/dnd/lookup", body) }).await;
            this.update(cx, |this, cx| {
                let l = this.widgets.local_mut(&uid);
                l.looking = false;
                match reply {
                    Ok(v) => {
                        l.answer = Some(v);
                        l.asked = asked;
                    }
                    Err(e) => {
                        l.answer = None;
                        let s = e.to_string();
                        l.error = Some(if s.is_empty() { t("widget.failed") } else { s });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn render_dnd_lookup(&self, kind: &str, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let small = size == "small";
        let l = self.widgets.local(uid);
        let can_post = kind != "condition";
        let tile = Tile::icon(None, lookup_icon(kind));
        let boxed = input_box("search", self.widgets.queue.get(uid).cloned(), small);
        let result = l.answer.as_ref().map(|a| self.xw_card(uid, kind, a, size, cx));
        if small {
            let art = self.mw_art(None, ui::icon(lookup_icon(kind), 13., lavender()).into_any_element(), 26., 6.);
            let mut col = div().flex().flex_col();
            col = col.child(div().relative().flex().items_center().gap(px(8.)).px(px(6.)).py(px(5.)).text_size(px(13.)).child(art).child(boxed));
            if let Some(e) = &l.error {
                col = col.child(div().p(px(5.)).text_size(px(11.5)).text_color(Theme::muted()).child(e.clone()));
            }
            return col.children(result.map(|r| div().px(px(6.)).pb(px(6.)).child(r))).into_any_element();
        }
        let share = (l.answer.is_some() && can_post).then(|| {
            let command = format!("/{kind} {}", l.asked);
            mw_btn(format!("dl-share-{uid}"), false, false, false, ui::icon("send", 13., Theme::ink()).into_any_element())
                .tooltip(ui::tooltip(t("widget.dnd.share")))
                .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.run_command(command.clone(), cx))))
                .into_any_element()
        });
        let mut kids = vec![div().flex().child(boxed).into_any_element()];
        kids.extend(result);
        self.mw_shell(Head::new(size, tile, lookup_title(kind)).sub(if l.looking { "…".to_string() } else { t("widget.dnd.lookupHint") }).right(share).note(l.error.clone()), kids)
    }

    /// `.xw-card .dnd-card`: the compendium card, compact.
    fn xw_card(&self, uid: &str, kind: &str, answer: &Value, size: &str, _cx: &mut Context<Self>) -> AnyElement {
        let max_h = if size == "large" { 520. } else { 320. };
        let Some(pl) = answer.get("payload").filter(|p| p.is_object()) else {
            let text = answer["text"].as_str().unwrap_or("").replace("**", "");
            return plain(format!("xw-card-{uid}"), text);
        };
        let kind = pl["type"].as_str().unwrap_or(kind).to_string();
        let accent = accent(&kind);
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let name = pl["name"].as_str().unwrap_or("").to_string();
        let glyph = match kind.as_str() {
            "spell" => "sparkles",
            "monster" => "swords",
            _ => "book-open",
        };
        let rune = div()
            .flex_none()
            .size(px(34.))
            .rounded(px(9.))
            .bg(gpui::linear_gradient(135., gpui::linear_color_stop(mix(accent, 0.7, gpui::white()), 0.), gpui::linear_color_stop(accent, 1.)))
            .flex()
            .items_center()
            .justify_center()
            .child(ui::icon(glyph, 16., gpui::white()));
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(rune)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(10.)).font_weight(FontWeight::EXTRA_BOLD).child(if kind.is_empty() { "Compendium".to_string() } else { kind.to_uppercase() }))
                    .child(div().font_family(crate::theme::DISPLAY_FONT).text_size(px(16.)).line_height(px(19.)).font_weight(FontWeight::BOLD).child(name.clone()))
                    .children(pl["subtitle"].as_str().filter(|s| !s.is_empty()).map(|s| div().text_size(px(12.)).italic().text_color(muted).child(s.to_string()))),
            );
        let mut card = div().flex().flex_col().child(head);
        let tags: Vec<String> = pl["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        if !tags.is_empty() {
            card = card.child(div().mt(px(6.)).flex().flex_wrap().gap(px(3.)).children(tags.into_iter().map(|tg| div().px(px(6.)).py(px(1.)).rounded_full().bg(accent.opacity(0.14)).border_1().border_color(accent.opacity(0.35)).text_size(px(10.5)).font_weight(FontWeight::BOLD).child(tg))));
        }
        let abilities: Vec<&Value> = pl["abilities"].as_array().into_iter().flatten().collect();
        if !abilities.is_empty() {
            let mut grid = div().mt(px(8.)).grid().grid_cols(3).gap(px(4.));
            for a in abilities {
                grid = grid.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .py(px(2.))
                        .rounded(px(8.))
                        .bg(accent.opacity(0.08))
                        .border_1()
                        .border_color(accent.opacity(0.28))
                        .child(div().text_size(px(10.)).font_weight(FontWeight::EXTRA_BOLD).text_color(muted).child(a["label"].as_str().unwrap_or("").to_string()))
                        .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).child(int_text(&a["score"])))
                        .child(div().text_size(px(10.)).font_weight(FontWeight::BOLD).text_color(muted).child(a["mod"].as_str().unwrap_or("").to_string())),
                );
            }
            card = card.child(grid);
        }
        let facts: Vec<&Value> = pl["facts"].as_array().into_iter().flatten().collect();
        if !facts.is_empty() {
            let mut grid = div().mt(px(8.)).flex().flex_wrap().gap(px(4.));
            for f in facts {
                let value = f["value"].as_str().unwrap_or("").to_string();
                let wide = value.chars().count() > 42;
                grid = grid.child(
                    div()
                        .when(wide, |d| d.w_full())
                        .px(px(7.))
                        .py(px(4.))
                        .rounded(px(8.))
                        .bg(accent.opacity(0.07))
                        .border_1()
                        .border_color(accent.opacity(0.22))
                        .child(div().text_size(px(9.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(muted).child(f["label"].as_str().unwrap_or("").to_uppercase()))
                        .child(div().mt(px(1.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(value)),
                );
            }
            card = card.child(grid);
        }
        let mut sections: Vec<(String, String)> = pl["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| (s["title"].as_str().unwrap_or("").to_string(), s["body"].as_str().unwrap_or("").to_string()))
            .collect();
        if sections.is_empty() && let Some(d) = pl["description"].as_str().filter(|s| !s.is_empty()) {
            sections.push((String::new(), d.to_string()));
        }
        for (title, body) in sections {
            card = card.child(
                div()
                    .mt(px(8.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(Theme::line())
                    .when(!title.is_empty(), |d| d.child(div().mb(px(4.)).text_size(px(11.)).font_weight(FontWeight::EXTRA_BOLD).child(title.to_uppercase())))
                    .child(div().text_size(px(12.5)).line_height(px(18.)).child(body.replace("**", "").replace('*', ""))),
            );
        }
        if let Some(source) = pl["source"].as_str().filter(|s| !s.is_empty()) {
            let text = match pl["page"].as_i64() {
                Some(n) if n > 0 => format!("{source}, p. {n}"),
                _ => source.to_string(),
            };
            card = card.child(div().mt(px(8.)).pt(px(6.)).border_t_1().border_color(Theme::line()).text_size(px(11.)).text_color(muted).child(text));
        }
        div()
            .id(SharedString::from(format!("xw-card-{uid}")))
            .max_h(px(max_h))
            .overflow_y_scroll()
            .child(
                div()
                    .relative()
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(Theme::panel())
                    .border_1()
                    .border_color(mix(accent, 0.34, Theme::line()))
                    .text_color(ink)
                    .text_size(px(12.5))
                    .child(card),
            )
            .into_any_element()
    }

    // ---- Party stash ----------------------------------------------------------------------------

    fn render_dnd_stash(&self, p: &Placement, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let (uid, size) = (p.uid.as_str(), p.size.as_str());
        let stash = self.server_id.as_ref().and_then(|s| self.widgets.stash.get(s)).cloned().unwrap_or_else(|| json!({ "currency": {}, "items": [], "quests": [] }));
        let gp = gp_text(total_gp(&stash["currency"]));
        let items: Vec<Value> = stash["items"].as_array().cloned().unwrap_or_default();
        let active = stash["quests"].as_array().map(|q| q.iter().filter(|q| q["status"].as_str() == Some("active")).count()).unwrap_or(0);
        let open = mw_btn(format!("ds-open-{uid}"), size == "small", false, false, div().child(t("stash.openBoard")).into_any_element())
            .when(live, |d| d.on_click(cx.listener(|this, _, _, cx| this.open_party_stash(cx))))
            .into_any_element();
        if size == "small" {
            let art = self.mw_art(None, ui::icon("coins", 13., lavender()).into_any_element(), 26., 6.);
            return div().relative().flex().items_center().gap(px(8.)).px(px(6.)).py(px(5.)).text_size(px(13.)).child(art).child(div().flex_1().min_w_0().truncate().child(format!("{gp} gp · {}", items.len()))).child(open).into_any_element();
        }
        let line = |key: String, title: String, end: String| {
            let mut spec = RowSpec::new(key, title);
            spec.end = Some(div().text_size(px(11.)).text_color(Theme::muted()).child(end).into_any_element());
            row_plain(spec)
        };
        let mut rows = vec![line(format!("{uid}-sum"), tc("stash.itemsCount", items.len() as i64, &[]), tc("stash.activeQuestsCount", active as i64, &[]))];
        for (i, item) in items.iter().take(3).enumerate() {
            let qty = item["qty"].as_i64().unwrap_or(1);
            let title = format!("{}{}", if qty > 1 { format!("{qty}× ") } else { String::new() }, item["name"].as_str().unwrap_or(""));
            rows.push(line(format!("{uid}-it{i}"), title, item["holder"].as_str().unwrap_or("").to_string()));
        }
        let rows = div().flex().flex_col().gap(px(2.)).children(rows).into_any_element();
        self.mw_shell(Head::new(size, Tile::icon(None, "coins"), t("widget.dndStash")).sub(tv("stash.totalValue", &[("gp", &gp)])).right(Some(open)), vec![rows])
    }
}

/// A list row with no click: built without a listener.
fn row_plain(spec: RowSpec) -> AnyElement {
    let text = div()
        .flex()
        .flex_col()
        .min_w_0()
        .flex_1()
        .child(div().truncate().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(spec.title))
        .children(spec.subtitle.map(|s| div().truncate().text_size(px(11.)).text_color(Theme::muted()).child(s)));
    let current = spec.current;
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .min_w_0()
        .rounded(px(8.))
        .when(current, |d| d.bg(mix(lavender(), 0.18, gpui::transparent_black())))
        .when(!current, |d| d.hover(|s| s.bg(mix(Theme::ink(), 0.06, gpui::transparent_black()))))
        .child(div().flex_1().min_w_0().flex().items_center().gap(px(8.)).px(px(4.)).py(px(3.)).children(spec.thumb).child(text))
        .when_some(spec.end, |d, end| d.child(div().flex_none().flex().items_center().gap(px(4.)).pr(px(4.)).child(end)))
        .into_any_element()
}
