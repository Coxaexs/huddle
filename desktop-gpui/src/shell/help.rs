//! The app's Help (components/help-dialog.tsx): ask the manual a question ("Ask the guide",
//! components/help-ask.tsx over /api/ai/help), jump to one of its chapters on hoffle.online, or open
//! the shortcuts and the tour. Opened by the header's ? button, Settings → Help & tour and the
//! Simple settings home.

use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, HighlightStyle, SharedString, StyledText, Subscription, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::t;
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::Theme;
use crate::ui;

/// HELP_SITE and helpUrl() (app/lib/help-toc.ts).
const HELP_SITE: &str = "https://hoffle.online";

/// HELP_TOC: the manual's chapters (slug, title, icon) in Turkish and English.
const TOC_TR: &[(&str, &str, &str)] = &[
    ("baslarken", "Başlarken", "👋"),
    ("sunucular", "Sunucular ve kanallar", "🏠"),
    ("roller", "Roller ve izinler", "🛡️"),
    ("moderasyon", "Moderasyon ve güvenlik", "🚨"),
    ("mesajlasma", "Mesajlaşma", "💬"),
    ("arkadaslar", "Arkadaşlar ve özel mesajlar", "🤝"),
    ("sesli-sohbet", "Sesli sohbet ve ekran paylaşımı", "🎙️"),
    ("dnd", "D&D ve masa oyunları", "🐉"),
    ("tavern", "D&D Companion (Tavern)", "🏰"),
    ("muzik", "Müzik botu ve DJ modu", "🎵"),
    ("oturma-odasi", "3D Oturma Odası", "🛋️"),
    ("birlikte-izle", "Birlikte İzle ve Reels", "🎬"),
    ("ikinci-ekran", "İkinci ekran", "🖥️"),
    ("ayarlar", "Ayarlar", "⚙️"),
    ("discord-gecis", "Discord'dan geçiş", "🔁"),
    ("profil", "Profil ve başarımlar", "🪪"),
    ("temalar", "Temalar ve Y2K / MSN", "🎨"),
    ("oyunlar", "Oyunlar, aktiviteler ve etkinlikler", "🎲"),
    ("botlar", "Botlar ve entegrasyonlar", "🤖"),
];
const TOC_EN: &[(&str, &str, &str)] = &[
    ("getting-started", "Getting Started", "👋"),
    ("servers", "Servers & Channels", "🏠"),
    ("roles", "Roles & Permissions", "🛡️"),
    ("moderation", "Moderation & Safety", "🚨"),
    ("messaging", "Messaging", "💬"),
    ("friends", "Friends & Direct Messages", "🤝"),
    ("voice-chat", "Voice Chat & Screen Sharing", "🎙️"),
    ("dnd", "D&D & Tabletop", "🐉"),
    ("tavern", "D&D Companion (Tavern)", "🏰"),
    ("music", "Music Bot & DJ Mode", "🎵"),
    ("living-room", "3D Living Room", "🛋️"),
    ("watch-together", "Watch Together & Reels", "🎬"),
    ("second-screen", "Second Screen", "🖥️"),
    ("settings", "Settings", "⚙️"),
    ("moving-from-discord", "Moving from Discord", "🔁"),
    ("profile", "Profile & Achievements", "🪪"),
    ("themes", "Themes & Y2K / MSN", "🎨"),
    ("games", "Games, Activities & Events", "🎲"),
    ("bots", "Bots & Integrations", "🤖"),
];

/// help-ask.tsx COPY: the box keeps its own words in the two languages the manual has.
struct Copy {
    lead: &'static str,
    placeholder: &'static str,
    send: &'static str,
    thinking: &'static str,
    from_guide: &'static str,
    examples: [&'static str; 4],
    age_question: &'static str,
    age_yes: &'static str,
    age_no: &'static str,
    fine: &'static str,
    clear: &'static str,
    failed: &'static str,
}

const COPY_EN: Copy = Copy {
    lead: "Ask in your own words. The answer comes from this guide, with links to the right section.",
    placeholder: "e.g. How do I share my screen?",
    send: "Ask",
    thinking: "Looking through the guide…",
    from_guide: "From the guide",
    examples: ["How do I make my own server?", "How do I share my screen?", "How do I add the music bot?", "Can I bring my Discord server over?"],
    age_question: "The assistant writes its answers with Google's Gemini AI, which is for people 18 and over. Are you 18 or older? If not, you'll still get links to the right sections.",
    age_yes: "Yes, I'm 18+",
    age_no: "No, just show sections",
    fine: "Answers are written by AI from this guide and can be wrong. Check the linked section.",
    clear: "Start over",
    failed: "Couldn't reach Hoffle. Check your connection and try again.",
};

const COPY_TR: Copy = Copy {
    lead: "Kendi kelimelerinle sor. Cevap bu kılavuzdan gelir, ilgili bölümün bağlantısıyla.",
    placeholder: "Örn. Ekranımı nasıl paylaşırım?",
    send: "Sor",
    thinking: "Kılavuza bakılıyor…",
    from_guide: "Kılavuzdan",
    examples: ["Kendi sunucumu nasıl kurarım?", "Ekranımı nasıl paylaşırım?", "Müzik botunu nasıl eklerim?", "Discord sunucumu taşıyabilir miyim?"],
    age_question: "Asistan cevaplarını Google'ın Gemini yapay zekâsıyla yazıyor; o da 18 yaş ve üstü için. 18 yaşında ya da daha büyük müsün? Değilsen de ilgili bölümlerin bağlantılarını görürsün.",
    age_yes: "Evet, 18+",
    age_no: "Hayır, sadece bölümleri göster",
    fine: "Cevapları yapay zekâ bu kılavuzdan yazar ve yanılabilir. Bağlantıdaki bölüme de göz at.",
    clear: "Baştan başla",
    failed: "Hoffle'a ulaşılamadı. Bağlantını kontrol edip tekrar dene.",
};

#[derive(Clone)]
struct Source {
    n: u64,
    chapter: String,
    icon: String,
    section: String,
    href: String,
}

#[derive(Clone)]
struct Turn {
    user: bool,
    text: String,
    sources: Vec<Source>,
    /// Shown instead of an answer when the reply is search results only.
    notice: Option<String>,
    error: bool,
}

pub(super) struct Help {
    input: Entity<TextInput>,
    turns: Vec<Turn>,
    busy: bool,
    /// A question waiting for the 18+ answer.
    pending: Option<String>,
    _sub: Subscription,
}

fn lang() -> &'static str {
    if crate::i18n::locale() == "tr" { "tr" } else { "en" }
}

fn copy() -> &'static Copy {
    if lang() == "tr" { &COPY_TR } else { &COPY_EN }
}

fn help_url(slug: Option<&str>) -> String {
    let base = format!("{HELP_SITE}{}", if lang() == "tr" { "/help" } else { "/en/help" });
    match slug {
        Some(slug) => format!("{base}/{slug}"),
        None => base,
    }
}

fn adult_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("help-ai-adult"))
}

/// `hoffle-help-ai-adult`: asked once, kept on this computer.
fn read_adult() -> Option<bool> {
    match adult_path().and_then(|p| std::fs::read_to_string(p).ok())?.trim() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn save_adult(value: bool) {
    if let Some(path) = adult_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, if value { "yes" } else { "no" });
    }
}

/// Superscript digits for a citation mark (`.hask-cite`, raised and small).
fn superscript(n: u64) -> String {
    n.to_string().chars().map(|c| match c {
        '0' => '⁰', '1' => '¹', '2' => '²', '3' => '³', '4' => '⁴', '5' => '⁵', '6' => '⁶', '7' => '⁷', '8' => '⁸', _ => '⁹',
    }).collect()
}

/// inline(): **bold**, `code` and [n] citations (only those that have a source); the rest plain.
fn inline(text: &str, sources: &[Source]) -> StyledText {
    let ink: Hsla = Theme::ink().into();
    let lavender: Hsla = Theme::lavender().into();
    let mut out = String::new();
    let mut runs: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let mut rest = text;
    loop {
        let next = [rest.find("**"), rest.find('`'), rest.find('[')].into_iter().flatten().min();
        let Some(at) = next else { break };
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let (consumed, piece, style) = if let Some(body) = tail.strip_prefix("**").and_then(|b| b.find("**").map(|end| &b[..end])).filter(|b| !b.is_empty() && !b.contains('*')) {
            (body.len() + 4, body.to_string(), Some(HighlightStyle { color: Some(ink), font_weight: Some(FontWeight::EXTRA_BOLD), ..Default::default() }))
        } else if let Some(body) = tail.strip_prefix('`').and_then(|b| b.find('`').map(|end| &b[..end])).filter(|b| !b.is_empty()) {
            (body.len() + 2, body.to_string(), Some(HighlightStyle { background_color: Some(ink.opacity(0.1)), ..Default::default() }))
        } else if let Some(n) = tail.strip_prefix('[').and_then(|b| b.find(']').map(|end| &b[..end])).and_then(|d| d.parse::<u64>().ok()) {
            let len = n.to_string().len() + 2;
            if sources.iter().any(|s| s.n == n) {
                (len, superscript(n), Some(HighlightStyle { color: Some(lavender), font_weight: Some(FontWeight::EXTRA_BOLD), ..Default::default() }))
            } else {
                (len, String::new(), None)
            }
        } else {
            (1, tail[..1].to_string(), None)
        };
        let start = out.len();
        out.push_str(&piece);
        if let Some(style) = style {
            runs.push((start..out.len(), style));
        }
        rest = &tail[consumed..];
    }
    out.push_str(rest);
    StyledText::new(SharedString::from(out)).with_highlights(runs)
}

/// Answer(): paragraphs and simple lists from the model's light Markdown.
fn answer(text: &str, sources: &[Source]) -> gpui::Div {
    let mut blocks = div().flex().flex_col().gap(px(7.75));
    let mut list: Option<(bool, Vec<String>)> = None;
    let flush = |blocks: gpui::Div, list: &mut Option<(bool, Vec<String>)>| -> gpui::Div {
        let Some((ordered, items)) = list.take() else { return blocks };
        blocks.child(div().pl(px(if ordered { 21. } else { 19.5 })).flex().flex_col().children(items.into_iter().enumerate().map(|(i, item)| {
            div().relative().child(div().absolute().left(px(if ordered { -21. } else { -14. })).child(if ordered { format!("{}.", i + 1) } else { "•".into() })).child(inline(&item, sources))
        })))
    };
    for raw in text.replace('\r', "").split('\n') {
        let line = raw.trim();
        let bullet = ["- ", "* ", "• "].iter().find_map(|p| line.strip_prefix(p));
        let numbered = line.find(|c: char| !c.is_ascii_digit()).filter(|&i| i > 0 && matches!(line.get(i..i + 1), Some("." | ")")) && line[i + 1..].starts_with(' ')).map(|i| line[i + 2..].trim_start());
        if let Some(item) = bullet.or(numbered) {
            let ordered = numbered.is_some();
            if list.as_ref().is_some_and(|(o, _)| *o != ordered) {
                blocks = flush(blocks, &mut list);
            }
            list.get_or_insert((ordered, Vec::new())).1.push(item.to_string());
            continue;
        }
        blocks = flush(blocks, &mut list);
        if line.is_empty() {
            continue;
        }
        let plain = line.trim_start_matches('#').trim_start();
        blocks = blocks.child(div().child(inline(plain, sources)));
    }
    flush(blocks, &mut list)
}

impl Shell {
    pub(super) fn open_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.help.is_some() {
            return;
        }
        let input = cx.new(|cx| {
            TextInput::new(copy().placeholder, cx).look(Look {
                size: 16.,
                line_height: 24.,
                height: 24.,
                color: Theme::ink().into(),
                placeholder: Hsla::from(Theme::muted()),
            })
        });
        // autoFocus
        window.focus(&gpui::Focusable::focus_handle(&input, cx));
        let sub = cx.subscribe_in(&input, window, |this, input, event, _, cx| match event {
            InputEvent::Submit => {
                let text = input.read(cx).text();
                this.help_submit(text, cx);
            }
            InputEvent::Escape => this.close_help(cx),
            _ => cx.notify(),
        });
        self.help = Some(Help { input, turns: Vec::new(), busy: false, pending: None, _sub: sub });
        cx.notify();
    }

    pub(super) fn close_help(&mut self, cx: &mut Context<Self>) {
        self.help = None;
        cx.notify();
    }

    /// submit(): at most 400 characters; the first question waits for the 18+ answer.
    fn help_submit(&mut self, question: String, cx: &mut Context<Self>) {
        let text: String = question.trim().chars().take(400).collect();
        let Some(help) = self.help.as_mut() else { return };
        if text.is_empty() || help.busy || help.pending.is_some() {
            return;
        }
        help.input.update(cx, |input, cx| input.clear(cx));
        match read_adult() {
            None => help.pending = Some(text),
            Some(adult) => self.help_ask(text, adult, cx),
        }
        cx.notify();
    }

    fn help_answer_age(&mut self, adult: bool, cx: &mut Context<Self>) {
        save_adult(adult);
        let Some(question) = self.help.as_mut().and_then(|h| h.pending.take()) else { return };
        self.help_ask(question, adult, cx);
    }

    /// ask(): the last six good turns go along as history; the answer lists only the sections it cites.
    fn help_ask(&mut self, question: String, adult: bool, cx: &mut Context<Self>) {
        let Some(help) = self.help.as_mut() else { return };
        let history: Vec<Value> = help
            .turns
            .iter()
            .filter(|turn| !turn.error && !turn.text.is_empty())
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|turn| json!({ "role": if turn.user { "user" } else { "model" }, "text": turn.text }))
            .collect();
        help.turns.push(Turn { user: true, text: question.clone(), sources: Vec::new(), notice: None, error: false });
        help.busy = true;
        cx.notify();
        let client = self.client.clone();
        let body = json!({ "question": question, "lang": lang(), "history": history, "adult": adult });
        cx.spawn(async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { client.settings_post("/api/ai/help", body) }).await;
            this.update(cx, |this, cx| {
                let Some(help) = this.help.as_mut() else { return };
                help.busy = false;
                let turn = match reply {
                    Ok(data) => {
                        let answer = data["answer"].as_str().unwrap_or("").to_string();
                        let mut sources: Vec<Source> = data["sources"]
                            .as_array()
                            .map(|list| {
                                list.iter()
                                    .map(|s| Source {
                                        n: s["n"].as_u64().unwrap_or(0),
                                        chapter: s["chapter"].as_str().unwrap_or("").into(),
                                        icon: s["icon"].as_str().unwrap_or("").into(),
                                        section: s["section"].as_str().unwrap_or("").into(),
                                        href: format!("{HELP_SITE}{}", s["href"].as_str().unwrap_or("")),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        if !answer.is_empty() {
                            sources.retain(|s| answer.contains(&format!("[{}]", s.n)));
                        }
                        let notice = if answer.is_empty() { data["notice"].as_str().map(str::to_string) } else { None };
                        Turn { user: false, text: answer, sources, notice, error: false }
                    }
                    Err(e) => {
                        crate::trace(format!("help: {e:#}"));
                        Turn { user: false, text: String::new(), sources: Vec::new(), notice: Some(copy().failed.into()), error: true }
                    }
                };
                help.turns.push(turn);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_help(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let help = self.help.as_ref()?;
        let c = copy();
        let ink: Hsla = Theme::ink().into();
        let muted: Hsla = Theme::muted().into();
        let line: Hsla = Theme::line().into();
        let accent: Hsla = Theme::lavender().into();
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let label = |text: String| {
            div().mb(px(8.)).text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::EXTRA_BOLD).text_color(muted).child(crate::i18n::Upper::upper(&text))
        };
        let primary = |id: &'static str, text: &'static str, height: f32, size: f32, pad: f32, enabled: bool| {
            div()
                .id(id)
                .flex_none()
                .h(px(height))
                .px(px(pad))
                .rounded(px(if height > 40. { 12. } else { 10. }))
                .bg(accent)
                .flex()
                .items_center()
                .text_size(px(size))
                .font_weight(FontWeight::BOLD)
                .text_color(gpui::white())
                .when(!enabled, |d| d.opacity(0.55))
                .when(enabled, |d| d.cursor_pointer())
                .child(text)
        };

        // The conversation so far (`.hask-log`, at most 38% of the window tall).
        let has_log = !help.turns.is_empty() || help.pending.is_some() || help.busy;
        let mut log = div().id("help-log").mt(px(14.)).max_h(px(vh * 0.38)).overflow_y_scroll().flex().flex_col().gap(px(12.));
        let question = |text: String| {
            div().flex().justify_end().child(div()
                .max_w(gpui::relative(0.85))
                .px(px(12.))
                .py(px(8.))
                .bg(accent)
                .text_color(gpui::white())
                .rounded_tl(px(14.))
                .rounded_tr(px(14.))
                .rounded_br(px(4.))
                .rounded_bl(px(14.))
                .child(text))
        };
        for (i, turn) in help.turns.iter().enumerate() {
            if turn.user {
                log = log.child(question(turn.text.clone()));
                continue;
            }
            let mut a = div().max_w_full().flex().flex_col();
            a = if turn.text.is_empty() {
                a.child(div().text_size(px(14.)).text_color(if turn.error { gpui::rgb(0xd14343).into() } else { muted }).child(turn.notice.clone().unwrap_or_default()))
            } else {
                a.child(answer(&turn.text, &turn.sources))
            };
            if !turn.sources.is_empty() {
                a = a.child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(muted).child(crate::i18n::Upper::upper(c.from_guide)))
                        .children(turn.sources.iter().enumerate().map(|(j, s)| {
                            let href = s.href.clone();
                            div()
                                .id(SharedString::from(format!("help-source-{i}-{j}")))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .px(px(10.))
                                .py(px(6.))
                                .rounded(px(10.))
                                .border_1()
                                .border_color(line)
                                .bg(accent.opacity(0.04))
                                .text_size(px(14.))
                                .text_color(ink)
                                .cursor_pointer()
                                .hover(move |st| st.border_color(accent))
                                .child(div().min_w(px(12.)).text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(accent).child(s.n.to_string()))
                                .child(s.icon.clone())
                                .child(div().child(if s.section != s.chapter { format!("{} · {}", s.section, s.chapter) } else { s.section.clone() }))
                                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&href)))
                        })),
                );
            }
            log = log.child(a);
        }
        if let Some(pending) = help.pending.clone() {
            log = log.child(question(pending)).child(
                div()
                    .p(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(line)
                    .text_size(px(14.))
                    .text_color(ink)
                    .child(c.age_question)
                    .child(
                        div()
                            .mt(px(10.))
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(primary("help-age-yes", c.age_yes, 36., 14., 14., true).on_click(cx.listener(|this, _, _, cx| this.help_answer_age(true, cx))))
                            .child(
                                div()
                                    .id("help-age-no")
                                    .h(px(36.))
                                    .px(px(12.))
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(line)
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .cursor_pointer()
                                    .child(c.age_no)
                                    .on_click(cx.listener(|this, _, _, cx| this.help_answer_age(false, cx))),
                            ),
                    ),
            );
        }
        if help.busy {
            log = log.child(div().text_size(px(14.)).text_color(muted).child(c.thinking));
        }

        let focused = gpui::Focusable::focus_handle(&help.input, cx).is_focused(window);
        let ready = !help.busy && help.pending.is_none() && !help.input.read(cx).text().trim().is_empty();
        let ask = div()
            .child(label(t("help.ask")))
            .child(div().text_size(px(14.)).text_color(muted).child(c.lead))
            .when(has_log, |d| d.child(log))
            // `.hask-form`
            .child(
                div()
                    .mt(px(14.))
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(44.))
                            .px(px(14.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(line)
                            // `.hask-input:focus`: a 2px accent outline 1px outside, the border hidden.
                            .when(focused, |d| d.border_color(gpui::transparent_black()).shadow(vec![
                                gpui::BoxShadow { color: Theme::paper().into(), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(1.) },
                                gpui::BoxShadow { color: accent, offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(3.) },
                            ]))
                            .bg(Theme::paper())
                            .flex()
                            .items_center()
                            .child(help.input.clone()),
                    )
                    .child(primary("help-send", c.send, 44., 15., 18., ready).on_click(cx.listener(|this, _, _, cx| {
                        let text = this.help.as_ref().map(|h| h.input.read(cx).text()).unwrap_or_default();
                        this.help_submit(text, cx);
                    }))),
            )
            .map(|d| {
                if help.turns.is_empty() && help.pending.is_none() {
                    // `.hask-chips`: the examples ask themselves.
                    d.child(div().mt(px(10.)).flex().flex_wrap().gap(px(6.)).children(c.examples.iter().enumerate().map(|(i, example)| {
                        let example = *example;
                        div()
                            .id(SharedString::from(format!("help-chip-{i}")))
                            .px(px(12.))
                            .py(px(5.))
                            .rounded_full()
                            .border_1()
                            .border_color(line)
                            .text_size(px(13.5))
                            .text_color(ink)
                            .cursor_pointer()
                            .hover(move |s| s.border_color(accent))
                            .child(example)
                            .on_click(cx.listener(move |this, _, _, cx| this.help_submit(example.to_string(), cx)))
                    })))
                } else {
                    let adult = read_adult() == Some(true);
                    d.child(
                        div()
                            .mt(px(10.))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(12.))
                            .text_color(muted)
                            .when(adult, |d| d.child(c.fine))
                            .child(
                                div()
                                    .id("help-clear")
                                    .text_size(px(13.))
                                    .underline()
                                    .cursor_pointer()
                                    .child(c.clear)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(help) = this.help.as_mut().filter(|h| !h.busy) {
                                            help.turns.clear();
                                            cx.notify();
                                        }
                                    })),
                            ),
                    )
                }
            });

        // `.help-dlg-chapters`: auto-fill columns at least 180px wide, 6px apart.
        let inner = vw.min(680.) - 40. - 2. - 40.;
        let columns = ((inner + 6.) / 186.).floor().max(1.);
        let cell = (inner - 6. * (columns - 1.)) / columns;
        let toc = if lang() == "tr" { TOC_TR } else { TOC_EN };
        let chapters = div().child(label(t("help.chapters"))).child(div().flex().flex_wrap().gap(px(6.)).children(toc.iter().map(|(slug, title, glyph)| {
            let url = help_url(Some(slug));
            div()
                .id(SharedString::from(format!("help-chapter-{slug}")))
                .w(px(cell))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(10.))
                .border_1()
                .border_color(line)
                .text_size(px(14.))
                .line_height(px(17.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .cursor_pointer()
                .hover(move |s| s.border_color(accent).bg(accent.opacity(0.08)))
                .child(div().flex_none().child(*glyph))
                .child(div().flex_1().min_w_0().child(*title))
                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
        })));

        let action = |id: &'static str, glyph: &'static str, text: String| {
            div()
                .id(id)
                .h(px(36.))
                .px(px(12.))
                .rounded(px(10.))
                .border_1()
                .border_color(line)
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .cursor_pointer()
                .hover(move |s| s.border_color(accent))
                .child(ui::icon(glyph, 15., ink))
                .child(text)
        };
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(action("help-guide", "external-link", t("help.openGuide")).on_click(cx.listener(|_, _, _, cx| cx.open_url(&help_url(None)))))
            .child(action("help-tour", "graduation-cap", t("help.tour")).on_click(cx.listener(|this, _, _, cx| {
                this.close_help(cx);
                this.open_tutorial(cx);
            })))
            .child(action("help-shortcuts", "keyboard", t("help.shortcuts")).on_click(cx.listener(|this, _, _, cx| {
                this.close_help(cx);
                this.shortcuts_open = true;
                cx.notify();
            })));

        Some(
            div()
                .id("help-backdrop")
                .absolute()
                .inset_0()
                .p(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::hsla(0., 0., 0., 0.6))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| this.close_help(cx)))
                .child(
                    div()
                        .id("help-dialog")
                        .w(px(640.))
                        .max_w_full()
                        .max_h(px(vh - 40.))
                        .flex()
                        .flex_col()
                        .bg(Theme::paper())
                        .text_color(ink)
                        .border_1()
                        .border_color(line)
                        .rounded(px(16.))
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.6), offset: gpui::point(px(0.), px(24.)), blur_radius: px(60.), spread_radius: px(-20.) }])
                        .overflow_hidden()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.))
                                .px(px(20.))
                                .py(px(16.))
                                .border_b_1()
                                .border_color(line)
                                .bg(Theme::panel())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .text_size(px(17.))
                                        .font_weight(FontWeight::EXTRA_BOLD)
                                        .child(ui::icon("book-open", 18., ink))
                                        .child(t("help.title")),
                                )
                                .child(
                                    div()
                                        .id("help-close")
                                        .size(px(32.))
                                        .rounded(px(8.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(ink.opacity(0.08)))
                                        .tooltip(ui::tooltip(t("common.close")))
                                        .child(ui::icon("x", 18., muted))
                                        .on_click(cx.listener(|this, _, _, cx| this.close_help(cx))),
                                ),
                        )
                        .child(
                            div()
                                .id("help-body")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .pt(px(18.))
                                .px(px(20.))
                                .pb(px(20.))
                                .flex()
                                .flex_col()
                                .gap(px(22.))
                                .text_size(px(15.))
                                .line_height(px(23.25))
                                .child(ask)
                                .child(chapters)
                                .child(actions),
                        ),
                )
                .into_any_element(),
        )
    }
}
