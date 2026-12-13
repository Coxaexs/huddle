//! User Settings (settings-dialog.tsx): a dimmed backdrop, the dialog with its sidebar (you, search,
//! the pages by group, the open page's sections on a rail, Terms, Log Out) and the page itself under
//! its title and the ESC button. Password & Security is settings/password-tab.tsx plus
//! settings/security-section.tsx.

use crate::i18n::Upper;
use gpui::{AnyElement, Context, Entity, FontWeight, Hsla, ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px, rgb, rgba};
use serde_json::{Value, json};

use super::Shell;
use crate::i18n::{t, tv};
use crate::input::{InputEvent, Look, TextInput};
use crate::theme::Theme;
use crate::ui;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tab {
    /// Simple's page of tiles.
    Home,
    Password,
    Privacy,
    Activities,
    Voice,
    Appearance,
    Language,
    Notifications,
    Tts,
    Accessibility,
    Dice,
    CustomCss,
    Invites,
    Requests,
    Tutorial,
    Licenses,
}

struct NavItem {
    tab: Tab,
    label: String,
    icon: &'static str,
    desc: String,
}

fn nav() -> Vec<(String, Vec<NavItem>)> {
    let item = |tab, label: String, icon, desc: &str| NavItem { tab, label, icon, desc: desc.to_string() };
    vec![
        (
            t("userSettings.group.user"),
            vec![
                item(Tab::Password, t("userSettings.tab.password"), "shield-check", "Username, email, password and account security"),
                item(Tab::Privacy, t("privacy.tab"), "lock", &t("privacy.navDesc")),
                item(Tab::Activities, t("userSettings.tab.activities"), "activity", "Status sharing, games and Spotify"),
            ],
        ),
        (
            t("userSettings.group.app"),
            vec![
                item(Tab::Voice, t("userSettings.tab.voice"), "mic", "Mic, speakers, mic test, camera and sounds"),
                item(Tab::Appearance, t("userSettings.tab.appearance"), "palette", "Themes, colours and extras"),
                item(Tab::Language, t("settings.nav.language"), "languages", &t("settings.nav.language.desc")),
                item(Tab::Notifications, t("userSettings.tab.notifications"), "bell", "Desktop, phone and email digest"),
                item(Tab::Tts, t("userSettings.tab.tts"), "audio-lines", "Your /tts and /say voice, hearing /tts messages, and live captions"),
                item(Tab::Accessibility, t("userSettings.tab.accessibility"), "eye", "Font size, readability, preview and animation"),
                item(Tab::Dice, t("userSettings.tab.dice"), "dices", "3D dice styles, materials, textures, and roll sound physics"),
                item(Tab::CustomCss, t("userSettings.tab.customUiCss"), "sparkles", "Personal client-side UI styling"),
            ],
        ),
        (
            t("userSettings.group.server"),
            if super::settings_invites::CAN_INVITE.load(std::sync::atomic::Ordering::Relaxed) { vec![item(Tab::Invites, t("userSettings.tab.invites"), "share-2", "Manage server invites and links")] } else { Vec::new() },
        ),
        (
            t("userSettings.group.community"),
            vec![
                item(Tab::Requests, t("userSettings.tab.requests"), "message-square-plus", "Ideas, bug reports and feature requests, sent straight to kiwi & flo"),
                item(Tab::Tutorial, t("userSettings.tab.tutorial"), "graduation-cap", "Replay the welcome tour and theme picker any time"),
                item(Tab::Licenses, t("userSettings.tab.licenses"), "globe", "Software licenses and legal notices"),
            ],
        ),
    ]
}

/// The sections of a page that the sidebar rail jumps to, by their place in the page.
fn anchors(tab: Tab) -> Vec<(String, usize)> {
    match tab {
        Tab::Password => vec![(t("account.username").into(), 0), (t("account.email").into(), 1), (t("account.password").into(), 2), (t("header.e2eeBackupTitle").into(), 6), (t("account.deleteTitle").into(), 7)],
        Tab::Privacy => vec![(t("privacy.dmTitle"), 0), (t("privacy.streamerTitle"), 1)],
        Tab::Voice => vec![
            (t("settings.voice.devices"), 0),
            (t("settings.voice.micTest"), 1),
            (t("settings.voice.inputMode"), 2),
            (t("settings.voice.video"), 5),
            (t("settings.voiceSounds.title"), 6),
            (t("settings.voice.keybinds"), 7),
            (t("settings.voice.spatialAudio"), 8),
            (t("settings.voice.connection"), 9),
        ],
        Tab::Appearance => vec![(t("appearance.tab.installed"), 100), (t("appearance.tab.community"), 101), (t("appearance.tab.look"), 102), (t("appearance.tab.extras"), 103)],
        _ => Vec::new(),
    }
}

/// Accessibility choices, kept on this computer like the web's localStorage.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Access {
    pub chat_font_size: u32,
    pub underline_links: bool,
    pub display_name_styles: bool,
    /// "hover", "always" or "still".
    pub name_motion: String,
    pub motion: bool,
}

impl Default for Access {
    fn default() -> Self {
        Self { chat_font_size: 16, underline_links: false, display_name_styles: true, name_motion: "hover".into(), motion: true }
    }
}

fn access_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("accessibility.json"))
}

pub fn load_access() -> Access {
    let access: Access = access_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    crate::rich::UNDERLINE_LINKS.store(access.underline_links, std::sync::atomic::Ordering::Relaxed);
    access
}

fn save_access(access: &Access) {
    if let Some(path) = access_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, serde_json::to_vec(access).unwrap_or_default());
    }
}

/// Desktop notifications on or off (`huddle-notify`, kept on this computer; on unless turned off).
pub(super) fn notify_setting() -> bool {
    notify_path().and_then(|p| std::fs::read_to_string(p).ok()).is_none_or(|s| s.trim() != "off")
}

fn notify_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("notify"))
}

/// Streamer Mode: off, on while sharing the screen, or always (kept on this computer).
pub(super) fn streamer_setting() -> String {
    streamer_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|s| s.trim().to_string()).filter(|s| ["off", "auto", "on"].contains(&s.as_str())).unwrap_or_else(|| "off".into())
}

/// Streamer Mode is on now (streamerModeActive): "on", or "auto" while sharing your screen (this
/// app does not share screens yet). Read once and kept, as it is asked every frame.
pub(super) fn streamer_active() -> bool {
    use std::sync::atomic::Ordering;
    // HOFFLE_DEV_STREAMER=1 (tests): on, leaving the saved choice alone.
    if std::env::var_os("HOFFLE_DEV_STREAMER").is_some() {
        return true;
    }
    let state = STREAMER.load(Ordering::Relaxed);
    if state == 0 {
        let on = streamer_setting() == "on";
        STREAMER.store(if on { 2 } else { 1 }, Ordering::Relaxed);
        return on;
    }
    state == 2
}

static STREAMER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn streamer_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("streamer-mode"))
}

pub(super) struct Settings {
    pub tab: Tab,
    /// Custom CSS: the code editor.
    pub css_editor: Entity<crate::textarea::TextArea>,
    /// Ideas & Bug Reports.
    pub requests: super::settings_requests::Requests,
    /// The dialog itself holds focus when no field does (the web opens with nothing focused).
    focus: gpui::FocusHandle,
    search: Entity<TextInput>,
    scroll: ScrollHandle,
    status: Option<String>,
    error: Option<String>,
    username: Entity<TextInput>,
    username_password: Entity<TextInput>,
    email: Entity<TextInput>,
    email_password: Entity<TextInput>,
    email_code: Entity<TextInput>,
    pending_email: Option<String>,
    current: Entity<TextInput>,
    next: Entity<TextInput>,
    delete_password: Entity<TextInput>,
    delete_messages: bool,
    deleting: bool,
    security: Security,
    /// Privacy: who may start a conversation (None until loaded), and the line under it.
    dm_policy: Option<String>,
    privacy_status: Option<String>,
    streamer: String,
    /// Language: whether the picker's list is open, and the row under the pointer.
    language_open: bool,
    language_active: usize,
    /// Notifications: desktop on/off (this computer), the ntfy topic and the weekly digest.
    notify: bool,
    ntfy: Entity<TextInput>,
    ntfy_token: Entity<TextInput>,
    ntfy_saved: Option<String>,
    ntfy_status: Option<String>,
    ntfy_busy: bool,
    digest: Option<Value>,
    /// Notifications: the account's quiet hours and keywords ({quiet:{on,from,to,tz},keywords}).
    notify_prefs: Option<Value>,
    kw_draft: Entity<TextInput>,
    quiet_from: Entity<TextInput>,
    quiet_to: Entity<TextInput>,
    digest_status: Option<String>,
    digest_busy: bool,
    /// Licenses: the full AGPL text shown, the package search and category.
    agpl_open: bool,
    license_search: Entity<TextInput>,
    license_category: &'static str,
    /// Activities: sharing switches (this computer) and the three fields.
    share_music: bool,
    /// Activities: the Steam link ({linked, persona, keyConfigured}) and its error.
    steam: Option<Value>,
    /// Text to speech: whether the server has a speech key (GET /api/stt configured).
    speech_server: Option<bool>,
    steam_error: Option<String>,
    share_apps: bool,
    manual_activity: Entity<TextInput>,
    lastfm: Entity<TextInput>,
    track: Entity<TextInput>,
    /// Voice & Video: devices (None until listed), the open select, and the mic choices.
    pub(super) audio: crate::voice::AudioPrefs,
    devices: Option<(Vec<(String, String)>, Vec<(String, String)>)>,
    open_select: Option<&'static str>,
    mic: MicPrefs,
    more_voice: bool,
    /// Which of the voice page's foldouts are open, the sounds list unfolded, a keybind being set.
    open_details: std::collections::HashSet<&'static str>,
    sounds_more: bool,
    pub capturing_key: Option<&'static str>,
    /// Appearance: its sub-tab and the layout choices (kept on this computer).
    appearance_tab: &'static str,
    /// Community themes (None until searched) and the search box.
    community: Option<Vec<Value>>,
    community_search: Entity<TextInput>,
    /// Extras switches kept on this computer, and the features hidden on the account.
    extras: std::collections::HashMap<String, bool>,
    disabled_modules: Vec<String>,
    /// Text-to-Speech choices (this computer) and the preview text.
    tts: TtsPrefs,
    tts_text: Entity<TextInput>,
    _subs: Vec<Subscription>,
}

#[derive(Default)]
struct Security {
    sessions: Option<Vec<Value>>,
    state: Option<Value>,
    error: Option<String>,
    notice: Option<String>,
    busy: bool,
    /// Which change is asking for the password: "setup", "recovery", "passkey" or a passkey id.
    ask: Option<String>,
    setup: Option<(String, String, Vec<Vec<bool>>)>,
    recovery: Option<Vec<String>>,
    disabling: bool,
    password: Option<Entity<TextInput>>,
    code: Option<Entity<TextInput>>,
}

fn field_look() -> Look {
    Look { size: 16., line_height: 24., height: 24., color: gpui::white(), placeholder: gpui::hsla(0., 0., 1., 0.45) }
}

impl Shell {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = cx.new(|cx| {
            TextInput::new(t("userSettings.search"), cx).look(Look { size: 12., line_height: 18., height: 18., color: Theme::ink().into(), placeholder: gpui::hsla(0., 0., 1., 0.45) })
        });
        let search_sub = cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
            InputEvent::Escape => this.close_settings(window, cx),
            _ => cx.notify(),
        });
        let mut subs = vec![search_sub];
        let mut make = |placeholder: &str, masked: bool, value: &str, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| {
                let mut i = TextInput::new(placeholder.to_string(), cx).look(field_look());
                if masked {
                    i = i.masked();
                }
                i.set_text(value.to_string(), cx);
                i
            });
            subs.push(cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Escape => this.close_settings(window, cx),
                InputEvent::Submit => {
                    // Enter in the keyword box adds the word.
                    if this.settings.as_ref().is_some_and(|s| gpui::Focusable::focus_handle(s.kw_draft.read(cx), cx).is_focused(window)) {
                        this.add_keywords(cx);
                    }
                    cx.notify();
                }
                InputEvent::Changed => {
                    this.quiet_times_changed(cx);
                    cx.notify();
                }
            }));
            input
        };
        let username = make("", false, &self.me.username.clone(), window, cx);
        let username_password = make("", true, "", window, cx);
        if self.account_email.is_none() {
            self.account_email = self.me.email.clone().filter(|e| !e.is_empty());
        }
        let email_now = self.account_email.clone().unwrap_or_default();
        let email = make(&t("emailPrompt.placeholder"), false, &email_now, window, cx);
        let email_password = make("", true, "", window, cx);
        let email_code = make("123456", false, "", window, cx);
        let current = make("", true, "", window, cx);
        let next = make("", true, "", window, cx);
        let delete_password = make("", true, "", window, cx);
        let security = Security { password: Some(make("", true, "", window, cx)), code: Some(make("123456", false, "", window, cx)), ..Default::default() };
        let ntfy = make("https://ntfy.sh/your-secret-topic", false, "", window, cx);
        let ntfy_token = make(&t("settings.ntfy.tokenPlaceholder"), true, "", window, cx);
        let kw_draft = make(&t("notificationSettings.keywordPlaceholder"), false, "", window, cx);
        let quiet_from = make("23:00", false, "23:00", window, cx);
        let quiet_to = make("08:00", false, "08:00", window, cx);
        let tts_text = make("", false, "Hey everyone, this is how I sound.", window, cx);
        let small_look = Look { size: 14., line_height: 18.67, height: 18.67, color: gpui::white(), placeholder: gpui::hsla(0., 0., 1., 0.45) };
        let mut small = |placeholder: &str, value: &str, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| {
                let mut i = TextInput::new(placeholder.to_string(), cx).look(small_look);
                i.set_text(value.to_string(), cx);
                i
            });
            subs.push(cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Escape => this.close_settings(window, cx),
                _ => cx.notify(),
            }));
            input
        };
        let manual_activity = small(&t("settings.activities.placeholder"), "", window, cx);
        let lastfm = small(&t("settings.activities.lastfmPlaceholder"), &self.me.lastfm_username.clone().unwrap_or_default(), window, cx);
        let track = small(&t("settings.activities.trackSearchPlaceholder"), "", window, cx);
        let community_search = small(&t("settings.appearance.searchThemesPlaceholder"), "", window, cx);
        let license_search = cx.new(|cx| {
            TextInput::new(t("settings.licenses.searchPlaceholder"), cx).look(Look { size: 12., line_height: 16., height: 16., color: gpui::white(), placeholder: rgb(0x80848e).into() })
        });
        subs.push(cx.subscribe_in(&license_search, window, |this, _, event, window, cx| match event {
            InputEvent::Escape => this.close_settings(window, cx),
            _ => cx.notify(),
        }));
        // Custom CSS: what you type applies as you type (setClientUiCss on every change).
        let css_editor = cx.new(|cx| {
            let mut area = crate::textarea::TextArea::new(
                &t("settings.css.placeholder"),
                cx,
            )
            .text(12., 16.)
            .min_height(194.)
            .max_lines(12)
            .enter_newline()
            .color(rgb(0xe5e7eb))
            .placeholder_color(rgb(0x6b7280));
            area.set_value(crate::theme::load_client_css().css, cx);
            area
        });
        subs.push(cx.subscribe_in(&css_editor, window, |_, editor, event, window, cx| {
            if matches!(event, crate::textarea::AreaEvent::Changed) {
                let css = editor.read(cx).value();
                crate::theme::set_client_css(&css, crate::theme::load_client_css().enabled);
                window.refresh();
                cx.notify();
            }
        }));
        let requests = self.new_requests(window, cx);
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.settings = Some(Settings {
            css_editor,
            requests,
            tab: if self.simple() { Tab::Home } else { Tab::Password },
            focus,
            search,
            scroll: ScrollHandle::new(),
            status: None,
            error: None,
            username,
            username_password,
            email,
            email_password,
            email_code,
            pending_email: None,
            current,
            next,
            delete_password,
            delete_messages: false,
            deleting: false,
            security,
            dm_policy: None,
            privacy_status: None,
            streamer: streamer_setting(),
            language_open: false,
            language_active: 0,
            notify: notify_setting(),
            ntfy,
            ntfy_token,
            notify_prefs: None,
            kw_draft,
            quiet_from,
            quiet_to,
            ntfy_saved: None,
            ntfy_status: None,
            ntfy_busy: false,
            digest: None,
            digest_status: None,
            digest_busy: false,
            agpl_open: false,
            license_search,
            license_category: "all",
            share_music: sharing_flag("music"),
            steam: None,
            speech_server: None,
            steam_error: None,
            share_apps: sharing_flag("apps"),
            manual_activity,
            lastfm,
            track,
            audio: crate::voice::load_prefs(),
            devices: None,
            open_select: None,
            mic: load_mic(),
            more_voice: false,
            open_details: Default::default(),
            sounds_more: false,
            capturing_key: None,
            appearance_tab: "installed",
            community: None,
            community_search,
            extras: load_extras(),
            tts: load_tts(),
            tts_text,
            disabled_modules: self.me.disabled_modules.clone(),
            _subs: subs,
        });
        self.load_security(cx);
        // The system's microphones and speakers (opening the audio module takes a moment).
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { crate::voice::list_devices() }).await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.settings.as_mut() {
                    s.devices = Some(found);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        self.settings_call(
            cx,
            |c| c.settings_get("/api/settings/privacy"),
            |this, result, _| {
                if let Some(s) = this.settings.as_mut() {
                    s.dm_policy = Some(result.ok().and_then(|v| v.get("dmPolicy").and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| "everyone".into()));
                }
            },
        );
        self.settings_call(
            cx,
            |c| c.settings_get("/api/push/ntfy"),
            |this, result, cx| {
                if let (Some(s), Ok(v)) = (this.settings.as_mut(), result) {
                    s.ntfy_saved = v.get("endpoint").and_then(Value::as_str).map(str::to_string);
                    if let Some(endpoint) = s.ntfy_saved.clone() {
                        s.ntfy.update(cx, |i, cx| i.set_text(endpoint, cx));
                    }
                }
            },
        );
        self.settings_call(
            cx,
            |c| c.settings_get("/api/auth/session"),
            |this, result, cx| {
                if let (Some(s), Ok(v)) = (this.settings.as_mut(), result) {
                    if let Some(n) = v.get("user").and_then(|u| u.get("notify")).cloned() {
                        let time = |k: &str| n.get("quiet").and_then(|q| q.get(k)).and_then(Value::as_str).map(str::to_string);
                        if let Some(f) = time("from") {
                            s.quiet_from.update(cx, |i, cx| i.set_text(f, cx));
                        }
                        if let Some(t) = time("to") {
                            s.quiet_to.update(cx, |i, cx| i.set_text(t, cx));
                        }
                        s.notify_prefs = Some(n);
                    }
                }
            },
        );
        self.settings_call(
            cx,
            |c| c.settings_get("/api/digest"),
            |this, result, _| {
                if let (Some(s), Ok(v)) = (this.settings.as_mut(), result) {
                    s.digest = Some(v);
                }
            },
        );
        cx.notify();
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.take().is_some() {
            self.stop_mic_test();
            window.focus(&gpui::Focusable::focus_handle(&self.composer, cx));
            cx.notify();
        }
    }

    /// A line for the open settings page (the chat's notice bar is hidden behind the dialog).
    pub(super) fn settings_note(&mut self, text: &str, cx: &mut Context<Self>) {
        match self.settings.as_mut() {
            Some(s) => {
                s.status = Some(text.to_string());
                cx.notify();
            }
            None => self.set_notice(text, cx),
        }
    }

    /// Development: the n-th page of the sidebar.
    pub(super) fn dev_settings_page(&mut self, n: usize, cx: &mut Context<Self>) {
        if let Some(tab) = nav().into_iter().flat_map(|(_, items)| items).nth(n).map(|i| i.tab) {
            self.settings_tab(tab, cx);
        }
        // HOFFLE_DEV_AP_TAB=installed|community|look|extras: that Appearance tab.
        if let (Ok(tab), Some(s)) = (std::env::var("HOFFLE_DEV_AP_TAB"), self.settings.as_mut()) {
            s.appearance_tab = match tab.as_str() {
                "community" => "community",
                "look" => "look",
                "extras" => "extras",
                _ => "installed",
            };
        }
        // HOFFLE_DEV_LANG_OPEN=1: the language list open.
        if std::env::var("HOFFLE_DEV_LANG_OPEN").is_ok()
            && let Some(s) = self.settings.as_mut()
        {
            s.language_open = true;
        }
    }

    pub(super) fn dev_settings_scroll(&mut self, y: f32) {
        if let Some(s) = self.settings.as_ref() {
            s.scroll.set_offset(gpui::point(px(0.), px(-y)));
        }
    }

    pub(super) fn settings_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if let Some(s) = self.settings.as_mut() {
            s.tab = tab;
            s.status = None;
            s.error = None;
            s.scroll.set_offset(gpui::point(px(0.), px(0.)));
            cx.notify();
        }
        if tab == Tab::Requests {
            self.load_requests(cx);
        }
        if tab == Tab::Invites {
            self.load_invites(cx);
        }
        if tab == Tab::Activities {
            self.load_steam(cx);
        }
        if tab == Tab::Tts {
            self.settings_call(cx, |c| c.settings_get("/api/stt"), |this, result, _| {
                if let Some(s) = this.settings.as_mut() {
                    s.speech_server = Some(result.ok().and_then(|v| v.get("configured").and_then(Value::as_bool)).unwrap_or(false));
                }
            });
        }
    }

    fn load_steam(&self, cx: &mut Context<Self>) {
        self.settings_call(cx, |c| c.settings_get("/api/integrations/steam"), |this, result, _| {
            if let (Some(s), Ok(v)) = (this.settings.as_mut(), result) {
                s.steam = Some(v);
            }
        });
    }

    /// The chosen microphone and speaker as (id, name), for the mic test.
    pub(super) fn chosen_audio_devices(&self) -> (Option<(String, String)>, Option<(String, String)>) {
        let Some(s) = self.settings.as_ref() else { return (None, None) };
        let (inputs, outputs) = s.devices.clone().unwrap_or_default();
        let pick = |id: &Option<String>, list: &[(String, String)]| id.as_ref().filter(|i| !i.is_empty()).map(|i| list.iter().find(|(d, _)| d == i).cloned().unwrap_or((i.clone(), String::new())));
        (pick(&s.audio.input, &inputs), pick(&s.audio.output, &outputs))
    }

    pub(super) fn settings_status(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        if let Some(s) = self.settings.as_mut() {
            s.status = text;
        }
        cx.notify();
    }

    /// The status clears itself, unless something else was said since.
    pub(super) fn settings_status_if(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.settings.as_ref().is_some_and(|s| s.status.as_deref() == Some(text)) {
            self.settings_status(None, cx);
        }
    }

    pub(super) fn settings_error(&mut self, text: String, cx: &mut Context<Self>) {
        if let Some(s) = self.settings.as_mut() {
            s.error = Some(text);
        }
        cx.notify();
    }

    /// A settings request off the main thread; its answer goes to `done`.
    fn settings_call(&self, cx: &mut Context<Self>, call: impl FnOnce(&crate::api::Client) -> anyhow::Result<Value> + Send + 'static, done: impl FnOnce(&mut Self, anyhow::Result<Value>, &mut Context<Self>) + 'static) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { call(&client) }).await;
            this.update(cx, |this, cx| {
                done(this, result, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_security(&self, cx: &mut Context<Self>) {
        self.settings_call(
            cx,
            |c| Ok(json!({ "sessions": c.settings_get("/api/settings/sessions")?.get("sessions").cloned(), "state": c.settings_get("/api/settings/two-factor")? })),
            |this, result, _| {
                let Some(s) = this.settings.as_mut() else { return };
                match result {
                    Ok(v) => {
                        s.security.sessions = v.get("sessions").and_then(Value::as_array).cloned();
                        s.security.state = v.get("state").cloned();
                    }
                    Err(_) => s.security.error = Some(t("security.loadFailed")),
                }
            },
        );
        // Whether the account has an email, and a code waiting.
        self.settings_call(
            cx,
            |c| c.settings_get("/api/settings/email"),
            |this, result, cx| {
                if let (Some(s), Ok(v)) = (this.settings.as_mut(), result) {
                    s.pending_email = v.get("pending").and_then(Value::as_str).map(str::to_string);
                    if let Some(email) = v.get("email").and_then(Value::as_str) {
                        this.account_email = Some(email.to_string());
                        let input = s.email.clone();
                        input.update(cx, |i, cx| i.set_text(email.to_string(), cx));
                    }
                }
            },
        );
    }

    fn text_of(input: &Entity<TextInput>, cx: &Context<Self>) -> String {
        input.read(cx).text()
    }

    fn save_username(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.error = None;
        let (name, password) = (Self::text_of(&s.username, cx).trim().to_string(), Self::text_of(&s.username_password, cx));
        self.settings_call(
            cx,
            move |c| c.settings_post("/api/settings/username", json!({ "username": name, "password": password })),
            |this, result, cx| {
                let Some(s) = this.settings.as_mut() else { return };
                s.username_password.update(cx, |i, cx| i.set_text("", cx));
                match result {
                    Ok(v) => {
                        if let Some(name) = v.pointer("/user/username").and_then(Value::as_str) {
                            s.status = Some(format!("You are now @{name}. Sign in with this name from now on."));
                            this.me.username = name.to_string();
                        }
                    }
                    Err(e) => s.error = Some(if e.to_string().is_empty() { "Could not change your username.".into() } else { e.to_string() }),
                }
            },
        );
    }

    fn save_email(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.error = None;
        let (email, password) = (Self::text_of(&s.email, cx).trim().to_string(), Self::text_of(&s.email_password, cx));
        self.settings_call(
            cx,
            move |c| c.settings_post("/api/settings/email", json!({ "email": email, "password": password })),
            |this, result, cx| {
                let Some(s) = this.settings.as_mut() else { return };
                s.email_password.update(cx, |i, cx| i.set_text("", cx));
                match result {
                    Ok(v) => {
                        let pending = v.get("pending").and_then(Value::as_str).unwrap_or_default().to_string();
                        s.status = Some(format!("We mailed a code to {pending}. Enter it below to finish."));
                        s.pending_email = Some(pending);
                    }
                    Err(e) => s.error = Some(if e.to_string().is_empty() { "Could not send the code.".into() } else { e.to_string() }),
                }
            },
        );
    }

    fn verify_email(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.error = None;
        let code = Self::text_of(&s.email_code, cx);
        self.settings_call(
            cx,
            move |c| c.settings_post("/api/settings/email/verify", json!({ "code": code })),
            |this, result, cx| {
                let Some(s) = this.settings.as_mut() else { return };
                match result {
                    Ok(v) => {
                        s.pending_email = None;
                        s.email_code.update(cx, |i, cx| i.set_text("", cx));
                        s.status = Some("Email verified. Password reset links will go there.".into());
                        this.account_email = v.pointer("/user/email").and_then(Value::as_str).map(str::to_string);
                    }
                    Err(e) => s.error = Some(if e.to_string().is_empty() { "Could not save your email.".into() } else { e.to_string() }),
                }
            },
        );
    }

    fn save_password(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.error = None;
        let (current, next) = (Self::text_of(&s.current, cx), Self::text_of(&s.next, cx));
        self.settings_call(
            cx,
            move |c| {
                let done = c.settings_post("/api/settings/password", json!({ "current": current, "next": next }))?;
                crate::e2ee::rekey_password_backup(c, &next);
                Ok(done)
            },
            |this, result, cx| {
                let Some(s) = this.settings.as_mut() else { return };
                match result {
                    Ok(_) => {
                        s.current.update(cx, |i, cx| i.set_text("", cx));
                        s.next.update(cx, |i, cx| i.set_text("", cx));
                        s.status = Some("Password changed. Other devices were signed out.".into());
                    }
                    Err(e) => s.error = Some(if e.to_string().is_empty() { "Could not save.".into() } else { e.to_string() }),
                }
            },
        );
    }

    fn delete_account(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        // window.confirm first, as the web does.
        let text = if s.delete_messages { "Delete your account and all your messages? This cannot be undone." } else { "Delete your account? This cannot be undone." };
        self.confirm = Some(super::context_menu::Confirm {
            title: "Delete my account".into(),
            text: text.into(),
            ok: "Delete my account".into(),
            cancel: t("common.cancel"),
            action: super::context_menu::ConfirmAction::DeleteAccount,
        });
        cx.notify();
    }

    pub(super) fn delete_account_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.error = None;
        s.deleting = true;
        let (password, messages) = (Self::text_of(&s.delete_password, cx), s.delete_messages);
        self.settings_call(
            cx,
            move |c| c.settings_delete("/api/settings/account", json!({ "password": password, "deleteMessages": messages })),
            |this, result, cx| match result {
                Ok(_) => this.sign_out(cx),
                Err(e) => {
                    if let Some(s) = this.settings.as_mut() {
                        s.deleting = false;
                        s.delete_password.update(cx, |i, cx| i.set_text("", cx));
                        s.error = Some(if e.to_string().is_empty() { "Could not delete the account.".into() } else { e.to_string() });
                    }
                }
            },
        );
    }

    /// security-section.tsx `run`: busy while it goes, its error shown under the sections.
    fn security_run(&mut self, cx: &mut Context<Self>, call: impl FnOnce(&crate::api::Client) -> anyhow::Result<Value> + Send + 'static, done: impl FnOnce(&mut Self, Value, &mut Context<Self>) + 'static) {
        let Some(s) = self.settings.as_mut() else { return };
        s.security.error = None;
        s.security.notice = None;
        s.security.busy = true;
        self.settings_call(cx, call, move |this, result, cx| {
            if let Some(s) = this.settings.as_mut() {
                s.security.busy = false;
            }
            match result {
                Ok(v) => done(this, v, cx),
                Err(e) => {
                    if let Some(s) = this.settings.as_mut() {
                        s.security.error = Some(if e.to_string().is_empty() { t("security.failed") } else { e.to_string() });
                    }
                }
            }
        });
    }

    fn security_password(&self, cx: &Context<Self>) -> String {
        self.settings.as_ref().and_then(|s| s.security.password.as_ref()).map(|p| p.read(cx).text()).unwrap_or_default()
    }

    fn security_code(&self, cx: &Context<Self>) -> String {
        self.settings.as_ref().and_then(|s| s.security.code.as_ref()).map(|p| p.read(cx).text()).unwrap_or_default()
    }

    fn clear_security_inputs(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.settings.as_mut() {
            for input in [s.security.password.clone(), s.security.code.clone()].into_iter().flatten() {
                input.update(cx, |i, cx| i.set_text("", cx));
            }
        }
    }

    fn sign_out_session(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let others = id.is_none();
        let body = match id {
            Some(id) => json!({ "id": id }),
            None => json!({ "others": true }),
        };
        self.security_run(
            cx,
            move |c| c.settings_delete("/api/settings/sessions", body),
            move |this, v, _| {
                if let Some(s) = this.settings.as_mut() {
                    s.security.sessions = v.get("sessions").and_then(Value::as_array).cloned();
                    if others {
                        s.security.notice = Some(t("security.signedOutOthers"));
                    }
                }
            },
        );
    }

    fn start_two_factor(&mut self, cx: &mut Context<Self>) {
        let password = self.security_password(cx);
        self.security_run(
            cx,
            move |c| c.settings_post("/api/settings/two-factor", json!({ "action": "setup", "password": password })),
            |this, v, cx| {
                let secret = v.get("secret").and_then(Value::as_str).unwrap_or_default().to_string();
                let uri = v.get("uri").and_then(Value::as_str).unwrap_or_default().to_string();
                let qr = qrcodegen::QrCode::encode_text(&uri, qrcodegen::QrCodeEcc::Medium)
                    .map(|q| (0..q.size()).map(|y| (0..q.size()).map(|x| q.get_module(x, y)).collect()).collect())
                    .unwrap_or_default();
                this.clear_security_inputs(cx);
                if let Some(s) = this.settings.as_mut() {
                    s.security.setup = Some((secret, uri, qr));
                    s.security.ask = None;
                }
            },
        );
    }

    fn confirm_two_factor(&mut self, cx: &mut Context<Self>) {
        let code = self.security_code(cx);
        self.security_run(
            cx,
            move |c| c.settings_post("/api/settings/two-factor", json!({ "action": "enable", "code": code })),
            |this, v, cx| {
                this.clear_security_inputs(cx);
                if let Some(s) = this.settings.as_mut() {
                    s.security.setup = None;
                    s.security.recovery = v.get("recoveryCodes").and_then(Value::as_array).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect());
                }
                this.load_security(cx);
            },
        );
    }

    fn new_recovery_codes(&mut self, cx: &mut Context<Self>) {
        let password = self.security_password(cx);
        self.security_run(
            cx,
            move |c| c.settings_post("/api/settings/two-factor", json!({ "action": "recovery", "password": password })),
            |this, v, cx| {
                this.clear_security_inputs(cx);
                if let Some(s) = this.settings.as_mut() {
                    s.security.ask = None;
                    s.security.recovery = v.get("recoveryCodes").and_then(Value::as_array).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect());
                }
                this.load_security(cx);
            },
        );
    }

    fn turn_off_two_factor(&mut self, cx: &mut Context<Self>) {
        let (password, code) = (self.security_password(cx), self.security_code(cx));
        self.security_run(
            cx,
            move |c| c.settings_post("/api/settings/two-factor", json!({ "action": "disable", "password": password, "code": code })),
            |this, _, cx| {
                this.clear_security_inputs(cx);
                if let Some(s) = this.settings.as_mut() {
                    s.security.disabling = false;
                    s.security.notice = Some(t("security.twoStepOff"));
                }
                this.load_security(cx);
            },
        );
    }

    fn remove_passkey(&mut self, id: String, cx: &mut Context<Self>) {
        let password = self.security_password(cx);
        self.security_run(
            cx,
            move |c| c.settings_delete("/api/settings/passkeys", json!({ "id": id, "password": password })),
            |this, _, cx| {
                this.clear_security_inputs(cx);
                if let Some(s) = this.settings.as_mut() {
                    s.security.ask = None;
                }
                this.load_security(cx);
            },
        );
    }

    /// "Download my data": the export, saved where the user picks.
    fn download_data(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let dir = dirs::download_dir().unwrap_or_else(std::env::temp_dir);
        let chosen = cx.prompt_for_new_path(&dir, Some("hoffle-data.json"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            let saved = cx.background_executor().spawn(async move { client.export_data().and_then(|bytes| Ok(std::fs::write(&path, bytes)?)) }).await;
            this.update(cx, |this, cx| {
                if let (Some(s), Err(e)) = (this.settings.as_mut(), saved) {
                    s.security.error = Some(e.to_string());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // -------------------------------------------------------------- rendering

    pub(super) fn render_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.settings.as_ref()?;
        // Development: HOFFLE_DEV_SETTINGS_SCROLL=<px>, kept while the page grows.
        if let Some(y) = std::env::var("HOFFLE_DEV_SETTINGS_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
            let max = f32::from(s.scroll.max_offset().height);
            s.scroll.set_offset(gpui::point(px(0.), px(-y.min(max))));
        }
        let size = window.viewport_size();
        let (vw, vh) = (f32::from(size.width), f32::from(size.height));
        let w = 1180f32.min(vw * 0.95).min(vw - 48.);
        let h = 840f32.min(vh * 0.92).min(vh - 48.);
        Some(
            div()
                .id("settings-overlay")
                .absolute()
                .inset_0()
                // Hides the chat beneath from hover: without it a card's tooltip (bounds-checked) kept showing over Settings.
                .occlude()
                .bg(rgba(0x000000c7))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("settings-modal")
                        .track_focus(&s.focus)
                        // `.modal`'s 10px top margin: centred, it sits 5px low.
                        .mt(px(10.))
                        .w(px(w))
                        .h(px(h))
                        .rounded(px(18.))
                        .bg(Theme::paper())
                        .border_1()
                        .border_color(rgba(0xffffff1a))
                        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.75), offset: gpui::point(px(0.), px(28.)), blur_radius: px(80.), spread_radius: px(0.) }])
                        .overflow_hidden()
                        .flex()
                        // Simple has no sidebar: Home's tiles and a Back pill instead.
                        .when(!self.simple(), |d| d.child(self.render_settings_sidebar(s, window, cx)))
                        .child(self.render_settings_main(s, window, cx)),
                )
                .into_any_element(),
        )
    }

    fn render_settings_sidebar(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let muted: Hsla = Theme::muted().into();
        let query = s.search.read(cx).text().trim().to_lowercase();
        let search_focused = gpui::Focusable::focus_handle(s.search.read(cx), cx).is_focused(window);
        let me = &self.me;
        let user = div()
            .flex_none()
            .px(px(12.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(rgba(0xffffff0a))
            .border_1()
            .border_color(rgba(0xffffff0f))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(ui::avatar_with(self.picture(&me.avatar_url), &me.avatar, &me.color, me.name(), 36., 16., FontWeight::NORMAL, Theme::ink().into()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(13.)).line_height(px(19.5)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(ui::fit(window, me.name(), FontWeight::BOLD, 13., px(149.))))
                    .child(
                        div()
                            .id("settings-edit-profiles")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(11.))
                            .line_height(px(16.5))
                            .text_color(Theme::lavender())
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .child(t("userSettings.editProfiles"))
                            .child(ui::icon("pen-line", 11., Theme::lavender()))
                            .on_click(cx.listener(|this, _, window, cx| this.open_profile_editor(window, cx))),
                    ),
            );
        let search = div()
            .flex_none()
            .relative()
            .h(px(36.))
            .pl(px(32.))
            .pr(px(12.))
            .rounded(px(8.))
            .bg(rgba(0x0000004d))
            .border_1()
            .border_color(if search_focused { Hsla::from(Theme::lavender()) } else { rgba(0xffffff1a).into() })
            .flex()
            .items_center()
            .child(div().absolute().left(px(9.)).top(px(10.)).child(ui::icon("search", 14., muted)))
            .child(div().flex_1().child(s.search.clone()));
        let mut groups = div().flex().flex_col().gap(px(14.));
        for (title, items) in nav() {
            let shown: Vec<NavItem> = items
                .into_iter()
                .filter(|i| query.is_empty() || i.label.to_lowercase().contains(&query) || i.desc.to_lowercase().contains(&query))
                .collect();
            if shown.is_empty() {
                continue;
            }
            let mut section = div().flex().flex_col().gap(px(3.)).child(
                div().pt(px(6.)).px(px(12.)).pb(px(2.)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(muted).child(title.upper()),
            );
            for item in shown {
                let active = s.tab == item.tab;
                let tab = item.tab;
                section = section.child(
                    Self::settings_nav_button(SharedString::from(format!("sn-{:?}", item.tab)), item.icon, item.label.clone(), active)
                        .on_click(cx.listener(move |this, _, _, cx| this.settings_tab(tab, cx))),
                );
                if active {
                    if let Some(rail) = self.render_settings_rail(s, cx) {
                        section = section.child(rail);
                    }
                }
            }
            groups = groups.child(section);
        }
        div()
            .id("settings-sidebar")
            .w(px(250.))
            .flex_none()
            .h_full()
            .bg(Theme::panel())
            .border_r_1()
            .border_color(rgba(0xffffff14))
            .overflow_y_scroll()
            .px(px(14.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(user)
            .child(search)
            .child(groups.flex_1())
            .child(
                Self::settings_nav_button("settings-terms".into(), "file-text", "Terms & Privacy".into(), false)
                    .on_click(|_, _, cx| cx.open_url("https://hoffle.online/terms")),
            )
            .child(
                div()
                    .id("settings-logout")
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(12.))
                    .pt(px(10.))
                    .pb(px(8.))
                    .rounded(px(8.))
                    .border_t_1()
                    .border_color(rgba(0xffffff14))
                    .text_size(px(13.))
                    .line_height(px(19.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(0xf87171))
                    .cursor_pointer()
                    .hover(|s| s.bg(Hsla::from(rgb(0xef4444)).opacity(0.15)).text_color(rgb(0xfca5a5)))
                    .child(ui::icon("log-out", 16., rgb(0xf87171)))
                    .child(t("userSettings.logOut"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings = None;
                        this.sign_out(cx);
                    })),
            )
            .into_any_element()
    }

    fn settings_nav_button(id: SharedString, icon: &'static str, label: String, active: bool) -> gpui::Stateful<gpui::Div> {
        let color: Hsla = if active { gpui::white() } else { rgb(0xb5bac1).into() };
        div()
            .id(id)
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(8.))
            .text_size(px(13.))
            .line_height(px(19.5))
            .font_weight(if active { FontWeight::BOLD } else { FontWeight::MEDIUM })
            .text_color(color)
            .cursor_pointer()
            .when(active, |d| d.bg(rgba(0xffffff1f)))
            .when(!active, |d| d.hover(|s| s.bg(rgba(0xffffff0f)).text_color(rgb(0xf2f3f5))))
            .child(ui::icon(icon, 16., color))
            .child(label)
    }

    /// `.settings-subnav`: the open page's sections, the one in view marked.
    fn render_settings_rail(&self, s: &Settings, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = anchors(s.tab);
        if list.len() < 2 {
            return None;
        }
        if s.tab == Tab::Appearance {
            let rail_color: Hsla = Hsla::from(Theme::muted()).opacity(0.35);
            let mut rail = div().mt(px(2.)).mb(px(6.)).ml(px(20.)).border_l_1().border_color(rail_color).flex().flex_col();
            for (label, key) in [(t("appearance.tab.installed"), "installed"), (t("appearance.tab.community"), "community"), (t("appearance.tab.look"), "look"), (t("appearance.tab.extras"), "extras")] {
                let active = s.appearance_tab == key;
                rail = rail.child(
                    div()
                        .id(SharedString::from(format!("rail-ap-{key}")))
                        .ml(px(-1.))
                        .pl(px(14.))
                        .pr(px(12.))
                        .py(px(6.))
                        .border_l_2()
                        .border_color(if active { Theme::ink().into() } else { gpui::transparent_black() })
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                        .text_color(if active { Theme::ink() } else { Theme::muted() })
                        .cursor_pointer()
                        .hover(|s| s.text_color(Theme::ink()))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.settings.as_mut() {
                                s.appearance_tab = key;
                                cx.notify();
                            }
                        })),
                );
            }
            return Some(rail.into_any_element());
        }
        let top = s.scroll.logical_scroll_top().0;
        // Scrolled to the end, the last section is the one being read.
        let at_end = s.scroll.max_offset().height > px(0.) && -s.scroll.offset().y >= s.scroll.max_offset().height - px(1.);
        let current = if at_end { list[list.len() - 1].1 } else { list.iter().rev().find(|(_, ix)| *ix <= top).map_or(0, |(_, ix)| *ix) };
        let rail_color: Hsla = Hsla::from(Theme::muted()).opacity(0.35);
        let mut rail = div().mt(px(2.)).mb(px(6.)).ml(px(20.)).border_l_1().border_color(rail_color).flex().flex_col();
        for (label, ix) in list {
            let active = ix == current;
            let scroll = s.scroll.clone();
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("rail-{ix}")))
                    .ml(px(-1.))
                    .pl(px(14.))
                    .pr(px(12.))
                    .py(px(6.))
                    .border_l_2()
                    .border_color(if active { Theme::ink().into() } else { gpui::transparent_black() })
                    .text_size(px(13.))
                    .line_height(px(19.5))
                    .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .text_color(if active { Theme::ink() } else { Theme::muted() })
                    .cursor_pointer()
                    .hover(|s| s.text_color(Theme::ink()))
                    .child(label)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        scroll.scroll_to_item(ix);
                        cx.notify();
                    })),
            );
        }
        Some(rail.into_any_element())
    }

    fn render_settings_main(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let simple = self.simple();
        let title = if s.tab == Tab::Home { t("common.settings") } else { nav().into_iter().flat_map(|(_, items)| items).find(|i| i.tab == s.tab).map(|i| i.label).unwrap_or_default() };
        // `.settings-simple-back`: back to the tiles from any page.
        let back = (simple && s.tab != Tab::Home).then(|| {
            div()
                .id("settings-simple-back")
                .flex_none()
                .mr(px(10.))
                .flex()
                .items_center()
                .gap(px(4.))
                .pl(px(8.))
                .pr(px(12.))
                .py(px(6.))
                .rounded_full()
                .border_1()
                .border_color(Theme::line())
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(Theme::ink())
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(|s| s.bg(Hsla::from(Theme::ink()).opacity(0.06)))
                .child(ui::icon("chevron-left", 18., Theme::ink()))
                .child(t("simpleSettings.back"))
                .on_click(cx.listener(|this, _, _, cx| this.settings_tab(Tab::Home, cx)))
        });
        let topbar = div()
            .flex_none()
            .pt(px(24.))
            .px(px(36.))
            .pb(px(16.))
            .border_b_1()
            .border_color(rgba(0xffffff12))
            .flex()
            .items_center()
            .justify_between()
            .children(back)
            .child(div().flex_1().text_size(px(20.)).line_height(px(30.)).font_weight(FontWeight::EXTRA_BOLD).text_color(Theme::ink()).child(title))
            .child(
                div()
                    .id("settings-esc")
                    .group("settings-esc")
                    .p(px(2.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(34.))
                            .rounded_full()
                            .border_2()
                            .border_color(rgba(0xffffff40))
                            .group_hover("settings-esc", |s| s.border_color(gpui::white()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon("x", 18., rgb(0xb5bac1))),
                    )
                    .child(div().text_size(px(10.)).line_height(px(15.)).font_weight(FontWeight::EXTRA_BOLD).text_color(rgb(0x949ba4)).child("ESC"))
                    .on_click(cx.listener(|this, _, window, cx| this.close_settings(window, cx))),
            );
        let mut content = div()
            .id("settings-content")
            .flex_1()
            .min_h_0()
            .when(!simple, |d| d.max_w(px(860.)))
            .overflow_y_scroll()
            .track_scroll(&s.scroll)
            .pt(px(28.))
            .px(px(44.))
            .pb(px(56.))
            .flex()
            .flex_col();
        let modal_w = 1180f32.min(f32::from(window.viewport_size().width) * 0.95).min(f32::from(window.viewport_size().width) - 48.);
        let page = match s.tab {
            Tab::Home => vec![self.render_simple_home(s, 760f32.min(modal_w - 2. - 88.), window, cx)],
            // `.account-settings`: 18px between its sections.
            Tab::Password => self.render_account_page(s, window, cx).into_iter().enumerate().map(|(n, e)| div().when(n > 0, |d| d.mt(px(18.))).child(e).into_any_element()).collect(),
            Tab::Privacy => self.render_privacy_page(s, cx),
            Tab::Language => self.render_language_page(s, window, cx),
            Tab::Notifications => self.render_notifications_page(s, window, cx),
            Tab::Accessibility => self.render_accessibility_page(cx),
            Tab::Licenses => self.render_licenses_page(s, window, cx),
            Tab::Activities => self.render_activities_page(s, window, cx),
            Tab::Voice => self.render_voice_page(s, window, cx),
            Tab::Appearance => self.render_appearance_page(s, window, cx),
            Tab::Tts => self.render_tts_page(s, window, cx),
            Tab::Dice => self.render_dice_page(window, cx),
            Tab::CustomCss => self.render_css_page(s, cx),
            Tab::Invites => self.render_invites_page(window, cx),
            Tab::Requests => self.render_requests_page(&s.requests, window, cx),
            // Help & tour: the tutorial's lead and button, then the Help dialog's.
            Tab::Tutorial => vec![
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(div().text_size(px(14.)).line_height(px(22.75)).text_color(rgb(0xd1d5dc)).child(t("help.tutorialLead")))
                    .child(div().flex().child(
                        Self::discord_button("tutorial-open".into(), &t("help.openTutorial"), true)
                            .h(px(38.))
                            // onOpenTutorial: Settings closes and the tutorial opens at its first page.
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_settings(window, cx);
                                this.open_tutorial(cx);
                            })),
                    ))
                    .child(div().pt(px(8.)).text_size(px(14.)).line_height(px(22.75)).text_color(rgb(0xd1d5dc)).child(t("help.guideLead")))
                    .child(div().flex().child(
                        Self::discord_button("help-open".into(), &t("help.title"), false).h(px(38.)).bg(gpui::transparent_black()).text_color(Theme::ink()).hover(|s| s.bg(gpui::transparent_black())).on_click(cx.listener(|this, _, window, cx| {
                            this.close_settings(window, cx);
                            this.open_help(window, cx);
                        })),
                    ))
                    .into_any_element(),
            ],
            _ => Vec::new(),
        };
        let home = s.tab == Tab::Home;
        for section in page {
            // Simple (easy.css): every section in the middle, at most 772px across.
            content = if simple && !home {
                // Fixed-width sections (Password & Security's 480px cards) sit in the middle of it.
                content.child(div().w_full().max_w(px(772.)).mx_auto().flex().flex_col().when(s.tab == Tab::Password, |d| d.items_center()).child(section))
            } else {
                content.child(section)
            };
        }
        if let Some(error) = &s.error {
            content = content.child(Self::auth_error(error.clone()).mt(px(12.)));
        }
        if let Some(status) = &s.status {
            content = content.child(div().mt(px(12.)).text_size(px(13.)).line_height(px(19.5)).text_color(Theme::mint()).child(status.clone()));
        }
        div().flex_1().min_w_0().h_full().bg(Theme::chat_bg()).flex().flex_col().child(topbar).child(content).into_any_element()
    }

    // ------------------------------------------------------- password & security

    fn section(id: &str) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(id.to_string()))
            .flex_none()
            .w(px(480.))
            .p(px(18.))
            .rounded(px(12.))
            .bg(rgba(0x00000038))
            .border_1()
            .border_color(Theme::line())
            .flex()
            .flex_col()
    }

    fn section_title(label: &str, icon: Option<&'static str>) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(14.))
            .line_height(px(21.))
            .font_weight(FontWeight::BOLD)
            .text_color(Theme::ink())
            .when_some(icon, |d, i| d.child(ui::icon(i, 16., Theme::ink())))
            .child(label.upper())
    }

    fn hint(text: impl Into<SharedString>) -> gpui::Div {
        div().text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0xaaaeba)).child(text.into())
    }

    fn label(text: &str) -> gpui::Div {
        div().mb(px(6.)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(rgb(0xc9cad2)).child(text.upper())
    }

    fn auth_error(text: String) -> gpui::Div {
        div().px(px(12.)).py(px(10.)).rounded(px(10.)).bg(rgba(0xef6b581a)).text_size(px(13.)).line_height(px(18.2)).text_color(rgb(0xef6b58)).child(text)
    }

    /// An input in settings: 42px, 10px corners, a lavender edge while focused.
    fn field(input: &Entity<TextInput>, window: &Window, cx: &Context<Self>) -> gpui::Div {
        let focused = gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window);
        div()
            .h(px(42.))
            .px(px(12.))
            .rounded(px(10.))
            .bg(rgb(0x17181e))
            .border_1()
            .border_color(if focused { Hsla::from(Theme::lavender()) } else { rgb(0x4b4d5b).into() })
            .flex()
            .items_center()
            .child(div().flex_1().child(input.clone()))
    }

    /// `button.primary` in settings: 42px, accent, dimmed while it cannot be used.
    fn primary(id: String, label: impl Into<SharedString>, enabled: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(id))
            .h(px(42.))
            .px(px(16.))
            .rounded(px(10.))
            .flex()
            .items_center()
            .text_size(px(16.))
            .font_weight(FontWeight::EXTRA_BOLD)
            // CSS `opacity: .45` fades the button as one picture: the dark label sits on the page,
            // not on the faded fill (GPUI fades each shape on its own).
            .when(enabled, |d| d.bg(Theme::lavender()).text_color(rgb(0x15121f)))
            .when(!enabled, |d| d.bg(Hsla::from(Theme::lavender()).opacity(0.45)).text_color(crate::theme::mix(rgb(0x15121f), 0.45, Theme::panel())))
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(crate::theme::mix(Theme::lavender(), 0.9, gpui::white()))))
            .child(label.into())
    }

    /// A plain button (security-section's Cancel, Sign out…): the web leaves these unstyled, so bare 16px text.
    fn plain(id: String, label: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(id))
            .text_size(px(16.))
            .line_height(px(24.))
            .text_color(Theme::ink())
            .cursor_pointer()
            .child(label.into())
    }

    fn render_account_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let left = |row: gpui::Stateful<gpui::Div>| div().flex().child(row);
        // Username.
        let name = s.username.read(cx).text();
        let changed = name.trim() != self.me.username;
        let can = !name.trim().is_empty() && changed && !s.username_password.read(cx).text().is_empty();
        out.push(
            Self::section("acct-username")
                .child(Self::section_title(&t("account.username"), None))
                .child(Self::field(&s.username, window, cx).mt(px(14.)))
                .child(Self::hint(t("account.usernameHint")).mt(px(8.)))
                .when(changed, |d| d.child(Self::label(&t("account.passwordToConfirm")).mt(px(14.))).child(Self::field(&s.username_password, window, cx)))
                .child(left(Self::primary("acct-username-save".into(), t("account.changeUsername"), can).mt(px(16.)).when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.save_username(cx))))))
                .into_any_element(),
        );
        // Email.
        let email_now = self.account_email.clone().or_else(|| self.me.email.clone()).unwrap_or_default();
        let typed = s.email.read(cx).text();
        let changed = typed.trim().to_lowercase() != email_now;
        let can = !typed.trim().is_empty() && changed && !s.email_password.read(cx).text().is_empty();
        let code_ok = s.email_code.read(cx).text().chars().filter(|c| c.is_ascii_digit()).count() == 6;
        out.push(
            Self::section("acct-email")
                .child(Self::section_title(&t("account.email"), None))
                .when(email_now.is_empty(), |d| d.child(Self::auth_error(t("account.noEmailYet")).mt(px(12.))))
                .child(div().mt(px(if email_now.is_empty() { 10. } else { 14. })).child(ui::streamer_hide(Self::field(&s.email, window, cx), streamer_active())))
                .child(Self::hint(t("account.emailHint")).mt(px(8.)))
                .when(changed, |d| d.child(Self::label(&t("account.passwordToConfirm")).mt(px(14.))).child(Self::field(&s.email_password, window, cx)))
                .child(left(
                    Self::primary("acct-email-save".into(), if email_now.is_empty() { t("account.sendCodeAddEmail") } else { t("account.sendCodeChangeEmail") }, can)
                        .mt(px(16.))
                        .when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.save_email(cx)))),
                ))
                .when_some(s.pending_email.clone(), |d, pending| {
                    d.child(Self::label(&tv("account.codeSentTo", &[("email", &(pending).to_string())])).mt(px(14.)))
                        .child(Self::field(&s.email_code, window, cx))
                        .child(left(Self::primary("acct-email-verify".into(), t("account.verifyEmail"), code_ok).mt(px(16.)).when(code_ok, |d| d.on_click(cx.listener(|this, _, _, cx| this.verify_email(cx))))))
                })
                .into_any_element(),
        );
        // Password.
        let can = !s.current.read(cx).text().is_empty() && !s.next.read(cx).text().is_empty();
        out.push(
            Self::section("acct-password")
                .child(Self::section_title(&t("account.password"), None))
                .child(Self::hint(t("account.passwordHint")).mt(px(4.)))
                .child(Self::label(&t("account.currentPassword")).mt(px(14.)))
                .child(Self::field(&s.current, window, cx))
                .child(Self::label(&t("account.newPassword")).mt(px(14.)))
                .child(Self::field(&s.next, window, cx))
                .child(left(Self::primary("acct-password-save".into(), t("account.changePassword"), can).mt(px(16.)).when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.save_password(cx))))))
                .into_any_element(),
        );
        out.extend(self.render_security(s, window, cx));
        out.extend(self.render_e2ee_settings(window, cx));
        // Delete account (not for Hoffle admins).
        if !self.me.is_admin {
            let can = !s.delete_password.read(cx).text().is_empty() && !s.deleting;
            let checked = s.delete_messages;
            out.push(
                div()
                    .id("acct-delete")
                    .flex_none()
                    .w(px(480.))
                    .p(px(16.))
                    .rounded(px(12.))
                    .bg(rgba(0x00000038))
                    .border_1()
                    .border_color(rgba(0xf59e6e73))
                    .flex()
                    .flex_col()
                    .child(Self::section_title(&t("account.deleteTitle"), None))
                    .child(
                        Self::hint(t("account.deleteHint"))
                            .mt(px(4.)),
                    )
                    .child(Self::label(&t("simpleSettings.account")).mt(px(14.)))
                    .child(Self::field(&s.delete_password, window, cx))
                    .child(
                        div()
                            .id("acct-delete-messages")
                            .px(px(12.))
                            .py(px(11.))
                            .rounded(px(12.))
                            .bg(Theme::panel())
                            .border_1()
                            .border_color(Theme::line())
                            .flex()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(t("account.deleteMessagesToo")))
                            .child(
                                div()
                                    .size(px(16.))
                                    .mr(px(1.5))
                                    .rounded(px(3.))
                                    .border_1()
                                    .border_color(if checked { Hsla::from(Theme::lavender()) } else { rgb(0x767676).into() })
                                    .bg(if checked { Hsla::from(Theme::lavender()) } else { rgb(0x3b3b3b).into() })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(checked, |d| d.child(ui::icon("check-bold", 12., rgb(0x15121f)))),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.settings.as_mut() {
                                    s.delete_messages = !s.delete_messages;
                                    cx.notify();
                                }
                            })),
                    )
                    .child(left(
                        div()
                            .id("acct-delete-go")
                            .h(px(40.))
                            .px(px(16.))
                            .rounded(px(8.))
                            .bg(Theme::coral())
                            .flex()
                            .items_center()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .when(!can, |d| d.opacity(0.5))
                            .when(can, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.delete_account(cx))))
                            .child(if s.deleting { t("account.deleting") } else { t("account.deleteMyAccount") }),
                    ))
                    .into_any_element(),
            );
        }
        out
    }

    fn render_security(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sec = &s.security;
        let mut out = Vec::new();
        let ink: Hsla = Theme::ink().into();
        let list_item = |icon: &'static str, title: String, sub: String| {
            div()
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(ink.opacity(0.14))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(ui::icon(icon, 18., ink))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(ink).child(title))
                        .child(div().text_size(px(12.)).line_height(px(18.)).text_color(ink.opacity(0.7)).child(sub)),
                )
        };
        // Where you're signed in.
        let mut devices = Self::section("sec-devices").child(Self::section_title(&t("security.devices.title"), None)).child(Self::hint(t("security.devices.hint")).mt(px(4.)));
        match &sec.sessions {
            None if sec.error.is_none() => devices = devices.child(Self::hint(t("common.loading")).mt(px(12.))),
            Some(sessions) => {
                let mut list = div().mt(px(12.)).mb(px(10.)).flex().flex_col().gap(px(6.));
                for session in sessions {
                    let f = |k: &str| session.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                    let current = session.get("current").and_then(Value::as_bool).unwrap_or(false);
                    let browser = match f("browser").as_str() {
                        "Unknown device" => t("device.unknown"),
                        "Hoffle desktop app" => t("device.hoffleDesktop"),
                        "Hoffle app" => t("device.hoffleApp"),
                        "A script or bot" => t("device.script"),
                        "A browser" => t("device.browser"),
                        other => other.to_string(),
                    };
                    let os = f("os");
                    let name = if os.is_empty() { browser.clone() } else { tv("security.device", &[("browser", &browser), ("os", &os)]) };
                    let phone = ["iPhone", "Android", "iPad"].iter().any(|p| os.contains(p)) || f("browser") == "Hoffle app";
                    let when = if current { t("security.devices.thisDevice") } else { tv("security.devices.lastActive", &[("when", &when(session.get("lastUsedAt").and_then(Value::as_str).or(session.get("createdAt").and_then(Value::as_str))))]) };
                    let ip = f("ip");
                    let sub = if !ip.is_empty() && ip != "unknown" { format!("{when} · {ip}") } else { when };
                    let id = f("id");
                    list = list.child(list_item(if phone { "smartphone" } else { "monitor" }, name, sub).when(!current, |d| {
                        d.child(Self::plain(format!("sec-out-{id}"), t("security.devices.signOut")).on_click(cx.listener(move |this, _, _, cx| this.sign_out_session(Some(id.clone()), cx))))
                    }));
                }
                devices = devices.child(list);
                if sessions.len() > 1 {
                    devices = devices.child(div().flex().child(
                        div().id("sec-out-others").flex().flex_col().text_size(px(16.)).line_height(px(24.)).text_color(Theme::ink()).cursor_pointer().child(ui::icon("log-out", 14., Theme::ink())).child(format!(" {}", t("security.devices.signOutOthers"))).on_click(cx.listener(|this, _, _, cx| this.sign_out_session(None, cx))),
                    ));
                }
            }
            None => {}
        }
        out.push(devices.into_any_element());

        // Two-step sign-in.
        let enabled = sec.state.as_ref().and_then(|s| s.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
        let mut two = Self::section("sec-two").child(Self::section_title(&t("security.twoStep.title"), Some("shield-check")));
        let password = sec.password.clone();
        let code = sec.code.clone();
        let prompt = |label: String, id: &str, action: Box<dyn Fn(&mut Self, &mut Context<Self>)>, window: &mut Window, cx: &mut Context<Self>| {
            let has = password.as_ref().is_some_and(|p| !p.read(cx).text().is_empty());
            let action = std::rc::Rc::new(action);
            div()
                .flex()
                .flex_col()
                .child(Self::label(&t("security.passwordToConfirm")).mt(px(14.)))
                .when_some(password.as_ref(), |d, p| d.child(Self::field(p, window, cx)))
                .child(
                    div()
                        .mt(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(Self::primary(format!("{id}-go"), label, has && !sec.busy).mt(px(16.)).when(has, |d| {
                            let action = action.clone();
                            d.on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
                        }))
                        .child(Self::plain(format!("{id}-cancel"), t("common.cancel")).mt(px(16.)).on_click(cx.listener(|this, _, _, cx| {
                            this.clear_security_inputs(cx);
                            if let Some(s) = this.settings.as_mut() {
                                s.security.ask = None;
                                cx.notify();
                            }
                        }))),
                )
        };
        if sec.state.is_some() && !enabled && sec.setup.is_none() {
            two = two.child(Self::hint(t("security.twoStep.about")).mt(px(4.)));
            if sec.ask.as_deref() == Some("setup") {
                two = two.child(prompt(t("gate.button.continue"), "sec-setup", Box::new(|this, cx| this.start_two_factor(cx)), window, cx));
            } else {
                two = two.child(div().flex().child(Self::primary("sec-two-on".into(), t("security.twoStep.turnOn"), true).mt(px(28.)).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.settings.as_mut() {
                        s.security.ask = Some("setup".into());
                        cx.notify();
                    }
                }))));
            }
        }
        if let Some((secret, uri, qr)) = &sec.setup {
            let n = qr.len().max(1) as f32;
            let side = 180.;
            let cell = side / (n + 4.);
            let mut grid = div().p(px(cell * 2.)).bg(gpui::white()).rounded(px(8.)).flex().flex_col();
            for row in qr {
                let mut line = div().flex();
                for &on in row {
                    line = line.child(div().size(px(cell)).when(on, |d| d.bg(gpui::black())));
                }
                grid = grid.child(line);
            }
            let grouped: String = secret.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ");
            let can = code.as_ref().is_some_and(|c| c.read(cx).text().chars().filter(|c| c.is_ascii_digit()).count() == 6) && !sec.busy;
            let uri = uri.clone();
            two = two
                .child(Self::hint(t("security.twoStep.scan")).mt(px(4.)))
                .child(div().mt(px(8.)).flex().child(grid))
                .child(
                    div()
                        .mt(px(12.))
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .text_color(rgb(0xaaaeba))
                        .child(t("security.twoStep.typeKey"))
                        .child(div().font_family(crate::theme::MONO_FONT).text_color(Theme::ink()).child(grouped)),
                )
                .child(div().id("sec-open-app").mt(px(8.)).text_size(px(13.)).text_color(Theme::lavender()).cursor_pointer().hover(|s| s.underline()).child(t("security.twoStep.openInApp")).on_click(move |_, _, cx| cx.open_url(&uri)))
                .child(Self::label(&t("security.twoStep.codeFromApp")).mt(px(14.)))
                .when_some(code.as_ref(), |d, c| d.child(Self::field(c, window, cx)))
                .child(
                    div()
                        .mt(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(Self::primary("sec-confirm".into(), t("security.twoStep.confirm"), can).mt(px(16.)).when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.confirm_two_factor(cx)))))
                        .child(Self::plain("sec-setup-cancel".into(), t("common.cancel")).mt(px(16.)).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.settings.as_mut() {
                                s.security.setup = None;
                                cx.notify();
                            }
                        }))),
                );
        }
        if let Some(codes) = &sec.recovery {
            let joined = codes.join("\n");
            let mut list = div().mt(px(8.)).flex().flex_col().gap(px(2.));
            for (n, c) in codes.iter().enumerate() {
                list = list.child(div().flex().gap(px(6.)).text_size(px(14.)).child(format!("{}.", n + 1)).child(div().font_family(crate::theme::MONO_FONT).child(c.clone())));
            }
            two = two
                .child(div().mt(px(8.)).text_size(px(14.)).line_height(px(21.)).text_color(Theme::ink()).child(format!("{} {}", t("security.twoStep.saveCodes"), t("security.twoStep.codesAbout"))))
                .child(list)
                .child(
                    div()
                        .mt(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(Self::plain("sec-copy".into(), t("common.copy")).on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(joined.clone()));
                            if let Some(s) = this.settings.as_mut() {
                                s.security.notice = Some(t("security.codesCopied"));
                                cx.notify();
                            }
                        })))
                        .child(Self::primary("sec-saved".into(), t("security.twoStep.savedThem"), true).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.settings.as_mut() {
                                s.security.recovery = None;
                                cx.notify();
                            }
                        }))),
                );
        }
        if enabled && sec.recovery.is_none() {
            let state = sec.state.as_ref();
            let since = when(state.and_then(|s| s.get("enabledAt")).and_then(Value::as_str));
            let left = state.and_then(|s| s.get("recoveryCodesLeft")).and_then(Value::as_i64).unwrap_or(0);
            let codes = tv(if left == 1 { "security.twoStep.codesLeft.one" } else { "security.twoStep.codesLeft.other" }, &[("count", &left.to_string())]);
            two = two.child(Self::hint(format!("{} {codes}", tv("security.twoStep.onSince", &[("when", &since)]))).mt(px(4.)));
            if sec.ask.as_deref() == Some("recovery") {
                two = two.child(prompt(t("security.twoStep.makeNewCodes"), "sec-recovery", Box::new(|this, cx| this.new_recovery_codes(cx)), window, cx));
            } else if sec.disabling {
                let can = password.as_ref().is_some_and(|p| !p.read(cx).text().is_empty()) && code.as_ref().is_some_and(|c| !c.read(cx).text().is_empty()) && !sec.busy;
                two = two
                    .child(Self::label(&t("gate.label.password")).mt(px(14.)))
                    .when_some(password.as_ref(), |d, p| d.child(Self::field(p, window, cx)))
                    .child(Self::label(&t("security.twoStep.offCode")).mt(px(14.)))
                    .when_some(code.as_ref(), |d, c| d.child(Self::field(c, window, cx)))
                    .child(
                        div()
                            .mt(px(10.))
                            .flex()
                            .gap(px(8.))
                            .child(
                                Self::plain("sec-off-go".into(), t("security.twoStep.turnOff"))
                                    .text_color(Theme::coral())
                                    .when(!can, |d| d.opacity(0.5))
                                    .when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.turn_off_two_factor(cx)))),
                            )
                            .child(Self::plain("sec-off-cancel".into(), t("common.cancel")).on_click(cx.listener(|this, _, _, cx| {
                                this.clear_security_inputs(cx);
                                if let Some(s) = this.settings.as_mut() {
                                    s.security.disabling = false;
                                    cx.notify();
                                }
                            }))),
                    );
            } else {
                two = two.child(
                    div()
                        .mt(px(10.))
                        .flex()
                        .gap(px(8.))
                        .child(Self::plain("sec-new-codes".into(), t("security.twoStep.newCodes")).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.settings.as_mut() {
                                s.security.ask = Some("recovery".into());
                                cx.notify();
                            }
                        })))
                        .child(Self::plain("sec-off".into(), t("security.twoStep.turnOff")).text_color(Theme::coral()).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.settings.as_mut() {
                                s.security.disabling = true;
                                cx.notify();
                            }
                        }))),
                );
            }
        }
        out.push(two.into_any_element());

        // Passkeys: listed and removable here; making one needs the browser (not in this app yet).
        let mut keys = Self::section("sec-keys").child(Self::section_title(&t("security.passkeys.title"), Some("key-round"))).child(Self::hint(t("security.passkeys.about")).mt(px(4.)));
        let passkeys: Vec<Value> = sec.state.as_ref().and_then(|s| s.get("passkeys")).and_then(Value::as_array).cloned().unwrap_or_default();
        if !passkeys.is_empty() {
            let mut list = div().mt(px(12.)).mb(px(10.)).flex().flex_col().gap(px(6.));
            for key in &passkeys {
                let f = |k: &str| key.get(k).and_then(Value::as_str).map(str::to_string);
                let id = f("id").unwrap_or_default();
                let sub = tv("security.passkeys.added", &[("when", &when(f("createdAt").as_deref())), ("used", &when(f("lastUsedAt").as_deref()))]);
                let asking = sec.ask.as_deref() == Some(id.as_str());
                list = list.child(list_item("key-round", f("name").unwrap_or_default(), sub).when(!asking, |d| {
                    let id = id.clone();
                    d.child(Self::plain(format!("sec-key-{id}"), t("common.remove")).on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.settings.as_mut() {
                            s.security.ask = Some(id.clone());
                            cx.notify();
                        }
                    })))
                }));
            }
            keys = keys.child(list);
            if let Some(id) = sec.ask.clone().filter(|a| passkeys.iter().any(|k| k.get("id").and_then(Value::as_str) == Some(a.as_str()))) {
                keys = keys.child(prompt(t("security.passkeys.remove"), "sec-key-remove", Box::new(move |this, cx| this.remove_passkey(id.clone(), cx)), window, cx));
            }
        }
        keys = keys.child(div().flex().child(Self::primary("sec-key-add".into(), t("security.passkeys.add"), true).mt(px(28.)).on_click(cx.listener(|this, _, _, cx| {
            this.settings_note("Adding a passkey is not in this app yet. Use Hoffle in your browser for that.", cx);
        }))));
        out.push(keys.into_any_element());

        // Your data.
        out.push(
            Self::section("sec-data")
                .child(Self::section_title(&t("security.data.title"), Some("download")))
                .child(Self::hint(t("security.data.about")).mt(px(4.)))
                .child(
                    div().flex().child(
                        div()
                            .id("sec-download")
                            .mt(px(20.))
                            .px(px(14.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(ink.opacity(0.25))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .text_color(ink)
                            .cursor_pointer()
                            .child(ui::icon("download", 14., ink))
                            .child(t("security.data.download"))
                            .on_click(cx.listener(|this, _, _, cx| this.download_data(cx))),
                    ),
                )
                .into_any_element(),
        );
        if let Some(error) = &sec.error {
            out.push(Self::auth_error(error.clone()).mt(px(-6.)).into_any_element());
        }
        if let Some(notice) = &sec.notice {
            out.push(Self::hint(notice.clone()).into_any_element());
        }
        out
    }
}

/// security-section.tsx `when`: just now, minutes or hours ago, else the date.
fn when(iso: Option<&str>) -> String {
    let Some(t0) = iso.and_then(crate::model::parse_time) else { return t("security.when.never") };
    let minutes = ((chrono::Utc::now() - t0.with_timezone(&chrono::Utc)).num_seconds() as f64 / 60.).round() as i64;
    if minutes < 15 {
        t("security.when.justNow")
    } else if minutes < 60 {
        tv("security.when.minutes", &[("count", &minutes.to_string())])
    } else if minutes < 24 * 60 {
        let hours = (minutes as f64 / 60.).round() as i64;
        tv(if hours == 1 { "security.when.hours.one" } else { "security.when.hours.other" }, &[("count", &hours.to_string())])
    } else {
        let (loc, pattern) = match crate::i18n::locale().split('-').next().unwrap_or("en") {
            "tr" => (chrono::Locale::tr_TR, "%-d %b %Y"),
            "de" => (chrono::Locale::de_DE, "%-d. %b %Y"),
            "fr" => (chrono::Locale::fr_FR, "%-d %b %Y"),
            "es" => (chrono::Locale::es_ES, "%-d %b %Y"),
            "pt" => (chrono::Locale::pt_BR, "%-d de %b de %Y"),
            "nl" => (chrono::Locale::nl_NL, "%-d %b %Y"),
            _ => (chrono::Locale::en_US, "%-d %b %Y"),
        };
        t0.with_timezone(&chrono::Local).format_localized(pattern, loc).to_string()
    }
}

impl Shell {
    fn choose_dm_policy(&mut self, next: &'static str, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        let previous = s.dm_policy.replace(next.to_string());
        s.privacy_status = None;
        self.settings_call(
            cx,
            move |c| c.settings_patch("/api/settings/privacy", json!({ "dmPolicy": next })),
            move |this, result, _| {
                let Some(s) = this.settings.as_mut() else { return };
                match result {
                    Ok(_) => s.privacy_status = Some(t("privacy.saved")),
                    Err(e) => {
                        s.dm_policy = previous;
                        s.privacy_status = Some(if e.to_string().is_empty() { t("privacy.failed") } else { e.to_string() });
                    }
                }
            },
        );
    }

    fn set_streamer(&mut self, value: &'static str, cx: &mut Context<Self>) {
        if let Some(path) = streamer_path() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(path, value);
        }
        STREAMER.store(if value == "on" { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
        if let Some(s) = self.settings.as_mut() {
            s.streamer = value.to_string();
        }
        cx.notify();
    }

    /// `label.appearance-switch` holding a radio: the choice in bold, the browser's radio on the right.
    fn radio_row(id: String, label: String, checked: bool, enabled: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(id))
            .h(px(48.))
            .px(px(12.))
            .rounded(px(12.))
            .bg(Theme::panel())
            .border_1()
            .border_color(Theme::line())
            .flex()
            .items_center()
            .justify_between()
            .when(enabled, |d| d.cursor_pointer())
            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(label))
            .child(
                // Chrome's dark radio, 19px with its margins: a grey ring, the accent dot when chosen.
                div()
                    .mr(px(1.))
                    .size(px(17.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(0x9b9aa3))
                    .bg(if checked { rgb(0x2b2541) } else { rgb(0x3b3b3b) })
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(checked, |d| d.child(div().size(px(11.)).rounded_full().bg(rgb(0x9d8cfa))))
                    .when(!enabled, |d| d.opacity(0.5)),
            )
    }

    fn render_privacy_page(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let section = |id: &str| {
            div()
                .id(SharedString::from(id.to_string()))
                .flex_none()
                .p(px(18.))
                .rounded(px(12.))
                .bg(rgba(0x00000038))
                .border_1()
                .border_color(Theme::line())
                .flex()
                .flex_col()
        };
        let loaded = s.dm_policy.is_some();
        let mut dms = div().mt(px(12.)).flex().flex_col().gap(px(8.));
        for policy in ["everyone", "servers", "friends"] {
            let checked = s.dm_policy.as_deref() == Some(policy);
            dms = dms.child(Self::radio_row(format!("pv-dm-{policy}"), t(&format!("privacy.dm.{policy}")), checked, loaded).when(loaded && !checked, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.choose_dm_policy(policy, cx)))
            }));
        }
        let mut streamer = div().mt(px(12.)).flex().flex_col().gap(px(8.));
        for value in ["off", "auto", "on"] {
            let checked = s.streamer == value;
            streamer = streamer.child(Self::radio_row(format!("pv-st-{value}"), t(&format!("privacy.streamer.{value}")), checked, true).when(!checked, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.set_streamer(value, cx)))
            }));
        }
        vec![
            section("pv-dms")
                .child(Self::section_title(&t("privacy.dmTitle"), None))
                .child(Self::hint(t("privacy.dmDesc")).mt(px(4.)))
                .child(dms)
                .when_some(s.privacy_status.clone(), |d, status| d.child(Self::hint(status).mb(px(12.))))
                .into_any_element(),
            section("pv-streamer")
                .child(Self::section_title(&t("privacy.streamerTitle"), None))
                .child(Self::hint(t("privacy.streamerDesc")).mt(px(4.)))
                .child(streamer)
                .into_any_element(),
        ]
    }
}

impl Shell {
    fn choose_language(&mut self, code: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        crate::i18n::set_locale(code);
        if let Some(s) = self.settings.as_mut() {
            s.language_open = false;
        }
        window.refresh();
        cx.notify();
    }

    fn render_language_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted: Hsla = Theme::muted().into();
        let ink: Hsla = Theme::ink().into();
        let current = crate::i18n::locale();
        let name = crate::i18n::NAMES.iter().find(|(c, _, _)| *c == current).map_or("English", |(_, n, _)| *n);
        let open = s.language_open;
        let trigger = div()
            .id("lang-trigger")
            .min_w(px(220.))
            .h(px(42.))
            .px(px(12.))
            .rounded(px(10.))
            .bg(ink.opacity(0.04))
            .border_1()
            .border_color(if open { Hsla::from(Theme::lavender()).opacity(0.6) } else { ink.opacity(0.22) })
            .hover(|s| s.border_color(Hsla::from(Theme::lavender()).opacity(0.6)))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(14.))
            .line_height(px(21.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .cursor_pointer()
            .child(ui::icon("globe", 16., muted))
            .child(div().flex_1().child(name))
            .child(ui::icon(if open { "chevron-up" } else { "chevron-down" }, 14., muted))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(s) = this.settings.as_mut() {
                    s.language_open = !s.language_open;
                    s.language_active = crate::i18n::NAMES.iter().position(|(c, _, _)| *c == crate::i18n::locale()).unwrap_or(0);
                    cx.notify();
                }
            }));
        // The hint's 12px and the picker's own 12px (an inline-block: they do not collapse).
        let mut picker = div().relative().mt(px(24.)).mb(px(6.)).flex().child(trigger);
        if open {
            let mut list = div()
                .id("lang-list")
                .absolute()
                .top(px(48.))
                .left_0()
                .p(px(6.))
                .rounded(px(12.))
                .bg(Theme::panel())
                .border_1()
                .border_color(ink.opacity(0.18))
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.55), offset: gpui::point(px(0.), px(18.)), blur_radius: px(40.), spread_radius: px(-16.) }])
                .flex()
                .flex_col()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.settings.as_mut() {
                        s.language_open = false;
                        cx.notify();
                    }
                }));
            for (n, (code, label, complete)) in crate::i18n::NAMES.iter().enumerate() {
                let selected = *code == current;
                let active = n == s.language_active;
                let code: &'static str = code;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("lang-{code}")))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .when(active, |d| d.bg(Hsla::from(Theme::lavender()).opacity(0.16)))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(14.))
                        .line_height(px(21.))
                        .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                        .text_color(ink)
                        .cursor_pointer()
                        .when(selected, |d| d.child(ui::icon("check", 14., Theme::lavender())))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .items_baseline()
                                .when(!selected, |d| d.pl(px(22.)))
                                .child(label.to_string())
                                .when(!complete, |d| d.child(div().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(muted).child(format!(" · {}", t("settings.language.partialTag"))))),
                        )
                        .child(div().ml(px(18.)).font_family(crate::theme::MONO_FONT).text_size(px(11.5)).text_color(muted).child(code))
                        .on_mouse_move(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.settings.as_mut()
                                && s.language_active != n
                            {
                                s.language_active = n;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| this.choose_language(code, window, cx))),
                );
            }
            // Drawn after the page, so the hints under the picker do not cover it.
            picker = picker.child(gpui::deferred(list).with_priority(1));
        }
        let _ = window;
        vec![
            Self::section("lang")
                .child(Self::section_title(&t("settings.language"), None))
                .child(Self::hint(t("settings.language.description")).mt(px(4.)))
                .child(picker)
                .child(Self::hint(t("settings.language.detected")))
                .child(Self::hint(t("settings.language.partialNote")).mt(px(12.)).mb(px(12.)))
                .into_any_element(),
        ]
    }

    /// `.appearance-switch` with a checkbox (the browser's, in the accent when on).
    fn checkbox(checked: bool) -> gpui::Div {
        div()
            .size(px(18.))
            .mr(px(0.5))
            .rounded(px(3.))
            .border_1()
            .border_color(if checked { Hsla::from(Theme::lavender()) } else { rgb(0x767676).into() })
            .bg(if checked { Hsla::from(Theme::lavender()) } else { rgb(0x3b3b3b).into() })
            .flex()
            .items_center()
            .justify_center()
            .when(checked, |d| d.child(ui::icon("check-bold", 12., rgb(0x15121f))))
    }

    /// `button.secondary` in settings: outlined, 42px.
    fn secondary(id: String, label: impl Into<SharedString>, enabled: bool) -> gpui::Stateful<gpui::Div> {
        let ink: Hsla = Theme::ink().into();
        div()
            .id(SharedString::from(id))
            .h(px(42.))
            .px(px(16.))
            .rounded(px(10.))
            .border_1()
            .border_color(ink.opacity(0.22))
            .flex()
            .items_center()
            .text_size(px(16.))
            .font_weight(FontWeight::BOLD)
            .text_color(ink)
            .when(!enabled, |d| d.opacity(0.45))
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(ink.opacity(0.07))))
            .child(label.into())
    }

    fn switch_box(id: &str) -> gpui::Stateful<gpui::Div> {
        div().id(SharedString::from(id.to_string())).px(px(12.)).py(px(11.)).rounded(px(12.)).bg(Theme::panel()).border_1().border_color(Theme::line()).flex()
    }

    /// Quiet hours and keywords: shown at once, saved to the account (setNotifyPrefs).
    fn change_notify_prefs(&mut self, change: impl FnOnce(&mut Value), cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        let mut prefs = s.notify_prefs.clone().unwrap_or_else(|| json!({ "quiet": { "on": false, "from": "23:00", "to": "08:00", "tz": "UTC" }, "keywords": [] }));
        change(&mut prefs);
        prefs["quiet"]["tz"] = json!(device_time_zone());
        s.notify_prefs = Some(prefs.clone());
        self.settings_call(cx, move |c| c.settings_post("/api/settings/notify", json!({ "notify": prefs })), |_, _, _| {});
        cx.notify();
    }

    fn quiet_times_changed(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_ref().filter(|s| s.notify_prefs.is_some()) else { return };
        let valid = |t: &str| t.len() == 5 && t.as_bytes()[2] == b':' && t[..2].parse::<u32>().is_ok_and(|h| h < 24) && t[3..].parse::<u32>().is_ok_and(|m| m < 60);
        let (from, to) = (s.quiet_from.read(cx).text(), s.quiet_to.read(cx).text());
        let cur = |k: &str| s.notify_prefs.as_ref().and_then(|n| n["quiet"][k].as_str()).unwrap_or_default().to_string();
        if valid(&from) && valid(&to) && (from != cur("from") || to != cur("to")) {
            self.change_notify_prefs(|p| {
                p["quiet"]["from"] = json!(from);
                p["quiet"]["to"] = json!(to);
            }, cx);
        }
    }

    fn add_keywords(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_ref() else { return };
        let draft = s.kw_draft.read(cx).text();
        let words: Vec<String> = draft.split(',').map(|w| w.trim().to_string()).filter(|w| w.chars().count() >= 2).collect();
        s.kw_draft.clone().update(cx, |i, cx| i.set_text("", cx));
        if words.is_empty() {
            return;
        }
        self.change_notify_prefs(|p| {
            let mut list: Vec<String> = p["keywords"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
            for w in words {
                let w: String = w.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(32).collect();
                if w.chars().count() >= 2 && !list.contains(&w) && list.len() < 20 {
                    list.push(w);
                }
            }
            p["keywords"] = json!(list);
        }, cx);
    }

    fn ntfy_save(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.ntfy_busy = true;
        s.ntfy_status = None;
        let (endpoint, token) = (s.ntfy.read(cx).text(), s.ntfy_token.read(cx).text());
        let client = self.client.clone();
        self.settings_call(
            cx,
            move |_| client.settings_put("/api/push/ntfy", json!({ "endpoint": endpoint, "token": token })),
            |this, result, _| {
                let Some(s) = this.settings.as_mut() else { return };
                s.ntfy_busy = false;
                match result {
                    Ok(v) => {
                        s.ntfy_saved = v.get("endpoint").and_then(Value::as_str).map(str::to_string);
                        s.ntfy_status = Some(t("settings.ntfy.testSent"));
                    }
                    Err(e) => s.ntfy_status = Some(e.to_string()),
                }
            },
        );
    }

    fn ntfy_remove(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.ntfy_busy = true;
        self.settings_call(
            cx,
            |c| c.settings_delete("/api/push/ntfy", json!({})),
            |this, result, cx| {
                let Some(s) = this.settings.as_mut() else { return };
                s.ntfy_busy = false;
                match result {
                    Ok(_) => {
                        s.ntfy_saved = None;
                        s.ntfy.update(cx, |i, cx| i.set_text("", cx));
                        s.ntfy_token.update(cx, |i, cx| i.set_text("", cx));
                        s.ntfy_status = Some(t("settings.ntfy.turnedOff"));
                    }
                    Err(e) => s.ntfy_status = Some(e.to_string()),
                }
            },
        );
    }

    fn choose_digest(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        let previous = s.digest.clone();
        if let Some(d) = s.digest.as_mut() {
            d["mode"] = json!(mode);
        }
        s.digest_status = None;
        self.settings_call(
            cx,
            move |c| c.settings_post("/api/digest", json!({ "mode": mode })),
            move |this, result, _| {
                if let (Some(s), Err(e)) = (this.settings.as_mut(), result) {
                    s.digest = previous;
                    s.digest_status = Some(if e.to_string().is_empty() { t("settings.digest.saveError") } else { e.to_string() });
                }
            },
        );
    }

    fn digest_preview(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.digest_busy = true;
        s.digest_status = None;
        self.settings_call(
            cx,
            |c| c.settings_post("/api/digest", json!({ "preview": true })),
            |this, result, _| {
                let Some(s) = this.settings.as_mut() else { return };
                s.digest_busy = false;
                s.digest_status = Some(match result {
                    Ok(v) if v.get("sent").and_then(Value::as_bool) == Some(true) => t("settings.digest.sent"),
                    Ok(v) => v.get("reason").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| t("settings.digest.nothingToSend")),
                    Err(e) => if e.to_string().is_empty() { t("settings.digest.sendError") } else { e.to_string() },
                });
            },
        );
    }

    fn render_notifications_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted: Hsla = Theme::muted().into();
        let small = |text: String| div().text_size(px(12.8)).line_height(px(19.2)).text_color(muted).child(text);
        let strong = |text: &str| div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(text.to_string());
        let mut out = Vec::new();
        // Desktop notifications.
        let on = s.notify;
        out.push(
            Self::switch_box("nt-desktop")
                .items_center()
                .justify_between()
                .cursor_pointer()
                .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("notificationSettings.enableDesktop"))).child(small(t("notificationSettings.desktopDesc"))))
                .child(Self::checkbox(on))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.settings.as_mut() {
                        s.notify = !s.notify;
                        if let Some(path) = notify_path() {
                            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
                            let _ = std::fs::write(path, if s.notify { "on" } else { "off" });
                        }
                        cx.notify();
                    }
                }))
                .into_any_element(),
        );
        // Quiet hours.
        let quiet_on = s.notify_prefs.as_ref().and_then(|n| n["quiet"]["on"].as_bool()).unwrap_or(false);
        let mut quiet = div()
            .flex()
            .flex_col()
            .child(
                Self::switch_box("nt-quiet")
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("notificationSettings.quietHours"))).child(small(t("notificationSettings.quietHoursDesc"))))
                    .child(Self::checkbox(quiet_on))
                    .on_click(cx.listener(move |this, _, _, cx| this.change_notify_prefs(|p| p["quiet"]["on"] = json!(!quiet_on), cx))),
            );
        if quiet_on {
            let time = |label: String, input: &Entity<TextInput>| div().flex_1().flex().flex_col().gap(px(4.)).child(small(label)).child(Self::field(input, window, cx));
            quiet = quiet.child(
                div()
                    .mt(px(8.))
                    .flex()
                    .gap(px(12.))
                    .child(time(t("notificationSettings.quietFrom"), &s.quiet_from))
                    .child(time(t("notificationSettings.quietTo"), &s.quiet_to)),
            );
        }
        out.push(quiet.into_any_element());
        // Keyword alerts.
        let keywords: Vec<String> = s.notify_prefs.as_ref().and_then(|n| n["keywords"].as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let full = keywords.len() >= 20;
        let can_add = !full && s.kw_draft.read(cx).text().trim().chars().count() >= 2;
        let mut kw = Self::switch_box("nt-keywords")
            .flex_col()
            .gap(px(8.))
            .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("notificationSettings.keywords"))).child(small(t("notificationSettings.keywordsDesc"))));
        if !keywords.is_empty() {
            let mut chips = div().flex().flex_wrap().gap(px(6.));
            for word in keywords {
                let w = word.clone();
                chips = chips.child(
                    div()
                        .id(SharedString::from(format!("nt-kw-{word}")))
                        .pl(px(10.))
                        .pr(px(6.))
                        .py(px(3.))
                        .rounded_full()
                        .border_1()
                        .border_color(Theme::line())
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .text_color(Theme::ink())
                        .child(word.clone())
                        .child(div().id(SharedString::from(format!("nt-kw-x-{word}"))).cursor_pointer().text_color(muted).hover(|s| s.text_color(Theme::ink())).child("×").on_click(cx.listener(move |this, _, _, cx| {
                            let w = w.clone();
                            this.change_notify_prefs(|p| {
                                if let Some(a) = p["keywords"].as_array_mut() {
                                    a.retain(|v| v.as_str() != Some(&w));
                                }
                            }, cx);
                        }))),
                );
            }
            kw = kw.child(chips);
        }
        kw = kw.child(
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_1().child(Self::field(&s.kw_draft, window, cx)))
                .child(Self::primary("nt-kw-add".into(), t("notificationSettings.keywordAdd"), can_add).when(can_add, |d| d.on_click(cx.listener(|this, _, _, cx| this.add_keywords(cx))))),
        );
        out.push(kw.into_any_element());
        // Phone notifications through ntfy.
        let endpoint = s.ntfy.read(cx).text();
        let can_save = !s.ntfy_busy && !endpoint.is_empty();
        let mut buttons = div().flex().flex_wrap().gap(px(8.)).child(
            Self::primary("nt-ntfy-save".into(), t(if s.ntfy_saved.is_some() { "settings.ntfy.updateTest" } else { "settings.ntfy.saveTest" }), can_save)
                .mt(px(16.))
                .when(can_save, |d| d.on_click(cx.listener(|this, _, _, cx| this.ntfy_save(cx)))),
        );
        if endpoint.is_empty() {
            buttons = buttons.child(Self::secondary("nt-ntfy-suggest".into(), t("settings.ntfy.makeTopic"), true).mt(px(16.)).on_click(cx.listener(|this, _, _, cx| {
                // 12 random bytes in base 36, the first 20 characters.
                let mut topic = String::new();
                let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1) as u64 | 1;
                for _ in 0..12 {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let b = (seed % 256) as u32;
                    topic.push_str(&format!("{:0>2}", radix36(b)));
                }
                topic.truncate(20);
                if let Some(s) = this.settings.as_mut() {
                    s.ntfy.update(cx, |i, cx| i.set_text(format!("https://ntfy.sh/hoffle-{topic}"), cx));
                }
            })));
        }
        if s.ntfy_saved.is_some() {
            buttons = buttons.child(Self::secondary("nt-ntfy-off".into(), t("settings.ntfy.turnOff"), !s.ntfy_busy).mt(px(16.)).when(!s.ntfy_busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.ntfy_remove(cx)))));
        }
        out.push(
            Self::switch_box("nt-phone")
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(strong(&t("settings.ntfy.title")))
                        .child(small(t("settings.ntfy.desc").into())),
                )
                .child(Self::field(&s.ntfy, window, cx))
                .child(Self::field(&s.ntfy_token, window, cx).h(px(38.)))
                .child(buttons)
                .when_some(s.ntfy_status.clone(), |d, status| d.child(small(status)))
                .into_any_element(),
        );
        // The weekly digest.
        if let Some(digest) = &s.digest {
            let mode = digest.get("mode").and_then(Value::as_str).unwrap_or("off").to_string();
            let has_email = digest.get("hasEmail").and_then(Value::as_bool).unwrap_or(false);
            let next = digest.get("nextAt").and_then(Value::as_str).and_then(crate::model::parse_time).filter(|_| mode != "off").map(|t| {
                let (loc, fmt) = match crate::i18n::locale() {
                    "tr" => (chrono::Locale::tr_TR, "%A %H:%M"),
                    "de" => (chrono::Locale::de_DE, "%A, %H:%M"),
                    "fr" => (chrono::Locale::fr_FR, "%A %H:%M"),
                    "es" => (chrono::Locale::es_ES, "%A, %H:%M"),
                    "nl" => (chrono::Locale::nl_NL, "%A %H:%M"),
                    "pt-BR" => (chrono::Locale::pt_BR, "%A %H:%M"),
                    _ => (chrono::Locale::en_US, "%A %-I:%M %p"),
                };
                tv("settings.digest.nextOne", &[("date", &t.with_timezone(&chrono::Local).format_localized(fmt, loc).to_string())])
            });
            let mut modes = div().flex().flex_wrap().gap(px(6.));
            for (value, label) in [("off", t("settings.digest.mode.off")), ("notes", t("settings.digest.mode.notes")), ("email", t("settings.digest.mode.email"))] {
                let active = mode == value;
                let disabled = value == "email" && !has_email;
                modes = modes.child(
                    div()
                        .id(SharedString::from(format!("nt-digest-{value}")))
                        .px(px(12.))
                        .py(px(5.))
                        .rounded_full()
                        .border_1()
                        .border_color(if active { Hsla::from(Theme::lavender()) } else { Theme::line().into() })
                        .when(active, |d| d.bg(Hsla::from(Theme::lavender()).opacity(0.16)))
                        .when(disabled, |d| d.opacity(0.5))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .text_color(Theme::ink())
                        .when(!disabled, |d| d.cursor_pointer())
                        .child(
                            div()
                                .size(px(17.))
                                .rounded_full()
                                .border_1()
                                .border_color(rgb(0x9b9aa3))
                                .bg(if active { rgb(0x2b2541) } else { rgb(0x3b3b3b) })
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(active, |d| d.child(div().size(px(11.)).rounded_full().bg(rgb(0x9d8cfa)))),
                        )
                        .child(label)
                        .when(!disabled && !active, |d| d.on_click(cx.listener(move |this, _, _, cx| this.choose_digest(value, cx)))),
                );
            }
            out.push(
                Self::switch_box("nt-digest")
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div().flex().flex_col().gap(px(2.)).child(strong(&t("settings.digest.title"))).child(small(format!("{}{}", t("settings.digest.desc"), next.unwrap_or_default()))),
                    )
                    .child(modes)
                    .when(!has_email, |d| d.child(small(t("settings.digest.needEmail").into())))
                    .child(div().flex().child(
                        Self::secondary("nt-digest-now".into(), t("settings.digest.sendNow"), !s.digest_busy)
                            .mt(px(16.))
                            .when(!s.digest_busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.digest_preview(cx)))),
                    ))
                    .when_some(s.digest_status.clone(), |d, status| d.child(small(status)))
                    .into_any_element(),
            );
        }
        out
    }
}

/// This device's IANA time zone (deviceTimeZone): TZ, else where /etc/localtime points.
fn device_time_zone() -> String {
    if let Ok(tz) = std::env::var("TZ")
        && tz.contains('/')
    {
        return tz;
    }
    std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| p.to_string_lossy().split("zoneinfo/").nth(1).map(str::to_string))
        .unwrap_or_else(|| "UTC".into())
}

/// A byte in base 36, as JavaScript's `toString(36)`.
fn radix36(mut n: u32) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

impl Shell {
    fn change_access(&mut self, change: impl FnOnce(&mut Access), cx: &mut Context<Self>) {
        change(&mut self.access);
        save_access(&self.access);
        crate::rich::UNDERLINE_LINKS.store(self.access.underline_links, std::sync::atomic::Ordering::Relaxed);
        // Message rows were measured with the old look.
        if let Some(list) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)) {
            self.list.splice(0..list.len(), list.len());
        }
        cx.notify();
    }

    /// `.toggle-switch`: 44×24, grey or accent, an 18px white knob.
    fn toggle(on: bool) -> gpui::Div {
        div()
            .relative()
            .flex_none()
            .w(px(44.))
            .h(px(24.))
            .rounded(px(24.))
            .bg(if on { Hsla::from(Theme::lavender()) } else { rgb(0x4e5058).into() })
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(px(if on { 23. } else { 3. }))
                    .size(px(18.))
                    .rounded_full()
                    .bg(gpui::white())
                    .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: gpui::point(px(0.), px(2.)), blur_radius: px(4.), spread_radius: px(0.) }]),
            )
    }

    fn render_accessibility_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let a = self.access.clone();
        let size = a.chat_font_size as f32;
        // Tailwind's colours the web page uses.
        let gray400: Hsla = rgb(0x99a1af).into();
        let gray300: Hsla = rgb(0xd1d5dc).into();
        let indigo400: Hsla = rgb(0x7c86ff).into();
        let pink400: Hsla = rgb(0xfb64b6).into();
        let me = &self.me;
        let glyph = if me.avatar.is_empty() { "K".to_string() } else { me.avatar.clone() };
        let name = if me.name().is_empty() { "kivu".to_string() } else { me.name().to_string() };
        let header = || {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().text_size(px(size)).line_height(px(size * 1.5)).font_weight(FontWeight::BOLD).text_color(pink400).child(name.clone()))
                .child(
                    div()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded_full()
                        .bg(Hsla::from(rgb(0xf6339a)).opacity(0.2))
                        .border_1()
                        .border_color(Hsla::from(rgb(0xf6339a)).opacity(0.3))
                        .text_size(px(10.))
                        .line_height(px(15.))
                        .text_color(rgb(0xfda5d5))
                        .child("❤️ LGBT"),
                )
                .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(gray400).child("14:48"))
        };
        let avatar = || div().size(px(40.)).flex_none().rounded_full().bg(rgb(0x4f39f6)).flex().items_center().justify_center().font_weight(FontWeight::BOLD).text_color(gpui::white()).child(glyph.clone());
        let pill = |text: &str, bg: Hsla, border: Hsla, color: Hsla| {
            div().px(px(8.)).py(px(2.)).rounded(px(4.)).bg(bg).border_1().border_color(border).text_size(px(12.)).line_height(px(16.)).text_color(color).child(text.to_string())
        };
        let preview = div()
            .flex()
            .flex_col()
            .child(div().mb(px(8.)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::BOLD).text_color(gray400).child(t("accessibilitySettings.preview").upper()))
            .child(
                div()
                    .p(px(16.))
                    .rounded(px(12.))
                    .bg(rgb(0x1e1f22))
                    .border_1()
                    .border_color(rgba(0xffffff1a))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div().flex().items_start().gap(px(12.)).child(avatar()).child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(header())
                                .child(div().text_size(px(size)).line_height(px(size * 1.5)).text_color(rgb(0xe5e7eb)).child("what happened to all the beans"))
                                .child(
                                    div()
                                        .pt(px(4.))
                                        .flex()
                                        .gap(px(6.))
                                        .child(pill("🫐 3", Hsla::from(rgb(0x1e1a4d)).opacity(0.6), Hsla::from(rgb(0x625fff)).opacity(0.4), rgb(0xa3b3ff).into()))
                                        .child(pill("🧱 1", rgba(0xffffff0d).into(), rgba(0xffffff1a).into(), gray300)),
                                ),
                        ),
                    )
                    .child(
                        div().pt(px(4.)).flex().items_start().gap(px(12.)).child(avatar()).child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(header())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .text_size(px(size))
                                        .line_height(px(size * 1.5))
                                        .text_color(rgb(0xe5e7eb))
                                        .child(
                                            div()
                                                .flex()
                                                .child("here's a link\u{a0}")
                                                .child(div().text_color(indigo400).when(a.underline_links, |d| d.underline()).child("https://hoffle.online/accessibility")),
                                        )
                                        .child(
                                            div()
                                                .ml(px(16.))
                                                // `button.primary` keeps its 16px top margin in settings.
                                                .mt(px(16.))
                                                .flex_none()
                                                .h(px(42.))
                                                .px(px(16.))
                                                .rounded(px(10.))
                                                .bg(Theme::lavender())
                                                .flex()
                                                .items_center()
                                                .text_size(px(12.))
                                                .font_weight(FontWeight::EXTRA_BOLD)
                                                .text_color(rgb(0x15121f))
                                                .child(String::from("Example Button")),
                                        ),
                                ),
                        ),
                    ),
            );
        // Chat font size: a 12–24 track with its marks.
        let spot = super::profile_card::spot();
        let fill = (size - 12.) / 12.;
        let mut marks = div().relative().h(px(16.)).mt(px(8.));
        for mark in [12u32, 14, 15, 16, 18, 20, 24] {
            let chosen = a.chat_font_size == mark;
            let frac = (mark as f32 - 12.) / 12.;
            marks = marks.child(
                div()
                    .id(SharedString::from(format!("ac-mark-{mark}")))
                    .absolute()
                    .top_0()
                    .left(gpui::relative(frac))
                    // `left: calc(8px + (100% - 16px) * f)`, centred on that point.
                    .ml(px(8. - 16. * frac - 12.))
                    .w(px(24.))
                    .flex()
                    .justify_center()
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .font_weight(if chosen { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .text_color(if chosen { indigo400 } else { gray400 })
                    .cursor_pointer()
                    .hover(|s| s.text_color(gpui::white()))
                    .child(format!("{mark}px"))
                    .on_click(cx.listener(move |this, _, _, cx| this.change_access(|a| a.chat_font_size = mark, cx))),
            );
        }
        let slider = div()
            .relative()
            .pt(px(4.))
            .pb(px(16.))
            .child(
                div()
                    .id("ac-font")
                    .relative()
                    .h(px(24.))
                    .cursor_pointer()
                    .child(div().absolute().left_0().right_0().top(px(10.)).h(px(8.)).rounded(px(8.)).bg(rgb(0x364153)))
                    .child(div().absolute().top(px(6.)).left(gpui::relative(fill)).ml(px(-16. * fill)).size(px(16.)).rounded_full().bg(rgb(0x6366f1)))
                    .child(super::profile_card::track(&spot))
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                        let b = spot.get();
                        let share = (f32::from(e.position.x - b.origin.x - px(8.)) / (f32::from(b.size.width) - 16.)).clamp(0., 1.);
                        let value = (12. + share * 12.).round() as u32;
                        this.change_access(|a| a.chat_font_size = value, cx);
                    })),
            )
            .child(marks);
        let row = |id: &str, title: String, desc: String, control: AnyElement| {
            div()
                .id(SharedString::from(id.to_string()))
                .py(px(12.))
                .border_t_1()
                .border_color(rgba(0xffffff1a))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(gpui::white()).child(title))
                        .child(div().text_size(px(12.)).line_height(px(16.)).text_color(gray400).child(desc)),
                )
                .child(control)
        };
        let mut segmented = div().flex_none().flex().p(px(4.)).rounded(px(8.)).bg(rgba(0xffffff0d));
        for (value, label) in [("hover", t("accessibilitySettings.motionHover")), ("always", t("accessibilitySettings.motionAlways")), ("still", t("accessibilitySettings.motionNever"))] {
            let on = a.name_motion == value;
            segmented = segmented.child(
                div()
                    .id(SharedString::from(format!("ac-motion-{value}")))
                    .px(px(12.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .when(on, |d| d.bg(rgba(0xffffff26)))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if on { gpui::white() } else { gray400 })
                    .cursor_pointer()
                    .when(!on, |d| d.hover(|s| s.text_color(gpui::white())))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.change_access(|a| a.name_motion = value.into(), cx))),
            );
        }
        let readability = div()
            .mt(px(24.))
            .pt(px(8.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child("Text Readability"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(gray300)
                            .child(t("accessibilitySettings.fontSize"))
                            .child(div().font_weight(FontWeight::BOLD).text_color(indigo400).child(format!("{}px", a.chat_font_size))),
                    )
                    .child(div().mt(px(4.)).mb(px(12.)).text_size(px(12.)).line_height(px(16.)).text_color(gray400).child(t("accessibilitySettings.fontSizeDesc")))
                    .child(slider),
            )
            .child(row(
                "ac-underline",
                t("accessibilitySettings.underlineLinks"),
                t("accessibilitySettings.underlineLinksDesc"),
                Self::toggle(a.underline_links).id("ac-underline-t").cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.change_access(|a| a.underline_links = !a.underline_links, cx))).into_any_element(),
            ))
            .child(row(
                "ac-names",
                t("accessibilitySettings.displayNameStyles"),
                t("accessibilitySettings.displayNameStylesDesc"),
                Self::toggle(a.display_name_styles).id("ac-names-t").cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.change_access(|a| a.display_name_styles = !a.display_name_styles, cx))).into_any_element(),
            ))
            .child(row("ac-name-motion", t("accessibilitySettings.animateNameEffects"), t("accessibilitySettings.animateNameEffectsDesc"), segmented.into_any_element()))
            .child(row(
                "ac-motion",
                t("accessibilitySettings.interfaceMotion"),
                t("accessibilitySettings.interfaceMotionDesc"),
                Self::toggle(a.motion).id("ac-motion-t").cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.change_access(|a| a.motion = !a.motion, cx))).into_any_element(),
            ))
            .child(row(
                "ac-eco",
                t("accessibilitySettings.ecoMode"),
                t("accessibilitySettings.ecoModeDesc"),
                Self::toggle(crate::theme::eco()).id("ac-eco-t").cursor_pointer().on_click(cx.listener(|_, _, _, cx| {
                    crate::theme::set_eco(!crate::theme::eco());
                    cx.notify();
                })).into_any_element(),
            ));
        vec![preview.into_any_element(), readability.into_any_element()]
    }
}

/// licenses-tab.tsx THIRD_PARTY_PACKAGES: name, category, license, its URL, author, what it is, project.
const PACKAGES: [(&str, &str, &str, &str, &str, &str, &str); 12] = [
    ("React & React DOM", "Core & UI", "MIT", "https://opensource.org/licenses/MIT", "Meta Platforms, Inc.", "The library for web and native user interfaces.", "https://react.dev"),
    ("Lucide React", "Core & UI", "ISC", "https://opensource.org/licenses/ISC", "Lucide Contributors", "Beautiful & consistent icons crafted for modern interfaces.", "https://lucide.dev"),
    ("Tailwind CSS", "Core & UI", "MIT", "https://opensource.org/licenses/MIT", "Tailwind Labs, Inc.", "Utility-first CSS framework for rapid UI styling.", "https://tailwindcss.com"),
    ("Three.js", "Audio & Graphics", "MIT", "https://opensource.org/licenses/MIT", "Ricardo Cabello (mrdoob) & contributors", "JavaScript 3D library used for tabletop dice rendering and 3D visualizers.", "https://threejs.org"),
    ("@3d-dice/dice-box", "Audio & Graphics", "MIT", "https://opensource.org/licenses/MIT", "Frank S", "3D physics-based dice rolling engine for the tabletop game room.", "https://github.com/3d-dice/dice-box"),
    ("RNNoise", "Audio & Graphics", "Apache-2.0", "https://www.apache.org/licenses/LICENSE-2.0", "Jean-Marc Valin / Xiph.Org Foundation", "Recurrent neural network for real-time microphone noise suppression.", "https://github.com/xiph/rnnoise"),
    ("pdf-lib & fontkit", "Documents & Tools", "MIT", "https://opensource.org/licenses/MIT", "Andrew Dillon (Hopding) & fontkit contributors", "PDF creation and modification library for interactive character sheets and handouts.", "https://pdf-lib.js.org"),
    ("PDF.js (pdfjs-dist)", "Documents & Tools", "Apache-2.0", "https://www.apache.org/licenses/LICENSE-2.0", "Mozilla Foundation", "Standards-based PDF viewer and canvas rendering engine.", "https://mozilla.github.io/pdf.js/"),
    ("yt-dlp", "Platform & Services", "The Unlicense", "https://unlicense.org", "yt-dlp contributors", "Command-line media extractor powering the self-hosted music resolver bot.", "https://github.com/yt-dlp/yt-dlp"),
    ("FFmpeg", "Platform & Services", "LGPL / GPL", "https://www.ffmpeg.org/legal.html", "FFmpeg team", "Cross-platform audio and video processing framework.", "https://ffmpeg.org"),
    ("Discord.js", "Platform & Services", "Apache-2.0", "https://www.apache.org/licenses/LICENSE-2.0", "Discord.js contributors", "JavaScript interface powering the optional bidirectional Discord chat bridge.", "https://discord.js.org"),
    ("Cloudflare Wrangler & Workers", "Platform & Services", "Apache-2.0", "https://www.apache.org/licenses/LICENSE-2.0", "Cloudflare, Inc.", "Developer tooling and runtime environment for local and edge service orchestration.", "https://developers.cloudflare.com/workers/"),
];

const AGPL_SUMMARY: [(&str, &str); 4] = [
    ("settings.licenses.agpl1Title", "settings.licenses.agpl1Desc"),
    ("settings.licenses.agpl2Title", "settings.licenses.agpl2Desc"),
    ("settings.licenses.agpl3Title", "settings.licenses.agpl3Desc"),
    ("settings.licenses.agpl4Title", "settings.licenses.agpl4Desc"),
];

const AGPL_TEXT: &str = "                    GNU AFFERO GENERAL PUBLIC LICENSE\n                       Version 3, 19 November 2007\n\n Copyright (C) 2007 Free Software Foundation, Inc. <https://fsf.org/>\n Everyone is permitted to copy and distribute verbatim copies\n of this license document, but changing it is not allowed.\n\n                            Preamble\n\n  The GNU Affero General Public License is a free, copyleft license for\nsoftware and other kinds of works, specifically designed to ensure\ncooperation with the community in the case of network server software.\n\n  The GNU Affero General Public License is designed specifically to ensure\nthat, in such cases, the modified source code becomes available to the\ncommunity. It requires the operator of a network server to provide the\nsource code of the modified version running there to the users of that\nserver. Therefore, public use of a modified version, on a publicly\naccessible server, gives the public access to the source code of the\nmodified version.\n\nSection 13: Remote Network Interaction; Use with the GNU General Public License.\n  Notwithstanding any other provision of this License, if you modify the\nProgram, your modified version must prominently offer all users\ninteracting with it remotely through a computer network (if your version\nsupports such interaction) an opportunity to receive the Corresponding\nSource of your version by providing access to the Corresponding Source\nfrom a network server at no charge, through some standard or customary\nmeans of facilitating copying of software.\n\nThe complete license text is available in the root LICENSE file of this\nrepository, or online at: https://www.gnu.org/licenses/agpl-3.0.html";

impl Shell {
    /// licenses-tab.tsx: Hoffle's AGPL card (the app hides Ko-fi and Sponsors, as the web's native
    /// shell does), then the third-party packages with search and categories.
    fn render_licenses_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let blurple: Hsla = rgb(0x5865f2).into();
        let muted: Hsla = rgb(0x949ba4).into();
        let faint: Hsla = rgb(0x80848e).into();
        let soft: Hsla = rgb(0xc4c9ce).into();
        let edge: Hsla = rgb(0x3f4147).into();
        let width = 772.;
        let link = |id: &str, url: &'static str| div().id(SharedString::from(id.to_string())).cursor_pointer().on_click(move |_, _, cx| cx.open_url(url));
        // The AGPL summaries, two to a row, each row as tall as its taller card.
        let cell_w = (730. - 10.) / 2.;
        let text_lines = |text: &str, size: f32, weight: FontWeight, w: f32| -> usize {
            let mut face = gpui::font(crate::theme::ui_font());
            face.weight = weight;
            let mut wrapper = window.text_system().line_wrapper(face, px(size));
            wrapper.wrap_line(&[gpui::LineFragment::text(text)], px(w)).count() + 1
        };
        let mut summary = div().mt(px(16.)).flex().flex_col().gap(px(10.));
        for pair in AGPL_SUMMARY.chunks(2) {
            let lines = pair.iter().map(|(_, d)| text_lines(&t(d), 11., FontWeight::NORMAL, cell_w - 22.)).max().unwrap_or(1);
            let height = 10. + 16. + 4. + lines as f32 * 17.875 + 10. + 2.;
            let mut row = div().flex().gap(px(10.));
            for (title, desc) in pair {
                row = row.child(
                    div()
                        .w(px(cell_w))
                        .h(px(height))
                        .p(px(10.))
                        .rounded(px(8.))
                        .bg(Hsla::from(rgb(0x232428)).opacity(0.8))
                        .border_1()
                        .border_color(edge.opacity(0.4))
                        .flex()
                        .flex_col()
                        .child(div().flex().items_center().gap(px(6.)).text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf2f3f5)).child(ui::icon("shield-check", 14., blurple)).child(t(title)))
                        .child(div().mt(px(4.)).text_size(px(11.)).line_height(px(17.875)).text_color(muted).child(t(desc))),
                );
            }
            summary = summary.child(row);
        }
        let open = s.agpl_open;
        let hero = div()
            .relative()
            .flex_none()
            .w(px(width))
            .p(px(20.))
            .rounded(px(12.))
            .border_1()
            .border_color(blurple.opacity(0.3))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(ui::css_background("linear-gradient(135deg, rgba(88, 101, 242, 0.1), #2b2d31 50%, #1e1f22)", 12.))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(div().size(px(44.)).flex_none().rounded(px(12.)).bg(blurple).flex().items_center().justify_center().child(ui::icon("scale", 24., gpui::white())))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(t("settings.licenses.platformTitle")))
                                            .child(div().px(px(8.)).py(px(2.)).rounded(px(4.)).bg(blurple.opacity(0.3)).border_1().border_color(blurple.opacity(0.5)).text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xa5b4fc)).child("GNU AGPLv3")),
                                    )
                                    .child(div().text_size(px(12.)).line_height(px(16.)).text_color(muted).child(t("settings.licenses.copyright"))),
                            ),
                    )
                    .child(
                        div().flex().child(
                            link("lic-source", "https://github.com/Coxaexs/huddle")
                                .px(px(12.))
                                .py(px(6.))
                                .rounded(px(8.))
                                .bg(rgb(0x35373c))
                                .hover(|s| s.bg(rgb(0x3e4046)))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui::white())
                                .child(ui::icon("code-xml", 14., gpui::white()))
                                .child(t("settings.licenses.sourceCode"))
                                .child(div().opacity(0.7).child(ui::icon("external-link", 12., gpui::white()))),
                        ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .mt(px(12.))
                    .text_size(px(12.))
                    .line_height(px(19.5))
                    .text_color(soft)
                    .child({
                        let lead = format!("{} ", t("settings.licenses.introPrefix"));
                        let name = "GNU Affero General Public License Version 3 (GNU AGPLv3)";
                        let text = format!("{lead}{name}{}", t("settings.licenses.introSuffix"));
                        gpui::StyledText::new(text).with_highlights([(lead.len()..lead.len() + name.len(), gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() })])
                    }),
            )
            .child(summary.relative())
            .child(
                div()
                    .relative()
                    .mt(px(16.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(edge.opacity(0.5))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("lic-agpl")
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xa5b4fc))
                            .cursor_pointer()
                            .hover(|s| s.text_color(gpui::white()))
                            .child(div().flex().items_center().gap(px(6.)).child(ui::icon("scale", 14., rgb(0xa5b4fc))).child(t(if open { "settings.licenses.hideFullAgpl" } else { "settings.licenses.readFullAgpl" })))
                            .child(ui::icon(if open { "chevron-up" } else { "chevron-down" }, 16., rgb(0xa5b4fc)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.settings.as_mut() {
                                    s.agpl_open = !s.agpl_open;
                                    cx.notify();
                                }
                            })),
                    )
                    .when(open, |d| {
                        d.child(
                            div()
                                .id("lic-agpl-text")
                                .mt(px(8.))
                                .max_h(px(288.))
                                .overflow_y_scroll()
                                .p(px(12.))
                                .rounded(px(8.))
                                .bg(rgb(0x18191c))
                                .border_1()
                                .border_color(edge.opacity(0.6))
                                .font_family(crate::theme::MONO_FONT)
                                .text_size(px(11.))
                                .line_height(px(17.875))
                                .text_color(rgb(0xb5bac1))
                                .children(AGPL_TEXT.split('\n').map(|l| div().min_h(px(17.875)).child(if l.is_empty() { " ".to_string() } else { l.to_string() }))),
                        )
                    }),
            );
        // Third-party attributions.
        let query = s.license_search.read(cx).text().trim().to_lowercase();
        let category = s.license_category;
        let shown: Vec<_> = PACKAGES
            .iter()
            .filter(|p| category == "all" || p.1 == category)
            .filter(|p| query.is_empty() || [p.0, p.2, p.4, p.5].iter().any(|f| f.to_lowercase().contains(&query)))
            .collect();
        let focused = gpui::Focusable::focus_handle(s.license_search.read(cx), cx).is_focused(window);
        let mut pills = div().pt(px(4.)).flex().flex_wrap().gap(px(6.));
        for cat in ["all", "Core & UI", "Audio & Graphics", "Documents & Tools", "Platform & Services"] {
            let on = category == cat;
            pills = pills.child(
                div()
                    .id(SharedString::from(format!("lic-cat-{cat}")))
                    .px(px(10.))
                    .py(px(2.))
                    .rounded_full()
                    .bg(if on { blurple } else { rgb(0x2b2d31).into() })
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if on { gpui::white() } else { muted })
                    .cursor_pointer()
                    .when(!on, |d| d.hover(|s| s.bg(rgb(0x35373c)).text_color(gpui::white())))
                    .child(t(match cat { "all" => "settings.licenses.cat.all", "Core & UI" => "settings.licenses.cat.core", "Audio & Graphics" => "settings.licenses.cat.audio", "Documents & Tools" => "settings.licenses.cat.docs", _ => "settings.licenses.cat.platform" }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.settings.as_mut() {
                            s.license_category = cat;
                            cx.notify();
                        }
                    })),
            );
        }
        let card_w = (width - 10.) / 2.;
        let mut grid = div().flex().flex_col().gap(px(10.));
        for pair in shown.chunks(2) {
            let desc_lines = pair.iter().map(|p| text_lines(p.5, 12., FontWeight::NORMAL, card_w - 26.).min(2)).max().unwrap_or(1);
            let height = 12. + 20.3 + 2. + 15.7 + 6. + desc_lines as f32 * 19.5 + 10. + 8. + 15.7 + 12. + 2. + 1.;
            let mut row = div().flex().gap(px(10.));
            for (n, p) in pair.iter().enumerate() {
                let (name, cat, license, license_url, author, desc, project) = **p;
                row = row.child(
                    div()
                        .w(px(card_w))
                        .h(px(height))
                        .p(px(12.))
                        .rounded(px(8.))
                        .bg(Hsla::from(rgb(0x2b2d31)).opacity(0.8))
                        .border_1()
                        .border_color(edge.opacity(0.5))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .items_start()
                                        .justify_between()
                                        .gap(px(8.))
                                        .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(gpui::white()).child(name))
                                        .child(
                                            link(&format!("lic-l-{name}-{n}"), license_url)
                                                .px(px(6.))
                                                .py(px(2.))
                                                .rounded(px(4.))
                                                .bg(rgb(0x1e1f22))
                                                .border_1()
                                                .border_color(edge)
                                                .flex()
                                                .items_center()
                                                .gap(px(4.))
                                                .font_family(crate::theme::MONO_FONT)
                                                .text_size(px(10.))
                                                .line_height(px(14.3))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(blurple)
                                                .hover(|s| s.text_color(rgb(0x7983f5)))
                                                .child(license)
                                                .child(ui::icon("external-link", 10., blurple)),
                                        ),
                                )
                                .child(div().mt(px(2.)).text_size(px(11.)).line_height(px(15.7)).text_color(faint).child(author))
                                .child(div().mt(px(6.)).text_size(px(12.)).line_height(px(19.5)).text_color(soft).line_clamp(2).child(desc)),
                        )
                        .child(
                            div()
                                .mt(px(10.))
                                .pt(px(8.))
                                .border_t_1()
                                .border_color(edge.opacity(0.3))
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(11.))
                                .line_height(px(15.7))
                                .child(div().text_color(faint).child(cat))
                                .child(
                                    link(&format!("lic-p-{name}-{n}"), project)
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .text_color(muted)
                                        .hover(|s| s.text_color(gpui::white()))
                                        .child(t("settings.licenses.visitProject"))
                                        .child(ui::icon("external-link", 11., muted)),
                                ),
                        ),
                );
            }
            grid = grid.child(row);
        }
        if shown.is_empty() {
            grid = grid.child(div().py(px(32.)).flex().justify_center().text_size(px(12.)).text_color(faint).child(tv("settings.licenses.noMatch", &[("query", &query)])));
        }
        let third = div()
            .flex_none()
            .mt(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().flex().items_center().gap(px(6.)).text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(ui::icon("heart", 15., rgb(0xff6467))).child(t("settings.licenses.thirdPartyTitle")))
                            .child(div().text_size(px(12.)).line_height(px(16.)).text_color(muted).child(t("settings.licenses.thirdPartySub"))),
                    )
                    .child(
                        div()
                            .relative()
                            .w(px(205.))
                            .h(px(30.))
                            .pl(px(32.))
                            .pr(px(12.))
                            .rounded(px(6.))
                            .bg(rgb(0x1e1f22))
                            .border_1()
                            .border_color(if focused { blurple } else { edge })
                            .flex()
                            .items_center()
                            .child(div().absolute().left(px(9.)).top(px(7.)).child(ui::icon("search", 14., faint)))
                            .child(div().flex_1().child(s.license_search.clone())),
                    ),
            )
            .child(pills)
            .child(grid);
        vec![hero.into_any_element(), third.into_any_element()]
    }
}

/// `huddle-share-activity` / apps (localStorage on the web): on unless turned off, kept on this computer.
fn sharing_flag(which: &str) -> bool {
    dirs::config_dir().map(|d| d.join("Hoffle Lite").join(format!("share-{which}"))).and_then(|p| std::fs::read_to_string(p).ok()).is_none_or(|s| s.trim() != "off")
}

fn set_sharing_flag(which: &str, on: bool) {
    if let Some(dir) = dirs::config_dir().map(|d| d.join("Hoffle Lite")) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("share-{which}")), if on { "on" } else { "off" });
    }
}

impl Shell {
    /// PATCH /api/settings/profile with one change; the account comes back.
    fn save_profile_field(&mut self, body: Value, ok: Option<String>, fail: String, cx: &mut Context<Self>) {
        self.settings_call(
            cx,
            move |c| c.settings_patch("/api/settings/profile", body),
            move |this, result, _| match result {
                Ok(v) => {
                    if let Some(user) = v.get("user") {
                        if let Some(a) = user.get("activity") {
                            this.me.activity = (!a.is_null()).then(|| a.clone());
                        }
                        if let Some(l) = user.get("lastfmUsername") {
                            this.me.lastfm_username = l.as_str().map(str::to_string);
                        }
                    }
                    if let (Some(s), Some(ok)) = (this.settings.as_mut(), ok) {
                        s.status = Some(ok);
                    }
                }
                Err(_) => {
                    if let Some(s) = this.settings.as_mut() {
                        s.error = Some(fail);
                    }
                }
            },
        );
    }

    fn set_manual_activity(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        let name = s.manual_activity.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        s.manual_activity.update(cx, |i, cx| i.set_text("", cx));
        let now = chrono::Utc::now().timestamp_millis();
        let activity = json!({ "kind": "playing", "name": name, "startedAt": now, "updatedAt": now, "manual": true });
        self.save_profile_field(json!({ "activity": activity }), Some(tv("settings.activities.nowShowing", &[("name", &(name).to_string())])), t("settings.activities.setError"), cx);
    }

    fn lastfm_connect(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        let name = s.lastfm.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.settings_call(
            cx,
            move |c| {
                c.settings_patch("/api/settings/profile", json!({ "lastfmUsername": name }))?;
                let now = c.settings_get(&format!("/api/integrations/spotify?username={}", url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>()))?;
                if let (Some(song), true) = (now.get("song").and_then(Value::as_str), now.get("isPlaying").and_then(Value::as_bool).unwrap_or(false)) {
                    let artist = now.get("artist").and_then(Value::as_str).unwrap_or("Spotify");
                    c.settings_patch("/api/settings/profile", json!({ "spotifyActivity": { "song": song, "artist": artist, "albumArt": now.get("albumArt"), "isPlaying": true } }))?;
                } else if now.get("error").is_none() {
                    c.settings_patch("/api/settings/profile", json!({ "spotifyActivity": null }))?;
                }
                Ok(json!({ "now": now, "name": name }))
            },
            |this, result, _| {
                let Some(s) = this.settings.as_mut() else { return };
                match result {
                    Ok(v) => {
                        this.me.lastfm_username = v.get("name").and_then(Value::as_str).map(str::to_string);
                        let now = &v["now"];
                        if let Some(e) = now.get("error").and_then(Value::as_str) {
                            s.error = Some(e.into());
                        } else if let (Some(song), true) = (now.get("song").and_then(Value::as_str), now.get("isPlaying").and_then(Value::as_bool).unwrap_or(false)) {
                            s.status = Some(tv("settings.activities.nowPlaying", &[("song", &(song).to_string()), ("artist", &(now.get("artist").and_then(Value::as_str).unwrap_or("Spotify")).to_string())]));
                        } else {
                            s.status = Some(now.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| t("settings.activities.connectedChecking")));
                        }
                    }
                    Err(e) => s.error = Some(tv("settings.activities.connectionFailed", &[("error", &(e).to_string())])),
                }
            },
        );
    }

    fn set_track(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        let query = s.track.read(cx).text().trim().to_string();
        if query.is_empty() {
            return;
        }
        self.settings_call(
            cx,
            move |c| {
                let res = c.settings_get(&format!("/api/integrations/spotify?track={}", url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>()))?;
                if let Some(song) = res.get("song").and_then(Value::as_str) {
                    c.settings_patch("/api/settings/profile", json!({ "spotifyActivity": { "song": song, "artist": res.get("artist").and_then(Value::as_str).unwrap_or("Spotify"), "albumArt": res.get("albumArt"), "isPlaying": true } }))?;
                }
                Ok(res)
            },
            |this, result, _| {
                let Some(s) = this.settings.as_mut() else { return };
                match result {
                    Ok(res) => {
                        if let Some(song) = res.get("song").and_then(Value::as_str) {
                            s.status = Some(tv("settings.activities.nowPlaying", &[("song", &(song).to_string()), ("artist", &(res.get("artist").and_then(Value::as_str).unwrap_or("Spotify")).to_string())]));
                        }
                    }
                    Err(_) => s.error = Some("Track search failed.".into()),
                }
            },
        );
    }

    /// `.discord-btn` (Cozy paints the indigo one lavender with dark text).
    fn discord_button(id: String, label: &str, primary: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(id))
            .flex_none()
            .h(px(40.7))
            .px(px(18.))
            .rounded(px(4.))
            .bg(if primary { Hsla::from(Theme::lavender()) } else { rgb(0x4e5058).into() })
            .flex()
            .items_center()
            .text_size(px(13.5))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if primary { rgb(0x15121f) } else { rgb(0xffffff) })
            .cursor_pointer()
            .when(!primary, |d| d.hover(|s| s.bg(rgb(0x6d6f78))))
            .child(label.to_string())
    }

    /// `.discord-text-input`.
    fn discord_input(input: &Entity<TextInput>, window: &Window, cx: &Context<Self>) -> gpui::Div {
        let focused = gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window);
        div()
            .flex_1()
            .min_w_0()
            .h(px(40.7))
            .px(px(12.))
            .rounded(px(4.))
            .bg(rgb(0x1e1f22))
            .border_1()
            .border_color(if focused { Hsla::from(Theme::lavender()) } else { rgba(0xffffff14).into() })
            .flex()
            .items_center()
            .child(div().flex_1().child(input.clone()))
    }

    fn render_activities_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted: Hsla = Theme::muted().into();
        let gray300: Hsla = rgb(0xd1d5dc).into();
        let gray400: Hsla = rgb(0x99a1af).into();
        let small = |text: &str| div().text_size(px(12.8)).line_height(px(19.2)).text_color(muted).child(text.to_string());
        let strong = |text: &str| div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(text.to_string());
        let mut out = Vec::new();
        out.push(
            Self::switch_box("act-music")
                .items_center()
                .justify_between()
                .cursor_pointer()
                .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("settings.activities.spotifyShare"))).child(small(&t("settings.activities.spotifyShareDesc"))))
                .child(Self::checkbox(s.share_music))
                .on_click(cx.listener(|this, _, _, cx| {
                    let Some(s) = this.settings.as_mut() else { return };
                    s.share_music = !s.share_music;
                    set_sharing_flag("music", s.share_music);
                    // Turning it off takes the song off your profile now.
                    if !s.share_music {
                        this.save_profile_field(json!({ "spotifyActivity": null }), None, "Could not save.".into(), cx);
                    }
                    cx.notify();
                }))
                .into_any_element(),
        );
        // Detecting games needs the desktop scanner, which this app does not have: the browser's text.
        out.push(
            Self::switch_box("act-apps")
                .mt(px(16.))
                .items_center()
                .justify_between()
                .cursor_pointer()
                .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("settings.activities.gamesShare"))).child(small(&t("settings.activities.gamesShareWeb"))))
                .child(Self::checkbox(s.share_apps))
                .on_click(cx.listener(|this, _, _, cx| {
                    let Some(s) = this.settings.as_mut() else { return };
                    s.share_apps = !s.share_apps;
                    set_sharing_flag("apps", s.share_apps);
                    cx.notify();
                }))
                .into_any_element(),
        );
        // What you are doing now.
        let now_ms = chrono::Utc::now().timestamp_millis() as f64;
        let current = self.me.activity.as_ref().filter(|a| {
            let manual = a.get("manual").and_then(Value::as_bool).unwrap_or(false);
            let updated = a.get("updatedAt").and_then(Value::as_f64).unwrap_or(0.);
            now_ms - updated <= if manual { 12. * 3_600_000. } else { 9. * 60_000. }
        });
        let indigo300: Hsla = rgb(0xa3b3ff).into();
        let mut doing = div()
            .mt(px(16.))
            .p(px(12.))
            .rounded(px(8.))
            .bg(Hsla::from(rgb(0x1e1a4d)).opacity(0.2))
            .border_1()
            .border_color(Hsla::from(rgb(0x7c86ff)).opacity(0.3))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().items_center().gap(px(8.)).text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::BOLD).text_color(indigo300).child(ui::icon("gamepad-2", 14., indigo300)).child(t("settings.activities.whatDoing")));
        doing = match current {
            Some(a) => {
                let manual = a.get("manual").and_then(Value::as_bool).unwrap_or(false);
                let name = a.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                doing.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(rgb(0xe5e7eb))
                        .child(div().flex().child(format!("{}: ", if manual { t("settings.activities.setByYou") } else { t("settings.activities.detected") })).child(div().font_weight(FontWeight::BOLD).child(name)))
                        .child(Self::discord_button("act-clear".into(), &t("settings.activities.clear"), false).on_click(cx.listener(|this, _, _, cx| this.save_profile_field(json!({ "activity": null }), None, t("settings.activities.clearError"), cx)))),
                )
            }
            None => doing.child(div().text_size(px(12.)).line_height(px(16.)).text_color(gray400).child(t("settings.activities.nothing"))),
        };
        doing = doing.child(
            div()
                .flex()
                .gap(px(8.))
                .child(Self::discord_input(&s.manual_activity, window, cx))
                .child(Self::discord_button("act-set".into(), &t("settings.activities.set"), true).on_click(cx.listener(|this, _, _, cx| this.set_manual_activity(cx)))),
        );
        out.push(doing.into_any_element());
        // Steam (Play together).
        {
            let steam = s.steam.clone();
            let linked = steam.as_ref().and_then(|v| v.get("linked")).and_then(Value::as_bool).unwrap_or(false);
            let persona = steam.as_ref().and_then(|v| v.get("persona")).and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_string);
            let key = steam.as_ref().and_then(|v| v.get("keyConfigured")).and_then(Value::as_bool).unwrap_or(true);
            let line = |text: String, color: Hsla| div().text_size(px(12.)).line_height(px(16.)).text_color(color).child(text);
            let mut card = div()
                .mt(px(16.))
                .p(px(12.))
                .rounded(px(8.))
                .bg(Hsla::from(rgb(0x1e1a4d)).opacity(0.2))
                .border_1()
                .border_color(Hsla::from(rgb(0x7c86ff)).opacity(0.3))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::BOLD).text_color(indigo300).child(t("play.steam.title").upper()))
                .child(line(t("play.steam.blurb"), gray400));
            card = if linked {
                card.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(rgb(0xe5e7eb))
                        .child(match &persona {
                            Some(n) => tv("play.steam.linkedAs", &[("name", n)]),
                            None => t("play.steam.linked"),
                        })
                        .child(Self::discord_button("act-steam-unlink".into(), &t("play.steam.unlink"), false).h(px(36.)).on_click(cx.listener(|this, _, _, cx| {
                            this.settings_call(cx, |c| c.settings_delete("/api/integrations/steam", json!({})), |this, result, cx| {
                                if let Some(s) = this.settings.as_mut() {
                                    s.steam_error = result.err().map(|_| t("play.error"));
                                }
                                this.load_steam(cx);
                            });
                        }))),
                )
            } else {
                card.child(div().flex().child(Self::discord_button("act-steam-link".into(), &t("play.action.linkSteam"), true).h(px(36.)).on_click(cx.listener(|this, _, _, cx| {
                    this.settings_call(cx, |c| c.settings_post("/api/integrations/steam", json!({})), |this, result, cx| {
                        match result {
                            Ok(v) => {
                                if let Some(url) = v.get("url").and_then(Value::as_str) {
                                    cx.open_url(url);
                                }
                            }
                            Err(_) => {
                                if let Some(s) = this.settings.as_mut() {
                                    s.steam_error = Some(t("play.error"));
                                }
                            }
                        }
                    });
                }))))
            };
            if linked {
                card = card.child(line(t("play.steam.public"), gray400));
            }
            if steam.is_some() && !key {
                card = card.child(line(t("play.steam.noKey"), rgb(0xffd230).into()));
            }
            if let Some(e) = s.steam_error.clone() {
                card = card.child(line(e, rgb(0xffa2a2).into()));
            }
            out.push(card.into_any_element());
        }
        if s.share_music {
            let green400: Hsla = rgb(0x05df72).into();
            let linked = self.me.lastfm_username.clone().filter(|n| !n.is_empty());
            out.push(
                div()
                    .mt(px(16.))
                    .p(px(12.))
                    .rounded(px(8.))
                    .bg(Hsla::from(rgb(0x032e15)).opacity(0.2))
                    .border_1()
                    .border_color(Hsla::from(rgb(0x00c758)).opacity(0.3))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(div().flex().items_center().gap(px(8.)).text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::BOLD).text_color(green400).child(ui::icon("activity", 14., green400)).child(t("settings.activities.spotifySyncTitle")))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().mb(px(4.)).text_size(px(12.)).line_height(px(16.)).text_color(gray300).child(match &linked {
                                Some(n) => format!("{}{}", t("settings.activities.lastfmLabel"), tv("settings.activities.lastfmLinked", &[("name", n)])),
                                None => t("settings.activities.lastfmLabel"),
                            }))
                            .child(div().mb(px(4.)).text_size(px(11.)).line_height(px(16.5)).text_color(gray400).child(t("settings.activities.lastfmWebHint")))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(Self::discord_input(&s.lastfm, window, cx))
                                    .child(Self::discord_button("act-lastfm".into(), &t(if linked.is_some() { "settings.activities.updateSync" } else { "settings.activities.connectSync" }), true).on_click(cx.listener(|this, _, _, cx| this.lastfm_connect(cx))))
                                    .when(linked.is_some(), |d| {
                                        d.child(Self::discord_button("act-lastfm-off".into(), &t("settings.activities.disconnect"), false).on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(s) = this.settings.as_mut() {
                                                s.lastfm.update(cx, |i, cx| i.set_text("", cx));
                                            }
                                            this.save_profile_field(json!({ "lastfmUsername": null, "spotifyActivity": null }), Some(t("settings.activities.lastfmDisconnected")), t("settings.activities.disconnectError"), cx);
                                        })))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().mb(px(4.)).text_size(px(12.)).line_height(px(16.)).text_color(gray300).child(t("settings.activities.trackSearchLabel")))
                            .child(div().flex().gap(px(8.)).child(Self::discord_input(&s.track, window, cx)).child(Self::discord_button("act-track".into(), &t("settings.activities.setSong"), false).on_click(cx.listener(|this, _, _, cx| this.set_track(cx))))),
                    )
                    .into_any_element(),
            );
        }
        out
    }
}

/// The mic choices that live in the app rather than the audio module (lib/mic-chain.ts MicSettings).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MicPrefs {
    /// "voice", "ptt" or "always".
    pub input_mode: String,
    pub auto_sensitivity: bool,
    /// The manual gate threshold in dB (SENSITIVITY_RANGE -80..-10), when Automatic is off.
    pub sensitivity: i32,
    /// The character voice's race (voice-effects.ts CHARACTER_RACES).
    pub character_race: String,
    /// What measuring the voice found (middle pitch Hz, brightness Hz); 0 = not measured.
    pub character_pitch_hz: u32,
    pub character_bright_hz: u32,
    /// "off", "browser", "rnnoise" or "voice".
    pub suppression: String,
    pub clarity: bool,
    pub voice_effect: String,
    pub delay_ms: u32,
    pub screen_audio: bool,
    /// Keybinds as "ctrl-shift-m" (gpui keystroke text).
    pub mute_key: String,
    pub deafen_key: String,
    /// The push-to-talk key, held while the window is in front (gpui key name; Space by default).
    pub ptt_key: String,
    /// The whisper key, held to whisper to the person picked last in a call (gpui key name; empty = none).
    pub whisper_key: String,
}

impl Default for MicPrefs {
    fn default() -> Self {
        Self {
            input_mode: "voice".into(),
            auto_sensitivity: true,
            sensitivity: -50,
            character_race: "human".into(),
            character_pitch_hz: 0,
            character_bright_hz: 0,
            suppression: "browser".into(),
            clarity: true,
            voice_effect: "none".into(),
            delay_ms: 0,
            screen_audio: true,
            mute_key: "ctrl-shift-m".into(),
            deafen_key: "ctrl-shift-d".into(),
            ptt_key: "space".into(),
            whisper_key: String::new(),
        }
    }
}

/// The web shows the key's code without "Key": Space, V, F5.
fn ptt_label(key: &str) -> String {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if key.chars().count() == 1 => first.to_uppercase().collect(),
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Space".into(),
    }
}

fn mic_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("mic.json"))
}

pub fn load_mic() -> MicPrefs {
    let mut prefs: MicPrefs = mic_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    // HOFFLE_MIC_MODE=voice|ptt|always (tests): that input mode for this run, the saved one left alone.
    if let Ok(mode) = std::env::var("HOFFLE_MIC_MODE") {
        prefs.input_mode = mode;
    }
    // HOFFLE_MIC_EFFECT=vampire|gramophone|character and HOFFLE_MIC_DELAY=<ms> (tests): the mic chain for this run.
    if let Ok(effect) = std::env::var("HOFFLE_MIC_EFFECT") {
        prefs.voice_effect = effect;
    }
    if let Some(ms) = std::env::var("HOFFLE_MIC_DELAY").ok().and_then(|v| v.parse().ok()) {
        prefs.delay_ms = ms;
    }
    prefs
}

/// Gives the capture hook (mic_chain) the saved gate, clarity, effect and delay; nothing on = no hook.
pub(super) fn apply_mic_chain(m: &MicPrefs) {
    crate::mic_chain::apply(crate::mic_chain::Settings {
        // Automatic sensitivity leaves the gate to libwebrtc (its voice detection); only a manual threshold gates here.
        gate: m.input_mode == "voice" && !m.auto_sensitivity,
        sensitivity: (!m.auto_sensitivity).then_some(m.sensitivity as f32),
        clarity: m.clarity,
        effect: m.voice_effect.clone(),
        race: m.character_race.clone(),
        measured: (m.character_pitch_hz > 0).then_some((m.character_pitch_hz as f32, m.character_bright_hz as f32)),
        delay_ms: m.delay_ms,
    });
}

pub(super) fn save_mic(prefs: &MicPrefs) {
    if let Some(path) = mic_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, serde_json::to_vec(prefs).unwrap_or_default());
    }
}

const SUPPRESSION: [(&str, &str); 4] = [
    ("off", "settings.voice.noise.off"),
    ("browser", "settings.voice.noise.browser"),
    ("rnnoise", "settings.voice.noise.rnnoise"),
    ("voice", "settings.voice.noise.voice"),
];

/// A string whose key the exported catalog may not have yet: the English fallback then.
fn tt(key: &str, fallback: &str) -> String {
    let v = t(key);
    if v == key { fallback.to_string() } else { v }
}

impl Shell {
    fn change_audio(&mut self, change: impl FnOnce(&mut crate::voice::AudioPrefs), cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        change(&mut s.audio);
        crate::voice::save_prefs(&s.audio);
        self.voice.send(crate::voice::VoiceCmd::Audio(s.audio.clone()));
        s.open_select = None;
        cx.notify();
    }

    /// A voice key rebound (or the capture cancelled).
    pub(super) fn end_key_capture(&mut self, bound: Option<(&'static str, String)>, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        s.capturing_key = None;
        if let Some((which, combo)) = bound {
            if which == "mute" {
                s.mic.mute_key = combo;
            } else if which == "ptt" {
                s.mic.ptt_key = combo;
            } else if which == "whisper" {
                s.mic.whisper_key = combo;
            } else {
                s.mic.deafen_key = combo;
            }
            save_mic(&s.mic);
            if std::env::var_os("GPUI_SNAPSHOT").is_none() {
                crate::desktop::set_mute_hotkey(&s.mic.mute_key);
                crate::desktop::set_ptt_key((s.mic.input_mode == "ptt").then_some(s.mic.ptt_key.as_str()));
                crate::desktop::set_whisper_key((!s.mic.whisper_key.is_empty()).then_some(s.mic.whisper_key.as_str()));
            }
            self.voice_keys = (s.mic.mute_key.clone(), s.mic.deafen_key.clone());
        }
        cx.notify();
    }

    pub(super) fn change_mic(&mut self, change: impl FnOnce(&mut MicPrefs), cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        change(&mut s.mic);
        save_mic(&s.mic);
        apply_mic_chain(&s.mic);
        if std::env::var_os("GPUI_SNAPSHOT").is_none() {
            crate::desktop::set_ptt_key((s.mic.input_mode == "ptt").then_some(s.mic.ptt_key.as_str()));
        }
        s.open_select = None;
        // Switching to or from push to talk in a call opens or closes the mic at once.
        self.apply_mic();
        cx.notify();
    }

    /// A `<select>` as Chrome draws it on this page: the value and a chevron, the options in a list
    /// under it when open.
    fn select_box(&self, key: &'static str, value: String, options: Vec<(String, String)>, width: f32, on_pick: std::rc::Rc<dyn Fn(&mut Self, String, &mut Context<Self>)>, cx: &mut Context<Self>) -> gpui::Div {
        let s = self.settings.as_ref();
        let open = s.is_some_and(|s| s.open_select == Some(key));
        let label = options.iter().find(|(v, _)| *v == value).map(|(_, l)| l.clone()).unwrap_or_else(|| options.first().map(|(_, l)| l.clone()).unwrap_or_default());
        let ink: Hsla = Theme::ink().into();
        let mut out = div().relative().w(px(width)).child(
            div()
                .id(SharedString::from(format!("sel-{key}")))
                .h(px(22.))
                .pl(px(4.))
                .pr(px(6.))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(16.))
                .text_color(ink)
                .cursor_pointer()
                .child(div().min_w_0().truncate().child(label))
                .child(ui::icon("chevron-down", 14., ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.settings.as_mut() {
                        s.open_select = if s.open_select == Some(key) { None } else { Some(key) };
                        cx.notify();
                    }
                })),
        );
        if open {
            let mut list = div()
                .id(SharedString::from(format!("sel-list-{key}")))
                .absolute()
                .top(px(24.))
                .left_0()
                .min_w(px(width))
                .max_h(px(320.))
                .overflow_y_scroll()
                .p(px(4.))
                .rounded(px(8.))
                .bg(rgb(0x2b2a33))
                .border_1()
                .border_color(rgb(0x5b5b66))
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.5), offset: gpui::point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.) }])
                .flex()
                .flex_col()
                .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.settings.as_mut()
                        && s.open_select == Some(key)
                    {
                        s.open_select = None;
                        cx.notify();
                    }
                }));
            for (n, (v, l)) in options.into_iter().enumerate() {
                let chosen = v == value;
                let pick = on_pick.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("sel-{key}-{n}")))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(ink)
                        .when(chosen, |d| d.bg(rgba(0xffffff1f)))
                        .hover(|s| s.bg(Theme::lavender()).text_color(rgb(0x15121f)))
                        .cursor_pointer()
                        .child(l)
                        .on_click(cx.listener(move |this, _, _, cx| pick(this, v.clone(), cx))),
                );
            }
            out = out.child(gpui::deferred(list).with_priority(1));
        }
        out
    }

    fn render_voice_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted: Hsla = Theme::muted().into();
        // `.field-label`'s 4px top margin collapses into the 22px between sections; only the first shows it.
        let field_label = |text: &str, first: bool| div().when(first, |d| d.mt(px(4.))).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(rgb(0xc9cad2)).child(text.upper());
        let small_label = |text: &str| div().text_size(px(13.)).line_height(px(19.5)).font_weight(FontWeight::SEMIBOLD).text_color(muted).child(text.to_string());
        let strong = |text: &str| div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(text.to_string());
        let small = |text: String| div().text_size(px(12.8)).line_height(px(19.2)).text_color(muted).child(text);
        let (inputs, outputs) = s.devices.clone().unwrap_or_default();
        let with_default = |list: Vec<(String, String)>| {
            let mut all = vec![(String::new(), t("settings.voice.systemDefault"))];
            all.extend(list);
            all
        };
        let half = (772. - 12.) / 2.;
        let mut out = Vec::new();
        // Devices.
        out.push(
            div()
                .flex_none()
                .mb(px(22.))
                .flex()
                .flex_col()
                .child(field_label(&t("settings.voice.devices"), true))
                .child(
                    div()
                        .mt(px(6.))
                        .flex()
                        .gap(px(12.))
                        .child(div().pt(px(10.)).flex().flex_col().gap(px(7.)).child(small_label(&t("settings.voice.inputDevice"))).child(self.select_box(
                            "input",
                            s.audio.input.clone().unwrap_or_default(),
                            with_default(inputs),
                            half,
                            std::rc::Rc::new(|this, v, cx| this.change_audio(|a| a.input = (!v.is_empty()).then_some(v), cx)),
                            cx,
                        )))
                        .child(div().pt(px(10.)).flex().flex_col().gap(px(7.)).child(small_label(&t("settings.voice.outputDevice"))).child(self.select_box(
                            "output",
                            s.audio.output.clone().unwrap_or_default(),
                            with_default(outputs),
                            half,
                            std::rc::Rc::new(|this, v, cx| this.change_audio(|a| a.output = (!v.is_empty()).then_some(v), cx)),
                            cx,
                        ))),
                )
                .into_any_element(),
        );
        // Mic test: playing the mic back is not in this app yet.
        out.push(
            div()
                .flex_none()
                .mb(px(22.))
                .flex()
                .flex_col()
                .child(field_label(&t("settings.voice.micTest"), false))
                .child(
                    div()
                        .mt(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child({
                            let checking = self.mic_checking();
                            let mut b = Self::discord_button("mic-check".into(), &t(if checking { "settings.voice.stopChecking" } else { "settings.voice.letsCheck" }), !checking).h(px(38.3)).min_w(px(128.)).justify_center().on_click(cx.listener(|this, _, _, cx| this.toggle_mic_test(cx)));
                            if checking {
                                b = b.bg(rgb(0xda373c)).text_color(gpui::white());
                            }
                            b
                        })
                        .child({
                            // `.input-meter`: dBFS -80..0 as a bar; the gate's threshold as a red line (manual voice activity only).
                            let db = self.mic_level();
                            let pct = ((db + 80.) / 80.).clamp(0., 1.);
                            let manual = s.mic.input_mode == "voice" && !s.mic.auto_sensitivity;
                            let threshold = s.mic.sensitivity as f32;
                            let open = self.mic_checking() && db > if manual { threshold } else { -50. };
                            let fill = if open {
                                div().h_full().rounded_full().w(gpui::relative(pct)).bg(gpui::linear_gradient(90., gpui::linear_color_stop(Theme::lavender(), 0.), gpui::linear_color_stop(Theme::mint(), 1.)))
                            } else {
                                div().h_full().rounded_full().w(gpui::relative(pct)).bg(rgba(0xffffff40))
                            };
                            div().flex_1().h(px(12.)).relative().rounded_full().bg(rgba(0xffffff1a)).overflow_hidden().child(fill).when(manual, |d| {
                                d.child(div().absolute().top_0().bottom_0().w(px(2.)).left(gpui::relative(((threshold + 80.) / 80.).clamp(0., 1.))).bg(rgb(0xe14d4d)))
                            })
                        }),
                )
                .child(Self::hint(if self.mic_checking() { format!("{}{}", t("settings.voice.micTestHearing"), t("settings.voice.micTestHeadphones")) } else { t("settings.voice.micTestIdle") }))
                .when(!self.mic_error().is_empty(), |d| d.child(div().mt(px(6.)).text_size(px(12.)).text_color(rgb(0xff8f93)).child(self.mic_error().to_string())))
                .into_any_element(),
        );
        // Input mode.
        let mut modes = div().mt(px(6.)).mb(px(10.)).flex().gap(px(8.));
        for (mode, label) in [("voice", t("settings.voice.mode.activity")), ("ptt", t("settings.voice.mode.ptt")), ("always", t("settings.voice.mode.open"))] {
            let on = s.mic.input_mode == mode;
            modes = modes.child(
                div()
                    .id(SharedString::from(format!("mode-{mode}")))
                    .flex_1()
                    .h(px(44.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if on { Hsla::from(Theme::lavender()) } else { Theme::line().into() })
                    .bg(if on { Hsla::from(Theme::lavender()) } else { Theme::panel().into() })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if on { rgb(0x15121f) } else { Theme::ink() })
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.change_mic(|m| m.input_mode = mode.into(), cx))),
            );
        }
        let auto = s.mic.auto_sensitivity;
        out.push(
            div()
                .flex_none()
                .mb(px(22.))
                .flex()
                .flex_col()
                .child(field_label(&t("settings.voice.inputMode"), false))
                .child(modes)
                // Voice activity: the sensitivity switch; push to talk: the key; always on: a hint.
                .when(s.mic.input_mode == "voice", |d| {
                    d.child(
                        Self::switch_box("mic-auto-sens")
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("settings.voice.autoSensitivity"))).child(small(t("settings.voice.autoSensitivityDesc").into())))
                            .child(Self::checkbox(auto))
                            .on_click(cx.listener(|this, _, _, cx| this.change_mic(|m| m.auto_sensitivity = !m.auto_sensitivity, cx))),
                    )
                })
                .when(s.mic.input_mode == "voice" && !s.mic.auto_sensitivity, |d| {
                    let v = s.mic.sensitivity;
                    d.child(
                        div()
                            .mt(px(10.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(div().text_size(px(13.)).text_color(Theme::ink()).child(format!("{} ", t("settings.voice.sensitivity"))).child(small(tv("settings.voice.sensitivityHint", &[("db", &v.to_string())]).into())))
                            .child(self.range("mic-sensitivity", (v as f32 + 80.) / 70., 772., std::rc::Rc::new(|this, share, cx| this.change_mic(|m| m.sensitivity = (-80. + share * 70.).round() as i32, cx)), cx)),
                    )
                })
                .when(s.mic.input_mode == "ptt", |d| {
                    let listening = s.capturing_key == Some("ptt");
                    d.child(
                        // `.ptt-key-button`
                        div()
                            .id("ptt-key")
                            // 6px under the mode row, which already leaves 5px less here than the web's.
                            .mt(px(1.))
                            .w_full()
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(if listening { Theme::lavender().into() } else { Hsla::from(Theme::line()) })
                            .bg(if listening { Theme::lavender_soft() } else { Theme::paper() })
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .text_color(Theme::ink())
                            .cursor_pointer()
                            .hover(|s| s.border_color(Theme::lavender()))
                            .child(if listening { t("settings.voice.pressKey") } else { tv("settings.voice.pttKey", &[("key", &(ptt_label(&s.mic.ptt_key)).to_string())]) })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.settings.as_mut() {
                                    s.capturing_key = if s.capturing_key == Some("ptt") { None } else { Some("ptt") };
                                    cx.notify();
                                }
                            })),
                    )
                })
                .when(s.mic.input_mode == "ptt" && !crate::desktop::ptt_access(), |d| d.child(Self::hint("To use this key while a game or another app is in front, allow Hoffle in System Settings → Privacy & Security → Input Monitoring, then reopen Hoffle.").mt(px(8.))))
                .when(s.mic.input_mode == "always", |d| d.child(Self::hint(t("settings.voice.alwaysOnHint")).mt(px(8.))))
                .into_any_element(),
        );
        // Noise suppression: Off turns libwebrtc's off; the stronger ones are the web's own filters.
        let suppression = s.mic.suppression.clone();
        let hint = match suppression.as_str() {
            "off" => t("settings.voice.noiseHint.off"),
            "browser" => t("settings.voice.noiseHint.browser"),
            "rnnoise" => t("settings.voice.noiseHint.rnnoise"),
            _ => t("settings.voice.noiseHint.voice"),
        };
        out.push(
            div()
                .flex_none()
                .mb(px(22.))
                .flex()
                .flex_col()
                .child(field_label(&t("settings.voice.noiseSuppression"), false))
                .child(div().mt(px(7.)).child(self.select_box(
                    "suppression",
                    suppression,
                    SUPPRESSION.iter().map(|(v, l)| (v.to_string(), t(l))).collect(),
                    772.,
                    std::rc::Rc::new(|this, v, cx| {
                        let on = v != "off";
                        this.change_mic(|m| m.suppression = v.clone(), cx);
                        this.change_audio(|a| a.noise_suppression = on, cx);
                    }),
                    cx,
                )))
                .child(Self::hint(hint).mt(px(1.)))
                .into_any_element(),
        );
        // More voice options.
        let open = s.more_voice;
        let mut more = div()
            .flex_none()
            .mb(px(22.))
            .rounded(px(12.))
            .bg(rgba(0x1a162899))
            .border_1()
            .border_color(Theme::line())
            .flex()
            .flex_col()
            .child(
                div()
                    .id("more-voice")
                    .px(px(14.))
                    .py(px(12.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(Theme::ink())
                    .cursor_pointer()
                    .child(t("settings.voice.moreOptions"))
                    .child(ui::icon(if open { "chevron-up" } else { "chevron-down" }, 16., muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.settings.as_mut() {
                            s.more_voice = !s.more_voice;
                            cx.notify();
                        }
                    })),
            );
        if open {
            let row = |id: &str, title: &str, desc: &str, on: bool| {
                Self::switch_box(id)
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .child(div().flex().flex_col().gap(px(2.)).child(strong(title)).child(small(desc.into())))
                    .child(Self::checkbox(on))
            };
            more = more.child(
                div()
                    .px(px(14.))
                    .pb(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(row("mv-agc", &t("settings.voice.autoGain"), &t(if s.audio.auto_gain { "settings.voice.autoGainOn" } else { "settings.voice.autoGainOff" }), s.audio.auto_gain).on_click(cx.listener(|this, _, _, cx| this.change_audio(|a| a.auto_gain = !a.auto_gain, cx))))
                    .child(
                        row("mv-aec", &t("settings.voice.echoCancellation"), &t("settings.voice.echoCancellationDesc"), s.audio.echo_cancellation)
                            .on_click(cx.listener(|this, _, _, cx| this.change_audio(|a| a.echo_cancellation = !a.echo_cancellation, cx))),
                    )
                    .child(row("mv-clarity", &t("settings.voice.voiceClarity"), &t("settings.voice.voiceClarityDesc"), s.mic.clarity).on_click(cx.listener(|this, _, _, cx| this.change_mic(|m| m.clarity = !m.clarity, cx))))
                    .child(
                        Self::switch_box("mv-effect")
                            .items_center()
                            .justify_between()
                            .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("settings.voice.voiceEffect"))).child(small(tt("settings.voice.effects.none.hint", "Your normal voice"))))
                            .child(self.select_box(
                                "effect",
                                s.mic.voice_effect.clone(),
                                [("none", "Yok", "None"), ("singer", "Şarkı", "Singing voice"), ("vampire", "Vampir", "Vampire"), ("gramophone", "Gramofon", "Gramophone"), ("character", "Karakter", "Character voice")].iter().map(|(v, _, l)| (v.to_string(), tt(&format!("settings.voice.effects.{v}.label"), l))).collect(),
                                119.,
                                std::rc::Rc::new(|this, v, cx| {
                                    this.change_mic(|m| m.voice_effect = v.clone(), cx);
                                }),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .mt(px(6.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(div().flex().justify_between().child(strong(&t("settings.voice.voiceDelay"))).child(div().text_size(px(12.8)).line_height(px(19.2)).text_color(Theme::ink()).child(format!("{} ms", s.mic.delay_ms))))
                            .child(div().relative().h(px(16.)).child(div().absolute().left_0().right_0().top(px(4.)).h(px(8.)).rounded_full().bg(rgb(0x2b2a33)).border_1().border_color(rgb(0x767680))).child(div().absolute().left_0().top_0().size(px(16.)).rounded_full().bg(Theme::lavender())))
                            .child(Self::hint(t("settings.voice.voiceDelayDesc"))),
                    )
                    .child(
                        div()
                            .mt(px(14.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(Self::discord_button("mv-record".into(), &t("settings.voice.recordSample"), false).h(px(38.3)).on_click(cx.listener(|this, _, _, cx| this.settings_note("Recording a sample is not in this app yet.", cx))))
                            .child(Self::hint(tv("settings.voice.recordIdleHint", &[("seconds", "10")]))),
                    ),
            );
        }
        out.push(more.into_any_element());
        // Video: the Mac's cameras (the choice is kept with the audio devices and used when the camera starts).
        let cameras = {
            let mut list = vec![(String::new(), t("settings.voice.systemDefault"))];
            list.extend(crate::capture::list_cameras());
            list
        };
        out.push(
            div()
                .flex_none()
                .mb(px(22.))
                .flex()
                .flex_col()
                .child(field_label(&t("settings.voice.video"), false))
                .child(div().mt(px(10.)).child(small_label(&t("settings.voice.camera"))))
                .child(div().mt(px(7.)).child(self.select_box("camera", s.audio.camera.clone().unwrap_or_default(), cameras, 772., std::rc::Rc::new(|this, v, cx| this.change_audio(|a| a.camera = (!v.is_empty()).then_some(v), cx)), cx)))
                .child(
                    Self::switch_box("vid-audio")
                        .mt(px(13.))
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("settings.voice.shareAudio"))).child(small(t("settings.voice.shareAudioDesc").into())))
                        .child(Self::checkbox(s.mic.screen_audio))
                        .on_click(cx.listener(|this, _, _, cx| this.change_mic(|m| m.screen_audio = !m.screen_audio, cx))),
                )
                .into_any_element(),
        );
        // Sounds: each cue with a preview and its switch; four, then the rest folded.
        let shown = if s.sounds_more { crate::sounds::SOUNDS.len() } else { 4 };
        let mut list = div().mt(px(6.)).flex().flex_col();
        let sound_row = |id: &'static str, label: &'static str, cx: &mut Context<Self>| {
            let on = crate::sounds::is_on(id);
            div()
                .py(px(11.))
                .border_b_1()
                .border_color(Theme::line())
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child(label))
                        .child(
                            div()
                                .id(SharedString::from(format!("snd-pre-{id}")))
                                .text_size(px(12.5))
                                .line_height(px(18.75))
                                .text_color(Theme::lavender())
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(t("settings.voiceSounds.preview"))
                                .on_click(move |_, _, _| crate::sounds::preview(id)),
                        ),
                )
                .child(Self::toggle(on).w(px(40.)).id(SharedString::from(format!("snd-{id}"))).cursor_pointer().on_click(cx.listener(move |_, _, _, cx| {
                    crate::sounds::set_on(id, !crate::sounds::is_on(id));
                    cx.notify();
                })))
        };
        for (id, label) in crate::sounds::SOUNDS.iter().take(4) {
            list = list.child(sound_row(id, label, cx));
        }
        let hidden = crate::sounds::SOUNDS.len() - 4;
        list = list.child(
            div()
                .id("snd-more")
                .group("snd-more")
                .py(px(11.))
                .border_b_1()
                .border_color(Theme::line())
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .child(div().text_size(px(14.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::ink()).child(if s.sounds_more { tv("settings.voiceSounds.hide", &[("count", &(hidden).to_string())]) } else { tv("settings.voiceSounds.showMore", &[("count", &(hidden).to_string())]) }))
                .child(
                    div()
                        .size(px(34.))
                        .rounded(px(8.))
                        .bg(rgba(0x211d2eb8))
                        .group_hover("snd-more", |s| s.bg(Theme::line()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ui::icon(if s.sounds_more { "chevron-up" } else { "chevron-down" }, 18., Theme::ink())),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.settings.as_mut() {
                        s.sounds_more = !s.sounds_more;
                        cx.notify();
                    }
                })),
        );
        for (id, label) in crate::sounds::SOUNDS.iter().take(shown).skip(4) {
            list = list.child(sound_row(id, label, cx));
        }
        out.push(div().flex_none().mb(px(22.)).flex().flex_col().child(field_label(&t("settings.voiceSounds.title"), false)).child(list).into_any_element());
        // Foldouts: keybinds, spatial audio, connection.
        let foldout = |key: &'static str, title: &str, open: bool, body: gpui::Div, cx: &mut Context<Self>| {
            div()
                .flex_none()
                .mb(px(10.))
                .rounded(px(12.))
                .bg(rgba(0x1a162899))
                .border_1()
                .border_color(Theme::line())
                .flex()
                .flex_col()
                .child(
                    div()
                        .id(SharedString::from(format!("fold-{key}")))
                        .px(px(14.))
                        .py(px(12.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(14.))
                        .line_height(px(21.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(Theme::ink())
                        .cursor_pointer()
                        .child(title.to_string())
                        .child(ui::icon(if open { "chevron-up" } else { "chevron-down" }, 16., muted))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.settings.as_mut() {
                                if !s.open_details.remove(key) {
                                    s.open_details.insert(key);
                                }
                                cx.notify();
                            }
                        })),
                )
                .when(open, |d| d.child(body.px(px(14.)).pb(px(14.))))
                .into_any_element()
        };
        let key_label = |combo: &str| combo.split('-').map(|k| match k { "ctrl" => "Ctrl".to_string(), "shift" => "Shift".into(), "alt" => "Alt".into(), "cmd" => "Cmd".into(), other => other.upper() }).collect::<Vec<_>>().join(" + ");
        let bind_row = |id: &'static str, title: &str, combo: Option<String>, capturing: bool, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(format!("bind-{id}")))
                .min_h(px(44.))
                .px(px(13.))
                .py(px(10.))
                .rounded(px(10.))
                .bg(Theme::paper())
                .border_1()
                .border_color(if capturing { Hsla::from(Theme::lavender()) } else { Theme::line().into() })
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .child(div().text_size(px(16.)).line_height(px(24.)).text_color(Theme::ink()).child(title.to_string()))
                .when_some(combo, |d, c| {
                    d.child(div().px(px(8.)).py(px(3.)).rounded(px(6.)).bg(Hsla::from(Theme::ink()).opacity(0.1)).border_1().border_color(Theme::line()).text_size(px(12.)).line_height(px(18.)).text_color(Theme::muted()).child(if capturing { t("settings.voice.pressKeyClear") } else { c }))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.settings.as_mut() {
                        s.capturing_key = if s.capturing_key == Some(id) { None } else { Some(id) };
                        cx.notify();
                    }
                }))
        };
        let capturing = s.capturing_key;
        let keybinds = div()
            .flex()
            .flex_col()
            .child(Self::hint(t("settings.voice.keybindsDesc")).mb(px(12.)))
            .child(bind_row("mute", &t("settings.voice.toggleMute"), Some(key_label(&s.mic.mute_key)), capturing == Some("mute"), cx).mb(px(14.)))
            .child(bind_row("deafen", &t("settings.voice.toggleDeafen"), Some(key_label(&s.mic.deafen_key)), capturing == Some("deafen"), cx).mb(px(14.)))
            .child({
                let listening = capturing == Some("whisper");
                let label = if listening {
                    t("settings.voice.pressKeyClear")
                } else if s.mic.whisper_key.is_empty() {
                    t("settings.voice.setWhisperKey")
                } else {
                    tv("settings.voice.whisperKey", &[("key", &ptt_label(&s.mic.whisper_key))])
                };
                div()
                    .id("whisper-key")
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if listening { Theme::lavender().into() } else { Hsla::from(Theme::line()) })
                    .bg(if listening { Theme::lavender_soft() } else { Theme::paper() })
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .text_color(Theme::ink())
                    .cursor_pointer()
                    .hover(|s| s.border_color(Theme::lavender()))
                    .tooltip(ui::tooltip(t("settings.voice.whisperTitle")))
                    .child(label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.settings.as_mut() {
                            s.capturing_key = if s.capturing_key == Some("whisper") { None } else { Some("whisper") };
                            cx.notify();
                        }
                    }))
            });
        out.push(foldout("keybinds", &t("settings.voice.keybinds"), s.open_details.contains("keybinds"), keybinds, cx));
        let spatial = div().child(
            Self::switch_box("spatial-table")
                .items_center()
                .justify_between()
                .cursor_pointer()
                .child(div().flex().flex_col().gap(px(2.)).child(strong(&t("settings.voice.tableMode"))).child(small(t("settings.voice.tableModeDesc").into())))
                .child(Self::checkbox(false))
                .on_click(cx.listener(|this, _, _, cx| this.settings_note("Spatial audio is not in this app yet.", cx))),
        );
        out.push(foldout("spatial", &t("settings.voice.spatialAudio"), s.open_details.contains("spatial"), spatial, cx));
        let region = self.call.as_ref().and_then(|c| c.region.clone());
        let connection = div()
            .flex()
            .flex_col()
            .child(Self::hint(match region {
                Some(r) => format!("Connected through the {} relay.", if r == "de" { t("voice.conn.germany") } else { t("voice.conn.netherlands") }),
                None => "Not checked yet. Join a voice room to test the relay.".into(),
            }))
            .child(div().flex().child(Self::plain("conn-check".into(), &t("settings.voice.checkAgain"))));
        out.push(foldout("connection", &t("settings.voice.connection"), s.open_details.contains("connection"), connection, cx));
        out.push(Self::hint(t("settings.voice.footnote")).flex_none().mt(px(8.)).opacity(0.8).into_any_element());
        let _ = window;
        out
    }
}

impl Shell {
    pub(super) fn apply_theme(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(def) = crate::theme::all_themes().into_iter().find(|t| t.id == id) {
            crate::theme::set_theme(&def, true);
            if let Some(list) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)) {
                self.list.splice(0..list.len(), list.len());
            }
            window.refresh();
            cx.notify();
        }
    }

    /// Switches Simple / Full at once and saves it to the account (POST /api/settings/ui-mode).
    pub(super) fn set_ui_mode(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        // As setUiMode: shown at once, a failed save is ignored.
        self.me.ui_mode = Some(mode.to_string());
        // The full interface has no Home page: Settings goes to its first tab.
        if let Some(s) = self.settings.as_mut()
            && mode == "full"
            && s.tab == Tab::Home
        {
            s.tab = Tab::Password;
        }
        cx.notify();
        self.settings_call(cx, move |c| c.settings_post("/api/settings/ui-mode", json!({ "mode": mode })), |_, _, _| {});
    }

    fn render_appearance_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted: Hsla = Theme::muted().into();
        let ink: Hsla = Theme::ink().into();
        let lavender: Hsla = Theme::lavender().into();
        let mut out = Vec::new();
        // Interface: Simple or Full, saved to the account (users.ui_mode) like lib/ui-mode.ts.
        let mut switch = div().flex_none().flex().p(px(3.)).rounded_full().bg(ink.opacity(0.08));
        let current = if self.simple() { "simple" } else { "full" };
        for (mode, label) in [("simple", t("userSettings.uiMode.simple")), ("full", t("userSettings.uiMode.full"))] {
            let on = mode == current;
            switch = switch.child(
                div()
                    .id(SharedString::from(format!("ui-mode-{mode}")))
                    .px(px(14.))
                    .py(px(6.))
                    .rounded_full()
                    .when(on, |d| d.bg(Theme::send()))
                    .text_size(px(12.5))
                    .line_height(px(18.75))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if on { rgb(0x15121f).into() } else { muted })
                    .cursor_pointer()
                    .child(label)
                    .when(!on, |d| d.on_click(cx.listener(move |this, _, _, cx| this.set_ui_mode(mode, cx)))),
            );
        }
        out.push(
            div()
                .flex_none()
                .px(px(15.))
                .py(px(13.))
                .rounded(px(12.))
                .bg(ink.opacity(0.03))
                .border_1()
                .border_color(Theme::line())
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(16.)).line_height(px(24.)).text_color(ink).child(t("userSettings.uiMode")))
                        .child(div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(0xaaaeba)).child(t("userSettings.uiMode.desc"))),
                )
                .child(switch)
                .into_any_element(),
        );
        // Layout.
        let option = |id: String, label: &str, active: bool, diagram: gpui::Div| {
            div()
                .id(SharedString::from(id))
                .w(px(82.))
                .h(px(81.))
                .pt(px(8.))
                .px(px(8.))
                .pb(px(6.))
                .rounded(px(12.))
                .border_1()
                .border_color(if active { lavender } else { Theme::line().into() })
                .flex()
                .flex_col()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .child(diagram.w(px(64.)).h(px(42.)).rounded(px(6.)).bg(Theme::chat_bg()).border_1().border_color(Theme::line()).relative())
                .child(div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(label.to_string()))
        };
        let block = |x: f32, y: f32, w: f32, h: f32, c: Hsla| div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px(2.)).bg(c);
        let dim = ink.opacity(0.06);
        let mid = ink.opacity(0.16);
        let group = |label: &str, options: Vec<gpui::Stateful<gpui::Div>>| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight(750.)).text_color(muted).child(label.upper()))
                .child(div().flex().gap(px(8.)).children(options))
        };
        let channels: Vec<_> = [("left", "layout.side.left"), ("right", "layout.side.right"), ("top", "layout.side.top"), ("bottom", "layout.side.bottom")]
            .into_iter()
            .map(|(v, l)| {
                let l = t(l);
                let d = match v {
                    "left" => div().child(block(3., 3., 14., 34., lavender)).child(block(19., 3., 26., 34., dim)).child(block(47., 3., 12., 34., mid)),
                    "right" => div().child(block(45., 3., 14., 34., lavender)).child(block(3., 3., 26., 34., dim)).child(block(31., 3., 12., 34., mid)),
                    "top" => div().child(block(3., 3., 56., 8., lavender)).child(block(3., 13., 42., 24., dim)).child(block(47., 13., 12., 24., mid)),
                    _ => div().child(block(3., 29., 56., 8., lavender)).child(block(3., 3., 42., 24., dim)).child(block(47., 3., 12., 24., mid)),
                };
                option(format!("lay-ch-{v}"), &l, self.layout_text("channels", "left") == v, d).on_click(cx.listener(move |this, _, _, cx| {
                    this.layout_set_text("channels", v, cx);
                }))
            })
            .collect();
        let members: Vec<_> = [("right", "layout.side.right"), ("left", "layout.side.left")]
            .into_iter()
            .map(|(v, l)| {
                let l = t(l);
                let d = if v == "right" {
                    div().child(block(3., 3., 14., 34., mid)).child(block(19., 3., 26., 34., dim)).child(block(47., 3., 12., 34., lavender))
                } else {
                    div().child(block(3., 3., 14., 34., mid)).child(block(33., 3., 26., 34., dim)).child(block(19., 3., 12., 34., lavender))
                };
                option(format!("lay-mem-{v}"), &l, self.layout_text("members", "right") == v, d).on_click(cx.listener(move |this, _, _, cx| {
                    this.layout_set_text("members", v, cx);
                }))
            })
            .collect();
        let calls: Vec<_> = [("bottom", "layout.side.bottom"), ("top", "layout.side.top"), ("left", "layout.side.left"), ("right", "layout.side.right")]
            .into_iter()
            .map(|(v, l)| {
                let l = t(l);
                let bar = match v {
                    "bottom" => block(18., 30., 26., 5., lavender),
                    "top" => block(18., 5., 26., 5., lavender),
                    "left" => block(5., 9., 5., 22., lavender),
                    _ => block(52., 9., 5., 22., lavender),
                };
                option(format!("lay-call-{v}"), &l, self.layout_text("callBar", "bottom") == v, div().child(block(3., 3., 56., 34., dim)).child(bar)).on_click(cx.listener(move |this, _, _, cx| {
                    this.layout_set_text("callBar", v, cx);
                }))
            })
            .collect();
        let show = |id: &'static str, label: &str, on: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .px(px(4.))
                .py(px(3.))
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(12.5))
                .line_height(px(18.75))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .cursor_pointer()
                .child(
                    div()
                        .size(px(16.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(if on { lavender } else { Theme::line().into() })
                        .when(on, |d| d.bg(lavender))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(gpui::white())
                        .when(on, |d| d.child("✓")),
                )
                .child(label.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.layout_set_part(match id { "show-banner" => "banner", "show-events" => "events", _ => "topic" }, on, cx)
                }))
        };
        out.push(
            div()
                .flex_none()
                .mt(px(18.))
                .p(px(14.))
                .rounded(px(14.))
                .border_1()
                .border_color(Theme::line())
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().pt(px(2.)).text_size(px(16.)).line_height(px(20.)).text_color(ink).child(t("layout.title")))
                        .child(div().mt(px(4.)).text_size(px(13.)).line_height(px(19.5)).text_color(rgb(0xaaaeba)).child(t("layout.desc"))),
                )
                .child(group(&t("intg.br.channels"), channels))
                .child(group(&t("serverSettings.tab.members"), members))
                .child(group(&t("layout.callBar"), calls))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight(750.)).text_color(muted).child(t("layout.show").upper()))
                        .child(div().flex().gap(px(8.)).child(show("show-banner", &t("layout.part.banner"), !self.layout_hides("banner"), cx)).child(show("show-events", &t("layout.part.events"), !self.layout_hides("events"), cx)).child(show("show-topic", &t("layout.part.topic"), !self.layout_hides("topic"), cx))),
                )
                .child(div().text_size(px(12.)).line_height(px(18.)).text_color(muted).child(t("layout.phoneNote")))
                .child(div().flex().child(
                    div()
                        .id("lay-customize")
                        .px(px(14.))
                        .py(px(7.))
                        .rounded(px(10.))
                        .bg(lavender)
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(FontWeight(650.))
                        .text_color(gpui::white())
                        .cursor_pointer()
                        .child(t("layout.customize"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_settings(window, cx);
                            this.open_customize(cx);
                        })),
                ))
                .into_any_element(),
        );
        // Sub-tabs.
        let mut tabs = div().flex_none().mt(px(18.)).mb(px(14.)).flex().gap(px(8.));
        for (key, label) in [("installed", "Themes"), ("community", "Community"), ("look", "Customize"), ("extras", "Extras")] {
            let on = s.appearance_tab == key;
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("ap-tab-{key}")))
                    .flex_1()
                    .h(px(44.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if on { lavender } else { Theme::line().into() })
                    .bg(if on { lavender } else { Theme::panel().into() })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if on { rgb(0x15121f).into() } else { ink })
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.settings.as_mut() {
                            s.appearance_tab = key;
                            cx.notify();
                        }
                    })),
            );
        }
        out.push(tabs.into_any_element());
        if s.appearance_tab == "installed" {
            out.extend(self.render_theme_grid(window, cx));
        } else if s.appearance_tab == "look" {
            out.extend(self.render_customize(cx));
        } else if s.appearance_tab == "community" {
            out.extend(self.render_community(s, window, cx));
        } else if s.appearance_tab == "extras" {
            out.extend(self.render_extras(s, cx));
        } else {
            out.push(Self::hint("This part of Appearance is not in this app yet.").flex_none().into_any_element());
        }
        out
    }

    /// A `.discord-btn` with its icon before the label, 36px (`text-xs` buttons).
    fn icon_button(id: &'static str, icon: &'static str, label: String, primary: bool) -> gpui::Stateful<gpui::Div> {
        let fg: Hsla = if primary { rgb(0x15121f).into() } else { gpui::white() };
        div()
            .id(id)
            .flex_none()
            .h(px(36.))
            .px(px(18.))
            .rounded(px(4.))
            .bg(if primary { Hsla::from(Theme::lavender()) } else { rgb(0x4e5058).into() })
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(13.5))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(fg)
            .cursor_pointer()
            .child(ui::icon(icon, 14., fg))
            .child(label)
    }

    fn render_theme_grid(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let _ = window;
        let active = crate::theme::active_theme();
        let gray400: Hsla = rgb(0x99a1af).into();
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .child(Self::hint(t("appearance.pickHint")))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(Self::icon_button("ap-create", "plus", t("appearance.create"), true).on_click(cx.listener(|this, _, _, cx| this.settings_note("Making themes is not in this app yet.", cx))))
                    .child(Self::icon_button("ap-import", "download", t("appearance.import"), false).on_click(cx.listener(|this, _, _, cx| this.settings_note("Importing themes is not in this app yet.", cx)))),
            );
        let mut grid = div().flex_none().mt(px(12.)).flex().flex_col().gap(px(10.));
        let themes = crate::theme::all_themes();
        for pair in themes.chunks(2) {
            let mut row = div().flex().gap(px(10.));
            for def in pair {
                let on = def.id == active;
                let purple: Hsla = rgb(0xad46ff).into();
                let mut dots = div().flex().gap(px(6.));
                for key in ["paper", "panel", "chatBg", "lavender", "coral", "mint"] {
                    let color = def.colors.get(key).and_then(|c| crate::theme::css_color(c)).unwrap_or(gpui::black());
                    dots = dots.child(div().size(px(16.)).rounded_full().bg(color).border_1().border_color(rgba(0xffffff33)));
                }
                let id = def.id.clone();
                row = row.child(
                    div()
                        .w(px(381.))
                        .h(px(125.5))
                        .p(px(12.))
                        .rounded(px(12.))
                        .bg(if on { Hsla::from(rgb(0x3c0366)).opacity(0.2) } else { rgba(0x0000004d).into() })
                        .border_1()
                        .border_color(if on { purple } else { rgba(0xffffff1a).into() })
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(def.name.clone()))
                                                .child(div().px(px(6.)).rounded(px(4.)).bg(rgba(0xffffff1a)).text_size(px(9.)).line_height(px(13.5)).text_color(rgb(0xd1d5dc)).child(if def.id == "cozy" { "DEFAULT" } else { "BUILT-IN" })),
                                        )
                                        .child(div().w(px(326.)).text_size(px(11.)).line_height(px(16.5)).text_color(gray400).child(ui::fit(window, &def.description, FontWeight::NORMAL, 11., px(326.)))),
                                )
                                .child(div().p(px(4.)).rounded(px(4.)).child(ui::icon("share-2", 13., gray400))),
                        )
                        .child(dots)
                        .child(
                            div()
                                .pt(px(8.))
                                .border_t_1()
                                .border_color(rgba(0xffffff0d))
                                .flex()
                                .justify_end()
                                .child(if on {
                                    div().px(px(10.)).py(px(4.)).rounded(px(4.)).bg(rgb(0x9810fa)).text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::MEDIUM).text_color(gpui::white()).child(t("settings.appearance.activeBadge")).into_any_element()
                                } else {
                                    div()
                                        .id(SharedString::from(format!("apply-{id}")))
                                        .px(px(10.))
                                        .py(px(4.))
                                        .rounded(px(4.))
                                        .bg(rgba(0xffffff1a))
                                        .hover(|s| s.bg(rgba(0xffffff26)))
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(0xe5e7eb))
                                        .cursor_pointer()
                                        .child(t("settings.deco.apply"))
                                        .on_click(cx.listener(move |this, _, window, cx| this.apply_theme(id.clone(), window, cx)))
                                        .into_any_element()
                                }),
                        ),
                );
            }
            grid = grid.child(row);
        }
        vec![head.into_any_element(), grid.into_any_element()]
    }
}

impl Shell {
    fn change_customize(&mut self, change: impl FnOnce(&mut crate::theme::Customize), window: &mut Window, cx: &mut Context<Self>) {
        let mut c = crate::theme::load_customize();
        change(&mut c);
        crate::theme::set_customize(&c);
        if let Some(list) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)) {
            self.list.splice(0..list.len(), list.len());
        }
        window.refresh();
        cx.notify();
    }

    fn render_customize(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = crate::theme::load_customize();
        let ink: Hsla = Theme::ink().into();
        let lavender: Hsla = Theme::lavender().into();
        let muted: Hsla = Theme::muted().into();
        let label = |text: &str| div().flex_none().mb(px(6.)).text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(rgb(0xc9cad2)).child(text.upper());
        let mut out = Vec::new();
        // Accent colour.
        let mut accents = div().flex_none().mb(px(16.)).flex().gap(px(8.));
        for hex in ["#9d8cf5", "#e0a56a", "#68a8ff", "#49c99a", "#ff8b72", "#f3bd5d", "#e57bd8"] {
            let color = crate::theme::css_color(hex).unwrap_or(lavender);
            let on = c.accent.as_deref() == Some(hex);
            accents = accents.child(
                div()
                    .id(SharedString::from(format!("accent-{hex}")))
                    .size(px(30.))
                    .rounded_full()
                    .bg(color)
                    .border_2()
                    .border_color(if on { ink } else { gpui::transparent_black() })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.change_customize(|c| c.accent = Some(hex.into()), window, cx))),
            );
        }
        // The colour box: back to the theme's own accent.
        accents = accents.child(
            div()
                .id("accent-reset")
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(div().w(px(22.)).h(px(16.)).rounded(px(2.)).bg(lavender).border_1().border_color(rgb(0x767676)))
                .on_click(cx.listener(|this, _, window, cx| this.change_customize(|c| c.accent = None, window, cx))),
        );
        out.push(label(&t("settings.appearance.accentColour")).into_any_element());
        out.push(accents.into_any_element());
        // Pride palette.
        let mut pride = div().flex_none().mb(px(16.)).flex().gap(px(8.));
        for (key, name, css) in [
            ("off", "Classic", "linear-gradient(90deg, #8b8d98, #8b8d98)"),
            ("trans", "Trans", "linear-gradient(90deg, #5bcffa 0%, #5bcffa 20%, #f5a9b8 20%, #f5a9b8 40%, #ffffff 40%, #ffffff 60%, #f5a9b8 60%, #f5a9b8 80%, #5bcffa 80%, #5bcffa 100%)"),
            ("pride", "Pride", "linear-gradient(90deg, #e40303 0%, #e40303 16.6%, #ff8c00 16.6%, #ff8c00 33.3%, #ffed00 33.3%, #ffed00 50%, #008026 50%, #008026 66.6%, #24408e 66.6%, #24408e 83.3%, #732982 83.3%, #732982 100%)"),
            ("nonbinary", "Nonbinary", "linear-gradient(90deg, #fff430 0%, #fff430 25%, #ffffff 25%, #ffffff 50%, #9c59d1 50%, #9c59d1 75%, #2c2c2c 75%, #2c2c2c 100%)"),
        ] {
            let on = c.pride == key;
            pride = pride.child(
                div()
                    .id(SharedString::from(format!("pride-{key}")))
                    .flex_1()
                    .h(px(53.))
                    .px(px(10.))
                    .py(px(9.))
                    .rounded(px(12.))
                    .bg(Theme::panel())
                    .border_1()
                    .border_color(if on { lavender } else { Theme::line().into() })
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(5.))
                    .cursor_pointer()
                    .child(div().relative().w_full().h(px(8.)).rounded_full().overflow_hidden().child(ui::css_background(css, 4.)))
                    .child(div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(if on { ink } else { muted }).child(name))
                    .on_click(cx.listener(move |this, _, window, cx| this.change_customize(|c| c.pride = key.into(), window, cx))),
            );
        }
        out.push(label(&t("settings.appearance.pridePalette")).into_any_element());
        out.push(pride.into_any_element());
        let choice_row = |prefix: &'static str, options: [(&'static str, &'static str); 3], current: &str, cx: &mut Context<Self>| {
            let mut row = div().flex_none().mb(px(14.)).flex().gap(px(8.));
            for (key, name) in options {
                let on = current == key;
                row = row.child(
                    div()
                        .id(SharedString::from(format!("{prefix}-{key}")))
                        .flex_1()
                        .h(px(44.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(if on { lavender } else { Theme::line().into() })
                        .bg(if on { lavender } else { Theme::panel().into() })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if on { rgb(0x15121f).into() } else { ink })
                        .cursor_pointer()
                        .child(name)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.change_customize(|c| if prefix == "spacing" { c.spacing = key.into() } else { c.backdrop = key.into() }, window, cx)
                        })),
                );
            }
            row
        };
        out.push(label(&t("settings.appearance.messageSpacing")).into_any_element());
        out.push(choice_row("spacing", [("compact", "Compact"), ("cozy", "Cozy"), ("roomy", "Roomy")], &c.spacing, cx).into_any_element());
        out.push(label(&t("settings.appearance.chatBackdrop")).into_any_element());
        out.push(choice_row("backdrop", [("plain", "Plain"), ("aurora", "Purple + Green"), ("dots", "Dots")], &c.backdrop, cx).mb(px(10.)).into_any_element());
        // Corner roundness: 0–32px.
        let radius = Theme::radius();
        let spot = super::profile_card::spot();
        let fill = (radius / 32.).clamp(0., 1.);
        out.push(
            div()
                .flex_none()
                .mt(px(0.))
                .mb(px(18.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().flex().justify_between().text_size(px(16.)).line_height(px(24.)).text_color(ink).child(t("settings.appearance.cornerRoundness")).child(div().font_weight(FontWeight::BOLD).child(format!("{}px", radius.round() as i32))))
                .child(
                    div()
                        .id("corners")
                        .relative()
                        .h(px(16.))
                        .cursor_pointer()
                        .child(div().absolute().left_0().right_0().top(px(4.)).h(px(8.)).rounded_full().bg(rgb(0x2b2a33)).border_1().border_color(rgb(0x767680)))
                        .child(div().absolute().left_0().top(px(4.)).w(gpui::relative(fill)).h(px(8.)).rounded_full().bg(lavender))
                        .child(div().absolute().top_0().left(gpui::relative(fill)).ml(px(-16. * fill)).size(px(16.)).rounded_full().bg(lavender))
                        .child(super::profile_card::track(&spot))
                        .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                            let b = spot.get();
                            let share = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width)).clamp(0., 1.);
                            let value = (share * 32.).round();
                            this.change_customize(|c| c.corners = Some(value), window, cx);
                        })),
                )
                .into_any_element(),
        );
        out.push(Self::hint(t("settings.appearance.motionHint")).flex_none().into_any_element());
        out
    }
}

impl Settings {
    /// The buddy put itself to sleep or woke up while Settings is open.
    pub(super) fn set_extra(&mut self, key: &str, on: bool) {
        self.extras.insert(key.to_string(), on);
    }
}

fn extras_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("extras.json"))
}

fn load_extras() -> std::collections::HashMap<String, bool> {
    let mut map: std::collections::HashMap<String, bool> = extras_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    map.entry("profileParticles".into()).or_insert(true);
    map
}

const EXTRAS: [(&str, &str, &str, Option<&str>); 5] = [
    ("cozyHoffle", "Cozy Hoffle", "Room pet, sparkles, tiny charms, and celebrations", Some("sparkles")),
    ("buddy", "Desktop buddy", "A little companion that matches your theme, with desk tools and break timers", Some("fish")),
    ("clickParticles", "Button click particles", "Themed sparks when you click buttons", Some("sparkles")),
    ("profileParticles", "Profile & background particles", "Animated scenes on profile cards and backgrounds", Some("sparkles")),
    ("retroSounds", "Retro 2000s sound effects", "Y2K-style chimes, nudges and old Windows sounds", None),
];

const MODULES: [(&str, &str, &str); 7] = [
    ("dnd", "D&D & Tabletop", "Character sheets, battlemaps, initiative tracker, /srd & /lookup commands"),
    ("games", "Mini-Games", "Chess, Checkers, Connect 4, Wordle, Poker, Uno & Trivia in chat"),
    ("music", "Music & Jam Synth", "Shared music player, Jam synth keyboard, and /music commands"),
    ("living_room", "3D Living Room & Cinema", "3D spatial lounge, meadow fishing, and cinema room in voice calls"),
    ("cosmetics", "Profile Cosmetics & FX", "Animated profile effects, avatar decorations, frames, and nameplates"),
    ("achievements", "Achievements", "Unlock popups, the achievements board and its button in the header"),
    ("y2k", "Nudges & Winks", "Window shakes and full-screen wink animations other people send you (you can still play a wink from its line in chat)"),
];

impl Shell {
    fn search_community(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_ref() else { return };
        let query = s.community_search.read(cx).text().trim().to_string();
        self.settings_call(
            cx,
            move |c| c.settings_get(&if query.is_empty() { "/api/themes".to_string() } else { format!("/api/themes?query={}", url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>()) }),
            |this, result, _| {
                if let Some(s) = this.settings.as_mut() {
                    s.community = Some(result.ok().and_then(|v| v.get("themes").and_then(Value::as_array).cloned()).unwrap_or_default());
                }
            },
        );
    }

    fn install_theme(&mut self, theme: Value, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(def) = serde_json::from_value::<crate::theme::ThemeDef>(theme) else { return };
        crate::theme::save_custom_theme(&def);
        let name = def.name.clone();
        self.apply_theme(def.id.clone(), window, cx);
        self.settings_note(&format!("Installed & applied \"{name}\"!"), cx);
    }

    fn render_community(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if s.community.is_none() {
            // Loaded on first view, as the web does.
            let weak = cx.weak_entity();
            cx.defer(move |cx| {
                weak.update(cx, |this, cx| {
                    if this.settings.as_ref().is_some_and(|s| s.community.is_none()) {
                        if let Some(s) = this.settings.as_mut() {
                            s.community = Some(Vec::new());
                        }
                        this.search_community(cx);
                    }
                })
                .ok();
            });
        }
        let gray400: Hsla = rgb(0x99a1af).into();
        let mut out = vec![
            div()
                .flex_none()
                .flex()
                .gap(px(8.))
                .child(Self::discord_input(&s.community_search, window, cx))
                .child(Self::discord_button("comm-search".into(), "Search", false).on_click(cx.listener(|this, _, _, cx| this.search_community(cx))))
                .into_any_element(),
        ];
        let themes = s.community.clone().unwrap_or_default();
        let mut grid = div().flex_none().mt(px(14.)).flex().flex_col().gap(px(10.));
        for pair in themes.chunks(2) {
            let mut row = div().flex().gap(px(10.));
            for theme in pair {
                let f = |k: &str| theme.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                let author = theme.pointer("/author/displayName").or_else(|| theme.pointer("/author/username")).and_then(Value::as_str).unwrap_or_default().to_string();
                let mut dots = div().flex().gap(px(6.));
                for key in ["paper", "panel", "chatBg", "lavender", "coral", "mint"] {
                    let color = theme.pointer(&format!("/colors/{key}")).and_then(Value::as_str).and_then(crate::theme::css_color).unwrap_or(gpui::black());
                    dots = dots.child(div().size(px(16.)).rounded_full().bg(color).border_1().border_color(rgba(0xffffff33)));
                }
                let (code_theme, install) = (theme.clone(), theme.clone());
                row = row.child(
                    div()
                        .w(px(381.))
                        .p(px(12.))
                        .rounded(px(12.))
                        .bg(rgba(0x0000004d))
                        .border_1()
                        .border_color(rgba(0xffffff1a))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .child(div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(f("name")))
                                .when(!author.is_empty(), |d| d.child(div().text_size(px(10.)).line_height(px(15.)).text_color(gray400).child(tv("customize.by", &[("bot", &(author).to_string())])))),
                        )
                        .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(gray400).child(ui::fit(window, &f("description"), FontWeight::NORMAL, 11., px(355.))))
                        .child(dots)
                        .child(
                            div()
                                .mt(px(4.))
                                .pt(px(8.))
                                .border_t_1()
                                .border_color(rgba(0xffffff0d))
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("comm-code-{}", f("id"))))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .text_size(px(11.))
                                        .text_color(gray400)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(gpui::white()))
                                        .child(ui::icon("copy", 12., gray400))
                                        .child(t("chat.invite.copyCode"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut data = code_theme.clone();
                                            if let Some(o) = data.as_object_mut() {
                                                o.retain(|k, _| ["id", "name", "description", "baseTheme", "colors", "corners", "backdrop", "customCss", "author"].contains(&k.as_str()));
                                            }
                                            let code = format!("huddle-theme:v1:{}", base64_encode(data.to_string().as_bytes()));
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(code));
                                            this.settings_note("Theme code copied.", cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("comm-install-{}", f("id"))))
                                        .h(px(36.))
                                        .px(px(14.))
                                        .rounded(px(4.))
                                        .bg(Theme::lavender())
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0x15121f))
                                        .cursor_pointer()
                                        .child(ui::icon("download", 12., rgb(0x15121f)))
                                        .child(t("chat.themeCard.installApply"))
                                        .on_click(cx.listener(move |this, _, window, cx| this.install_theme(install.clone(), window, cx))),
                                ),
                        ),
                );
            }
            grid = grid.child(row);
        }
        out.push(grid.into_any_element());
        out
    }

    fn render_extras(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted: Hsla = Theme::muted().into();
        let row = |id: String, title: &str, desc: &str, icon: Option<&str>, on: bool| {
            Self::switch_box(&id)
                .flex_none()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().flex().items_center().gap(px(6.)).text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(Theme::ink()).child(title.to_string()).when_some(icon, |d, i| d.child(ui::icon(i, 14., Theme::ink()))))
                        .child(div().text_size(px(12.8)).line_height(px(19.2)).text_color(muted).child(desc.to_string())),
                )
                .child(Self::checkbox(on))
        };
        let mut out = Vec::new();
        for (key, title, desc, icon) in EXTRAS {
            let on = s.extras.get(key).copied().unwrap_or(false);
            let (title, desc) = if key == "buddy" { (t("settings.appearance.buddyTitle"), t("settings.appearance.buddyDesc")) } else { (title.to_string(), desc.to_string()) };
            out.push(
                row(format!("extra-{key}"), &title, &desc, icon, on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.settings.as_mut() {
                            let v = s.extras.entry(key.to_string()).or_insert(false);
                            *v = !*v;
                            let now = *v;
                            if let Some(path) = extras_path() {
                                let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
                                let _ = std::fs::write(path, serde_json::to_vec(&s.extras).unwrap_or_default());
                            }
                            if key == "buddy" {
                                this.buddy_set_enabled(now, cx);
                            }
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
            );
        }
        out.push(div().flex_none().my(px(16.)).h(px(1.)).bg(Theme::line()).into_any_element());
        out.push(
            div()
                .flex_none()
                .mb(px(8.))
                .flex()
                .flex_col()
                .child(div().flex().items_center().gap(px(6.)).text_size(px(15.)).line_height(px(22.)).text_color(Theme::ink()).child(ui::icon("layers", 14., Theme::ink())).child("Features"))
                .child(div().text_size(px(11.5)).line_height(px(17.)).text_color(muted).child("Hide what you don't use to keep chat and slash commands tidy."))
                .into_any_element(),
        );
        for (key, title, desc) in MODULES {
            let on = !s.disabled_modules.iter().any(|m| m == key);
            out.push(
                row(format!("module-{key}"), title, desc, None, on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(s) = this.settings.as_mut() else { return };
                        if s.disabled_modules.iter().any(|m| m == key) {
                            s.disabled_modules.retain(|m| m != key);
                        } else {
                            s.disabled_modules.push(key.to_string());
                        }
                        let next = s.disabled_modules.clone();
                        this.me.disabled_modules = next.clone();
                        this.save_profile_field(json!({ "disabledModules": next }), None, "Could not save that.".into(), cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        out
    }
}

/// Standard base64, as `btoa` gives.
fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Text-to-Speech (lib/tts/client.ts and captions), kept on this computer as the web keeps them.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TtsPrefs {
    pub playback: bool,
    pub speaker: String,
    pub turkish: String,
    pub tempo: f32,
    pub pitch: f32,
    pub effect: String,
    pub lang: String,
    pub engine: String,
    pub language: String,
}

impl Default for TtsPrefs {
    fn default() -> Self {
        Self {
            playback: true,
            speaker: "default".into(),
            turkish: "alania2-f1".into(),
            tempo: 1.,
            pitch: 1.,
            effect: "none".into(),
            lang: "en".into(),
            engine: "auto".into(),
            language: "tr".into(),
        }
    }
}

fn tts_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("tts.json"))
}

/// Whether /tts messages are read aloud on this computer (on unless turned off).
pub(super) fn tts_playback_enabled() -> bool {
    load_tts().playback
}

/// This computer's voice for /tts and /say, as the speech page takes it.
pub(super) fn tts_voice() -> serde_json::Value {
    let t = load_tts();
    serde_json::json!({ "tempo": t.tempo, "pitch": t.pitch, "effect": t.effect, "speaker": t.speaker, "turkish": t.turkish })
}

fn load_tts() -> TtsPrefs {
    tts_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

const ALANIA: [(&str, &str, &str); 11] = [
    ("alania2-f1", "Default", "Alania-2's standard voice"),
    ("alania2-nisa", "Nisa", "Gentle and playful"),
    ("alania2-selin", "Selin", "Relaxed and friendly"),
    ("alania2-lina", "Lina", "Warm and calm"),
    ("alania2-melisa", "Melisa", "Bright and energetic"),
    ("alania2-nil", "Nil", "Warm and enthusiastic"),
    ("alania2-oncel", "Öncel", "Mature and reassuring"),
    ("alania2-m1", "M1", "Alania-2's standard male voice"),
    ("alania2-emre", "Emre", "Smooth and thoughtful"),
    ("alania2-fikri", "Fikri", "Clear and gentle"),
    ("alania2-sezgin", "Sezgin", "Soft-spoken and breathy"),
];

impl Shell {
    fn change_tts(&mut self, change: impl FnOnce(&mut TtsPrefs), cx: &mut Context<Self>) {
        let Some(s) = self.settings.as_mut() else { return };
        change(&mut s.tts);
        s.tts.tempo = s.tts.tempo.clamp(0.6, 1.3);
        s.tts.pitch = s.tts.pitch.clamp(0.75, 1.15);
        if let Some(path) = tts_path() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(path, serde_json::to_vec(&s.tts).unwrap_or_default());
        }
        s.open_select = None;
        cx.notify();
    }

    /// A 0..1 range like Chrome's (dark track, accent fill and thumb) that sets a value on click.
    pub(super) fn range(&self, id: &'static str, fill: f32, width: f32, on_set: std::rc::Rc<dyn Fn(&mut Self, f32, &mut Context<Self>)>, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let spot = super::profile_card::spot();
        let lavender: Hsla = Theme::lavender().into();
        div()
            .id(id)
            .relative()
            .w(px(width))
            .h(px(16.))
            .cursor_pointer()
            .child(div().absolute().left_0().right_0().top(px(4.)).h(px(8.)).rounded_full().bg(rgb(0x2b2a33)).border_1().border_color(rgb(0x767680)))
            .child(div().absolute().left_0().top(px(4.)).w(px(width * fill)).h(px(8.)).rounded_full().bg(lavender))
            .child(div().absolute().top_0().left(px((width - 16.) * fill)).size(px(16.)).rounded_full().bg(lavender))
            .child(super::profile_card::track(&spot))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                let b = spot.get();
                let share = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width)).clamp(0., 1.);
                on_set(this, share, cx);
            }))
    }

    fn render_tts_page(&self, s: &Settings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = &s.tts;
        let muted: Hsla = Theme::muted().into();
        let label = |text: &str| div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::EXTRA_BOLD).text_color(rgb(0xc9cad2)).child(text.upper());
        let heading = |text: &str| div().text_size(px(13.)).line_height(px(19.5)).font_weight(FontWeight::BOLD).text_color(muted).child(text.upper());
        let options = |list: &[(&str, &str)]| list.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect::<Vec<_>>();
        let describe = |v: f32, low: &str, high: &str| if v < 0.97 { crate::i18n::t(low) } else if v > 1.03 { crate::i18n::t(high) } else { crate::i18n::t("tts.normal") };
        let value_label = |name: &str, v: f32, desc: String| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(label(name))
                .child(div().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::MEDIUM).text_color(muted).child(format!("{v:.2}× · {desc}").upper()))
        };
        let col = div()
            .flex_none()
            .w(px(560.))
            .flex()
            .flex_col()
            .child(Self::hint(crate::i18n::t("tts.intro")))
            .child(
                div()
                    .id("tts-playback")
                    .mt(px(20.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .child(Self::checkbox(t.playback).size(px(13.)).mr(px(0.)))
                    .child(div().text_size(px(16.)).text_color(Theme::ink()).child(crate::i18n::t("tts.readAloud")))
                    .on_click(cx.listener(|this, _, _, cx| this.change_tts(|t| t.playback = !t.playback, cx))),
            )
            .child(heading(&crate::i18n::t("tts.yourVoice")).mt(px(26.)))
            .child(Self::hint(crate::i18n::t("tts.yourVoiceHint")).mt(px(8.)))
            .child(label(&crate::i18n::t("tts.englishVoice")).mt(px(34.)))
            .child(div().mt(px(14.)).child(self.select_box("tts-speaker", t.speaker.clone(), options(&[("default", &crate::i18n::t("tts.female")), ("male", &crate::i18n::t("tts.male"))]), 560., std::rc::Rc::new(|this, v, cx| this.change_tts(|t| t.speaker = v, cx)), cx)))
            .child(label(&crate::i18n::t("tts.turkishVoice")).mt(px(22.)))
            .child(div().mt(px(14.)).child(self.select_box(
                "tts-turkish",
                t.turkish.clone(),
                ALANIA.iter().map(|(id, name, desc)| (id.to_string(), format!("{name} — {}", desc.to_lowercase()))).collect(),
                560.,
                std::rc::Rc::new(|this, v, cx| this.change_tts(|t| t.turkish = v, cx)),
                cx,
            )))
            .when(s.speech_server == Some(false), |d| d.child(Self::hint(crate::i18n::t("tts.noAlaniaKey")).mt(px(8.))))
            .child(value_label(&crate::i18n::t("tts.tempo"), t.tempo, describe(t.tempo, "tts.slower", "tts.faster")).mt(px(if s.speech_server == Some(false) { 32. } else { 22. })))
            .child(div().mt(px(14.)).child(self.range("tts-tempo", (t.tempo - 0.6) / 0.7, 560., std::rc::Rc::new(|this, f, cx| this.change_tts(|t| t.tempo = ((0.6 + f * 0.7) * 20.).round() / 20., cx)), cx)))
            .child(value_label(&crate::i18n::t("tts.pitch"), t.pitch, describe(t.pitch, "tts.deeper", "tts.higher")).mt(px(22.)))
            .child(div().mt(px(14.)).child(self.range("tts-pitch", (t.pitch - 0.75) / 0.4, 560., std::rc::Rc::new(|this, f, cx| this.change_tts(|t| t.pitch = ((0.75 + f * 0.4) * 20.).round() / 20., cx)), cx)))
            .child(label(&crate::i18n::t("tts.effect")).mt(px(22.)))
            .child(div().mt(px(14.)).child(self.select_box("tts-effect", t.effect.clone(), options(&[("none", &crate::i18n::t("tts.effectNatural")), ("robot", &crate::i18n::t("tts.effectRobot"))]), 560., std::rc::Rc::new(|this, v, cx| this.change_tts(|t| t.effect = v, cx)), cx)))
            .child(heading(&crate::i18n::t("tts.preview")).mt(px(26.)))
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(self.select_box("tts-lang", t.lang.clone(), options(&[("en", "English"), ("tr", "Türkçe")]), 75., std::rc::Rc::new(|this, v, cx| {
                        let sample = if v == "tr" { "Merhaba millet, sesim böyle duyuluyor." } else { "Hey everyone, this is how I sound." };
                        if let Some(s) = this.settings.as_ref() {
                            s.tts_text.update(cx, |i, cx| i.set_text(sample, cx));
                        }
                        this.change_tts(|t| t.lang = v, cx)
                    }), cx))
                    .child(Self::field(&s.tts_text, window, cx).flex_1())
                    .child(Self::primary("tts-play".into(), crate::i18n::t("tts.play"), true).on_click(cx.listener(|this, _, _, cx| {
                        // The voice as set here, saying what is in the box.
                        let Some(s) = this.settings.as_ref() else { return };
                        let text = s.tts_text.read(cx).text();
                        let text = if text.trim().is_empty() { "Hey everyone, this is how I sound.".to_string() } else { text };
                        let t = &s.tts;
                        let voice = serde_json::json!({ "tempo": t.tempo, "pitch": t.pitch, "effect": t.effect, "speaker": t.speaker, "turkish": t.turkish });
                        let lang = t.lang.clone();
                        this.speak(&text, &lang, &voice, cx);
                    }))),
            )
            .child(heading(&crate::i18n::t("tts.liveCaptions")).mt(px(26.)))
            .child(Self::hint(crate::i18n::t("tts.liveCaptionsHint")).mt(px(8.)))
            .child(label(&crate::i18n::t("tts.recognizer")).mt(px(34.)))
            .child(div().mt(px(14.)).child(self.select_box(
                "tts-engine",
                t.engine.clone(),
                options(&[("auto", &crate::i18n::t("tts.recognizerAuto")), ("duyu", "Duyu"), ("browser", &crate::i18n::t("tts.recognizerBrowser"))]),
                560.,
                std::rc::Rc::new(|this, v, cx| this.change_tts(|t| t.engine = v, cx)),
                cx,
            )))
            .when(t.engine != "browser" && s.speech_server != Some(false), |d| {
                d.child(label(&crate::i18n::t("tts.duyuLanguage")).mt(px(22.)))
                    .child(div().mt(px(14.)).child(self.select_box("tts-duyu", t.language.clone(), options(&[("tr", &crate::i18n::t("tts.langTurkish")), ("auto", &crate::i18n::t("tts.langDetect"))]), 560., std::rc::Rc::new(|this, v, cx| this.change_tts(|t| t.language = v, cx)), cx)))
            })
            .when(s.speech_server == Some(false), |d| d.child(Self::hint(crate::i18n::t("tts.noDuyuKey")).mt(px(8.))))
            .child(div().mt(px(18.)).flex().child(
                div()
                    .id("tts-reset")
                    .h(px(40.))
                    .px(px(16.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(Theme::line())
                    .flex()
                    .items_center()
                    .text_size(px(16.))
                    .text_color(Theme::ink())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::hover()))
                    .child(crate::i18n::t("tts.reset"))
                    .on_click(cx.listener(|this, _, _, cx| this.change_tts(|t| {
                        let keep = (t.playback, t.lang.clone(), t.engine.clone(), t.language.clone());
                        *t = TtsPrefs::default();
                        (t.playback, t.lang, t.engine, t.language) = keep;
                    }, cx))),
            ));
        vec![col.into_any_element()]
    }
}
