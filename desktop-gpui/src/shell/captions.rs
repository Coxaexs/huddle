//! Live captions in a call (hooks/use-live-captions.ts, components/live-captions.tsx): the lines
//! others share arrive over the hub ("caption"), one per speaker, the newest four kept, each gone
//! seven seconds after its speaker last said anything; shown over the stage when "Show captions" is
//! on (remembered on this computer). "Caption my voice" listens to the microphone with macOS's speech
//! recognizer (src/speech.rs) while you are in a room and unmuted, and shares the lines the same way
//! the web's Chrome path does: a hub `caption` at most every 450 ms while unfinished, the last 220
//! characters, and your own line shown to you as "You".

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb, rgba};
use serde_json::Value;

use std::sync::{Arc, Mutex};

use serde_json::json;

use super::Shell;
use crate::speech::{Captioner, Event, Failure};

/// INTERIM_EVERY_MS.
const INTERIM_EVERY: Duration = Duration::from_millis(450);

/// LINE_TTL_MS.
const LINE_TTL: Duration = Duration::from_millis(7000);

struct Line {
    connection: String,
    name: String,
    text: String,
    final_: bool,
    at: Instant,
}

pub(super) struct Captions {
    pub showing: bool,
    lines: Vec<Line>,
    /// "Caption my voice" is on.
    pub sharing: bool,
    listener: Option<Captioner>,
    /// What the recognizer heard (it reports on its own threads) and the permission answer.
    heard: Arc<Mutex<Vec<(String, bool)>>>,
    failed: Arc<Mutex<Option<Failure>>>,
    permission: Arc<Mutex<Option<bool>>>,
    allowed: bool,
    last_interim: Option<Instant>,
    /// Bumped to end the polling loop.
    run: u64,
}

impl Default for Captions {
    fn default() -> Self {
        Self {
            showing: load_showing(),
            lines: Vec::new(),
            sharing: false,
            listener: None,
            heard: Arc::default(),
            failed: Arc::default(),
            permission: Arc::default(),
            allowed: false,
            last_interim: None,
            run: 0,
        }
    }
}

/// The recognizer's locale for the app's language (the web gives the browser its own).
fn speech_locale() -> &'static str {
    match crate::i18n::locale() {
        "tr" => "tr-TR",
        "de" => "de-DE",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "nl" => "nl-NL",
        "pt-BR" => "pt-BR",
        _ => "en-US",
    }
}

fn show_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("captions-show"))
}

fn load_showing() -> bool {
    // HOFFLE_DEV_CAPTIONS_SHOW=1 (tests): showing, without touching the saved setting.
    if std::env::var_os("HOFFLE_DEV_CAPTIONS_SHOW").is_some() {
        return true;
    }
    show_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|v| v.trim() == "1")
}

impl Shell {
    /// Hub "caption": someone's line in the room you are in.
    pub(super) fn on_caption(&mut self, value: &Value, cx: &mut Context<Self>) {
        let room = self.call.as_ref().map(|c| c.channel_id.clone()).or_else(|| std::env::var_os("HOFFLE_DEV_STAGE_ONLY").and(self.stage.as_ref().map(|s| s.channel_id.clone())));
        if room.is_none() || value.get("channelId").and_then(Value::as_str) != room.as_deref() {
            return;
        }
        let s = |k: &str| value.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let line = Line { connection: s("connectionId"), name: s("displayName"), text: s("text"), final_: value.get("final").and_then(Value::as_bool).unwrap_or(false), at: Instant::now() };
        let lines = &mut self.captions.lines;
        lines.retain(|l| l.connection != line.connection && l.at.elapsed() < LINE_TTL);
        lines.push(line);
        let extra = lines.len().saturating_sub(4);
        lines.drain(..extra);
        cx.notify();
    }

    /// Once a second: old lines fade out; leaving the room clears the board.
    pub(super) fn captions_tick(&mut self, cx: &mut Context<Self>) {
        let before = self.captions.lines.len();
        if self.call.is_none() && std::env::var_os("HOFFLE_DEV_STAGE_ONLY").is_none() {
            self.captions.lines.clear();
        }
        self.captions.lines.retain(|l| l.at.elapsed() < LINE_TTL);
        if self.captions.lines.len() != before {
            cx.notify();
        }
    }

    /// toggleSharing(): "Caption my voice" on or off; on also shows the captions.
    pub(super) fn toggle_captions_sharing(&mut self, cx: &mut Context<Self>) {
        if self.captions.sharing {
            self.stop_captioning();
            cx.notify();
            return;
        }
        self.captions.sharing = true;
        if !self.captions.showing {
            self.toggle_captions(cx);
        }
        self.captions.run += 1;
        let run = self.captions.run;
        *self.captions.permission.lock().unwrap() = None;
        let answer = self.captions.permission.clone();
        crate::speech::ask_permission(move |ok| *answer.lock().unwrap() = Some(ok));
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let go = this.update(cx, |this, cx| this.captions_poll(run, cx)).unwrap_or(false);
                if !go {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn stop_captioning(&mut self) {
        self.captions.sharing = false;
        self.captions.allowed = false;
        self.captions.run += 1;
        if let Some(mut listener) = self.captions.listener.take() {
            listener.stop();
        }
        self.captions.heard.lock().unwrap().clear();
    }

    /// While sharing: starts and stops the recognizer with the room and the mic, and sends what it heard.
    fn captions_poll(&mut self, run: u64, cx: &mut Context<Self>) -> bool {
        if run != self.captions.run || !self.captions.sharing {
            return false;
        }
        let fail = |this: &mut Self, message: &str, cx: &mut Context<Self>| {
            this.stop_captioning();
            this.set_notice(message.to_string(), cx);
            cx.notify();
        };
        let answered = self.captions.permission.lock().unwrap().take();
        if let Some(answer) = answered {
            if answer {
                self.captions.allowed = true;
            } else {
                fail(self, "Captions need microphone access for speech recognition.", cx);
                return false;
            }
        }
        // Leaving the room stops sharing; the mic muted only pauses it.
        if self.call.is_none() && std::env::var_os("HOFFLE_DEV_STAGE_ONLY").is_none() && self.captions.allowed {
            self.stop_captioning();
            cx.notify();
            return false;
        }
        let listening = self.captions.allowed && !self.muted && self.call.is_some();
        if listening && self.captions.listener.is_none() {
            let (heard, failed) = (self.captions.heard.clone(), self.captions.failed.clone());
            match Captioner::start(speech_locale(), move |event| match event {
                Event::Text(text, is_final) => heard.lock().unwrap().push((text, is_final)),
                Event::Fatal(why) => *failed.lock().unwrap() = Some(why),
            }) {
                Ok(listener) => self.captions.listener = Some(listener),
                Err(Failure::LanguageNotSupported) => {
                    fail(self, "Your computer cannot caption this language.", cx);
                    return false;
                }
                Err(Failure::NotAllowed) => {
                    fail(self, "Captions need microphone access for speech recognition.", cx);
                    return false;
                }
            }
        } else if !listening && let Some(mut listener) = self.captions.listener.take() {
            listener.stop();
            self.captions.heard.lock().unwrap().clear();
        }
        let failure = self.captions.failed.lock().unwrap().take();
        if let Some(why) = failure {
            fail(self, if why == Failure::LanguageNotSupported { "Your computer cannot caption this language." } else { "Captions need microphone access for speech recognition." }, cx);
            return false;
        }
        let heard: Vec<(String, bool)> = std::mem::take(&mut *self.captions.heard.lock().unwrap());
        for (text, is_final) in heard {
            self.emit_caption(text, is_final, cx);
        }
        true
    }

    /// emit(): an unfinished line goes out at most every 450 ms; long ones keep their last 220 characters.
    fn emit_caption(&mut self, text: String, is_final: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        if !is_final && self.captions.last_interim.is_some_and(|t| now.duration_since(t) < INTERIM_EVERY) {
            return;
        }
        if !is_final {
            self.captions.last_interim = Some(now);
        }
        let count = text.chars().count();
        let clipped = if count > 220 { format!("…{}", text.chars().skip(count - 220).collect::<String>()) } else { text };
        self.hub.send(json!({ "t": "caption", "text": clipped, "final": is_final }));
        let lines = &mut self.captions.lines;
        lines.retain(|l| l.connection != "self" && l.at.elapsed() < LINE_TTL);
        lines.push(Line { connection: "self".into(), name: "You".into(), text: clipped, final_: is_final, at: now });
        let extra = lines.len().saturating_sub(4);
        lines.drain(..extra);
        cx.notify();
    }

    pub(super) fn toggle_captions(&mut self, cx: &mut Context<Self>) {
        self.captions.showing = !self.captions.showing;
        if let Some(path) = show_path() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(path, if self.captions.showing { "1" } else { "0" });
        }
        cx.notify();
    }

    /// `.live-captions`: centred over the stage, 96px up from its bottom.
    pub(super) fn render_captions(&self, width: f32) -> Option<AnyElement> {
        if !self.captions.showing || self.captions.lines.is_empty() {
            return None;
        }
        let mut column = div().w(px((width - 32.).min(760.))).flex().flex_col().gap(px(4.));
        for line in &self.captions.lines {
            column = column.child(
                div()
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(10.))
                    .bg(rgba(0x000000b8))
                    .text_color(gpui::white())
                    .text_size(px(16.))
                    .line_height(px(21.6))
                    .text_center()
                    .when(!line.final_, |d| d.opacity(0.85))
                    .child(
                        gpui::StyledText::new(format!("{}\u{00A0}\u{2002}{}", line.name, line.text)).with_highlights(vec![(
                            0..line.name.len(),
                            gpui::HighlightStyle { color: Some(rgb(0xc4b5fd).into()), font_weight: Some(FontWeight::BOLD), ..Default::default() },
                        )]),
                    ),
            );
        }
        Some(div().absolute().left_0().right_0().bottom(px(96.)).flex().justify_center().child(column).into_any_element())
    }
}
