//! The D&D session recording UI on the voice stage (components/recording-director.tsx): the banner
//! under the room's header (idle "Record D&D session", live / paused / finished states), the consent
//! prompt, the setup form, the director's panel, the character presentation editor and the
//! summary. State arrives over the hub (`recording-state`, `-consent`, `-scene`); the calls are
//! POST /api/recordings and /api/recordings/presentation. Shown when /api/features says
//! `recordSessions`, controlled by RECORD_SESSIONS (or the server's configured DM role).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AnyElement, Focusable, Context, Entity, FontWeight, Hsla, SharedString, Stateful, Subscription, Window, div, prelude::*, px, rgb, rgba};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{Upper, t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::textarea::TextArea;
use crate::theme::{Theme, mix};
use crate::ui;

/// Permission.RECORD_SESSIONS (lib/permissions.ts).
const RECORD_SESSIONS: u64 = 1 << 4;

const MODAL_BG: u32 = 0x202027;
const FIELD_BG: u32 = 0x15151a;
const INK: u32 = 0xf5f3f7;
const DIRECTOR_INK: u32 = 0xf6f3f7;
const DANGER_BG: u32 = 0x8f303a;
const PANEL_DIM: u32 = 0xaaa6b2;
const CARD_DARK: u32 = 0x17171d;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct RecConsent {
    pub user_id: String,
    pub display_name: String,
    pub decision: String,
}

/// RecordingState (lib/protocol.ts): what every participant of the room may see.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct RecState {
    pub id: String,
    pub channel_id: String,
    pub title: String,
    pub status: String,
    pub scene: String,
    pub retention_days: f64,
    pub automatic_direction: bool,
    pub locked_speaker_id: Option<String>,
    pub started_at: Option<String>,
    pub updated_at: String,
    pub elapsed_ms: f64,
    pub recorder_healthy: bool,
    pub estimated_bytes: Option<f64>,
    pub disk_free_bytes: Option<f64>,
    pub error: Option<String>,
    pub consents: Vec<RecConsent>,
}

impl RecState {
    fn finished(&self) -> bool {
        matches!(self.status.as_str(), "completed" | "failed" | "cancelled")
    }

    /// `red`: the banner is live.
    fn red(&self) -> bool {
        matches!(self.status.as_str(), "countdown" | "recording")
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Pres {
    user_id: String,
    character_name: String,
    class_name: Option<String>,
    level: Option<f64>,
    accent_color: String,
    player_name: Option<String>,
    public_card: Vec<Field>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Field {
    label: String,
    value: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Output {
    kind: String,
    filename: String,
    bytes: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Diagnostic {
    level: String,
    code: String,
    message: String,
}

#[derive(Clone, Debug, Default)]
struct Summary {
    outputs: Vec<Output>,
    diagnostics: Vec<Diagnostic>,
    events: usize,
}

/// One editable line of the director's timeline.
struct TlRow {
    id: String,
    kind: String,
    at_ms: f64,
    /// payload.name: only what was typed (or came from the server).
    name_edit: Option<String>,
    automatic: bool,
    time: Entity<TextInput>,
    name: Entity<TextInput>,
    time_focus: Cell<bool>,
    name_focus: Cell<bool>,
    _subs: Vec<Subscription>,
}

pub(super) struct Setup {
    title: Entity<TextInput>,
    campaign: Entity<TextInput>,
    episode: Entity<TextInput>,
    retention: Entity<TextInput>,
    resolution: String,
    frame_rate: String,
    theme: String,
    separate_audio: bool,
    selected: HashSet<String>,
    people_key: String,
    _subs: Vec<Subscription>,
}

/// The character presentation editor's fields (they keep their values between openings).
struct CharEd {
    name: Entity<TextInput>,
    class: Entity<TextInput>,
    level: Entity<TextInput>,
    card: Entity<TextArea>,
    reveal_title: Entity<TextInput>,
    reveal_fields: Entity<TextArea>,
    _subs: Vec<Subscription>,
}

pub(super) struct RecUi {
    /// The room's recording by channel (hub `recordings` / `recording-state`).
    states: HashMap<String, RecState>,
    setup: Option<Setup>,
    director_open: bool,
    busy: bool,
    open_select: Option<&'static str>,
    presentations: Vec<Pres>,
    pres_for: Option<String>,
    reveal_user: String,
    reveal_mode: String,
    timeline: Vec<TlRow>,
    tl_for: Option<String>,
    summary: Option<Summary>,
    summary_open: bool,
    summary_key: Option<String>,
    char_open: bool,
    char_ed: Option<CharEd>,
    /// mine: name, class, level, card text; kept until the editor exists.
    prefill: Option<(String, String, String, String)>,
    accent: String,
    show_player: bool,
    portrait: Option<(String, String)>,
    artwork: Option<(String, String)>,
    dismissed: Option<String>,
    /// The status last heard, for the start / stop tones (None: not looked at yet).
    tone: Option<Option<String>>,
    ticking: bool,
    /// Servers whose DM role was asked: server → whether I hold their configured DM role.
    dm_role: HashMap<String, bool>,
    dm_asked: HashSet<String>,
    /// /record asked for the form (opened on the next frame, which has a window).
    pub want_setup: bool,
}

impl Default for RecUi {
    fn default() -> Self {
        Self {
            states: HashMap::new(),
            setup: None,
            director_open: false,
            busy: false,
            open_select: None,
            presentations: Vec::new(),
            pres_for: None,
            reveal_user: String::new(),
            reveal_mode: "compact".into(),
            timeline: Vec::new(),
            tl_for: None,
            summary: None,
            summary_open: false,
            summary_key: None,
            char_open: false,
            char_ed: None,
            prefill: None,
            accent: "#ffd67c".into(),
            show_player: false,
            portrait: None,
            artwork: None,
            dismissed: dismissed_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            tone: None,
            ticking: false,
            dm_role: HashMap::new(),
            dm_asked: HashSet::new(),
            want_setup: false,
        }
    }
}

/// localStorage "hoffle-rec-dismissed".
fn dismissed_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("rec-dismissed"))
}

fn format_time(ms: f64) -> String {
    let seconds = (ms / 1000.).floor().max(0.) as u64;
    format!("{:02}:{:02}:{:02}", seconds / 3600, (seconds % 3600) / 60, seconds % 60)
}

fn format_bytes(bytes: Option<f64>) -> String {
    let Some(b) = bytes else { return "unknown".into() };
    if b < 1024f64.powi(2) {
        format!("{} KB", (b / 1024.).round())
    } else if b < 1024f64.powi(3) {
        format!("{:.1} MB", b / 1024f64.powi(2))
    } else {
        format!("{:.1} GB", b / 1024f64.powi(3))
    }
}

/// playRecordTone: three rising notes to start, two falling to stop, as a WAV.
fn tone_wav(start: bool) -> Vec<u8> {
    let notes: &[f64] = if start { &[440., 660., 880.] } else { &[660., 440.] };
    let rate = 22050.;
    let total = notes.len() as f64 * 0.13 + 0.12;
    let count = (total * rate) as usize;
    let mut pcm: Vec<u8> = Vec::with_capacity(count * 2);
    for n in 0..count {
        let time = n as f64 / rate;
        let mut sample = 0.;
        for (i, freq) in notes.iter().enumerate() {
            let t0 = i as f64 * 0.13;
            if time < t0 || time > t0 + 0.12 {
                continue;
            }
            let local = time - t0;
            let gain = if local < 0.015 { 0.0001 * (0.12f64 / 0.0001).powf(local / 0.015) } else if local < 0.11 { 0.12 * (0.0001f64 / 0.12).powf((local - 0.015) / 0.095) } else { 0.0001 };
            sample += (2. * std::f64::consts::PI * freq * time).sin() * gain;
        }
        pcm.extend_from_slice(&((sample * 32767.) as i16).to_le_bytes());
    }
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&(rate as u32).to_le_bytes());
    wav.extend_from_slice(&(rate as u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    wav.extend_from_slice(&pcm);
    wav
}

fn play_tone(start: bool) {
    // Test runs (HOFFLE_DEV_MUTED) make no sound.
    if std::env::var_os("HOFFLE_DEV_MUTED").is_some() {
        return;
    }
    crate::sounds::play_clip(tone_wav(start), "wav");
}

/// fieldsFromText: "Label: value" lines.
fn fields_from_text(text: &str) -> Vec<Value> {
    text.split('\n')
        .filter_map(|line| {
            let (label, rest) = line.split_once(':').unwrap_or((line, ""));
            let (label, value) = (label.trim(), rest.trim());
            (!label.is_empty() && !value.is_empty()).then(|| json!({ "label": label, "value": value }))
        })
        .collect()
}

fn white(alpha: f32) -> Hsla {
    Hsla::from(gpui::white()).opacity(alpha)
}

fn input_look() -> Look {
    Look { size: 16., line_height: 24., height: 24., color: rgb(INK).into(), placeholder: Hsla::from(rgb(INK)).opacity(0.4) }
}

/// A plain `button` of this feature: no box of its own, icon and text 6px apart.
fn plain(id: impl Into<gpui::ElementId>, color: impl Into<Hsla>) -> Stateful<gpui::Div> {
    div().id(id).flex().flex_none().items_center().gap(px(6.)).h(px(24.)).text_size(px(16.)).line_height(px(24.)).text_color(color).cursor_pointer()
}

/// `.recording-setup` text field: 44px, 9px 10px padding, 8px radius.
fn field(input: &Entity<TextInput>, bg: u32) -> gpui::Div {
    div().h(px(44.)).px(px(10.)).rounded(px(8.)).bg(rgb(bg)).border_1().border_color(white(0.13)).flex().items_center().child(div().flex_1().min_w_0().child(input.clone()))
}

/// A checkbox the way Chrome draws it on a dark page (13px).
fn checkbox(id: impl Into<gpui::ElementId>, on: bool) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(13.))
        .rounded(px(2.))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(if on { rgb(0x99c8ff).into() } else { white(0.55) })
        .bg(if on { rgb(0x99c8ff) } else { rgb(FIELD_BG) })
        .cursor_pointer()
        .when(on, |d| d.child(ui::icon("check", 11., rgb(0x101010))))
}

/// `.eyebrow`: 9px, 800, spaced, purple.
fn eyebrow(window: &Window, text: &str) -> gpui::Div {
    div().h(px(13.5)).text_color(rgb(0xa78bfa)).child(ui::tracked(window, &text.upper(), 9., FontWeight::EXTRA_BOLD, 1.08, 13.5, 1000.))
}

/// A grid column of this width.
fn col(width: f32, child: impl IntoElement) -> gpui::Div {
    div().w(px(width)).flex_none().min_w_0().child(child)
}

impl Shell {
    // -- state from the hub --------------------------------------------------------------------

    /// `ready`'s recordings, keyed by channel.
    pub(super) fn rec_ready(&mut self, value: &Value) {
        if let Some(map) = value.get("recordings").and_then(Value::as_object) {
            self.rec.states = map.iter().filter_map(|(k, v)| serde_json::from_value::<RecState>(v.clone()).ok().map(|s| (k.clone(), s))).collect();
        }
    }

    /// recording-state, recording-consent and recording-scene.
    pub(super) fn on_recording_event(&mut self, kind: &str, value: &Value, cx: &mut Context<Self>) {
        let Some(channel) = value.get("channelId").and_then(Value::as_str).map(str::to_string) else { return };
        match kind {
            "recording-state" => match value.get("state").filter(|s| !s.is_null()).and_then(|s| serde_json::from_value::<RecState>(s.clone()).ok()) {
                Some(state) => {
                    self.rec.states.insert(channel, state);
                }
                None => {
                    self.rec.states.remove(&channel);
                }
            },
            "recording-consent" => {
                let session = value.get("sessionId").and_then(Value::as_str).unwrap_or("");
                if let Some(state) = self.rec.states.get_mut(&channel).filter(|s| s.id == session)
                    && let Ok(consent) = serde_json::from_value::<RecConsent>(value.get("consent").cloned().unwrap_or_default())
                    && let Some(mine) = state.consents.iter_mut().find(|c| c.user_id == consent.user_id)
                {
                    *mine = consent;
                }
            }
            "recording-scene" => {
                let session = value.get("sessionId").and_then(Value::as_str).unwrap_or("");
                if let Some(state) = self.rec.states.get_mut(&channel).filter(|s| s.id == session) {
                    state.scene = value.get("scene").and_then(Value::as_str).unwrap_or("").to_string();
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// The recording of the room on the stage.
    fn rec_current(&self) -> Option<&RecState> {
        let channel = self.stage.as_ref()?.channel_id.as_str();
        self.rec.states.get(channel)
    }

    /// Who is in the room, bots and the recorder left out (`people`).
    fn rec_people(&self) -> Vec<crate::model::VoiceParticipant> {
        let Some(stage) = self.stage.as_ref() else { return Vec::new() };
        self.rooms.get(&stage.channel_id).map(|l| l.iter().filter(|p| !p.bot && !p.recorder).cloned().collect()).unwrap_or_default()
    }

    /// hasConfiguredDmRole: I hold the role this server set as its game master.
    fn rec_dm_role(&self) -> bool {
        self.server_id.as_ref().and_then(|s| self.rec.dm_role.get(s)).copied().unwrap_or(false)
    }

    /// canRecordSessions.
    fn rec_can_control(&self) -> bool {
        self.has_permission(RECORD_SESSIONS) || self.rec_dm_role()
    }

    /// What the effects of the component do whenever the room's state may have changed: the
    /// start / stop tones, the character cards, the timeline and summary loads, the clock.
    pub(super) fn rec_sync(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.stage.as_ref().map(|s| s.channel_id.clone()) else {
            self.rec.tone = None;
            return;
        };
        // The DM role of this server, asked once.
        if let Some(server) = self.server_id.clone().filter(|s| !self.home && s != "@me")
            && self.rec.dm_asked.insert(server.clone())
            && !self.server().is_some_and(|s| s.disabled_modules.iter().any(|m| m == "dnd"))
        {
            let client = self.client.clone();
            let me = self.me.id.clone();
            let path = format!("/api/integrations/dnd/settings?serverId={}", url::form_urlencoded::byte_serialize(server.as_bytes()).collect::<String>());
            cx.spawn(async move |this, cx| {
                let result = cx.background_executor().spawn(async move { client.settings_get(&path) }).await;
                this.update(cx, |this, cx| {
                    let role = result.ok().and_then(|v| v.get("gmRoleId").and_then(Value::as_str).filter(|r| !r.is_empty()).map(str::to_string));
                    let holds = role.is_some_and(|role| {
                        this.members
                            .get(&server)
                            .and_then(|list| list.iter().find(|m| m.id == me))
                            .and_then(|m| m.role_ids.get(&server))
                            .and_then(Value::as_array)
                            .is_some_and(|ids| ids.iter().any(|i| i.as_str() == Some(role.as_str())))
                    });
                    this.rec.dm_role.insert(server, holds);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        let state = self.rec.states.get(&channel).cloned();
        let status = state.as_ref().map(|s| s.status.clone());
        // The tones.
        match self.rec.tone.clone() {
            None => self.rec.tone = Some(status.clone()),
            Some(previous) if previous != status => {
                if status.as_deref() == Some("recording") && previous.as_deref() != Some("recording") {
                    play_tone(true);
                }
                if previous.as_deref().is_some_and(|p| matches!(p, "recording" | "paused" | "finalizing")) && (matches!(status.as_deref(), Some("completed" | "failed")) || status.is_none()) {
                    play_tone(false);
                }
                self.rec.tone = Some(status.clone());
            }
            _ => {}
        }
        let id = state.as_ref().map(|s| s.id.clone());
        // The room's character cards.
        if self.rec.pres_for != id {
            self.rec.pres_for = id.clone();
            match id.clone() {
                None => self.rec.presentations.clear(),
                Some(id) => {
                    let client = self.client.clone();
                    let path = format!("/api/recordings/presentation?sessionId={}", url::form_urlencoded::byte_serialize(id.as_bytes()).collect::<String>());
                    cx.spawn(async move |this, cx| {
                        let result = cx.background_executor().spawn(async move { client.settings_get(&path) }).await;
                        this.update(cx, |this, cx| {
                            if let Ok(v) = result {
                                let list: Vec<Pres> = serde_json::from_value(v.get("presentations").cloned().unwrap_or_default()).unwrap_or_default();
                                this.rec_apply_presentations(list, cx);
                            }
                        })
                        .ok();
                    })
                    .detach();
                }
            }
        }
        // The timeline, while the director is open.
        if self.rec.director_open && id.is_some() && self.rec.tl_for != id {
            self.rec.tl_for = id.clone();
            self.rec_load_timeline(id.unwrap_or_default(), cx);
        }
        // The summary of a finished recording.
        if let Some(state) = state.as_ref().filter(|s| matches!(s.status.as_str(), "completed" | "failed")) {
            let key = format!("{}:{}", state.id, state.status);
            if self.rec.summary_key.as_deref() != Some(key.as_str()) {
                self.rec.summary_key = Some(key);
                let client = self.client.clone();
                let path = format!("/api/recordings?sessionId={}", url::form_urlencoded::byte_serialize(state.id.as_bytes()).collect::<String>());
                cx.spawn(async move |this, cx| {
                    let result = cx.background_executor().spawn(async move { client.settings_get(&path) }).await;
                    this.update(cx, |this, cx| {
                        if let Ok(v) = result {
                            let list = |k: &str| v.get(k).cloned().unwrap_or_default();
                            this.rec.summary = Some(Summary {
                                outputs: serde_json::from_value(list("outputs")).unwrap_or_default(),
                                diagnostics: serde_json::from_value(list("diagnostics")).unwrap_or_default(),
                                events: v.get("events").and_then(Value::as_array).map_or(0, Vec::len),
                            });
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        }
        // The people to record: everyone again whenever the room changes while the form is open.
        let people = self.rec_people();
        let key = people.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(",");
        if let Some(setup) = self.rec.setup.as_mut()
            && setup.people_key != key
        {
            setup.people_key = key;
            setup.selected = people.iter().map(|p| p.id.clone()).collect();
        }
        // The clock of a live recording.
        if state.as_ref().is_some_and(RecState::red) && !self.rec.ticking {
            self.rec.ticking = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                    let go = this
                        .update(cx, |this, cx| {
                            let live = this.rec_current().is_some_and(RecState::red);
                            if !live {
                                this.rec.ticking = false;
                            }
                            cx.notify();
                            live
                        })
                        .unwrap_or(false);
                    if !go {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    fn rec_apply_presentations(&mut self, list: Vec<Pres>, cx: &mut Context<Self>) {
        if self.rec.reveal_user.is_empty()
            && let Some(first) = list.first()
        {
            self.rec.reveal_user = first.user_id.clone();
        }
        if let Some(mine) = list.iter().find(|p| p.user_id == self.me.id) {
            let card = mine.public_card.iter().map(|f| format!("{}: {}", f.label, f.value)).collect::<Vec<_>>().join("\n");
            let level = mine.level.filter(|l| *l > 0.).map(|l| (l as i64).to_string()).unwrap_or_default();
            let values = (mine.character_name.clone(), mine.class_name.clone().unwrap_or_default(), level, card);
            if let Some(ed) = self.rec.char_ed.as_ref() {
                let (v0, v1, v2, v3) = values.clone();
                ed.name.update(cx, |i, cx| i.set_text(v0, cx));
                ed.class.update(cx, |i, cx| i.set_text(v1, cx));
                ed.level.update(cx, |i, cx| i.set_text(v2, cx));
                ed.card.update(cx, |a, cx| a.set_value(v3, cx));
            }
            self.rec.prefill = Some(values);
            self.rec.accent = if mine.accent_color.is_empty() { "#ffd67c".into() } else { mine.accent_color.clone() };
            self.rec.show_player = mine.player_name.is_some();
        }
        self.rec.presentations = list;
        cx.notify();
    }

    fn rec_load_timeline(&mut self, id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let path = format!("/api/recordings?sessionId={}", url::form_urlencoded::byte_serialize(id.as_bytes()).collect::<String>());
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_get(&path) }).await;
            this.update(cx, |this, cx| {
                let Ok(v) = result else { return };
                let events = v.get("events").and_then(Value::as_array).cloned().unwrap_or_default();
                let mut rows = Vec::new();
                for event in events {
                    let kind = event.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
                    if !["marker", "scene", "automatic.scene", "reveal"].contains(&kind.as_str()) {
                        continue;
                    }
                    rows.push(this.rec_row(&event, kind, cx));
                }
                this.rec.timeline = rows;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// One timeline row: its seconds field and its name field.
    fn rec_row(&self, event: &Value, kind: String, cx: &mut Context<Self>) -> TlRow {
        let id = event.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let at_ms = event.get("atMs").and_then(Value::as_f64).unwrap_or(0.);
        let payload = event.get("payload").cloned().unwrap_or_default();
        let text_of = |k: &str| payload.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let name_edit = text_of("name");
        let shown = name_edit.clone().or_else(|| text_of("scene")).unwrap_or_else(|| kind.replace('.', " "));
        let look = || Look { size: 16., line_height: 24., height: 24., color: rgb(DIRECTOR_INK).into(), placeholder: white(0.4) };
        let time = cx.new(|cx| {
            let mut i = TextInput::new("", cx).look(look());
            i.set_text(((at_ms / 1000.).round() as i64).to_string(), cx);
            i
        });
        let name = cx.new(|cx| {
            let mut i = TextInput::new("", cx).look(look());
            i.set_text(shown, cx);
            i
        });
        let row_id = id.clone();
        let sub_time = cx.subscribe(&time, move |this, input, event, cx| match event {
            InputEvent::Changed => {
                // The seconds are digits only; what is typed is the event's new time.
                let text = input.read(cx).text();
                let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                if digits != text {
                    input.update(cx, |i, cx| i.set_text(digits.clone(), cx));
                }
                if let Some(row) = this.rec.timeline.iter_mut().find(|r| r.id == row_id) {
                    row.at_ms = digits.parse::<f64>().unwrap_or(0.) * 1000.;
                }
            }
            InputEvent::Submit => this.rec_row_commit(row_id.clone(), true, cx),
            InputEvent::Escape => {}
        });
        let row_id = id.clone();
        let sub_name = cx.subscribe(&name, move |this, input, event, cx| match event {
            InputEvent::Changed => {
                let text = input.read(cx).text();
                if let Some(row) = this.rec.timeline.iter_mut().find(|r| r.id == row_id) {
                    row.name_edit = Some(text);
                }
            }
            InputEvent::Submit => this.rec_row_commit(row_id.clone(), false, cx),
            InputEvent::Escape => {}
        });
        TlRow { id, kind, at_ms, name_edit, automatic: event.get("automatic").and_then(Value::as_bool).unwrap_or(false), time, name, time_focus: Cell::new(false), name_focus: Cell::new(false), _subs: vec![sub_time, sub_name] }
    }

    /// updateTimelineEvent, on blur: the seconds or the name of one line.
    fn rec_row_commit(&mut self, id: String, time: bool, cx: &mut Context<Self>) {
        let Some(session) = self.rec_current().map(|s| s.id.clone()) else { return };
        let Some(row) = self.rec.timeline.iter().find(|r| r.id == id) else { return };
        let patch = if time { json!({ "atMs": row.at_ms }) } else { json!({ "name": row.name_edit.clone().unwrap_or_default() }) };
        let mut body = json!({ "action": "event-update", "sessionId": session, "eventId": id });
        for (k, v) in patch.as_object().cloned().unwrap_or_default() {
            body[k] = v;
        }
        self.rec_call("/api/recordings", body, false, "Timeline edit failed.", cx, |_, _, _| {});
    }

    // -- calls -----------------------------------------------------------------------------------

    /// POST to the recorder routes; errors go to the notice line, as `onNotice` does.
    fn rec_call(&mut self, path: &'static str, body: Value, busy: bool, fallback: &'static str, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, Value, &mut Context<Self>) + 'static) {
        if busy {
            self.rec.busy = true;
            cx.notify();
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.settings_post(path, body) }).await;
            this.update(cx, |this, cx| {
                if busy {
                    this.rec.busy = false;
                }
                match result {
                    Ok(v) => then(this, v, cx),
                    Err(e) => {
                        let text = e.to_string();
                        this.set_notice(if text.is_empty() { fallback.to_string() } else { text }, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// act(): one control of the running recording.
    pub(super) fn rec_act(&mut self, action: &str, extra: Value, cx: &mut Context<Self>) {
        let Some(id) = self.rec_current().map(|s| s.id.clone()) else { return };
        let mut body = json!({ "action": action, "sessionId": id });
        for (k, v) in extra.as_object().cloned().unwrap_or_default() {
            body[k] = v;
        }
        self.rec_call("/api/recordings", body, true, "Recording control failed.", cx, |_, _, _| {});
    }

    /// The "huddle-recording-setup" event (/record): the form, when this may start one.
    pub(super) fn rec_open_setup_event(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rec_can_control() && self.rec_current().is_none_or(RecState::finished) {
            self.rec_open_setup(window, cx);
        }
    }

    fn rec_open_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = cx.new(|cx| TextInput::new("", cx).look(input_look()));
        let campaign = cx.new(|cx| TextInput::new("", cx).look(input_look()));
        let episode = cx.new(|cx| TextInput::new("", cx).look(input_look()));
        let retention = cx.new(|cx| {
            let mut i = TextInput::new("", cx).look(input_look());
            i.set_text("90", cx);
            i
        });
        let mut subs = Vec::new();
        for input in [&title, &campaign, &episode, &retention] {
            subs.push(cx.subscribe_in(input, window, |this, input, event, _, cx| match event {
                // Enter in any field sends the form; the number fields keep digits only.
                InputEvent::Submit => this.rec_submit_setup(cx),
                InputEvent::Changed => {
                    let is_number = this.rec.setup.as_ref().is_some_and(|s| s.episode == *input || s.retention == *input);
                    if is_number {
                        let text = input.read(cx).text();
                        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                        if digits != text {
                            input.update(cx, |i, cx| i.set_text(digits, cx));
                        }
                    }
                    cx.notify();
                }
                InputEvent::Escape => {}
            }));
        }
        window.focus(&title.focus_handle(cx));
        let people = self.rec_people();
        let key = people.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(",");
        self.rec.setup = Some(Setup {
            title,
            campaign,
            episode,
            retention,
            resolution: "1920x1080".into(),
            frame_rate: "30".into(),
            theme: "tavern".into(),
            separate_audio: true,
            selected: people.iter().map(|p| p.id.clone()).collect(),
            people_key: key,
            _subs: subs,
        });
        self.rec.open_select = None;
        cx.notify();
    }

    /// setup(): ask the room for consent.
    fn rec_submit_setup(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.stage.as_ref().map(|s| s.channel_id.clone()) else { return };
        let Some(setup) = self.rec.setup.as_ref() else { return };
        let title = setup.title.read(cx).text();
        // `required` on the title, and someone to record.
        if self.rec.busy || title.trim().is_empty() || setup.selected.is_empty() {
            return;
        }
        let number = |input: &Entity<TextInput>| input.read(cx).text().trim().parse::<f64>().ok();
        let mut body = json!({
            "action": "setup",
            "channelId": channel,
            "title": title,
            "campaign": setup.campaign.read(cx).text(),
            "resolution": setup.resolution,
            "frameRate": setup.frame_rate.parse::<f64>().unwrap_or(30.),
            "theme": setup.theme,
            "separateAudio": setup.separate_audio,
            "retentionDays": number(&setup.retention).unwrap_or(0.),
            "automaticDirection": true,
            "participantIds": self.rec_people().iter().filter(|p| setup.selected.contains(&p.id)).map(|p| p.id.clone()).collect::<Vec<_>>(),
        });
        if let Some(n) = number(&setup.episode) {
            body["episodeNumber"] = json!(n);
        }
        self.rec_call("/api/recordings", body, true, "Could not set up recording.", cx, |this, _, cx| {
            this.rec.setup = None;
            this.rec.director_open = true;
            this.set_notice(t("rec.readyNotice"), cx);
            this.rec_sync(cx);
        });
    }

    fn rec_toggle_director(&mut self, cx: &mut Context<Self>) {
        self.rec.director_open = !self.rec.director_open;
        self.rec_sync(cx);
        cx.notify();
    }

    fn rec_open_char(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rec.char_ed.is_none() {
            let (name, class, level, card) = self.rec.prefill.clone().unwrap_or_default();
            let mk = |text: String, cx: &mut Context<Self>| {
                cx.new(|cx| {
                    let mut i = TextInput::new("", cx).look(input_look());
                    i.set_text(text, cx);
                    i
                })
            };
            let (name, class, level) = (mk(name, cx), mk(class, cx), mk(level, cx));
            let reveal_title = cx.new(|cx| TextInput::new("", cx).look(input_look()));
            let area = |placeholder: &str, rows: f32, text: String, cx: &mut Context<Self>| {
                cx.new(|cx| {
                    let mut a = TextArea::new(placeholder.to_string(), cx).text(16., 24.).color(rgb(INK)).placeholder_color(white(0.4)).enter_newline().min_height(rows * 24.);
                    a.set_max_height(rows * 24.);
                    a.set_value(text, cx);
                    a
                })
            };
            let card = area("Armor Class: 18\nPassive Perception: 14\nPronouns: she/her", 6., card, cx);
            let reveal_fields = area("Range: 150 feet\nDamage: 8d6 fire", 4., String::new(), cx);
            let mut subs = Vec::new();
            for input in [&name, &class, &level, &reveal_title] {
                subs.push(cx.subscribe_in(input, window, |this, input, event, _, cx| {
                    if matches!(event, InputEvent::Changed) {
                        // The level is a number field.
                        if this.rec.char_ed.as_ref().is_some_and(|e| e.level == *input) {
                            let text = input.read(cx).text();
                            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                            if digits != text {
                                input.update(cx, |i, cx| i.set_text(digits, cx));
                            }
                        }
                        cx.notify();
                    }
                }));
            }
            self.rec.char_ed = Some(CharEd { name, class, level, card, reveal_title, reveal_fields, _subs: subs });
        }
        self.rec.char_open = true;
        self.rec.open_select = None;
        cx.notify();
    }

    /// uploadCharacterImage: the picture goes to /api/uploads, its key is sent with the profile.
    fn rec_pick_image(&mut self, artwork: bool, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
            let mime = match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
                Some("png") => "image/png",
                Some("webp") => "image/webp",
                _ => "image/jpeg",
            };
            this.update(cx, |this, cx| {
                this.rec.busy = true;
                cx.notify();
            })
            .ok();
            let file = name.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bytes = std::fs::read(&path)?;
                    client.upload(&name, mime, &bytes)
                })
                .await;
            this.update(cx, |this, cx| {
                this.rec.busy = false;
                match result {
                    Ok(key) => {
                        if artwork {
                            this.rec.artwork = Some((key, file));
                        } else {
                            this.rec.portrait = Some((key, file));
                        }
                    }
                    Err(e) => {
                        let text = e.to_string();
                        this.set_notice(if text.is_empty() { "Image upload failed.".to_string() } else { text }, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// saveCharacter.
    fn rec_save_character(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.rec_current().map(|s| s.id.clone()) else { return };
        let Some(ed) = self.rec.char_ed.as_ref() else { return };
        let name = ed.name.read(cx).text();
        if self.rec.busy || name.trim().is_empty() {
            return;
        }
        let level = ed.level.read(cx).text().trim().parse::<f64>().ok();
        let mut body = json!({
            "action": "save",
            "sessionId": id,
            "characterName": name,
            "className": ed.class.read(cx).text(),
            "accentColor": self.rec.accent,
            "showPlayerName": self.rec.show_player,
            "portraitKey": self.rec.portrait.as_ref().map(|p| p.0.clone()),
            "artworkKey": self.rec.artwork.as_ref().map(|p| p.0.clone()),
            "publicCard": fields_from_text(&ed.card.read(cx).value()),
        });
        if let Some(level) = level {
            body["level"] = json!(level);
        }
        self.rec_call("/api/recordings/presentation", body, true, "Could not save character.", cx, |this, v, cx| {
            if let Some(saved) = v.get("presentation").filter(|p| !p.is_null()).and_then(|p| serde_json::from_value::<Pres>(p.clone()).ok()) {
                this.rec.presentations.retain(|p| p.user_id != saved.user_id);
                this.rec.presentations.push(saved);
            }
            this.set_notice("Public character presentation saved.", cx);
            this.rec.char_open = false;
        });
    }

    /// showReveal: a card on the recording for 8 seconds.
    fn rec_reveal(&mut self, mode: String, user: String, cx: &mut Context<Self>) {
        let Some(id) = self.rec_current().map(|s| s.id.clone()) else { return };
        let (title, fields) = self.rec.char_ed.as_ref().map(|e| (e.reveal_title.read(cx).text(), e.reveal_fields.read(cx).value())).unwrap_or_default();
        let user = if user.is_empty() { self.me.id.clone() } else { user };
        let mut body = json!({ "action": "reveal", "sessionId": id, "userId": user, "mode": mode, "fields": fields_from_text(&fields), "durationMs": 8000 });
        if !title.is_empty() {
            body["title"] = json!(title);
        }
        self.rec_call("/api/recordings/presentation", body, true, "Reveal failed.", cx, |_, _, _| {});
    }

    fn rec_delete_event(&mut self, event: String, cx: &mut Context<Self>) {
        let Some(id) = self.rec_current().map(|s| s.id.clone()) else { return };
        let body = json!({ "action": "event-delete", "sessionId": id, "eventId": event });
        self.rec_call("/api/recordings", body, false, "Could not delete event.", cx, move |this, _, _| this.rec.timeline.retain(|r| r.id != event));
    }

    fn rec_dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.rec_current().map(|s| s.id.clone()) else { return };
        self.rec.dismissed = Some(id.clone());
        if let Some(path) = dismissed_path() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(path, id);
        }
        cx.notify();
    }

    /// A select's pick.
    fn rec_pick(&mut self, key: &'static str, value: String, cx: &mut Context<Self>) {
        self.rec.open_select = None;
        match key {
            "resolution" | "fps" | "theme" => {
                if let Some(s) = self.rec.setup.as_mut() {
                    match key {
                        "resolution" => s.resolution = value,
                        "fps" => s.frame_rate = value,
                        _ => s.theme = value,
                    }
                }
            }
            "lock" => self.rec_act("direction", json!({ "lockedSpeakerId": if value.is_empty() { Value::Null } else { json!(value) } }), cx),
            "reveal_user" => self.rec.reveal_user = value,
            "card_type" => self.rec.reveal_mode = value,
            _ => {}
        }
        cx.notify();
    }

    /// Development: HOFFLE_DEV_REC=setup|director|char|summary|fake (comma list) opens those once
    /// the stage is up; `fake` puts a completed recording with files in the room (the test copy
    /// has no recorder service to finish one).
    pub(super) fn rec_dev(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.rec.want_setup) {
            self.rec_open_setup_event(window, cx);
        }
        static DONE: AtomicBool = AtomicBool::new(false);
        let Ok(spec) = std::env::var("HOFFLE_DEV_REC") else { return };
        let Some(channel) = self.stage.as_ref().map(|s| s.channel_id.clone()) else { return };
        if DONE.swap(true, Ordering::Relaxed) {
            return;
        }
        for part in spec.split(',') {
            match part {
                "fake" => {
                    let me = self.me.id.clone();
                    let state = json!({
                        "id": "dev-fake", "channelId": channel, "title": "Krallar Gecesi", "status": "completed", "scene": "party", "retentionDays": 90,
                        "automaticDirection": true, "elapsedMs": 5_025_000, "recorderHealthy": true, "estimatedBytes": 734_003_200u64, "diskFreeBytes": 52_000_000_000u64,
                        "updatedAt": "2026-12-01T10:00:00Z", "startedAt": "2026-12-01T08:30:00Z",
                        "consents": [{ "userId": me, "displayName": self.me.name(), "decision": "accepted" }],
                    });
                    self.on_recording_event("recording-state", &json!({ "channelId": channel, "state": state }), cx);
                    self.rec.summary_key = Some("dev-fake:completed".into());
                    self.rec.summary = Some(Summary {
                        outputs: vec![
                            Output { kind: "video".into(), filename: "episode-1.mp4".into(), bytes: 612_000_000. },
                            Output { kind: "timeline".into(), filename: "timeline.json".into(), bytes: 18_000. },
                            Output { kind: "voice".into(), filename: "voice-qa-tester.wav".into(), bytes: 122_000_000. },
                        ],
                        diagnostics: vec![Diagnostic { level: "warning".into(), code: "late-frames".into(), message: "12 frames arrived late.".into() }, Diagnostic { level: "error".into(), code: "no-battlemap".into(), message: "The map never opened.".into() }],
                        events: 14,
                    });
                }
                "consent" => {
                    if let Some(state) = self.rec.states.get_mut(&channel)
                        && let Some(mine) = state.consents.iter_mut().find(|c| c.user_id == self.me.id)
                    {
                        mine.decision = "declined".into();
                    }
                }
                "setup" => self.rec_open_setup(window, cx),
                "director" => {
                    self.rec.director_open = true;
                    self.rec_sync(cx);
                }
                "char" => self.rec_open_char(window, cx),
                "summary" => self.rec.summary_open = true,
                _ => {}
            }
        }
        cx.notify();
    }

    // -- the pieces on the stage ------------------------------------------------------------------

    /// The banner, the consent prompt and the director's panel: first on the stage.
    pub(super) fn render_recording(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.features_record || self.stage.is_none() {
            return None;
        }
        let state = self.rec_current();
        let can = self.rec_can_control();
        let people = self.rec_people();
        let me = self.me.id.clone();
        let finished = state.is_some_and(RecState::finished);
        let hidden = finished && state.is_some_and(|s| self.rec.dismissed.as_deref() == Some(s.id.as_str()));
        let my_consent = state.and_then(|s| s.consents.iter().find(|c| c.user_id == me));
        let red = state.is_some_and(RecState::red);
        let muted = Theme::muted();
        let ink: Hsla = if red { gpui::white().into() } else { muted.into() };
        let busy = self.rec.busy;

        let mut banner = div().w_full().flex_none().min_h(px(42.)).px(px(14.)).py(px(8.)).flex().items_center().gap(px(10.)).text_size(px(16.)).line_height(px(24.)).text_color(ink).border_b_1().border_color(white(0.08));
        banner = if red {
            banner.bg(gpui::linear_gradient(90., gpui::linear_color_stop(rgba(0x9a1f29f0), 0.), gpui::linear_color_stop(rgba(0x371b20f5), 1.)))
        } else {
            banner.bg(mix(Theme::panel(), 0.92, gpui::black()))
        };
        match state.filter(|_| !hidden) {
            Some(state) => {
                let label = match state.status.as_str() {
                    "paused" => "rec.banner.paused",
                    "awaiting-consent" => "rec.ready",
                    "finalizing" => "rec.banner.finalizing",
                    "completed" => "rec.banner.completed",
                    "failed" => "rec.banner.failed",
                    "countdown" => "rec.banner.countdown",
                    _ => "rec.banner.live",
                };
                // `.recording-dot`: red with a soft ring; white and pulsing while live.
                let dot = div().flex_none().size(px(10.)).rounded_full().bg(if red { Hsla::from(gpui::white()) } else { rgb(0xef4f5f).into() });
                let dot: AnyElement = if red {
                    use gpui::{Animation, AnimationExt};
                    div()
                        .flex_none()
                        .size(px(10.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(dot.with_animation("rec-pulse", Animation::new(std::time::Duration::from_millis(1250)).repeat(), |d, delta| {
                            let tri = 1. - (2. * delta - 1.).abs();
                            d.size(px(10. * (1. - 0.18 * tri))).bg(Hsla::from(gpui::white()).opacity(1. - 0.58 * tri))
                        }))
                        .into_any_element()
                } else {
                    div().flex_none().size(px(10.)).rounded_full().shadow(vec![gpui::BoxShadow { color: gpui::hsla(352. / 360., 0.85, 0.63, 0.16), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(4.) }]).child(dot).into_any_element()
                };
                banner = banner.child(dot).child(div().flex_none().font_weight(FontWeight::BOLD).child(t(label))).child(div().flex_none().child(state.title.clone()));
                if red {
                    let elapsed = rec_elapsed(state);
                    banner = banner.child(div().ml_auto().flex_none().font_weight(FontWeight::BOLD).child(format_time(elapsed)));
                }
                if can {
                    let is_finished = state.finished();
                    banner = banner.child(
                        plain("rec-director-btn", ink)
                            .child(ui::icon("clapperboard", 15., ink))
                            .child(t(if is_finished { "rec.newSession" } else { "rec.director" }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if is_finished {
                                    this.rec_open_setup(window, cx);
                                } else {
                                    this.rec_toggle_director(cx);
                                }
                            })),
                    );
                }
                if matches!(state.status.as_str(), "completed" | "failed") {
                    banner = banner.child(plain("rec-summary-btn", ink).child(t("rec.summary")).on_click(cx.listener(|this, _, _, cx| {
                        this.rec.summary_open = true;
                        cx.notify();
                    })));
                }
                if can && state.finished() {
                    banner = banner.child(plain("rec-delete-btn", ink).child(t("rec.deleteMedia")).on_click(cx.listener(|this, _, _, cx| {
                        if this.rec.busy {
                            return;
                        }
                        this.confirm = Some(super::context_menu::Confirm {
                            title: t("rec.deleteMedia"),
                            text: t("rec.deleteConfirm"),
                            ok: t("rec.deleteMedia"),
                            cancel: t("common.cancel"),
                            action: super::context_menu::ConfirmAction::RecordingDelete,
                        });
                        cx.notify();
                    })));
                }
                if my_consent.is_some() {
                    banner = banner.child(plain("rec-char-btn", ink).child(t("rec.charPresentation")).on_click(cx.listener(|this, _, window, cx| this.rec_open_char(window, cx))));
                }
                if my_consent.is_none_or(|c| c.decision == "accepted") && red && people.iter().any(|p| p.id == me) {
                    banner = banner.child(
                        plain("rec-withdraw-btn", rgb(0xffd3d7))
                            .bg(rgba(0x63161fe6))
                            .border_1()
                            .border_color(rgba(0xff7e8b66))
                            .child(t("rec.withdrawConsent"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.rec.busy {
                                    this.rec_act("consent", json!({ "decision": "withdrawn" }), cx);
                                }
                            })),
                    );
                }
                if finished {
                    banner = banner.child(
                        div()
                            .id("rec-banner-close")
                            .ml_auto()
                            .flex_none()
                            .p(px(4.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(white(0.08)))
                            .tooltip(ui::tooltip(t("common.close")))
                            .child(ui::icon("x", 16., ink))
                            .on_click(cx.listener(|this, _, _, cx| this.rec_dismiss(cx))),
                    );
                }
                let _ = busy;
            }
            None if can => {
                banner = banner.child(
                    plain("rec-record-btn", ink)
                        .child(ui::icon("circle", 15., ink))
                        .child(t("rec.recordSession"))
                        .on_click(cx.listener(|this, _, window, cx| this.rec_open_setup(window, cx))),
                );
            }
            None => banner = banner.child(div().child(t("rec.noneActive"))),
        }

        let mut wrap = div().relative().w_full().flex_none().flex().flex_col().child(banner);
        // The consent prompt.
        if let Some(state) = state
            && let Some(consent) = my_consent
            && matches!(consent.decision.as_str(), "pending" | "declined")
        {
            let gold = rgba(0xffcf6373);
            wrap = wrap.child(
                div().w_full().flex_none().p(px(12.)).child(
                    div()
                        .p(px(14.))
                        .rounded(px(12.))
                        .bg(rgb(0x2a251d))
                        .border_1()
                        .border_color(gold)
                        .text_color(rgb(0xf7f0dd))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(div().flex_none().child(ui::icon("shield-check", 24., rgb(0xf7f0dd))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().font_weight(FontWeight::BOLD).text_size(px(16.)).line_height(px(24.)).child(t("rec.consentTitle")))
                                .child(div().mt(px(3.)).text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0xcfc6b3)).whitespace_normal().child(tv("rec.consentBody", &[("title", &state.title)]))),
                        )
                        .child(plain("rec-consent-yes", rgb(0xf7f0dd)).child(t("rec.iConsent")).on_click(cx.listener(|this, _, _, cx| {
                            if !this.rec.busy {
                                this.rec_act("consent", json!({ "decision": "accepted" }), cx);
                            }
                        })))
                        .child(plain("rec-consent-no", gpui::white()).bg(rgb(DANGER_BG)).child(t("rec.decline")).on_click(cx.listener(|this, _, _, cx| {
                            if !this.rec.busy {
                                this.rec_act("consent", json!({ "decision": "declined" }), cx);
                            }
                        }))),
                ),
            );
        }
        // The director's panel sits over the stage, on the right.
        if self.rec.director_open
            && can
            && let Some(state) = state
        {
            let width = f32::from(window.viewport_size().width);
            let stage_width = (width - 300. - 2.).min(width);
            let stage_total = f32::from(window.viewport_size().height) - 10. - 1. - 73.;
            wrap = wrap.child(gpui::deferred(self.render_director(state, &people, stage_width.max(240.), stage_total, window, cx)).with_priority(3));
        }
        Some(wrap.into_any_element())
    }

    /// `.recording-director`.
    fn render_director(&self, state: &RecState, people: &[crate::model::VoiceParticipant], stage_width: f32, stage_total: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ink: Hsla = rgb(DIRECTOR_INK).into();
        let dim: Hsla = rgb(PANEL_DIM).into();
        let busy = self.rec.busy;
        let elapsed = rec_elapsed(state);
        let width = 390f32.min(stage_width - 24.);
        let section = |title: String| {
            div()
                .mt(px(12.))
                .pt(px(12.))
                .border_t_1()
                .border_color(white(0.09))
                .flex()
                .flex_col()
                .child(div().h(px(16.5)).text_color(dim).child(ui::tracked(window, &title.upper(), 11., FontWeight::NORMAL, 0.88, 16.5, 1000.)))
        };
        let row = || div().mt(px(12.)).flex().flex_wrap().gap(px(7.));
        let sid = state.id.clone();
        let _ = sid;

        let mut primary = row();
        let st = state.status.as_str();
        if st == "awaiting-consent" {
            primary = primary.child(plain("dir-start", ink).child(ui::icon("circle-play", 17., ink)).child(t("rec.start")).on_click(cx.listener(move |this, _, _, cx| {
                if !busy {
                    this.rec_act("start", json!({}), cx);
                }
            })));
        }
        if st == "recording" || st == "countdown" {
            primary = primary.child(plain("dir-pause", ink).child(ui::icon("circle-pause", 17., ink)).child(t("rec.pauseLarp")).on_click(cx.listener(move |this, _, _, cx| {
                if !busy {
                    this.rec_act("pause", json!({}), cx);
                }
            })));
        }
        if st == "paused" {
            primary = primary.child(plain("dir-resume", ink).child(ui::icon("circle-play", 17., ink)).child(t("rec.resumeCountdown")).on_click(cx.listener(move |this, _, _, cx| {
                if !busy {
                    this.rec_act("resume", json!({}), cx);
                }
            })));
        }
        if matches!(st, "awaiting-consent" | "countdown" | "recording" | "paused") {
            primary = primary.child(plain("dir-stop", gpui::white()).bg(rgb(DANGER_BG)).child(ui::icon("square", 16., gpui::white())).child(t("rec.stop")).on_click(cx.listener(move |this, _, _, cx| {
                if !busy {
                    this.rec_act("stop", json!({}), cx);
                }
            })));
        }

        let mut scenes = row();
        for (scene, key) in [("party", "rec.scene.party"), ("speaker", "rec.scene.speaker"), ("battlemap", "rec.scene.battlemap"), ("split", "rec.scene.split"), ("intermission", "rec.scene.intermission")] {
            let on = state.scene == scene;
            scenes = scenes.child(
                plain(SharedString::from(format!("dir-scene-{scene}")), if on { Hsla::from(gpui::white()) } else { ink })
                    .when(on, |d| d.bg(rgb(0x8e693d)))
                    .child(t(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.rec.busy {
                            this.rec_act("scene", json!({ "scene": scene }), cx);
                        }
                    })),
            );
        }

        // Direction: automatic scenes, and a speaker lock.
        let auto = state.automatic_direction;
        let lock_options: Vec<(String, String)> = std::iter::once((String::new(), t("rec.noSpeakerLock"))).chain(people.iter().map(|p| (p.id.clone(), p.name().to_string()))).collect();
        let lock_label = lock_options.iter().find(|(v, _)| Some(v.as_str()) == state.locked_speaker_id.as_deref().or(Some(""))).map(|(_, l)| l.clone()).unwrap_or_else(|| t("rec.noSpeakerLock"));
        let lock = self.rec_select("lock", lock_label, lock_options, None, 0x15151a, window, cx);

        // Character reveal.
        let reveal_options: Vec<(String, String)> = self.rec.presentations.iter().map(|p| (p.user_id.clone(), p.character_name.clone())).collect();
        let reveal_label = reveal_options.iter().find(|(v, _)| *v == self.rec.reveal_user).map(|(_, l)| l.clone()).unwrap_or_default();
        let reveal_select = self.rec_select("reveal_user", reveal_label, reveal_options, None, 0x15151a, window, cx);
        let has_user = !self.rec.reveal_user.is_empty();
        let reveal_btn = |id: &'static str, label: String, mode: &'static str, cx: &mut Context<Self>| {
            plain(id, ink).child(label).on_click(cx.listener(move |this, _, _, cx| {
                if !this.rec.busy && !this.rec.reveal_user.is_empty() {
                    let user = this.rec.reveal_user.clone();
                    this.rec_reveal(mode.to_string(), user, cx);
                }
            }))
        };
        let _ = has_user;
        let reveal = div().mt(px(12.)).flex().flex_wrap().gap(px(7.)).child(reveal_btn("dir-rv-portrait", t("rec.cardType.portrait"), "portrait", cx)).child(reveal_btn("dir-rv-compact", t("rec.compact"), "compact", cx)).child(reveal_btn("dir-rv-sheet", t("rec.cardType.sheet"), "sheet", cx)).child(
            plain("dir-rv-clear", ink).child(t("rec.clear")).on_click(cx.listener(|this, _, _, cx| {
                let Some(id) = this.rec_current().map(|s| s.id.clone()) else { return };
                this.rec_call("/api/recordings/presentation", json!({ "action": "clear", "sessionId": id }), false, "", cx, |_, _, _| {});
            })),
        );

        // The timeline: markers, and the editable events.
        let markers = row()
            .child(plain("dir-chapter", ink).child(ui::icon("flag", 15., ink)).child(t("rec.chapter")).on_click(cx.listener(|this, _, _, cx| {
                if !this.rec.busy {
                    this.rec_act("marker", json!({ "kind": "chapter", "name": "Chapter" }), cx);
                }
            })))
            .child(plain("dir-highlight", ink).child(ui::icon("flag", 15., ink)).child(t("rec.highlight")).on_click(cx.listener(|this, _, _, cx| {
                if !this.rec.busy {
                    this.rec_act("marker", json!({ "kind": "highlight", "name": "Highlight" }), cx);
                }
            })));
        let mut events = div().mt(px(12.)).flex().flex_col().gap(px(6.));
        for event in &self.rec.timeline {
            // A blur: the field was focused and no longer is.
            for (input, was, is_time) in [(&event.time, &event.time_focus, true), (&event.name, &event.name_focus, false)] {
                let focused = input.focus_handle(cx).is_focused(window);
                if was.replace(focused) && !focused {
                    let id = event.id.clone();
                    cx.spawn(async move |this, cx| {
                        this.update(cx, |this, cx| this.rec_row_commit(id, is_time, cx)).ok();
                    })
                    .detach();
                }
            }
            let small = |input: &Entity<TextInput>| div().h(px(38.)).px(px(6.)).rounded(px(6.)).bg(rgb(0x111117)).border_1().border_color(white(0.12)).flex().items_center().child(div().flex_1().min_w_0().child(input.clone()));
            let id = event.id.clone();
            events = events.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().w(px(62.)).flex_none().child(small(&event.time)))
                    .child(div().flex_1().min_w_0().child(small(&event.name)))
                    .child(div().flex_none().text_size(px(10.)).text_color(rgb(0x9f9aa7)).child((if event.automatic { t("rec.auto") } else { event.kind.clone() }).upper()))
                    .child(
                        div()
                            .id(SharedString::from(format!("dir-del-{}", event.id)))
                            .w(px(26.))
                            .flex_none()
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .tooltip(ui::tooltip(t("rec.deleteEventAria")))
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| this.rec_delete_event(id.clone(), cx))),
                    ),
            );
        }

        // Consent and the audio tracks.
        let mut tracks = div().flex().flex_col().gap(px(7.));
        for consent in &state.consents {
            let person = people.iter().find(|p| p.id == consent.user_id);
            let identity = person.map(|p| format!("{}|{}", p.id, p.connection_id));
            let active = identity.is_some_and(|i| self.call.as_ref().is_some_and(|c| c.speaking.contains(&i)));
            let color = match consent.decision.as_str() {
                "accepted" => rgb(0x65d49b),
                "pending" => rgb(0xe4bd69),
                _ => rgb(0xff7d89),
            };
            let mut word = consent.decision.clone();
            if let Some(first) = word.get(0..1) {
                word = first.to_uppercase() + &word[1..];
            }
            tracks = tracks.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(9.)).flex_none().flex().justify_start().child(div().w(px(5.)).h(px(14.)).rounded(px(4.)).bg(if active { rgb(0x57d497) } else { rgb(0x484751) }).when(active, |d| d.shadow(vec![gpui::BoxShadow { color: gpui::hsla(155. / 360., 0.6, 0.58, 0.7), offset: gpui::point(px(0.), px(0.)), blur_radius: px(7.), spread_radius: px(0.) }]))))
                    .child(div().flex_1().min_w_0().child(consent.display_name.clone()))
                    .child(div().flex_none().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(color).child(word)),
            );
        }

        let mut panel = div()
            .id("rec-director")
            .absolute()
            .top(px(54.))
            .right(px(12.))
            .w(px(width))
            .max_h(px((stage_total - 120.).max(120.)))
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(14.))
            .bg(rgba(0x17171dfa))
            .border_1()
            .border_color(white(0.12))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.45), offset: gpui::point(px(0.), px(18.)), blur_radius: px(60.), spread_radius: px(0.) }])
            .text_color(ink)
            .text_size(px(16.))
            .line_height(px(24.))
            .flex()
            .flex_col()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(div().flex().flex_col().child(eyebrow(window, &t("rec.directorPanel"))).child(div().mt(px(2.)).font_weight(FontWeight::BOLD).child(state.title.clone())))
                    .child(div().id("dir-close").flex_none().cursor_pointer().tooltip(ui::tooltip(t("common.close"))).child("×").on_click(cx.listener(|this, _, _, cx| {
                        this.rec.director_open = false;
                        cx.notify();
                    }))),
            )
            // `.director-health`
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(dim)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(div().flex().items_center().gap(px(5.)).child(ui::icon("gauge", 14., dim)).child(t(if state.recorder_healthy { "rec.healthy" } else { "rec.waiting" })))
                            .child(div().flex().items_center().gap(px(5.)).child(ui::icon("hard-drive", 14., dim)).child(format!("{} · {}", format_bytes(state.estimated_bytes), tv("rec.freeSpace", &[("free", &format_bytes(state.disk_free_bytes))])))),
                    )
                    .child(div().flex_none().font_family(crate::theme::MONO_FONT).text_size(px(18.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(format_time(elapsed))),
            )
            .child(primary)
            .child(section(t("rec.scenes")).child(scenes))
            .child(
                section(t("rec.direction")).child(
                    div().mt(px(8.)).flex().flex_col().child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .h(px(24.))
                            .child(checkbox("dir-auto", auto))
                            .child(div().id("dir-auto-label").cursor_pointer().child(t("rec.autoScene")))
                            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                if !this.rec.busy {
                                    this.rec_act("direction", json!({ "automaticDirection": !auto }), cx);
                                }
                            })),
                    ).child(lock),
                ),
            )
            .child(section(t("rec.charReveal")).child(div().mt(px(8.)).child(reveal_select)).child(reveal))
            .child(section(t("rec.timeline")).child(markers).child(events))
            .child(section(t("rec.consentAndTracks")).child(div().mt(px(8.)).child(tracks)));
        if let Some(error) = state.error.as_ref() {
            panel = panel.child(div().mt(px(16.)).text_color(rgb(0xff7d89)).whitespace_normal().child(error.clone()));
        }
        panel.into_any_element()
    }

    /// A `<select>`: its closed field and, open, the list of options under it.
    #[allow(clippy::too_many_arguments)]
    fn rec_select(&self, key: &'static str, label: String, options: Vec<(String, String)>, width: Option<f32>, bg: u32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let open = self.rec.open_select == Some(key);
        // Padding, border and Chrome's arrow take 38.4px around the text.
        let w = width.unwrap_or_else(|| f32::from(ui::text_width(window, &label, FontWeight::NORMAL, 16.)) + 38.4);
        let mut field = div().relative().flex_none().w(px(w)).child(
            div()
                .id(SharedString::from(format!("rec-sel-{key}")))
                .w_full()
                .h(px(42.))
                .px(px(10.))
                .rounded(px(8.))
                .bg(rgb(bg))
                .border_1()
                .border_color(white(0.13))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(16.))
                .cursor_pointer()
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().child(label))
                .child(ui::icon("chevron-down", 14., rgb(INK)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rec.open_select = if this.rec.open_select == Some(key) { None } else { Some(key) };
                    cx.notify();
                })),
        );
        if open {
            let mut menu = div().id(SharedString::from(format!("rec-menu-{key}"))).absolute().top(px(44.)).left_0().min_w_full().max_h(px(240.)).overflow_y_scroll().p(px(4.)).rounded(px(8.)).bg(rgb(0x2b2b33)).border_1().border_color(white(0.14)).shadow(ui::card_shadow()).flex().flex_col().text_color(rgb(INK)).on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
            for (n, (value, text)) in options.into_iter().enumerate() {
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("rec-opt-{key}-{n}")))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded(px(5.))
                        .text_size(px(16.))
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(0x0a5fd0)))
                        .child(text)
                        .on_click(cx.listener(move |this, _, _, cx| this.rec_pick(key, value.clone(), cx))),
                );
            }
            field = field.child(gpui::deferred(menu).with_priority(6));
        }
        field.into_any_element()
    }

    // -- the dialogs (window-wide) -------------------------------------------------------------------

    /// `.recording-modal-backdrop`: dimmed window, the card in the middle.
    fn rec_backdrop(card: impl IntoElement) -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .p(px(20.))
            .bg(rgba(0x08080ec2))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(card)
            .into_any_element()
    }

    pub(super) fn render_recording_modals(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if !self.features_record || self.stage.is_none() {
            return out;
        }
        if self.rec.setup.is_some() {
            out.push(self.render_rec_setup(window, cx));
        }
        if self.rec.char_open && self.rec_current().is_some() {
            out.push(self.render_rec_character(window, cx));
        }
        if self.rec.summary_open && self.rec_current().is_some() {
            out.push(self.render_rec_summary(window, cx));
        }
        out
    }

    fn rec_card(id: &'static str, width: f32, window: &Window) -> Stateful<gpui::Div> {
        let vh = f32::from(window.viewport_size().height);
        div()
            .id(id)
            .w(px(width))
            .max_w_full()
            .max_h(px((820f32).min(vh - 40.)))
            .overflow_y_scroll()
            .p(px(22.))
            .rounded(px(16.))
            .bg(rgb(MODAL_BG))
            .text_color(rgb(INK))
            .text_size(px(16.))
            .line_height(px(24.))
            .flex()
            .flex_col()
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(24.)), blur_radius: px(90.), spread_radius: px(0.) }])
    }

    /// The card's header: eyebrow and title on the left, × on the right.
    fn rec_header(window: &Window, eyebrow_text: String, title: String, close: impl Fn(&mut Self, &mut Context<Self>) + 'static, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(div().flex().flex_col().child(eyebrow(window, &eyebrow_text)).child(div().mt(px(2.)).child(title)))
            .child(div().id("rec-modal-x").flex_none().cursor_pointer().tooltip(ui::tooltip(t("common.close"))).child("×").on_click(cx.listener(move |this, _, _, cx| close(this, cx))))
    }

    fn rec_label(text: String, child: impl IntoElement) -> gpui::Div {
        div().flex().flex_col().gap(px(6.)).min_w_0().child(text).child(child)
    }

    /// The setup form.
    fn render_rec_setup(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let setup = self.rec.setup.as_ref().expect("setup");
        let people = self.rec_people();
        let busy = self.rec.busy;
        let can_send = !busy && !setup.selected.is_empty();
        let mut people_grid = div().flex().flex_wrap().gap(px(6.));
        for person in &people {
            let id = person.id.clone();
            let on = setup.selected.contains(&person.id);
            people_grid = people_grid.child(
                div()
                    .id(SharedString::from(format!("rec-person-{}", person.id)))
                    .w(px(302.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(24.))
                    .cursor_pointer()
                    .child(checkbox(SharedString::from(format!("rec-person-box-{}", person.id)), on))
                    .child(div().child(person.name().to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.rec.setup.as_mut()
                            && !s.selected.remove(&id)
                        {
                            s.selected.insert(id.clone());
                        }
                        cx.notify();
                    })),
            );
        }
        // The fieldset: the legend sits on its top border.
        let fieldset = div()
            .relative()
            .mt(px(16.))
            .child(div().mt(px(12.)).px(px(12.)).pt(px(23.)).pb(px(12.)).rounded(px(10.)).border_1().border_color(white(0.1)).child(people_grid))
            .child(div().absolute().top_0().left(px(13.)).px(px(6.)).bg(rgb(MODAL_BG)).child(t("rec.participantsToRecord")));
        let themes = ["tavern", "parchment", "minimal", "arcane", "noir"].map(|k| (k.to_string(), t(&format!("rec.theme.{k}"))));
        let theme_label = themes.iter().find(|(k, _)| *k == setup.theme).map(|(_, l)| l.clone()).unwrap_or_default();
        let res_options = vec![("1920x1080".to_string(), "1080p".to_string()), ("1280x720".to_string(), "720p".to_string())];
        let res_label = res_options.iter().find(|(k, _)| *k == setup.resolution).map(|(_, l)| l.clone()).unwrap_or_default();
        let fps_options = vec![("30".to_string(), "30 fps".to_string()), ("60".to_string(), "60 fps".to_string())];
        let fps_label = fps_options.iter().find(|(k, _)| *k == setup.frame_rate).map(|(_, l)| l.clone()).unwrap_or_default();
        let separate = setup.separate_audio;
        let card = Self::rec_card("rec-setup", 680., window)
            .child(Self::rec_header(window, t("rec.virtualProduction"), t("rec.recordSession"), |this, cx| {
                this.rec.setup = None;
                cx.notify();
            }, cx))
            .child(div().mt(px(16.)).child(Self::rec_label(t("rec.sessionTitle"), field(&setup.title, FIELD_BG))))
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .gap(px(12.))
                    .child(col(285.6, Self::rec_label(t("rec.campaign"), field(&setup.campaign, FIELD_BG))))
                    .child(col(122.4, Self::rec_label(t("rec.episode"), field(&setup.episode, FIELD_BG)))),
            )
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .gap(px(12.))
                    .child(col(285.6, Self::rec_label(t("rec.resolution"), self.rec_select("resolution", res_label, res_options, Some(285.6), FIELD_BG, window, cx))))
                    .child(col(122.4, Self::rec_label(t("rec.frameRate"), self.rec_select("fps", fps_label, fps_options, Some(122.4), FIELD_BG, window, cx))))
                    .child(col(204., Self::rec_label(t("rec.theme"), self.rec_select("theme", theme_label, themes.to_vec(), Some(204.), FIELD_BG, window, cx)))),
            )
            .child(fieldset)
            .child(
                div()
                    .id("rec-separate")
                    .mt(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(24.))
                    .cursor_pointer()
                    .child(checkbox("rec-separate-box", separate))
                    .child(t("rec.separateAudio"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.rec.setup.as_mut() {
                            s.separate_audio = !s.separate_audio;
                        }
                        cx.notify();
                    })),
            )
            .child(div().mt(px(16.)).child(Self::rec_label(t("rec.retentionDays"), field(&setup.retention, FIELD_BG))))
            .child(
                div()
                    .mt(px(22.))
                    .flex()
                    .justify_end()
                    .gap(px(12.))
                    .child(plain("rec-setup-cancel", rgb(INK)).child(t("common.cancel")).on_click(cx.listener(|this, _, _, cx| {
                        this.rec.setup = None;
                        cx.notify();
                    })))
                    .child(plain("rec-setup-send", rgb(INK)).child(t("rec.requestConsent")).on_click(cx.listener(move |this, _, _, cx| {
                        if can_send {
                            this.rec_submit_setup(cx);
                        }
                    }))),
            );
        Self::rec_backdrop(card)
    }

    /// The character presentation editor with the one-off card below it.
    fn render_rec_character(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(ed) = self.rec.char_ed.as_ref() else { return div().into_any_element() };
        let busy = self.rec.busy;
        let name_ok = !ed.name.read(cx).text().trim().is_empty();
        let tr = crate::i18n::locale() == "tr";
        let (choose, none) = if tr { ("Dosya Seç", "Dosya seçilmedi") } else { ("Choose File", "No file chosen") };
        let file_field = |id: &'static str, picked: &Option<(String, String)>, artwork: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .h(px(44.))
                .px(px(10.))
                .rounded(px(8.))
                .bg(rgb(FIELD_BG))
                .border_1()
                .border_color(white(0.13))
                .flex()
                .items_center()
                .gap(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .cursor_pointer()
                .child(div().flex_none().child(choose))
                .child(div().min_w_0().overflow_hidden().child(picked.as_ref().map(|p| p.1.clone()).unwrap_or_else(|| none.to_string())))
                .on_click(cx.listener(move |this, _, _, cx| this.rec_pick_image(artwork, cx)))
        };
        let accent = rgb(u32::from_str_radix(self.rec.accent.trim_start_matches('#'), 16).unwrap_or(0xffd67c));
        let colour = div()
            .id("rec-accent")
            .w(px(50.))
            .h(px(27.))
            .px(px(5.))
            .py(px(4.))
            .rounded(px(8.))
            .bg(rgb(FIELD_BG))
            .border_1()
            .border_color(white(0.13))
            .cursor_pointer()
            .child(div().size_full().rounded(px(3.)).bg(accent))
            .on_click(cx.listener(|this, _, _, cx| {
                // No colour panel here: the swatch steps through a few good ones.
                const SWATCHES: [&str; 8] = ["#ffd67c", "#ff8a65", "#e57373", "#ba68c8", "#7986cb", "#4fc3f7", "#81c784", "#f5f3f7"];
                let at = SWATCHES.iter().position(|s| s.eq_ignore_ascii_case(&this.rec.accent)).map_or(0, |i| i + 1) % SWATCHES.len();
                this.rec.accent = SWATCHES[at].to_string();
                cx.notify();
            }));
        let show = self.rec.show_player;
        let mode = self.rec.reveal_mode.clone();
        let modes = ["portrait", "compact", "sheet", "spell", "ability", "item"].map(|k| (k.to_string(), t(&format!("rec.cardType.{k}"))));
        let mode_label = modes.iter().find(|(k, _)| *k == mode).map(|(_, l)| l.clone()).unwrap_or_default();
        let area = |a: &Entity<TextArea>, rows: f32| div().w_full().h(px(rows * 24. + 18. + 2.)).px(px(10.)).py(px(9.)).rounded(px(8.)).bg(rgb(FIELD_BG)).border_1().border_color(white(0.13)).overflow_hidden().child(a.clone());
        let user = self.rec.reveal_user.clone();
        let mode_for_reveal = mode.clone();
        let card = Self::rec_card("rec-char", 820., window)
            .child(Self::rec_header(window, t("rec.viewerSafeProfile"), t("rec.charPresentation"), |this, cx| {
                this.rec.char_open = false;
                cx.notify();
            }, cx))
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .gap(px(12.))
                    .child(col(350.9, Self::rec_label(t("rec.charName"), field(&ed.name, FIELD_BG))))
                    .child(col(150.4, Self::rec_label(t("rec.class"), field(&ed.class, FIELD_BG))))
                    .child(col(250.7, Self::rec_label(t("rec.level"), field(&ed.level, FIELD_BG)))),
            )
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .gap(px(12.))
                    .child(col(350.9, Self::rec_label(t("rec.portrait"), file_field("rec-portrait", &self.rec.portrait, false, cx))))
                    .child(col(150.4, Self::rec_label(t("rec.fullBodyArt"), file_field("rec-artwork", &self.rec.artwork, true, cx))))
                    .child(col(250.7, Self::rec_label(t("rec.accent"), div().h(px(44.)).flex().items_center().child(colour)))),
            )
            .child(div().mt(px(16.)).child(Self::rec_label(t("rec.approvedFields"), area(&ed.card, 6.))))
            .child(
                div()
                    .id("rec-show-name")
                    .mt(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(24.))
                    .cursor_pointer()
                    .child(checkbox("rec-show-name-box", show))
                    .child(t("rec.showPlayerName"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.rec.show_player = !this.rec.show_player;
                        cx.notify();
                    })),
            )
            .child(div().mt(px(14.)).px(px(12.)).py(px(10.)).rounded(px(9.)).bg(rgba(0xd6a45619)).border_1().border_color(rgba(0xd6a4563d)).text_size(px(12.)).line_height(px(18.)).text_color(rgb(0xd9cfb7)).whitespace_normal().child(t("rec.privacyNote")))
            .child(
                div()
                    .mt(px(22.))
                    .flex()
                    .justify_end()
                    .gap(px(12.))
                    .child(plain("rec-char-cancel", rgb(INK)).child(t("common.cancel")).on_click(cx.listener(|this, _, _, cx| {
                        this.rec.char_open = false;
                        cx.notify();
                    })))
                    .child(plain("rec-char-save", rgb(INK)).child(t("rec.savePublicProfile")).on_click(cx.listener(move |this, _, _, cx| {
                        if !busy && name_ok {
                            this.rec_save_character(cx);
                        }
                    }))),
            )
            .child(
                div()
                    .mt(px(18.))
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(white(0.1))
                    .flex()
                    .flex_col()
                    .child(div().child(t("rec.showCardNow")))
                    .child(
                        div()
                            .mt(px(16.))
                            .flex()
                            .gap(px(12.))
                            .child(col(350.9, Self::rec_label(t("rec.cardType"), self.rec_select("card_type", mode_label, modes.to_vec(), Some(350.9), FIELD_BG, window, cx))))
                            .child(col(150.4, Self::rec_label(t("rec.title"), field(&ed.reveal_title, FIELD_BG)))),
                    )
                    .child(area(&ed.reveal_fields, 4.))
                    .child(div().mt(px(6.)).flex().child(plain("rec-reveal-go", rgb(INK)).child(t("rec.reveal8s")).on_click(cx.listener(move |this, _, _, cx| {
                        if !this.rec.busy {
                            this.rec_reveal(mode_for_reveal.clone(), user.clone(), cx);
                        }
                    })))),
            );
        // The reveal button names the user the director picked; here it is always your own card.
        let _ = &card;
        Self::rec_backdrop(card)
    }

    /// The summary of a finished recording.
    fn render_rec_summary(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.rec_current() else { return div().into_any_element() };
        let summary = self.rec.summary.clone().unwrap_or_default();
        let total: f64 = summary.outputs.iter().map(|o| o.bytes).sum();
        let stat = |label: String, value: String| {
            div().flex_1().min_w_0().p(px(12.)).rounded(px(9.)).bg(rgb(CARD_DARK)).flex().flex_col().child(div().text_size(px(11.)).line_height(px(16.5)).text_color(rgb(0x9f9aa7)).child(label)).child(div().mt(px(4.)).font_weight(FontWeight::BOLD).child(value))
        };
        let mut files = div().mt(px(8.)).flex().flex_col().gap(px(7.));
        for output in &summary.outputs {
            files = files.child(
                div()
                    .p(px(9.))
                    .rounded(px(7.))
                    .bg(rgb(CARD_DARK))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().w(px(110.)).flex_none().text_color(rgb(0xaaa5b1)).child(output.kind.clone()))
                    .child(div().flex_1().min_w_0().font_weight(FontWeight::BOLD).child(output.filename.clone()))
                    .child(div().flex_none().text_size(px(13.3)).text_color(rgb(0xaaa5b1)).child(format_bytes(Some(output.bytes)))),
            );
        }
        let id = state.id.clone();
        let _ = id;
        let mut card = Self::rec_card("rec-summary", 680., window)
            .child(Self::rec_header(window, t("rec.recordingSummary"), state.title.clone(), |this, cx| {
                this.rec.summary_open = false;
                cx.notify();
            }, cx))
            .child(
                div()
                    .my(px(20.))
                    .flex()
                    .gap(px(10.))
                    .child(stat(t("rec.status"), state.status.clone()))
                    .child(stat(t("rec.recordedDuration"), format_time(state.elapsed_ms)))
                    .child(stat(t("rec.timelineEvents"), summary.events.to_string()))
                    .child(stat(t("rec.outputSize"), format_bytes(Some(total)))),
            )
            .child(div().child(t("rec.reviewFiles")))
            .child(files);
        if !summary.diagnostics.is_empty() {
            let mut list = div().mt(px(8.)).flex().flex_col().gap(px(7.));
            for d in &summary.diagnostics {
                let color = match d.level.as_str() {
                    "error" => Some(rgb(0xff8792)),
                    "warning" => Some(rgb(0xe8c16f)),
                    _ => None,
                };
                list = list.child(div().when_some(color, |d, c| d.text_color(c)).whitespace_normal().child(div().child(format!("{} {}", d.code, d.message))));
            }
            card = card.child(div().mt(px(16.)).child(t("rec.diagnostics"))).child(list);
        }
        card = card.child(div().mt(px(14.)).px(px(12.)).py(px(10.)).rounded(px(9.)).bg(rgba(0xd6a45619)).border_1().border_color(rgba(0xd6a4563d)).text_size(px(12.)).line_height(px(18.)).text_color(rgb(0xd9cfb7)).whitespace_normal().child(tv("rec.retentionNotice", &[("days", &(state.retention_days as i64).to_string())])));
        Self::rec_backdrop(card)
    }
}

/// activeElapsed: what the recorder last said plus what has passed since.
fn rec_elapsed(state: &RecState) -> f64 {
    if state.red() && state.started_at.is_some() {
        let since = chrono::DateTime::parse_from_rfc3339(&state.updated_at).map(|t| chrono::Utc::now().timestamp_millis() as f64 - t.timestamp_millis() as f64).unwrap_or(0.);
        state.elapsed_ms + since.max(0.)
    } else {
        state.elapsed_ms
    }
}
