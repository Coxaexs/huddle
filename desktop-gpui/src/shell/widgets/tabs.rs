//! Customize's Layout ("Düzen") and Buttons ("Düğmeler") tabs (components/widgets/layout-picker.tsx,
//! toolbar.tsx, lib/layout-prefs.ts): where the panels sit, which parts show, and each toolbar's
//! buttons in their order, to drag and to switch off. They are saved on the account with the widgets.
//! The shell here draws the default layout and toolbars only so far, so a change is kept (and shows
//! on the web) but does not move anything in this window yet.

use gpui::Render;

use super::*;

pub(super) const CHANNEL_SIDES: [&str; 4] = ["left", "right", "top", "bottom"];
pub(super) const MEMBER_SIDES: [&str; 2] = ["right", "left"];
pub(super) const CALL_SIDES: [&str; 4] = ["bottom", "top", "left", "right"];
pub(super) const PANEL_PARTS: [&str; 3] = ["banner", "events", "topic"];

/// TOOLBARS: every button a toolbar can show in the order it ships, which start tucked away, and which
/// can move but not hide.
pub(super) struct ToolbarSpec {
    pub id: &'static str,
    pub items: &'static [&'static str],
    pub hidden: &'static [&'static str],
    pub locked: &'static [&'static str],
}

pub(super) const TOOLBARS: [ToolbarSpec; 3] = [
    ToolbarSpec { id: "header", items: &["invite", "secondScreen", "search", "mentions", "pins", "saved", "achievements", "members", "help"], hidden: &["invite"], locked: &[] },
    ToolbarSpec { id: "composer", items: &["emoji", "gif", "format", "poll", "games", "commands"], hidden: &["format", "poll", "games", "commands"], locked: &[] },
    ToolbarSpec {
        id: "call",
        items: &["table", "living", "important", "priority", "sep1", "mute", "deafen", "camera", "screen", "sep2", "focus", "activities", "more", "qa", "sep3", "leave", "sep4", "popout", "fullscreen"],
        hidden: &[],
        locked: &["more"],
    },
];

fn spec(id: &str) -> &'static ToolbarSpec {
    TOOLBARS.iter().find(|s| s.id == id).unwrap_or(&TOOLBARS[0])
}

fn is_separator(item: &str) -> bool {
    item.len() == 4 && item.starts_with("sep") && item.as_bytes()[3].is_ascii_digit()
}

/// The icon of a toolbar button (toolbar.tsx ICONS).
fn item_icon(toolbar: &str, item: &str) -> Option<&'static str> {
    Some(match (toolbar, item) {
        ("header", "invite") => "user-plus",
        ("header", "secondScreen") => "monitor",
        ("header", "search") => "search",
        ("header", "mentions") => "at-sign",
        ("header", "pins") => "pin",
        ("header", "saved") => "bookmark",
        ("header", "achievements") => "award",
        ("header", "members") => "users",
        ("header", "help") => "circle-help",
        ("composer", "emoji") => "smile",
        ("composer", "gif") => "film",
        ("composer", "format") => "type",
        ("composer", "poll") => "vote",
        ("composer", "games") => "gamepad-2",
        ("call", "table") => "sliders-horizontal",
        ("call", "living") => "armchair",
        ("call", "important") => "megaphone",
        ("call", "priority") => "crown",
        ("call", "mute") => "mic",
        ("call", "deafen") => "headphones",
        ("call", "camera") => "video",
        ("call", "screen") => "monitor",
        ("call", "focus") => "layout-grid",
        ("call", "activities") => "sparkles",
        ("call", "more") => "ellipsis",
        ("call", "qa") => "message-circle-question-mark",
        ("call", "leave") => "phone-off",
        ("call", "popout") => "external-link",
        ("call", "fullscreen") => "maximize-2",
        _ => return None,
    })
}

impl Layout {
    fn text(&self, key: &str, default: &str) -> String {
        self.raw.get(key).and_then(Value::as_str).unwrap_or(default).to_string()
    }

    fn hidden_parts(&self) -> Vec<String> {
        self.raw.get("hide").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
    }

    fn set_part_hidden(&mut self, part: &str, hidden: bool) {
        let mut next: HashSet<String> = self.hidden_parts().into_iter().collect();
        if hidden {
            next.insert(part.to_string());
        } else {
            next.remove(part);
        }
        let list: Vec<Value> = PANEL_PARTS.iter().filter(|p| next.contains(**p)).map(|p| json!(p)).collect();
        self.raw.insert("hide".into(), Value::Array(list));
    }

    /// toolbarState(): every item in order, and which are hidden.
    pub(super) fn toolbar_state(&self, id: &str) -> (Vec<String>, HashSet<String>) {
        let s = spec(id);
        let prefs = self.raw.get("toolbars").and_then(|t| t.get(id)).filter(|p| p.is_object());
        match prefs {
            Some(p) => {
                let strings = |k: &str| -> Vec<String> { p.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default() };
                (strings("order"), strings("hidden").into_iter().collect())
            }
            None => (s.items.iter().map(|i| i.to_string()).collect(), s.hidden.iter().map(|i| i.to_string()).collect()),
        }
    }

    /// withToolbar() + normalizeToolbar(): unknown items drop, new ones go in beside the item they ship
    /// after; the default is stored as nothing.
    fn with_toolbar(&mut self, id: &str, order: Vec<String>, hidden: HashSet<String>) {
        let s = spec(id);
        let mut seen = HashSet::new();
        let mut order: Vec<String> = order.into_iter().filter(|i| s.items.contains(&i.as_str()) && seen.insert(i.clone())).collect();
        for (index, item) in s.items.iter().enumerate() {
            if order.iter().any(|o| o == item) {
                continue;
            }
            let before = if index > 0 { order.iter().position(|o| o == s.items[index - 1]).map(|p| p as i64).unwrap_or(-1) } else { -1 };
            order.insert((before + 1) as usize, item.to_string());
        }
        let hidden: Vec<String> = s.items.iter().filter(|i| hidden.contains(**i) && !s.locked.contains(i)).map(|i| i.to_string()).collect();
        let same_order = order.iter().zip(s.items.iter()).all(|(a, b)| a == b);
        let same_hidden = hidden.len() == s.hidden.len() && hidden.iter().all(|h| s.hidden.contains(&h.as_str()));
        let mut toolbars = self.raw.get("toolbars").and_then(Value::as_object).cloned().unwrap_or_default();
        if same_order && same_hidden {
            toolbars.remove(id);
        } else {
            toolbars.insert(id.into(), json!({ "order": order, "hidden": hidden }));
        }
        self.raw.insert("toolbars".into(), Value::Object(toolbars));
    }

    /// moveToolbarItem(): next to another (before it, or after it when `after`), or to the end; a hidden
    /// item that is moved into the bar shows again.
    pub(super) fn move_toolbar_item(&mut self, id: &str, item: &str, target: Option<&str>, after: bool) {
        let (order_in, mut hidden) = self.toolbar_state(id);
        if !order_in.iter().any(|o| o == item) {
            return;
        }
        let mut order: Vec<String> = order_in.iter().filter(|o| *o != item).cloned().collect();
        let at = target.filter(|t| *t != item).and_then(|t| order.iter().position(|o| o == t));
        match (at, target) {
            (Some(at), _) => order.insert(if after { at + 1 } else { at }, item.to_string()),
            (None, Some(t)) if t == item => order.insert(order_in.iter().position(|o| o == item).unwrap_or(0), item.to_string()),
            _ => order.push(item.to_string()),
        }
        hidden.remove(item);
        self.with_toolbar(id, order, hidden);
    }

    pub(super) fn set_toolbar_item_hidden(&mut self, id: &str, item: &str, hide: bool) {
        let (order, mut hidden) = self.toolbar_state(id);
        if !order.iter().any(|o| o == item) || (hide && spec(id).locked.contains(&item)) {
            return;
        }
        if hide {
            hidden.insert(item.to_string());
        } else {
            hidden.remove(item);
        }
        self.with_toolbar(id, order, hidden);
    }

    fn reset_toolbar(&mut self, id: &str) {
        let mut toolbars = self.raw.get("toolbars").and_then(Value::as_object).cloned().unwrap_or_default();
        toolbars.remove(id);
        self.raw.insert("toolbars".into(), Value::Object(toolbars));
    }
}

/// What a toolbar chip carries while dragged.
#[derive(Clone)]
pub(super) struct DragButton {
    toolbar: &'static str,
    item: String,
    name: String,
}

/// What a widget carries while dragged: from the tray a new copy, from an area (with a uid) that one.
#[derive(Clone)]
pub(super) struct DragWidget {
    pub id: String,
    pub uid: Option<String>,
    pub offered: Vec<String>,
    pub title: String,
}

/// The pill that follows the pointer.
pub(super) struct Ghost(pub String);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.))
            .py(px(6.))
            .rounded(px(10.))
            .bg(Theme::panel())
            .border_1()
            .border_color(lavender())
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(Theme::ink())
            .child(self.0.clone())
    }
}

/// A tiny drawing of a window: boxes for the channel list, the chat and the member list.
fn diagram(channels: &str, members: &str, highlight: &str) -> AnyElement {
    let bar = |on: bool| div().rounded(px(2.)).bg(if on { lavender() } else { mix(Theme::ink(), 0.16, gpui::transparent_black()) });
    let chat = || div().rounded(px(2.)).bg(mix(Theme::ink(), 0.06, gpui::transparent_black()));
    let chan = |w: Option<f32>, h: Option<f32>| {
        let mut d = bar(highlight == "channels");
        if let Some(w) = w {
            d = d.w(px(w)).flex_none();
        }
        if let Some(h) = h {
            d = d.h(px(h)).flex_none();
        }
        d
    };
    let mem = || bar(highlight == "members").w(px(12.)).flex_none();
    let frame = div().flex_none().w(px(64.)).h(px(42.)).p(px(3.)).gap(px(2.)).rounded(px(6.)).border_1().border_color(Theme::line()).bg(Theme::chat_bg());
    let row = |children: Vec<gpui::Div>| div().flex_1().min_h_0().flex().gap(px(2.)).children(children);
    match channels {
        "top" | "bottom" => {
            let body = if members == "right" { row(vec![chat().flex_1(), mem()]) } else { row(vec![mem(), chat().flex_1()]) };
            let strip = chan(None, Some(8.)).w_full();
            let f = frame.flex().flex_col();
            if channels == "top" { f.child(strip).child(body) } else { f.child(body).child(strip) }.into_any_element()
        }
        _ => {
            let left = channels == "left";
            let parts: Vec<gpui::Div> = match (left, members == "right") {
                (true, true) => vec![chan(Some(14.), None), chat().flex_1(), mem()],
                (true, false) => vec![chan(Some(14.), None), mem(), chat().flex_1()],
                (false, true) => vec![chat().flex_1(), mem(), chan(Some(14.), None)],
                (false, false) => vec![mem(), chat().flex_1(), chan(Some(14.), None)],
            };
            frame.flex().children(parts).into_any_element()
        }
    }
}

/// The call view with its control bar on one side.
fn call_diagram(side: &str) -> AnyElement {
    let bar = div().absolute().rounded(px(2.)).bg(lavender());
    let bar = match side {
        "top" => bar.left(px(18.)).right(px(18.)).top(px(5.)).h(px(5.)),
        "left" => bar.top(px(9.)).bottom(px(9.)).left(px(5.)).w(px(5.)),
        "right" => bar.top(px(9.)).bottom(px(9.)).right(px(5.)).w(px(5.)),
        _ => bar.left(px(18.)).right(px(18.)).bottom(px(5.)).h(px(5.)),
    };
    div()
        .relative()
        .flex_none()
        .w(px(64.))
        .h(px(42.))
        .p(px(3.))
        .rounded(px(6.))
        .border_1()
        .border_color(Theme::line())
        .bg(Theme::chat_bg())
        .child(div().size_full().rounded(px(2.)).bg(mix(Theme::ink(), 0.06, gpui::transparent_black())))
        .child(bar)
        .into_any_element()
}

fn picker_label(text: String) -> AnyElement {
    div().text_size(px(11.)).line_height(px(14.)).font_weight(FontWeight(750.)).text_color(Theme::muted()).child(text.upper()).into_any_element()
}

impl Shell {
    /// The account layout's text choice (`channels`, `members`, `callBar`), as the web's data-* attributes.
    pub(in crate::shell) fn layout_text(&self, key: &str, default: &str) -> String {
        self.widgets.layout.text(key, default)
    }

    /// Settings → Layout → Show: is this part ("banner", "events", "topic") hidden?
    pub(in crate::shell) fn layout_hides(&self, part: &str) -> bool {
        self.widgets.layout.hidden_parts().iter().any(|p| p == part)
    }

    /// A toolbar's item order and hidden set (layout `toolbars`).
    pub(in crate::shell) fn layout_toolbar(&self, id: &str) -> (Vec<String>, HashSet<String>) {
        self.widgets.layout.toolbar_state(id)
    }

    /// Has this toolbar been rearranged (stored in the layout)?
    pub(in crate::shell) fn layout_has_toolbar(&self, id: &str) -> bool {
        self.widgets.layout.raw.get("toolbars").and_then(|t| t.get(id)).is_some_and(|p| p.is_object())
    }

    /// Customize / Settings: a panel side or the call bar's side.
    pub(in crate::shell) fn layout_set_text(&mut self, key: &'static str, value: &'static str, cx: &mut Context<Self>) {
        self.set_widget_layout(|l| { l.raw.insert(key.into(), Value::String(value.into())); }, cx);
    }

    /// Settings → Show: a part ("banner", "events", "topic") on or off.
    pub(in crate::shell) fn layout_set_part(&mut self, part: &'static str, hidden: bool, cx: &mut Context<Self>) {
        self.set_widget_layout(|l| l.set_part_hidden(part, hidden), cx);
    }

    /// Writes a layout change (shown now, saved a moment later).
    pub(in crate::shell) fn layout_change(&mut self, change: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        self.set_widget_layout(change, cx);
    }

    fn layout_option(&self, id: String, picture: AnyElement, label: String, active: bool, on: impl Fn(&mut Layout) + 'static, cx: &mut Context<Self>) -> AnyElement {
        let lav = lavender();
        div()
            .id(SharedString::from(id))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(5.))
            .px(px(8.))
            .pt(px(8.))
            .pb(px(6.))
            .rounded(px(12.))
            .border_1()
            .border_color(if active { lav } else { Theme::line().into() })
            .when(active, |d| d.shadow(vec![gpui::BoxShadow { color: mix(lav, 0.3, gpui::transparent_black()), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.) }]))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .child(picture)
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| this.set_widget_layout(|l| on(l), cx)))
            .into_any_element()
    }

    /// The Layout tab (LayoutPicker compact).
    pub(super) fn render_customize_layout_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = &self.widgets.layout;
        let (channels, members, call) = (l.text("channels", "left"), l.text("members", "right"), l.text("callBar", "bottom"));
        let hidden = l.hidden_parts();
        let group = |label: String, body: AnyElement| div().flex_none().flex().flex_col().gap(px(6.)).child(picker_label(label)).child(body);
        let mut chan_opts = Vec::new();
        for side in CHANNEL_SIDES {
            let s = side.to_string();
            chan_opts.push(self.layout_option(format!("lay-chan-{side}"), diagram(side, &members, "channels"), t(&format!("layout.side.{side}")), channels == side, move |l| { l.raw.insert("channels".into(), json!(s)); }, cx));
        }
        let mut mem_opts = Vec::new();
        for side in MEMBER_SIDES {
            let s = side.to_string();
            mem_opts.push(self.layout_option(format!("lay-mem-{side}"), diagram(&channels, side, "members"), t(&format!("layout.side.{side}")), members == side, move |l| { l.raw.insert("members".into(), json!(s)); }, cx));
        }
        let mut call_opts = Vec::new();
        for side in CALL_SIDES {
            let s = side.to_string();
            call_opts.push(self.layout_option(format!("lay-call-{side}"), call_diagram(side), t(&format!("layout.side.{side}")), call == side, move |l| { l.raw.insert("callBar".into(), json!(s)); }, cx));
        }
        let mut shows = div().flex().flex_col().gap(px(4.));
        for part in PANEL_PARTS {
            let shown = !hidden.iter().any(|h| h == part);
            let lav = lavender();
            shows = shows.child(
                div()
                    .id(SharedString::from(format!("lay-show-{part}")))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(4.))
                    .py(px(3.))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .child(
                        div()
                            .flex_none()
                            .size(px(16.))
                            .rounded(px(5.))
                            .border(px(1.5))
                            .border_color(if shown { lav } else { Theme::line().into() })
                            .when(shown, |d| d.bg(lav))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(shown, |d| d.child(ui::icon("check", 11., Theme::on_accent()))),
                    )
                    .child(t(&format!("layout.part.{part}")))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_widget_layout(|l| l.set_part_hidden(part, shown), cx))),
            );
        }
        div()
            .flex()
            .gap(px(20.))
            .items_start()
            .child(group(t("layout.channels"), div().flex().gap(px(8.)).children(chan_opts).into_any_element()))
            .child(group(t("layout.members"), div().flex().gap(px(8.)).children(mem_opts).into_any_element()))
            .child(group(t("layout.callBar"), div().flex().gap(px(8.)).children(call_opts).into_any_element()))
            .child(group(t("layout.show"), shows.into_any_element()))
            .into_any_element()
    }

    /// One toolbar's chips (ToolbarEditor).
    fn toolbar_editor(&self, toolbar: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let l = &self.widgets.layout;
        let (order, hidden) = l.toolbar_state(toolbar);
        let locked = spec(toolbar).locked;
        let changed = l.raw.get("toolbars").and_then(|t| t.get(toolbar)).is_some();
        let lav = lavender();
        let mut chips = div().flex().gap(px(4.)).py(px(3.)).px(px(2.)).min_w_0().overflow_hidden();
        for (index, item) in order.iter().enumerate() {
            let off = hidden.contains(item);
            let sep = is_separator(item);
            let name = if sep { t("tb.separator") } else { t(&format!("tb.{toolbar}.{item}")) };
            let fixed = locked.contains(&item.as_str());
            let tip = if fixed { tv("tb.lockedHint", &[("name", &name)]) } else if off { tv("tb.showHint", &[("name", &name)]) } else { tv("tb.hideHint", &[("name", &name)]) };
            let payload = DragButton { toolbar, item: item.clone(), name: name.clone() };
            let (it_click, it_drop) = (item.clone(), item.clone());
            let order_c = order.clone();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("tb-chip-{toolbar}-{item}")))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .h(px(30.))
                    .px(px(if sep { 7. } else { 9. }))
                    .rounded(px(9.))
                    .border_1()
                    .when(off, |d| d.border_dashed().opacity(0.7))
                    .border_color(Theme::line())
                    .when(!off, |d| d.bg(Theme::chat_bg()))
                    .text_color(if off { Theme::muted() } else { Theme::ink() })
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(move |s| s.border_color(mix(lav, 0.6, Theme::line())))
                    .tooltip(ui::tooltip(tip))
                    .on_drag(payload, |p, _, _, cx| cx.new(|_| Ghost(p.name.clone())))
                    .drag_over::<DragButton>(move |s, d, _, _| if d.toolbar == toolbar { s.border_color(lav) } else { s })
                    .on_drop(cx.listener(move |this, d: &DragButton, _, cx| {
                        if d.toolbar != toolbar {
                            return;
                        }
                        let from = order_c.iter().position(|o| *o == d.item);
                        let to = order_c.iter().position(|o| *o == it_drop);
                        let after = matches!((from, to), (Some(f), Some(t)) if f < t);
                        let (dragged, target) = (d.item.clone(), it_drop.clone());
                        this.set_widget_layout(move |l| l.move_toolbar_item(toolbar, &dragged, Some(&target), after), cx);
                    }))
                    .child(if sep {
                        div().w(px(2.)).h(px(16.)).rounded(px(2.)).bg(mix(Theme::ink(), 0.3, gpui::transparent_black())).into_any_element()
                    } else {
                        match item_icon(toolbar, item) {
                            Some(icon) => ui::icon(icon, 15., if off { Theme::muted() } else { Theme::ink() }).into_any_element(),
                            None => div().text_size(px(11.)).font_weight(FontWeight::EXTRA_BOLD).child("/").into_any_element(),
                        }
                    })
                    .when(!sep, |d| d.child(div().when(off, |d| d.line_through()).child(name)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !fixed {
                            let item = it_click.clone();
                            this.set_widget_layout(move |l| l.set_toolbar_item_hidden(toolbar, &item, !off), cx);
                        }
                    })),
            );
            let _ = index;
        }
        let head = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(2.))
            .w(px(128.))
            .flex_none()
            .child(picker_label(t(&format!("tb.{toolbar}"))))
            .when(changed, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("tb-reset-{toolbar}")))
                        .text_size(px(11.5))
                        .font_weight(FontWeight(650.))
                        .text_color(lav)
                        .cursor_pointer()
                        .child(t("tb.reset"))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_widget_layout(|l| l.reset_toolbar(toolbar), cx))),
                )
            });
        div()
            .id(SharedString::from(format!("tb-editor-{toolbar}")))
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .child(head)
            .child(div().flex_1().min_w_0().child(chips))
            .on_drop(cx.listener(move |this, d: &DragButton, _, cx| {
                if d.toolbar == toolbar {
                    let item = d.item.clone();
                    this.set_widget_layout(move |l| l.move_toolbar_item(toolbar, &item, None, false), cx);
                }
            }))
            .into_any_element()
    }

    /// The Buttons tab: the three toolbars and the bin for hiding.
    pub(super) fn render_customize_buttons_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let bin = div()
            .id("tb-bin")
            .w(px(180.))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .p(px(10.))
            .rounded(px(12.))
            .border(px(2.))
            .border_dashed()
            .border_color(Theme::line())
            .text_color(Theme::muted())
            .text_size(px(12.))
            .text_center()
            .drag_over::<DragButton>(|s, _, _, _| s.border_color(Theme::coral()).bg(mix(Theme::coral(), 0.1, gpui::transparent_black())).text_color(Theme::ink()))
            .on_drop(cx.listener(|this, d: &DragButton, _, cx| {
                let (toolbar, item) = (d.toolbar, d.item.clone());
                this.set_widget_layout(move |l| l.set_toolbar_item_hidden(toolbar, &item, true), cx);
            }))
            .child(ui::icon("eye-off", 16., Theme::muted()))
            .child(t("customize.hideBin"));
        div()
            .flex()
            .gap(px(16.))
            .w_full()
            .min_w_0()
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(6.)).child(self.toolbar_editor("header", cx)).child(self.toolbar_editor("composer", cx)).child(self.toolbar_editor("call", cx)))
            .child(div().flex_none().flex().flex_col().justify_center().child(bin))
            .into_any_element()
    }
}
