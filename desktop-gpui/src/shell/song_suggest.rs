//! Song suggestions after /play and /playnext (hooks/chat-shell/use-song-suggest.ts, the song-suggest
//! menu in chat/shell/composer.tsx): while a song name is typed, up to 10 songs the music bot already
//! has are listed above the composer. Up / Down move, Tab or Enter fills in the exact name, Esc closes.
//! Only a nicety: when the server has no answer the list simply stays away.

use std::time::Duration;

use gpui::{Context, FontWeight, Hsla, SharedString, div, prelude::*, px};

use super::Shell;
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui;

#[derive(Default)]
pub(super) struct SongSuggest {
    /// What the server last answered.
    found: Vec<String>,
    /// The highlighted row (taken modulo the list).
    index: usize,
    /// The query whose list was closed with Esc.
    dismissed: Option<String>,
    /// The query the last answer was asked for, and a counter that cancels older timers.
    asked: String,
    seq: u64,
}

/// `/play some na…`: the command and the text after it, while the box is one line.
fn split(text: &str) -> Option<(String, String)> {
    if text.contains('\n') || !text.starts_with('/') {
        return None;
    }
    let rest = &text[1..];
    let end = rest.find(char::is_whitespace)?;
    let command = rest[..end].to_lowercase();
    if command != "play" && command != "playnext" {
        return None;
    }
    // `\s+(.*)$`: the text after the first run of whitespace, trimmed like the web's `query`.
    Some((command, rest[end..].trim().to_string()))
}

/// Links go straight to the bot; nothing on disk to suggest.
fn searchable(query: &str) -> bool {
    let low = query.to_lowercase();
    query.chars().count() >= 2 && !low.starts_with("http:") && !low.starts_with("https:") && !low.starts_with("spotify:")
}

impl Shell {
    /// `enabled`: a server channel with the music module on.
    fn song_enabled(&self) -> bool {
        if self.home {
            return false;
        }
        let off = self.disabled_command_modules();
        !off.contains("music") && !off.contains("music-bot")
    }

    /// The songs listed for this text: older answers stay up while typing on, but only those that still match.
    fn song_songs(&self, text: &str) -> Vec<String> {
        if !self.song_enabled() {
            return Vec::new();
        }
        let Some((_, query)) = split(text) else { return Vec::new() };
        if !searchable(&query) {
            return Vec::new();
        }
        let needle = query.to_lowercase();
        self.song.found.iter().filter(|name| name.to_lowercase().contains(&needle)).cloned().collect()
    }

    pub(super) fn song_active(&self, text: &str) -> bool {
        let Some((_, query)) = split(text) else { return false };
        if !self.song_enabled() {
            return false;
        }
        let songs = self.song_songs(text);
        let picked = songs.iter().any(|name| name.to_lowercase() == query.to_lowercase());
        !songs.is_empty() && !picked && self.song.dismissed.as_deref() != Some(query.as_str())
    }

    /// After every change to the box: ask for songs once the typing settles (180 ms).
    pub(super) fn song_changed(&mut self, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value();
        let Some((_, query)) = split(&text) else { return };
        if !self.song_enabled() || !searchable(&query) || query == self.song.asked {
            return;
        }
        // HOFFLE_DEV_SONGS=a|b|c stands in for the server's answer in tests.
        if let Ok(list) = std::env::var("HOFFLE_DEV_SONGS") {
            self.song.found = list.split('|').map(str::to_string).collect();
            let active = self.slash_active(&text) || self.song_active(&text);
            self.composer.update(cx, |c, _| c.set_intercept(active));
            cx.notify();
            return;
        }
        self.song.asked = query.clone();
        self.song.seq += 1;
        let seq = self.song.seq;
        let client = self.client.clone();
        let query = query.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(180)).await;
            if this.update(cx, |this, _| this.song.seq != seq).unwrap_or(true) {
                return;
            }
            let reply = cx.background_executor().spawn(async move { client.music_suggest(&query) }).await;
            this.update(cx, |this, cx| {
                if this.song.seq != seq {
                    return;
                }
                let Ok(reply) = reply else { return };
                this.song.found = reply["songs"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
                this.song.index = 0;
                let text = this.composer.read(cx).value();
                let active = this.slash_active(&text) || this.song_active(&text);
                this.composer.update(cx, |c, _| c.set_intercept(active));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The highlighted row (pickHighlighted).
    pub(super) fn song_index_now(&self) -> usize {
        self.song.index
    }

    pub(super) fn song_move(&mut self, by: i32, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value();
        let n = self.song_songs(&text).len() as i32;
        if n > 0 {
            let at = (self.song.index as i32).rem_euclid(n);
            self.song.index = (at + by).rem_euclid(n) as usize;
            cx.notify();
        }
    }

    /// pick(name): the box becomes `/<command> <name>`.
    pub(super) fn song_pick(&mut self, index: usize, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value();
        let Some((command, _)) = split(&text) else { return };
        let songs = self.song_songs(&text);
        let Some(name) = songs.get(index % songs.len().max(1)).cloned() else { return };
        self.composer.update(cx, |c, cx| c.set_value(format!("/{command} {name}"), cx));
        self.on_composer_changed(cx);
    }

    /// Esc: closes the list for this query. True when there was one to close.
    pub(super) fn song_dismiss(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self.composer.read(cx).value();
        if !self.song_active(&text) {
            return false;
        }
        self.song.dismissed = split(&text).map(|(_, q)| q);
        self.on_composer_changed(cx);
        true
    }

    /// `.mention-menu.song-suggest-menu`: the list above the composer.
    pub(super) fn render_song_suggest(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let text = self.composer.read(cx).value();
        if !self.song_active(&text) {
            return None;
        }
        let songs = self.song_songs(&text);
        let highlighted = self.song.index % songs.len().max(1);
        let lav: Hsla = Theme::lavender_soft().into();
        let mut menu = div()
            .id("song-suggest-menu")
            .flex_none()
            .mb(px(8.))
            .max_h(px(240.))
            .overflow_y_scroll()
            .rounded(px(12.))
            .bg(Theme::paper())
            .border_1()
            .border_color(Theme::line())
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.18), offset: gpui::point(px(0.), px(12.)), blur_radius: px(40.), spread_radius: px(0.) }])
            .flex()
            .flex_col()
            .child(div().flex_none().pt(px(8.)).px(px(12.)).pb(px(4.)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(Theme::muted()).child(t("composer.songSuggest.title")));
        for (index, name) in songs.into_iter().enumerate() {
            let active = index == highlighted;
            menu = menu.child(
                div()
                    .id(SharedString::from(format!("song-{index}")))
                    .flex_none()
                    .w_full()
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(lav))
                    .text_color(Theme::ink())
                    .child(ui::icon("music", 16., Theme::muted()))
                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().font_weight(FontWeight::SEMIBOLD).text_size(px(16.)).line_height(px(24.)).child(name))
                    .when(active, |d| d.child(div().flex_none().max_w(gpui::relative(0.55)).overflow_hidden().whitespace_nowrap().text_size(px(12.)).line_height(px(18.)).text_color(Theme::muted()).child(t("composer.songSuggest.hint"))))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered && this.song.index != index {
                            this.song.index = index;
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.song_pick(index, cx);
                    })),
            );
        }
        Some(menu.into_any_element())
    }
}
