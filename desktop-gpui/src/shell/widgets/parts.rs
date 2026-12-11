//! What the built-in widgets share (components/widgets/widget-parts.tsx): a tile, a bold title over a
//! small line, a progress bar, and list rows. They use the music widget's `.mw` look on purpose.

use super::*;

/// What a tile shows when there is no picture.
pub(super) enum Glyph {
    Icon(&'static str),
    Text(String),
}

/// `<Tile image>{icon}</Tile>`.
pub(super) struct Tile {
    pub image: Option<String>,
    pub glyph: Glyph,
}

impl Tile {
    pub fn icon(image: Option<String>, icon: &'static str) -> Tile {
        Tile { image: image.filter(|s| !s.is_empty()), glyph: Glyph::Icon(icon) }
    }
}

/// The parts of `<Shell>`: small is one line (tile, title, `right`); medium and large are the same head
/// with the children under it. `big` gives large the music widget's big art.
pub(super) struct Head {
    pub size: String,
    pub big: bool,
    pub tile: Tile,
    pub title: String,
    pub subtitle: Option<String>,
    pub right: Option<AnyElement>,
    pub note: Option<String>,
    pub bar: Option<AnyElement>,
}

impl Head {
    pub fn new(size: &str, tile: Tile, title: impl Into<String>) -> Head {
        Head { size: size.into(), big: false, tile, title: title.into(), subtitle: None, right: None, note: None, bar: None }
    }
    pub fn sub(mut self, s: impl Into<String>) -> Head {
        self.subtitle = Some(s.into());
        self
    }
    pub fn sub_opt(mut self, s: Option<String>) -> Head {
        self.subtitle = s;
        self
    }
    pub fn right(mut self, e: Option<AnyElement>) -> Head {
        self.right = e;
        self
    }
    pub fn note(mut self, n: Option<String>) -> Head {
        self.note = n;
        self
    }
    pub fn bar(mut self, b: Option<AnyElement>) -> Head {
        self.bar = b;
        self
    }
    pub fn big(mut self) -> Head {
        self.big = true;
        self
    }
}

/// `.xw-edge-bar` (small, along the bottom edge) or `.mw-progress` with times (the others).
pub(super) fn progress(percent: f64, position: f64, duration: f64, times: bool) -> AnyElement {
    let track_bg = mix(Theme::ink(), 0.12, gpui::transparent_black());
    div()
        .relative()
        .flex_none()
        .h(px(4.))
        .rounded_full()
        .bg(track_bg)
        .mb(px(if times { 14. } else { 0. }))
        .child(div().absolute().top_0().left_0().bottom_0().w(gpui::relative((percent / 100.) as f32)).rounded_full().bg(lavender()))
        .when(times, |d| {
            d.child(div().absolute().top(px(7.)).left_0().text_size(px(10.5)).line_height(px(13.)).text_color(Theme::muted()).child(clock(position)))
                .child(div().absolute().top(px(7.)).right_0().text_size(px(10.5)).line_height(px(13.)).text_color(Theme::muted()).child(clock(duration)))
        })
        .into_any_element()
}

/// ThinBar edge: 2px along the bottom of a small widget.
pub(super) fn edge_bar(percent: f64) -> AnyElement {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(2.))
        .bg(mix(Theme::ink(), 0.12, gpui::transparent_black()))
        .child(div().h_full().w(gpui::relative((percent / 100.) as f32)).bg(lavender()))
        .into_any_element()
}

/// ThinBar in a row: 3px under the row's text.
pub(super) fn row_bar(percent: f64) -> AnyElement {
    div()
        .mt(px(3.))
        .h(px(3.))
        .rounded_full()
        .overflow_hidden()
        .bg(mix(Theme::ink(), 0.12, gpui::transparent_black()))
        .child(div().h_full().w(gpui::relative((percent / 100.) as f32)).bg(lavender()))
        .into_any_element()
}

/// `.xw-thumb`: a 32px square picture, or a letter or icon.
pub(super) fn thumb(client: &crate::api::Client, image: Option<&str>, glyph: AnyElement) -> AnyElement {
    let tile = div().flex_none().size(px(32.)).rounded(px(6.)).overflow_hidden().bg(Theme::chat_bg());
    match image.filter(|s| !s.is_empty()) {
        Some(src) => tile.child(gpui::img(client.absolute(&super::super::links::proxied(src))).size_full().rounded(px(6.)).object_fit(gpui::ObjectFit::Cover)).into_any_element(),
        None => tile.flex().items_center().justify_center().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(lavender()).child(glyph).into_any_element(),
    }
}

/// `.xw-badge`: a number (or total) in a rounded box; `mood` is "crit", "fail" or "".
pub(super) fn badge(text: String, mood: &str) -> AnyElement {
    let color: Hsla = match mood {
        "crit" => Theme::mint().into(),
        "fail" => Theme::coral().into(),
        _ => Theme::ink().into(),
    };
    div()
        .flex_none()
        .min_w(px(32.))
        .h(px(32.))
        .px(px(4.))
        .rounded(px(8.))
        .bg(Theme::chat_bg())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .font_weight(FontWeight(750.))
        .text_color(color)
        .when(!mood.is_empty(), |d| d.border_1().border_color(color))
        .child(text)
        .into_any_element()
}

/// One row of a list: thumb, two lines of text, what sits at the end (`on_hover` shows it only over the row).
pub(super) struct RowSpec {
    pub key: String,
    pub thumb: Option<AnyElement>,
    pub title: String,
    pub subtitle: Option<String>,
    pub bar: Option<AnyElement>,
    pub end: Option<AnyElement>,
    pub end_on_hover: bool,
    pub current: bool,
    pub label: Option<String>,
    pub on_click: Option<Rc<dyn Fn(&mut Shell, &mut Context<Shell>)>>,
}

impl RowSpec {
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> RowSpec {
        RowSpec { key: key.into(), thumb: None, title: title.into(), subtitle: None, bar: None, end: None, end_on_hover: false, current: false, label: None, on_click: None }
    }
}

pub(super) fn row(spec: RowSpec, cx: &mut Context<Shell>) -> AnyElement {
    let group = SharedString::from(format!("xw-{}", spec.key));
    let text = div()
        .flex()
        .flex_col()
        .min_w_0()
        .flex_1()
        .child(div().truncate().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(spec.title))
        .children(spec.subtitle.map(|s| div().truncate().text_size(px(11.)).text_color(Theme::muted()).child(s)))
        .children(spec.bar);
    let main = div()
        .id(SharedString::from(format!("xw-main-{}", spec.key)))
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(4.))
        .py(px(3.))
        .rounded(px(8.))
        .children(spec.thumb)
        .child(text)
        .when_some(spec.label, |d, l| d.tooltip(ui::tooltip(l)))
        .when_some(spec.on_click, |d, f| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| f(this, cx))));
    let lav = lavender();
    let hover_end = spec.end_on_hover;
    let current = spec.current;
    div()
        .group(group.clone())
        .relative()
        .flex()
        .items_center()
        .gap(px(4.))
        .min_w_0()
        .rounded(px(8.))
        .when(current, |d| d.bg(mix(lav, 0.18, gpui::transparent_black())))
        .when(!current, |d| d.hover(|s| s.bg(mix(Theme::ink(), 0.06, gpui::transparent_black()))))
        .child(main)
        .when_some(spec.end, |d, end| {
            if hover_end {
                d.child(div().absolute().right_0().top_0().bottom_0().flex().items_center().pr(px(4.)).opacity(0.).group_hover(group, |s| s.opacity(1.)).child(div().rounded(px(8.)).bg(Theme::panel()).child(end)))
            } else {
                d.child(div().flex_none().flex().items_center().gap(px(4.)).pr(px(4.)).child(end))
            }
        })
        .into_any_element()
}

/// `.xw-list`: rows, 2px apart, scrolling past 260px.
pub(super) fn list(id: String, rows: Vec<AnyElement>) -> AnyElement {
    div().id(SharedString::from(id)).flex().flex_col().gap(px(2.)).max_h(px(260.)).overflow_y_scroll().children(rows).into_any_element()
}

/// `.mw-more`.
pub(super) fn more(text: String) -> AnyElement {
    div().text_size(px(11.)).text_color(Theme::muted()).child(text).into_any_element()
}

/// `.xw-text`: pre-wrapped plain text that scrolls past 240px.
pub(super) fn plain(id: String, text: String) -> AnyElement {
    div().id(SharedString::from(id)).max_h(px(240.)).overflow_y_scroll().text_size(px(12.5)).line_height(px(17.5)).child(text).into_any_element()
}

/// `.mw-queue`: a rounded box with an icon and a text box.
pub(super) fn input_box(icon: &'static str, input: Option<Entity<TextInput>>, small: bool) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .h(px(if small { 26. } else { 32. }))
        .rounded(px(8.))
        .border_1()
        .border_color(Theme::line())
        .bg(Theme::chat_bg())
        .text_color(Theme::muted())
        .child(ui::icon(icon, 13., Theme::muted()))
        .children(input.map(|i| div().flex_1().min_w_0().child(i)))
        .into_any_element()
}

/// `.xw-seg` button cell.
pub(super) fn seg_cell(id: String, label: AnyElement, on: bool, disabled: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id))
        .h(px(26.))
        .min_w(px(26.))
        .px(px(8.))
        .overflow_hidden()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(if on { Theme::on_accent() } else { Theme::ink() })
        .when(on, |d| d.bg(lavender()))
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| d.cursor_pointer().when(!on, |d| d.hover(|s| s.bg(mix(Theme::ink(), 0.08, gpui::transparent_black())))))
        .child(label)
}

/// `.xw-seg`: a bordered group.
pub(super) fn seg(cells: Vec<AnyElement>) -> gpui::Div {
    div().min_w_0().flex().items_center().border_1().border_color(Theme::line()).rounded(px(8.)).overflow_hidden().children(cells)
}

impl Shell {
    /// `<Shell>`: the frame every built-in widget draws in.
    pub(super) fn mw_shell(&self, h: Head, children: Vec<AnyElement>) -> AnyElement {
        let small = h.size == "small";
        let big = h.size == "large" && h.big;
        let isz = if small { 13. } else { 18. };
        let glyph: AnyElement = match &h.tile.glyph {
            Glyph::Icon(name) => ui::icon(name, isz, lavender()).into_any_element(),
            Glyph::Text(s) => div().child(s.clone()).into_any_element(),
        };
        let tile = self.mw_art(h.tile.image.as_deref(), glyph, if small { 26. } else if big { 72. } else { 44. }, if small { 6. } else if big { 10. } else { 8. });
        if small {
            let sub = h.note.clone().or(h.subtitle.clone());
            return div()
                .relative()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(6.))
                .py(px(5.))
                .text_size(px(13.))
                .child(tile)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().text_size(px(12.5)).font_weight(FontWeight(650.)).child(h.title))
                        .children(sub.map(|s| div().truncate().text_size(px(11.5)).text_color(Theme::muted()).child(s))),
                )
                .children(h.right)
                .children(h.bar)
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(10.))
            .text_size(px(13.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .child(tile)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().truncate().font_weight(FontWeight(650.)).child(h.title))
                            .children(h.subtitle.map(|s| div().truncate().text_size(px(11.5)).text_color(Theme::muted()).child(s))),
                    )
                    .children(h.right),
            )
            .children(h.bar)
            .children(children)
            .children(h.note.map(|n| div().text_size(px(11.5)).text_color(Theme::muted()).child(n)))
            .into_any_element()
    }
}
