//! The signed-in window: server rail, channel sidebar (with who is in each voice room), the open
//! conversation and the composer. State comes from the REST API once and then from the hub socket.

mod cards;
mod strip;
mod chat;
mod context_menu;
mod emoji_picker;
mod files;
mod banners;
mod watch;
mod device_prompt;
mod edit_history;
mod email_prompt;
mod e2ee;
mod follow_channel;
mod forward;
mod prompts;
mod invite;
mod server_settings;
mod integrations;
mod events;
mod forum;
mod composer_tools;
mod games;
mod listen_along;
mod play_together;
mod blahaj;
mod hoffy_motion;
mod now_playing;
mod rota;
mod voice_card;
mod chperm;
mod invite_card;
mod theme_share;
mod status_menu;
mod member_actions;
mod achievement_toast;
mod video_player;
mod soundboard;
mod dm_call;
mod group_dm;
mod embed_player;
mod dnd_card;
mod dnd_rolls;
mod tts;
mod qa;
mod recording;
mod captions;
mod activities;
mod battlemap;
mod dice;
mod folders;
mod pdf_view;
mod living_room;
mod ic_mode;
mod song_suggest;
mod profile_look;
mod channel_tools;
mod music_player;
mod thread;
mod gif_picker;
mod links;
mod message_link;
mod music_cards;
mod poll;
mod friends;
mod members;
mod notify_menu;
mod profile_card;
mod side_panels;
mod stage;
mod system_message;
mod unread;
mod user_menu;

pub use gif_picker::MediaItem;
pub use links::Preview;
pub use user_menu::VoicePref;
pub use side_panels::{MentionEntry, SavedEntry, SearchResult};
mod rail;
mod reaction_viewer;
mod server_menu;
mod settings;
mod achievements;
mod bot_menu;
mod commands;
mod settings_css;
mod settings_dice;
mod settings_requests;
mod profile_editor;
mod sidebar;
mod user_search;
mod share;
mod simple;
mod simple_settings;
mod switcher;
mod help;
mod role_picker;
mod conn_modal;
mod dmove;
mod extras;
mod settings_invites;
mod whisper;
mod welcome_gate;
mod dock;
mod second_screen;
mod party_stash;
mod widgets;
mod accounts;
mod directory;
mod tutorial;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, ListAlignment, ListState, SharedString,
    Subscription, Task, Window, prelude::*, px,
};
use serde_json::{Value, json};

use crate::api::Client;
use crate::input::TextInput;
use crate::textarea::{AreaEvent, TextArea};
use crate::model::{self, Channel, DmConversation, Member, Message, MessagePage, ReadState, Server, User, VoiceParticipant};
use crate::realtime::{self, Hub, HubEvent};
use crate::voice::{Voice, VoiceCmd, VoiceEvent};

/// Where the emoji picker's choice goes.
#[derive(Clone, PartialEq)]
enum PickerTarget {
    /// A reaction on this message; the picker opens beside the point it was asked from.
    Reaction { message_id: String, left: f32, top: f32 },
    Composer,
}

struct OpenPicker {
    target: PickerTarget,
    entity: Entity<emoji_picker::EmojiPicker>,
    key: u64,
    _sub: Subscription,
}

#[derive(Clone, Copy, PartialEq)]
enum CallState {
    Joining,
    Connected,
    Reconnecting,
}

struct Call {
    channel_id: String,
    state: CallState,
    /// Where the media server is ("nl" or "de"), once the token said.
    region: Option<String>,
    /// LiveKit identities talking right now.
    speaking: HashSet<String>,
}

/// The message list, kept twice in step: anchored at the bottom (a long conversation opens at its
/// newest message and follows new ones) and at the top (one shorter than the window starts at the
/// top, as on the web). `fits` says which one shows.
pub(crate) struct Lists {
    bottom: ListState,
    top: ListState,
    fits: std::cell::Cell<bool>,
    /// A scroll to make on the next frame, once the rows above the target are measured.
    nudge: std::cell::Cell<Option<(u8, gpui::Pixels)>>,
}

impl Lists {
    fn new() -> Self {
        Self {
            bottom: ListState::new(0, ListAlignment::Bottom, px(800.)),
            top: ListState::new(0, ListAlignment::Top, px(800.)),
            fits: std::cell::Cell::new(false),
            nudge: std::cell::Cell::new(None),
        }
    }

    fn reset(&self, count: usize) {
        self.bottom.reset(count);
        self.top.reset(count);
        self.fits.set(false);
    }

    fn splice(&self, range: std::ops::Range<usize>, count: usize) {
        self.bottom.splice(range.clone(), count);
        self.top.splice(range, count);
    }

    /// Brings message `ix` into view, in the middle when it can be (scrollIntoView, block: center):
    /// to the top now, and half a view back once the rows above it have been drawn and measured.
    pub(crate) fn reveal_middle(&self, ix: usize) {
        for list in [&self.bottom, &self.top] {
            list.scroll_to(gpui::ListOffset { item_ix: ix, offset_in_item: px(0.) });
        }
        let height = self.bottom.viewport_bounds().size.height.max(self.top.viewport_bounds().size.height);
        self.nudge.set(Some((2, -(height / 2.) + px(40.))));
    }

    /// Puts message `ix` at the top of the list.
    pub(crate) fn scroll_to_item(&self, ix: usize) {
        self.scroll_to_offset(ix, 0.);
    }

    pub(crate) fn scroll_to_offset(&self, ix: usize, offset: f32) {
        for list in [&self.bottom, &self.top] {
            list.scroll_to(gpui::ListOffset { item_ix: ix, offset_in_item: px(offset) });
        }
    }

    /// The list to draw now, judged from the last frame: show the top-anchored one while everything
    /// fits, the bottom-anchored one as soon as it does not.
    pub(crate) fn current(&self) -> ListState {
        // Two frames after a reveal_middle: the rows above are measured, so scroll back by half a view.
        if let Some((frames, by)) = self.nudge.get() {
            if frames > 0 {
                self.nudge.set(Some((frames - 1, by)));
            } else {
                self.nudge.set(None);
                self.bottom.scroll_by(by);
                self.top.scroll_by(by);
            }
        }
        let shown = if self.fits.get() { &self.top } else { &self.bottom };
        let fits = shown.max_offset_for_scrollbar().height <= px(0.5) && shown.item_count() > 0;
        self.fits.set(fits);
        if fits { self.top.clone() } else { self.bottom.clone() }
    }
}

pub enum ShellEvent {
    SignedOut,
    /// Another account took over (switched, added, or this one removed): start again as it.
    Restart(Client),
}

pub struct Shell {
    client: Client,
    hub: Hub,
    me: User,
    servers: Vec<Server>,
    server_id: Option<String>,
    channel_id: Option<String>,
    messages: HashMap<String, Vec<Message>>,
    has_more: HashMap<String, bool>,
    /// How many messages were unread when a channel was opened: the "New" line sits above them.
    new_from: HashMap<String, usize>,
    loading: HashSet<String>,
    list: Lists,
    online: HashSet<String>,
    /// Who sits in each voice room, from the hub.
    rooms: HashMap<String, Vec<VoiceParticipant>>,
    voice: Voice,
    /// The room this app is in, and how far the connection got.
    call: Option<Call>,
    /// This app's hub connection id: the second half of its LiveKit identity.
    connection_id: Option<String>,
    muted: bool,
    deafened: bool,
    /// The mic was closed by deafening, so undeafening opens it again.
    mute_from_deafen: bool,
    dev_joined: bool,
    dev_edit_done: bool,
    dev_role_picker_done: bool,
    dev_ctx_done: bool,
    dev_forward_done: bool,
    dev_thread_done: bool,
    dev_settings_done: bool,
    dev_draft_done: bool,
    dev_botmenu_done: bool,
    dev_find_done: bool,
    dev_ach_done: bool,
    dev_editor_done: bool,
    dev_rv_done: bool,
    dev_extras_done: bool,
    /// Who is typing where: (user id, name, when it was last heard).
    typing: HashMap<String, Vec<(String, String, Instant)>>,
    /// Unread counts and mentions per channel, from /api/channels/reads, kept current by the hub.
    reads: HashMap<String, ReadState>,
    /// Members of each server (members panel, presence, statuses).
    members: HashMap<String, Vec<Member>>,
    dms: Vec<DmConversation>,
    /// Categories folded shut in the sidebar.
    collapsed: HashSet<String>,
    members_open: bool,
    /// Simple: the header's "More" menu is open.
    header_more: bool,
    /// The / menu's highlighted row, and its scroll.
    slash_index: usize,
    slash_scroll: gpui::ScrollHandle,
    /// Song suggestions after /play and /playnext; /ic mode and the call's character sheets.
    song: song_suggest::SongSuggest,
    ic: ic_mode::IcMode,
    /// The command just run and who ran it, for the bot's reply header (pendingCommandRef).
    pending_command: Option<(String, String)>,
    /// /api/features: session recording is switched on here.
    features_record: bool,
    /// Screen shares in the call (by identity), and the ones you tuned in to.
    offered_screens: HashSet<String>,
    tuned_screens: HashSet<String>,
    /// The newest picture of each camera and screen share in the call, by (LiveKit identity, screen).
    videos: HashMap<(String, bool), std::sync::Arc<gpui::RenderImage>>,
    /// Your own camera and screen share: on or not, and the quality popover (share.rs).
    share: share::ShareState,
    /// Push to talk: its key is held right now.
    ptt_held: bool,
    /// The number last put on the dock icon.
    last_badge: Option<u32>,
    /// Commands the server's connected bots registered (the / menu's Bots group).
    bot_commands: Vec<commands::SlashCommand>,
    /// Simple: how many of Hoffy's tips were dismissed (kept on this computer).
    tips_seen: usize,
    /// The interface last drawn, so switching to Simple can close the member list once.
    was_simple: bool,
    /// Each server's custom emoji.
    emojis: HashMap<String, Vec<model::Emoji>>,
    /// The message the composer is answering: (id, author shown).
    reply_to: Option<(String, String)>,
    /// DMs home (the "h" button): the friends view or a DM conversation, instead of a server.
    home: bool,
    friends: model::FriendsData,
    friends_tab: friends::Tab,
    friends_search: Entity<TextInput>,
    /// The friends view's Add Friend and Block User fields, their result lines (ok, text), whether
    /// one is on its way, and the friend whose ⋮ menu is open.
    friends_add: Entity<TextInput>,
    friends_block: Entity<TextInput>,
    friends_add_status: Option<(bool, String)>,
    friends_block_status: Option<(bool, String)>,
    friends_busy: bool,
    friend_menu: Option<String>,
    /// Room players from the hub (`ready.players`, `player` events), by voice channel id.
    players: HashMap<String, Value>,
    /// The small menu over the user card.
    footer_menu: bool,
    /// The presence menu from the user card, what you picked there (None: as stored), and the
    /// "Clear after" choice for custom statuses.
    status_open: bool,
    my_status: Option<String>,
    status_clear: String,
    /// The user card's mic / headphones device list ("mic" or "speaker") and the devices found.
    device_menu: Option<&'static str>,
    /// Auto-idle: the last key or click, and whether idle was set by it (not by hand).
    last_input: std::time::Instant,
    /// The open server's banned people (managers only) and who is muted on the server (hub).
    banned_ids: HashSet<String>,
    /// Files from Finder are being dragged over the chat (the "Drop to attach" overlay).
    file_drag: bool,
    /// The picture whose description (ALT) is shown over it.
    shown_alt: Option<String>,
    /// Inline audio players' bars (for seeking), by player.
    audio_spots: std::cell::RefCell<HashMap<String, std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>>>,
    /// Video files playing in messages.
    film: video_player::Videos,
    /// The stage's ⋯ menu and soundboard.
    soundboard: soundboard::Board,
    /// The stage's full-screen button put the window in full screen.
    full_screen: bool,
    /// DM calls: ringing you, or the one you are in.
    calls: dm_call::Calls,
    /// Starting a group DM or adding to one, and a group's right-click menu.
    group_dialog: Option<group_dm::GroupDialog>,
    group_menu: Option<group_dm::GroupMenu>,
    /// The web view playing the open profile card's effect, with what it is for.
    /// Link players that are playing (their web views).
    link_players: embed_player::SharedPlayers,
    /// D&D cards opened past their fold.
    dnd_expanded: std::collections::HashSet<String>,
    /// V5 cards' Willpower picks and rerolls.
    willpower: dnd_rolls::Willpower,
    /// The hidden page that reads /tts messages aloud.
    speech: tts::Speech,
    /// The call's live Q&A.
    qa: qa::Qa,
    /// The D&D session recording UI (recording-director.tsx).
    rec: recording::RecUi,
    /// Live captions shared in the call.
    captions: captions::Captions,
    /// The room's activity and the web view that shows the panel.
    activities: activities::Activities,
    living_room: living_room::LivingRoom,
    /// The welcome tutorial, while it is open (or folded into its pill).
    tutorial: Option<tutorial::Tutorial>,
    /// The quick switcher (Ctrl+K) and the keyboard shortcuts cheat sheet (Ctrl+/).
    switcher: Option<switcher::Switcher>,
    /// 2nd Screen: its state once opened, and whether the dialog shows.
    second_screen: Option<second_screen::SecondScreen>,
    second_screen_open: bool,
    /// Open the directory on the next frame (closing the first tutorial asks for it).
    directory_next: bool,
    /// The server directory (Discover / Invite / Create), while open.
    directory: Option<directory::Directory>,
    /// Accounts signed in on this computer, and the Add account dialog.
    accounts: accounts::Accounts,
    add_account: Option<accounts::AddAccount>,
    /// The party stash dialog, while open.
    party_stash: Option<party_stash::PartyStash>,
    widgets: widgets::Widgets,
    /// The Help dialog.
    help: Option<help::Help>,
    role_picker: Option<role_picker::RolePicker>,
    extras: extras::Extras,
    welcome: welcome_gate::WelcomeState,
    /// The tabletop dock's panel is open, under the dice button there.
    dock_at: Option<gpui::Bounds<gpui::Pixels>>,
    /// The channel header's search box (`.header-search-box`).
    header_search: Entity<crate::input::TextInput>,
    _header_search_sub: Subscription,
    shortcuts_open: bool,
    pdf: pdf_view::PdfView,
    /// Server folders on the rail (the account's), which are open (this computer's), the folder
    /// menu, and where a dragged server would land.
    server_folders: Vec<folders::ServerFolder>,
    open_folders: std::collections::HashSet<String>,
    folder_menu: Option<(String, gpui::Point<gpui::Pixels>)>,
    server_drop_hint: Option<folders::DropHint>,
    living_room_frame: std::rc::Rc<std::cell::Cell<Option<(f32, f32, f32, f32, bool)>>>,
    /// The voice room's battlemap (its web view) and where its board was laid out last frame.
    battlemap: battlemap::Battlemap,
    /// The 3D dice overlay and where it was laid out last frame.
    dice: dice::Dice,
    dice_frame: std::rc::Rc<std::cell::Cell<Option<(f32, f32, f32, f32)>>>,
    watch: watch::Watch,
    battlemap_frame: std::rc::Rc<std::cell::Cell<Option<(f32, f32, f32, f32)>>>,
    /// Where the activities panel was laid out last frame (window points, and whether covered).
    activities_frame: std::rc::Rc<std::cell::Cell<Option<(f32, f32, f32, f32, bool)>>>,
    fx_overlay: std::rc::Rc<std::cell::RefCell<Option<(String, crate::webview::WebOverlay)>>>,
    /// Achievement unlock popups, and whether the periodic check has started.
    unlocks: achievement_toast::Toasts,
    ach_checks: bool,
    forced_mutes: HashSet<String>,
    auto_idle: bool,
    footer_devices: Option<(Vec<(String, String)>, Vec<(String, String)>)>,
    /// Hub clock minus ours, in ms: voice seat timers count in the hub's time.
    clock_offset: f64,
    /// Messages whose spoilers were clicked open.
    revealed: HashSet<String>,
    composer: Entity<TextArea>,
    /// The message being edited in place, and its editor.
    editing: Option<(String, Entity<TextArea>, Subscription)>,
    /// A question waiting for an answer (delete, report).
    confirm: Option<context_menu::Confirm>,
    /// The right-click menu on a message.
    ctx_menu: Option<context_menu::CtxMenu>,
    /// Bookmarked message ids (/api/saved).
    saved: HashSet<String>,
    /// The bar above the composer ("Message text copied.").
    notice: Option<String>,
    toasts: Vec<(u64, String)>,
    toast_seq: u64,
    /// The emoji picker, open for a reaction or for the composer.
    picker: Option<OpenPicker>,
    picker_seq: u64,
    /// "N new messages since …" over the list, and a channel waiting to land on its first unread.
    unread_bar: Option<unread::UnreadBar>,
    unread_pending: Option<(String, usize)>,
    /// Link previews by URL (none when there is no card), and the ones on their way.
    unfurls: std::cell::RefCell<HashMap<String, Option<links::Preview>>>,
    unfurl_pending: std::cell::RefCell<HashSet<String>>,
    /// Messages that message links point at (`None`: unavailable to us).
    linked_messages: std::cell::RefCell<HashMap<String, Option<serde_json::Value>>>,
    invites: std::cell::RefCell<HashMap<String, serde_json::Value>>,
    invites_loading: std::cell::RefCell<HashSet<String>>,
    /// A settings card's state since its buttons were used (the web keeps it per card).
    music_settings: HashMap<String, serde_json::Map<String, serde_json::Value>>,
    polls: std::cell::RefCell<HashMap<String, poll::PollState>>,
    settings: Option<settings::Settings>,
    /// The account's email, once Settings asked (None: none set or not asked yet).
    account_email: Option<String>,
    access: settings::Access,
    /// Voice keybinds (Settings → Voice & Video): mute and deafen.
    voice_keys: (String, String),
    /// The menu for a person (right-click), their voice settings, and where its slider was drawn.
    user_menu: Option<user_menu::UserMenu>,
    /// Find people (the header's person-plus).
    user_search: Option<user_search::UserSearch>,
    /// Edit Profiles.
    profile_editor: Option<profile_editor::ProfileEditor>,
    /// The achievement board (the header's award).
    achievements: Option<achievements::Board>,
    /// A bot's right-click menu, and each server's bot-registered menus by bot.
    bot_menu: Option<bot_menu::BotMenu>,
    bot_menus: HashMap<String, HashMap<String, bot_menu::AppMenu>>,
    voice_prefs: HashMap<String, user_menu::VoicePref>,
    volume_spot: profile_card::Spot,
    /// The ••• menu under the server's name, and notification levels by channel / `server:<id>`.
    server_menu: bool,
    /// Right-click on a channel or a server icon.
    notify_menu: Option<notify_menu::NotifyMenu>,
    server_menu_closed: Option<Instant>,
    channel_prefs: HashMap<String, String>,
    /// Who reacted with one emoji to a message, and where its rows were drawn.
    reaction_viewer: Option<reaction_viewer::ReactionViewer>,
    theme_share: theme_share::ThemeShareState,
    forward: Option<forward::Forward>,
    /// Edit history, Follow channel, the email prompt, the audio-device offer and the banners (prompts.rs).
    prompts: prompts::Prompts,
    invite: Option<invite::InviteDialog>,
    /// Each server's upcoming events, and which are being fetched.
    events: HashMap<String, Vec<serde_json::Value>>,
    events_loading: std::cell::RefCell<std::collections::HashSet<String>>,
    events_panel: Option<events::EventsPanel>,
    /// The forum board's filters, next-post tags and editors.
    forum: forum::ForumState,
    /// The composer's More tools popover, its formatting bar and games picker, and the poll dialog.
    composer_menu: bool,
    format_open: bool,
    /// The formatting bar's custom colour: picker open, its hue / saturation / value, and where its two areas are.
    fmt_picker: bool,
    fmt_hsv: [f32; 3],
    fmt_sv_spot: profile_card::Spot,
    fmt_hue_spot: profile_card::Spot,
    games_open: bool,
    poll_dialog: Option<composer_tools::PollDialog>,
    /// Game cards waiting on a move, and the last error each showed.
    game_busy: HashSet<String>,
    listen: listen_along::Listen,
    play: play_together::Play,
    /// The desktop buddy (blahaj.rs).
    buddy: blahaj::Buddy,
    /// The live now-playing card and the lyrics card's timing (now_playing.rs).
    np: now_playing::Np,
    game_errors: HashMap<String, String>,
    /// Each Rota card's typed guess.
    rota_inputs: std::cell::RefCell<HashMap<String, Entity<crate::input::TextInput>>>,
    rota_subs: std::cell::RefCell<Vec<gpui::Subscription>>,
    /// Rota's names in Turkish (its own TR / EN switch; Turkish by default for a Turkish app).
    rota_tr: bool,
    /// Voice messages: the one playing, positions, speeds, decoded clips, transcripts.
    voice_msgs: voice_card::VoiceState,
    /// The channel permissions editor.
    chperm: Option<chperm::ChPerm>,
    /// The lightbox: the message's pictures and which one shows.
    lightbox: Option<(Vec<String>, usize)>,
    /// Where each voice message's wave starts on screen, for seeking.
    voice_wave_x: std::rc::Rc<std::cell::RefCell<HashMap<String, f32>>>,
    server_settings: Option<server_settings::ServerSettings>,
    /// Create Role answered: open the newest role when the servers come back.
    pending_new_role: bool,
    /// The five-kind channel picker, open under the "+" of the channel list (None) or of a category.
    kind_menu: Option<Option<String>>,
    /// A channel just made, opened once the servers come back with it.
    pending_open_channel: Option<String>,
    /// The hub said ready at least once (HOFFLE_DEV_JOIN waits for it and the servers).
    dev_hub_ready: bool,
    dev_sheet_done: bool,
    dev_kind_done: bool,
    dev_ss_done: bool,
    music_player: Option<music_player::MusicPlayer>,
    music_tick: std::cell::Cell<bool>,
    music_bar_spot: profile_card::Spot,
    music_progress_spot: profile_card::Spot,
    music_window_width: std::cell::Cell<gpui::Pixels>,
    /// The open prompt's field events (Enter saves, Escape cancels).
    prompt_sub: Option<gpui::Subscription>,
    dev_invite_done: bool,
    dev_np_room: Option<String>,
    hoffies: std::cell::RefCell<HashMap<String, Entity<hoffy_motion::HoffyView>>>,
    thread: Option<thread::Thread>,
    /// Thread replies already counted on their root (the hub and the send both report them).
    counted_replies: HashSet<String>,
    viewer_spot: profile_card::Spot,
    /// Shift is down: message toolbars show their extra actions.
    shift_held: bool,
    /// The GIF / sticker picker over the composer.
    gif_picker: Option<gif_picker::GifPicker>,
    /// Files waiting in the composer.
    pending_files: Vec<files::Pending>,
    /// Pictures whose real size has been seen (their rows measured again once).
    sized: std::cell::RefCell<HashSet<String>>,
    /// The voice room being looked at.
    stage: Option<stage::Stage>,
    /// Pins, saved, mentions and search.
    panels: side_panels::Panels,
    /// The profile card that is open.
    profile: Option<profile_card::OpenProfile>,
    profile_seq: u64,
    /// Where the last message menu was opened (its Add Reaction places the picker there).
    ctx_at: gpui::Point<gpui::Pixels>,
    /// Translations asked for from the message menu.
    translations: HashMap<String, context_menu::Translation>,
    connected: bool,
    status: Option<SharedString>,
    last_typing_sent: Option<Instant>,
    focus: FocusHandle,
    _tasks: Vec<Task<()>>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ShellEvent> for Shell {}

const TYPING_SHOWN_FOR: Duration = Duration::from_secs(6);

impl Shell {
    /// `<Hoffy motion=…>`: one animated mascot per place (`key`), created on first use.
    pub(super) fn hoffy(&self, key: &str, face: &str, pose: &str, size: f32, motion: hoffy_motion::Motion, cx: &mut Context<Self>) -> gpui::AnyElement {
        let id = format!("{key}|{face}|{pose}|{size}");
        let view = self.hoffies.borrow_mut().entry(id).or_insert_with(|| cx.new(|cx| hoffy_motion::HoffyView::new(face, pose, size, motion, cx))).clone();
        view.into_any_element()
    }

    pub fn new(client: Client, me: User, window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::e2ee::init(&me.id);
        { let c = client.clone(); std::thread::spawn(move || crate::e2ee::ensure_registered(&c)); }
        let (hub, events) = realtime::start(client.clone());
        let (voice, voice_events) = Voice::start();
        let voice_task = cx.spawn(async move |this, cx| {
            while let Ok(event) = voice_events.recv().await {
                if this.update(cx, |this, cx| this.on_voice(event, cx)).is_err() {
                    break;
                }
            }
        });
        // `.header-search-box input`: 12.5px, the placeholder in --muted; Escape closes the search.
        let header_search = cx.new(|cx| {
            crate::input::TextInput::new("", cx).look(crate::input::Look {
                size: 12.5,
                line_height: 18.75,
                height: 18.75,
                color: crate::theme::Theme::ink().into(),
                placeholder: crate::theme::Theme::muted().into(),
            })
        });
        let _header_search_sub = cx.subscribe_in(&header_search, window, |this: &mut Shell, input, event: &crate::input::InputEvent, window, cx| match event {
            crate::input::InputEvent::Changed => this.header_search_changed(window, cx),
            crate::input::InputEvent::Escape => {
                if this.panels.search.is_some() {
                    this.toggle_search(window, cx);
                } else {
                    input.update(cx, |input, cx| input.clear(cx));
                }
            }
            _ => {}
        });
        let composer = cx.new(|cx| TextArea::new("Message", cx).text(14., 20.3).placeholder_color(gpui::rgb(0x5a5275)));
        // The friends view's fields: Enter sends, like their forms.
        // text-sm and text-xs, the placeholder at --muted 50%.
        let faint = gpui::Hsla::from(crate::theme::Theme::muted()).opacity(0.5);
        let friends_add = cx.new(|cx| {
            TextInput::new(crate::i18n::t("friends.addFriendInputPlaceholder"), cx).look(crate::input::Look { size: 14., line_height: 20., height: 20., color: crate::theme::Theme::ink().into(), placeholder: faint })
        });
        let friends_block = cx.new(|cx| {
            TextInput::new(crate::i18n::t("friends.blockInputPlaceholder"), cx).look(crate::input::Look { size: 12., line_height: 16., height: 16., color: crate::theme::Theme::ink().into(), placeholder: faint })
        });
        let board = soundboard::Board::new(cx);
        let friend_subs = vec![
            // Searching the soundboard filters it as you type.
            cx.subscribe(&board.search, |_, _, _: &crate::input::InputEvent, cx| cx.notify()),
            cx.subscribe(&friends_add, |this, _, event: &crate::input::InputEvent, cx| match event {
                crate::input::InputEvent::Submit => this.send_friend_request(cx),
                _ => cx.notify(),
            }),
            cx.subscribe(&friends_block, |this, _, event: &crate::input::InputEvent, cx| match event {
                crate::input::InputEvent::Submit => this.block_by_username(cx),
                _ => cx.notify(),
            }),
        ];
        let subs = vec![cx.subscribe_in(&composer, window, |this, _, event, _window, cx| match event {
            AreaEvent::Submit => this.send_composer(cx),
            AreaEvent::PasteImage(image) => {
                if this.channel_id.is_some() {
                    this.accept_pasted_image(image.clone(), cx);
                }
            }
            AreaEvent::Changed => {
                this.note_typing();
                this.on_composer_changed(cx);
            }
            AreaEvent::MenuUp => this.slash_move(-1, cx),
            AreaEvent::MenuDown => this.slash_move(1, cx),
            AreaEvent::MenuPick => {
                let index = this.slash_index;
                this.pick_command(index, true, cx);
            }
            AreaEvent::Escape => {
                if this.song_dismiss(cx) {
                    return;
                }
                if this.reply_to.take().is_some() {
                    cx.notify();
                }
            }
        })];

        let hub_task = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |this, cx| this.on_hub(event, cx)).is_err() {
                    break;
                }
            }
        });
        // Typing lines fade on their own; nothing tells us someone stopped.
        let typing_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update(cx, |this, cx| {
                    let before: usize = this.typing.values().map(Vec::len).sum();
                    for list in this.typing.values_mut() {
                        list.retain(|(_, _, at)| at.elapsed() < TYPING_SHOWN_FOR);
                    }
                    let after: usize = this.typing.values().map(Vec::len).sum();
                    if before != after {
                        cx.notify();
                    }
                    this.check_auto_idle(cx);
                    this.dm_call_tick(cx);
                    this.captions_tick(cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        // Bottom-anchored: opens at the newest message and keeps following while you are at the end.
        // A conversation shorter than the window sits at the top instead (see render_messages).
        let list = Lists::new();
        for state in [&list.bottom, &list.top] {
            let weak = cx.weak_entity();
            state.set_scroll_handler(move |event, _window, cx| {
                // Near the top of what is loaded: fetch the page before it.
                if event.visible_range.start < 3 {
                    weak.update(cx, |this, cx| this.load_older(cx)).ok();
                }
                let (end, count) = (event.visible_range.end, event.count);
                weak.update(cx, |this, cx| this.saw_bottom(end, count, cx)).ok();
            });
        }

        // Cmd-Q while in a room: leave properly, so nobody sees a ghost seat until LiveKit times it out.
        let quit = cx.on_app_quit(|this: &mut Self, _cx| {
            // A voice message's afplay would play on after the app.
            this.stop_voice_message();
            this.halt_video();
            if this.call.take().is_some() {
                this.hub.send(json!({ "t": "voice-leave" }));
                let left = this.voice.leave_blocking(Duration::from_millis(700));
                crate::trace(format!("quit: left voice cleanly: {left}"));
            }
            async {}
        });
        let mut shell = Self {
            client,
            hub,
            me,
            servers: Vec::new(),
            server_id: None,
            channel_id: None,
            messages: HashMap::new(),
            has_more: HashMap::new(),
            new_from: HashMap::new(),
            loading: HashSet::new(),
            list,
            online: HashSet::new(),
            rooms: HashMap::new(),
            voice,
            call: None,
            connection_id: None,
            // Development: HOFFLE_DEV_MUTED=1 joins with the mic closed.
            muted: std::env::var_os("HOFFLE_DEV_MUTED").is_some(),
            deafened: false,
            mute_from_deafen: false,
            dev_joined: false,
            dev_edit_done: false,
            dev_role_picker_done: false,
            dev_ctx_done: false,
            dev_forward_done: false,
            dev_thread_done: false,
            dev_settings_done: false,
            dev_draft_done: false,
            dev_botmenu_done: false,
            dev_find_done: false,
            dev_ach_done: false,
            dev_editor_done: false,
            dev_rv_done: false,
            dev_extras_done: false,
            typing: HashMap::new(),
            reads: HashMap::new(),
            members: HashMap::new(),
            dms: Vec::new(),
            collapsed: HashSet::new(),
            members_open: true,
            header_more: std::env::var_os("HOFFLE_DEV_MORE").is_some(),
            slash_index: 0,
            slash_scroll: gpui::ScrollHandle::new(),
            song: Default::default(),
            ic: Default::default(),
            pending_command: None,
            features_record: true,
            bot_commands: Vec::new(),
            last_badge: None,
            ptt_held: false,
            videos: HashMap::new(),
            share: Default::default(),
            offered_screens: HashSet::new(),
            tuned_screens: HashSet::new(),
            tips_seen: simple::load_tips_seen(),
            was_simple: false,
            emojis: HashMap::new(),
            reply_to: None,
            home: false,
            friends: Default::default(),
            friends_tab: friends::Tab::Online,
            friends_search: cx.new(|cx| TextInput::new(crate::i18n::t("friends.searchPlaceholder"), cx).bare().small()),
            friends_add,
            friends_block,
            friends_add_status: None,
            friends_block_status: None,
            friends_busy: false,
            friend_menu: None,
            players: HashMap::new(),
            footer_menu: false,
            status_open: false,
            my_status: None,
            status_clear: status_menu::load_clear_choice(),
            device_menu: None,
            last_input: std::time::Instant::now(),
            banned_ids: HashSet::new(),
            file_drag: false,
            shown_alt: None,
            audio_spots: Default::default(),
            film: Default::default(),
            soundboard: board,
            full_screen: false,
            calls: Default::default(),
            group_dialog: None,
            group_menu: None,
            fx_overlay: Default::default(),
            link_players: Default::default(),
            dnd_expanded: Default::default(),
            willpower: Default::default(),
            speech: Default::default(),
            qa: Default::default(),
            rec: Default::default(),
            captions: Default::default(),
            activities: Default::default(),
            living_room: living_room::LivingRoom::new(),
            tutorial: None,
            switcher: None,
            shortcuts_open: false,
            header_search,
            _header_search_sub,
            help: None,
            role_picker: None,
            extras: extras::Extras::new(cx),
            welcome: Default::default(),
            dock_at: None,
            second_screen: None,
            second_screen_open: false,
            party_stash: None,
            widgets: Default::default(),
            accounts: Default::default(),
            add_account: None,
            directory: None,
            directory_next: false,
            pdf: Default::default(),
            server_folders: Vec::new(),
            open_folders: folders::load_open(),
            folder_menu: None,
            server_drop_hint: None,
            living_room_frame: Default::default(),
            battlemap: Default::default(),
            dice: Default::default(),
            dice_frame: Default::default(),
            watch: Default::default(),
            battlemap_frame: Default::default(),
            activities_frame: Default::default(),
            unlocks: Default::default(),
            ach_checks: false,
            forced_mutes: HashSet::new(),
            auto_idle: false,
            footer_devices: None,
            clock_offset: 0.,
            revealed: HashSet::new(),
            composer,
            editing: None,
            confirm: None,
            ctx_menu: None,
            saved: HashSet::new(),
            notice: None,
            toasts: Vec::new(),
            toast_seq: 0,
            translations: HashMap::new(),
            picker: None,
            picker_seq: 0,
            profile: None,
            profile_seq: 0,
            panels: Default::default(),
            stage: None,
            pending_files: Vec::new(),
            gif_picker: None,
            // Development: HOFFLE_DEV_SHIFT=1 behaves as if Shift were held.
            shift_held: std::env::var_os("HOFFLE_DEV_SHIFT").is_some(),
            reaction_viewer: None,
            theme_share: Default::default(),
            forward: None,
            prompts: Default::default(),
            invite: None,
            events: HashMap::new(),
            events_loading: Default::default(),
            events_panel: None,
            forum: Default::default(),
            composer_menu: false,
            format_open: false,
            fmt_picker: false,
            fmt_hsv: [219., 0.76, 0.98],
            fmt_sv_spot: profile_card::spot(),
            fmt_hue_spot: profile_card::spot(),
            games_open: false,
            poll_dialog: None,
            game_busy: HashSet::new(),
            listen: Default::default(),
            play: Default::default(),
            buddy: Default::default(),
            np: Default::default(),
            game_errors: HashMap::new(),
            rota_inputs: Default::default(),
            rota_subs: Default::default(),
            rota_tr: crate::i18n::locale().starts_with("tr"),
            voice_msgs: Default::default(),
            chperm: None,
            lightbox: None,
            voice_wave_x: Default::default(),
            server_settings: None,
            pending_new_role: false,
            kind_menu: None,
            pending_open_channel: None,
            dev_hub_ready: false,
            dev_sheet_done: false,
            dev_kind_done: false,
            dev_ss_done: false,
            music_player: None,
            music_tick: std::cell::Cell::new(false),
            music_bar_spot: profile_card::spot(),
            music_progress_spot: profile_card::spot(),
            music_window_width: std::cell::Cell::new(px(1180.)),
            prompt_sub: None,
            dev_invite_done: false,
            dev_np_room: None,
            hoffies: Default::default(),
            thread: None,
            counted_replies: HashSet::new(),
            viewer_spot: profile_card::spot(),
            server_menu: false,
            notify_menu: None,
            server_menu_closed: None,
            channel_prefs: HashMap::new(),
            user_menu: None,
            user_search: None,
            profile_editor: None,
            achievements: None,
            bot_menu: None,
            bot_menus: HashMap::new(),
            voice_prefs: HashMap::new(),
            volume_spot: profile_card::spot(),
            unfurls: Default::default(),
            unfurl_pending: Default::default(),
            linked_messages: Default::default(),
            invites: Default::default(),
            invites_loading: Default::default(),
            music_settings: HashMap::new(),
            polls: Default::default(),
            settings: None,
            account_email: None,
            access: settings::load_access(),
            voice_keys: {
                let m = settings::load_mic();
                // The mute key works system-wide too (the desktop app's global shortcut); test runs
                // leave it to the installed app.
                if std::env::var_os("GPUI_SNAPSHOT").is_none() {
                    crate::desktop::set_mute_hotkey(&m.mute_key);
                    crate::desktop::set_ptt_key((m.input_mode == "ptt").then_some(m.ptt_key.as_str()));
                    crate::desktop::set_whisper_key((!m.whisper_key.is_empty()).then_some(m.whisper_key.as_str()));
                }
                (m.mute_key, m.deafen_key)
            },
            unread_bar: None,
            unread_pending: None,
            sized: Default::default(),
            ctx_at: gpui::Point::default(),
            connected: false,
            status: Some("Loading your servers…".into()),
            last_typing_sent: None,
            focus: cx.focus_handle(),
            _tasks: vec![hub_task, typing_task, voice_task],
            _subs: { let mut subs = subs; subs.push(quit); subs.extend(friend_subs); subs },
        };
        shell.load_servers(cx);
        shell.load_side_data(cx);
        // Just signed up on the sign-in page: the welcome tutorial opens by itself.
        if let Some(note) = crate::login::take_first_run() {
            shell.start_first_run(&note, cx);
        }
        // HOFFLE_DEV_TUTORIAL=<page>[,folded] (tests): the tutorial open at that page.
        if let Ok(dev) = std::env::var("HOFFLE_DEV_TUTORIAL") {
            let mut parts = dev.split(',');
            let page = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
            shell.tutorial = Some(tutorial::Tutorial { page, folded: parts.next() == Some("folded"), ..Default::default() });
        }
        shell.load_saved(cx);
        shell.load_voice_prefs(cx);
        shell.load_channel_prefs(cx);
        // Voice seat timers tick once a second.
        shell._tasks.push(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |this, cx| if this.rooms.values().any(|r| !r.is_empty()) { cx.notify() }).is_err() {
                break;
            }
        }));
        shell
    }

    fn server(&self) -> Option<&Server> {
        if self.home {
            return None;
        }
        let id = self.server_id.as_ref()?;
        self.servers.iter().find(|s| &s.id == id)
    }

    fn channel(&self) -> Option<&Channel> {
        let id = self.channel_id.as_ref()?;
        self.servers.iter().flat_map(|s| s.channels.iter()).find(|c| &c.id == id)
    }

    fn load_servers(&mut self, cx: &mut Context<Self>) {
        // /api/features: whether session recording is on here (it shows /record).
        let features = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { features.settings_get("/api/features") }).await;
            if let Ok(v) = result {
                this.update(cx, |this, _| this.features_record = v.get("recordSessions").and_then(serde_json::Value::as_bool).unwrap_or(true)).ok();
            }
        })
        .detach();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { client.servers() }).await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(servers) => {
                        crate::trace(format!("servers loaded: {}", servers.len()));
                        this.servers = servers;
                        if std::mem::take(&mut this.pending_new_role) {
                            let sid = this.server_settings.as_ref().map(|s| s.server_id_pub());
                            if let Some(role) = sid.and_then(|sid| this.servers.iter().find(|s| s.id == sid)).and_then(|s| s.roles.last()).map(|r| r.id.clone()) {
                                this.set_active_role(role);
                            }
                        }
                        if let Some(id) = this.pending_open_channel.take()
                            && this.servers.iter().any(|s| s.channels.iter().any(|c| c.id == id && c.is_text()))
                        {
                            this.open_channel(id, cx);
                        }
                        if this.dev_hub_ready {
                            this.dev_join(cx);
                        }
                        // Development: HOFFLE_DEV_HOME=1 starts on the DMs home.
                        if std::env::var_os("HOFFLE_DEV_HOME").is_some() && this.server_id.is_none() {
                            this.server_id = this.servers.first().map(|s| s.id.clone());
                            this.open_home(cx);
                        }
                        this.status = None;
                        let keep = this.server_id.as_ref().is_some_and(|id| this.servers.iter().any(|s| &s.id == id));
                        if !keep {
                            let first = this.servers.first().map(|s| s.id.clone());
                            if let Some(id) = first {
                                if this.home {
                                    // Already in the DMs home (a DM opened first): just remember the server.
                                    this.server_id = Some(id.clone());
                                    this.load_members(id, cx);
                                } else {
                                    this.open_server(id, cx);
                                }
                            }
                        }
                    }
                    Err(err) => this.status = Some(format!("Could not load servers: {err}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// DMs, unread counts and friends: once at start and after reconnecting (the web loads its
    /// friends at start too, so a profile card knows who is a friend before Home is opened).
    fn load_side_data(&mut self, cx: &mut Context<Self>) {
        self.reload_friends(cx);
        self.load_server_folders(cx);
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let fetch = client.clone();
            let (dms, reads) = cx.background_executor().spawn(async move { (fetch.dms(), fetch.reads()) }).await;
            this.update(cx, |this, cx| {
                if let Ok(dms) = dms {
                    this.dms = dms;
                    // Development: HOFFLE_DEV_DM=<name> opens that DM once the list is in.
                    if let Ok(want) = std::env::var("HOFFLE_DEV_DM")
                        && let Some(id) = this.dms.iter().find(|d| d.user.username == want || d.user.display_name == want).map(|d| d.channel_id.clone())
                    {
                        this.open_dm(id, cx);
                    }
                    // HOFFLE_DEV_DM_MENU=<username>,x,y: that DM row right-clicked there.
                    if let Ok(spec) = std::env::var("HOFFLE_DEV_DM_MENU") {
                        let parts: Vec<&str> = spec.split(',').collect();
                        if let [who, x, y] = parts.as_slice()
                            && let Some(dm) = this.dms.iter().find(|d| d.user.username == *who || d.user.display_name == *who).cloned()
                            && let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>())
                        {
                            if dm.group.is_some() {
                                this.group_menu = Some(group_dm::GroupMenu { channel: dm.channel_id.clone(), at: gpui::point(gpui::px(x), gpui::px(y)) });
                            } else {
                                this.open_dm_user_menu(dm.user.id.clone(), dm.channel_id.clone(), dm.pinned, gpui::point(gpui::px(x), gpui::px(y)), cx);
                            }
                        }
                    }
                }
                if let Ok(mut reads) = reads {
                    // The open channel is being read right now.
                    if let Some(open) = &this.channel_id {
                        reads.remove(open);
                    }
                    this.reads = reads;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_members(&mut self, server_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let id = server_id.clone();
            let result = cx.background_executor().spawn(async move { client.members(&id) }).await;
            this.update(cx, |this, cx| {
                if let Ok(members) = result {
                    this.members.insert(server_id, members);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn mark_read(&mut self, channel_id: &str, cx: &mut Context<Self>) {
        let had = self.reads.remove(channel_id).is_some_and(|r| r.unread || r.count > 0);
        if had {
            let client = self.client.clone();
            let id = channel_id.to_string();
            cx.background_executor().spawn(async move { client.mark_read(&id) }).detach();
        }
    }

    fn bump_unread(&mut self, channel: &str, message: &Message) {
        if message.user_id.as_deref() == Some(self.me.id.as_str()) {
            return;
        }
        let entry = self.reads.entry(channel.to_string()).or_default();
        entry.unread = true;
        entry.count += 1;
        let mentioned = mentions(&message.text, &self.me.username);
        if mentioned {
            entry.mentions += 1;
        }
        self.notify_message(channel, message, mentioned);
    }

    /// use-shell-realtime.ts and showNotification: a message in a channel you are not looking at
    /// pops up when Hoffle is not in front, notifications are on and Streamer Mode is off; a
    /// mention unless the level is "nothing", anything else at "all"; @silent never.
    fn notify_message(&self, channel: &str, message: &Message, mentioned: bool) {
        if std::env::var_os("GPUI_SNAPSHOT").is_some() || !settings::notify_setting() || settings::streamer_setting() == "on" || crate::desktop::app_active() {
            return;
        }
        if message.payload.as_ref().and_then(|p| p.get("silent")).and_then(Value::as_bool).unwrap_or(false) {
            return;
        }
        let server = self.servers.iter().find(|s| s.channels.iter().any(|c| c.id == channel)).map(|s| s.id.clone());
        let level = self
            .channel_prefs
            .get(channel)
            .or_else(|| server.as_ref().and_then(|s| self.channel_prefs.get(&format!("server:{s}"))))
            .map(String::as_str)
            .unwrap_or("all");
        let body: String = message.text.chars().take(140).collect();
        if mentioned && level != "nothing" {
            crate::desktop::notify(&format!("{} mentioned you", message.author), &body);
        } else if level == "all" {
            crate::desktop::notify(&message.author, &body);
        }
    }

    /// The dock badge (updateAppBadge → setBadgeCount): unread mentions plus unread DM messages
    /// that are not mentions.
    pub(super) fn sync_badge(&mut self) {
        if std::env::var_os("GPUI_SNAPSHOT").is_some() {
            return;
        }
        let mentions: u32 = self.reads.values().map(|r| r.mentions).sum();
        let dms: u32 = self.dms.iter().filter_map(|d| self.reads.get(&d.channel_id)).map(|r| if r.mentions > 0 { 0 } else { r.count }).sum();
        let count = mentions + dms;
        if self.last_badge != Some(count) {
            self.last_badge = Some(count);
            crate::desktop::set_badge(count);
        }
    }

    /// Development: HOFFLE_DEV_JOIN=<room name or id> joins that voice room once, as soon as both
    /// the hub is ready and the servers are in (either can come first).
    fn dev_join(&mut self, cx: &mut Context<Self>) {
        if self.call.is_some() || self.dev_joined {
            return;
        }
        let Ok(want) = std::env::var("HOFFLE_DEV_JOIN") else { return };
        let room = self.servers.iter().flat_map(|s| s.channels.iter()).find(|c| c.is_voice() && (c.id == want || c.name == want)).map(|c| c.id.clone());
        if let Some(room) = room {
            self.dev_joined = true;
            self.join_voice(room, cx);
        }
    }

    /// The hub's clock in our terms, in ms.
    fn hub_now(&self) -> f64 {
        chrono::Utc::now().timestamp_millis() as f64 + self.clock_offset
    }

    pub(super) fn dm(&self, channel_id: &str) -> Option<&DmConversation> {
        self.dms.iter().find(|d| d.channel_id == channel_id)
    }

    fn open_dm(&mut self, channel_id: String, cx: &mut Context<Self>) {
        self.home = true;
        let name = self.dm(&channel_id).map(|d| (d.user.id == self.me.id, d.user.name().to_string()));
        self.channel_id = None;
        self.open_channel(channel_id, cx);
        let _ = name;
        self.refresh_placeholder(cx);
    }

    /// The composer's placeholder (composer.tsx): "Say something…" in Simple; in DMs "Message @name"
    /// or the note-to-self line in your own chat; otherwise "Message #channel".
    pub(super) fn refresh_placeholder(&mut self, cx: &mut Context<Self>) {
        use crate::i18n::{t, tv};
        let text = if self.channel_id.is_some() && self.simple() {
            t("simple.typeHere")
        } else if let Some(dm) = self.channel_id.as_ref().and_then(|c| self.dm(c)) {
            if dm.user.id == self.me.id { t("composer.notePlaceholder") } else { tv("composer.dmPlaceholder", &[("channel", dm.user.name())]) }
        } else if self.is_forum() {
            t("composer.threadPostPlaceholder")
        } else {
            let name = self.channel().map(|c| c.name.clone()).unwrap_or_default();
            tv("composer.channelPlaceholder", &[("channel", &name)])
        };
        self.composer.update(cx, |input, cx| input.set_placeholder(text, cx));
    }

    pub(super) fn open_dm_with(&mut self, user_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let fetch = client.clone();
            let opened = cx.background_executor().spawn(async move { fetch.open_dm(&user_id).map(|id| (id, fetch.dms())) }).await;
            this.update(cx, |this, cx| match opened {
                Ok((id, dms)) => {
                    if let Ok(dms) = dms {
                        this.dms = dms;
                    }
                    this.open_dm(id, cx);
                }
                Err(err) => {
                    this.status = Some(err.to_string().into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The "h" button: friends and direct messages.
    fn open_home(&mut self, cx: &mut Context<Self>) {
        self.home = true;
        if self.channel_id.as_ref().is_some_and(|c| !self.dms.iter().any(|d| &d.channel_id == c)) {
            self.channel_id = None;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let data = cx.background_executor().spawn(async move { client.friends() }).await;
            this.update(cx, |this, cx| {
                if let Ok(data) = data {
                    this.friends = data;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn load_emojis(&mut self, server_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let id = server_id.clone();
            let result = cx.background_executor().spawn(async move { client.emojis(&id) }).await;
            this.update(cx, |this, cx| {
                if let Ok(list) = result {
                    this.emojis.insert(server_id, list);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// toggleReaction in use-shell-messaging.ts: flip it here at once, then tell the server; the hub's
    /// echo of the change is ignored when it matches.
    pub(super) fn toggle_reaction(&mut self, message_id: String, emoji: String, cx: &mut Context<Self>) {
        let Some(channel) = self.channel_id.clone() else { return };
        if let Some(list) = self.messages.get_mut(&channel)
            && let Some(ix) = list.iter().position(|m| m.id == message_id)
        {
            let reactions = &mut list[ix].reactions;
            match reactions.iter().position(|r| r.emoji == emoji) {
                Some(r) if reactions[r].mine => {
                    reactions[r].mine = false;
                    reactions[r].count = reactions[r].count.saturating_sub(1);
                    reactions[r].users.retain(|u| u.id != self.me.id);
                    if reactions[r].count == 0 {
                        reactions.remove(r);
                    }
                }
                Some(r) => {
                    reactions[r].mine = true;
                    reactions[r].count += 1;
                    reactions[r].users.push(self.me.clone());
                }
                None => reactions.push(model::Reaction { emoji: emoji.clone(), count: 1, mine: true, users: vec![self.me.clone()] }),
            }
            self.list.splice(ix..ix + 1, 1);
        }
        let client = self.client.clone();
        cx.background_executor().spawn(async move { client.toggle_reaction(&message_id, &emoji) }).detach();
        cx.notify();
    }

    /// beginEdit: the message's text in an editor in its place; Enter saves, Escape cancels.
    pub(super) fn start_edit(&mut self, message_id: String, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| {
            let mut area = TextArea::new("", cx).text(16., 24.).min_height(54.);
            area.set_value(text, cx);
            area
        });
        let id = message_id.clone();
        let sub = cx.subscribe_in(&editor, window, move |this, editor, event, window, cx| match event {
            AreaEvent::Submit => {
                let content = editor.read(cx).value();
                this.save_edit(id.clone(), content, window, cx);
            }
            AreaEvent::Escape => {
                this.editing = None;
                window.focus(&this.composer.focus_handle(cx));
                cx.notify();
            }
            _ => {}
        });
        window.focus(&editor.focus_handle(cx));
        self.editing = Some((message_id, editor, sub));
        self.refresh_message_rows();
        cx.notify();
    }

    fn save_edit(&mut self, message_id: String, content: String, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        window.focus(&self.composer.focus_handle(cx));
        if let Some(channel) = self.channel_id.clone()
            && let Some(list) = self.messages.get_mut(&channel)
            && let Some(m) = list.iter_mut().find(|m| m.id == message_id)
        {
            if m.text == content {
                self.refresh_message_rows();
                cx.notify();
                return;
            }
            m.text = content.clone();
            m.edited_at = Some(chrono::Utc::now().to_rfc3339());
        }
        self.refresh_message_rows();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let edit_channel = this.update(cx, |this, _| this.channel_id.clone().unwrap_or_default()).unwrap_or_default();
            let result = cx.background_executor().spawn(async move { client.edit_message_in(&edit_channel, &message_id, &content) }).await;
            if let Err(err) = result {
                this.update(cx, |this, cx| {
                    this.status = Some(format!("Not saved: {err}").into());
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn delete_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.confirm = None;
        if let Some(channel) = self.channel_id.clone()
            && let Some(list) = self.messages.get_mut(&channel)
            && let Some(ix) = list.iter().position(|m| m.id == message_id)
        {
            list.remove(ix);
            self.list.splice(ix..ix + 1, 0);
        }
        let client = self.client.clone();
        cx.background_executor().spawn(async move { client.delete_message(&message_id) }).detach();
        cx.notify();
    }

    /// Measures one message's row again after it changed how it looks.
    pub(super) fn refresh_message(&self, message_id: &str) {
        if let Some(ix) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)).and_then(|l| l.iter().position(|m| m.id == message_id)) {
            self.list.splice(ix..ix + 1, 1);
        }
    }

    /// Rows are measured once; after a change to how one looks (editing) measure them again.
    fn refresh_message_rows(&self) {
        if let Some(list) = self.channel_id.as_ref().and_then(|c| self.messages.get(c)) {
            self.list.splice(0..list.len(), list.len());
        }
    }

    pub(super) fn start_reply(&mut self, message_id: String, author: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reply_to = Some((message_id, author));
        window.focus(&self.composer.focus_handle(cx));
        cx.notify();
    }

    pub(super) fn open_server(&mut self, id: String, cx: &mut Context<Self>) {
        self.home = false;
        if !self.emojis.contains_key(&id) {
            self.load_emojis(id.clone(), cx);
        }
        if !self.members.contains_key(&id) {
            self.load_members(id.clone(), cx);
        }
        self.server_id = Some(id);
        let first_text = self.server().and_then(|s| {
            let mut channels: Vec<&Channel> = s.channels.iter().filter(|c| c.is_text()).collect();
            channels.sort_by_key(|c| (c.category_id.is_some(), c.position));
            channels.first().map(|c| c.id.clone())
        });
        if let Some(channel) = first_text {
            self.open_channel(channel, cx);
        }
        cx.notify();
    }

    /// A server, at one of its channels rather than the first.
    pub(super) fn open_server_channel(&mut self, server: String, channel: String, cx: &mut Context<Self>) {
        self.home = false;
        if !self.emojis.contains_key(&server) {
            self.load_emojis(server.clone(), cx);
        }
        if !self.members.contains_key(&server) {
            self.load_members(server.clone(), cx);
        }
        self.server_id = Some(server);
        self.open_channel(channel, cx);
    }

    fn open_channel(&mut self, id: String, cx: &mut Context<Self>) {
        if self.channel_id.as_deref() == Some(&id) {
            return;
        }
        self.thread = None;
        // The board's filter belongs to the forum it was set on (the web keeps it per mount).
        self.forum.filter.clear();
        self.forum.editing_post = None;
        if let Some(previous) = self.channel_id.clone() {
            self.reads.insert(previous.clone(), ReadState { unread: true, ..Default::default() });
            self.mark_read(&previous, cx);
        }
        let unread = self.reads.get(&id).map_or(0, |r| r.count as usize);
        if unread > 0 {
            self.new_from.insert(id.clone(), unread);
        } else {
            self.new_from.remove(&id);
        }
        self.unread_bar = None;
        self.unread_pending = (unread > 0).then(|| (id.clone(), unread));
        self.mark_read(&id, cx);
        if self.panels.open == Some(side_panels::Panel::Pins) {
            self.panels.open = None;
        }
        self.stage = None;
        self.channel_id = Some(id.clone());
        self.hub.send(json!({ "t": "subscribe", "channelId": id }));
        let count = self.messages.get(&id).map_or(0, Vec::len);
        self.list.reset(count);
        if !self.messages.contains_key(&id) {
            self.fetch_messages(id, None, cx);
        } else {
            self.land_on_unread(&id, cx);
        }
        self.refresh_placeholder(cx);
        self.load_bot_commands(cx);
        self.load_bot_menus(cx);
        cx.notify();
    }

    fn fetch_messages(&mut self, channel: String, before: Option<String>, cx: &mut Context<Self>) {
        if !self.loading.insert(channel.clone()) {
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let id = channel.clone();
            let older = before.clone();
            let result: anyhow::Result<MessagePage> = cx
                .background_executor()
                .spawn(async move { client.messages(&id, older.as_deref()) })
                .await;
            this.update(cx, |this, cx| {
                this.loading.remove(&channel);
                match result {
                    Ok(page) => {
                        this.has_more.insert(channel.clone(), page.has_more);
                        let added = page.messages.len();
                        let list = this.messages.entry(channel.clone()).or_default();
                        if before.is_some() {
                            // Older page: goes in front, and the view stays where the reader was.
                            let mut merged = page.messages;
                            merged.append(list);
                            *list = merged;
                            if this.channel_id.as_deref() == Some(&channel) {
                                this.list.splice(0..0, added);
                            }
                        } else {
                            *list = page.messages;
                            if this.channel_id.as_deref() == Some(&channel) {
                                this.list.reset(list.len());
                                if std::env::var_os("HOFFLE_DEV_HOVER").is_some()
                                    && let Some(last) = list.last()
                                {
                                    this.reply_to = Some((last.id.clone(), last.author.clone()));
                                }
                            }
                        }
                    }
                    Err(err) => this.status = Some(format!("Could not load messages: {err}").into()),
                }
                if before.is_none() {
                    this.land_on_unread(&channel, cx);
                }
                this.continue_jump(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_older(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel_id.clone() else { return };
        if !self.has_more.get(&channel).copied().unwrap_or(false) || self.loading.contains(&channel) {
            return;
        }
        let oldest = self.messages.get(&channel).and_then(|m| m.first()).map(|m| m.id.clone());
        if let Some(oldest) = oldest {
            self.fetch_messages(channel, Some(oldest), cx);
        }
    }

    pub(super) fn send_composer(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel_id.clone() else { return };
        let text = self.composer.read(cx).value();
        // sendMessage: a slash command (with nothing attached) runs instead of being sent.
        if text.trim().starts_with('/') && self.pending_files.is_empty() {
            self.composer.update(cx, |input, cx| input.clear(cx));
            self.on_composer_changed(cx);
            self.run_command(text.trim().to_string(), cx);
            return;
        }
        if !self.pending_files.is_empty() {
            self.composer.update(cx, |input, cx| input.clear(cx));
            let reply = self.reply_to.take().map(|(id, _)| id);
            self.send_with_files(channel, text, reply, cx);
            return;
        }
        if text.trim().is_empty() {
            return;
        }
        self.composer.update(cx, |input, cx| input.clear(cx));
        self.last_typing_sent = None;
        let client = self.client.clone();
        let reply = self.reply_to.take().map(|(id, _)| id);
        // In-character mode (/ic): the message goes out as your tabletop character.
        let speaker = self.ic_speaker();
        // A new forum post takes the tags picked on the board.
        let payload = if self.is_forum() { forum::post_payload(&self.forum_draft_tags()) } else { None };
        if payload.is_some() {
            self.forum.draft = None;
        }
        cx.spawn(async move |this, cx| {
            let body = members::retro::apply_message_font(text.clone());
            let result = cx
                .background_executor()
                .spawn(async move {
                    match (payload, speaker) {
                        (Some(payload), _) => client.send_payload(&channel, &body, payload),
                        (None, Some(character)) => client.send_as_character(&channel, &body, reply.as_deref(), character),
                        (None, None) => client.send(&channel, &body, reply.as_deref()),
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    // The hub echoes the message to every tab, this one included; add it now in case
                    // the socket is down, and the echo is dropped as a duplicate.
                    Ok(message) => {
                        crate::sounds::msn("send");
                        this.add_message(message, cx)
                    }
                    Err(err) => {
                        crate::sounds::msn("error");
                        this.status = Some(format!("Not sent: {err}").into());
                        this.composer.update(cx, |input, cx| input.set_value(text, cx));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn note_typing(&mut self) {
        let Some(channel) = &self.channel_id else { return };
        if self.last_typing_sent.is_some_and(|at| at.elapsed() < Duration::from_secs(3)) {
            return;
        }
        self.last_typing_sent = Some(Instant::now());
        self.hub.send(json!({ "t": "typing", "channelId": channel }));
    }

    fn add_message(&mut self, message: Message, cx: &mut Context<Self>) {
        let Some(channel) = message.channel_id.clone() else { return };
        // A thread reply belongs to its thread, not the channel's main list.
        if message.thread_id.is_some() {
            self.add_thread_reply(message, cx);
            return;
        }
        let Some(list) = self.messages.get_mut(&channel) else {
            if self.channel_id.as_deref() != Some(&channel) {
                self.bump_unread(&channel, &message);
                cx.notify();
            }
            return;
        };
        if list.iter().any(|m| m.id == message.id) {
            return;
        }
        // A winkie sent now plays over the conversation, in every theme.
        if let (Some(system_message::Line::Wink(_, emoji)), Some(id)) = (system_message::nudge_or_wink(&message), system_message::wink_id(&message)) {
            Self::retro_wink(id, emoji, cx);
        }
        // MSN skin: its message / nudge sounds for what others send (msn-sounds.ts).
        if crate::theme::retro_skin() == Some("msn") && message.user_id.as_deref() != Some(self.me.id.as_str()) {
            let nudge = message.payload.as_ref().and_then(|p| p.get("nudge")).and_then(Value::as_bool) == Some(true);
            crate::sounds::msn(if nudge { "nudge" } else { "message" });
            if nudge {
                Self::retro_shake(cx);
            }
        }
        if let Some(user) = &message.user_id
            && let Some(typing) = self.typing.get_mut(&channel)
        {
            typing.retain(|(id, _, _)| id != user);
        }
        list.push(message);
        let len = list.len();
        if self.channel_id.as_deref() == Some(&channel) {
            self.list.splice(len - 1..len - 1, 1);
            // A message above it can now continue into it, so redraw that one too.
            if len >= 2 {
                self.list.splice(len - 2..len - 1, 1);
            }
        } else {
            let message = self.messages.get(&channel).and_then(|l| l.last()).cloned().unwrap_or_default();
            self.bump_unread(&channel, &message);
        }
        cx.notify();
    }

    fn on_hub(&mut self, event: HubEvent, cx: &mut Context<Self>) {
        match &event {
            HubEvent::Connected => crate::trace("hub connected"),
            HubEvent::Disconnected(reason) => crate::trace(format!("hub disconnected: {reason}")),
            HubEvent::Event(v) => crate::trace(format!("hub event {}", v.get("t").and_then(Value::as_str).unwrap_or("?"))),
        }
        match event {
            HubEvent::Connected => {
                self.connected = true;
            }
            HubEvent::Disconnected(reason) => {
                if self.connected {
                    eprintln!("hub: disconnected: {reason}");
                }
                self.connected = false;
            }
            HubEvent::Event(value) => {
                self.on_hub_event(value, cx);
                self.rec_sync(cx);
            }
        }
        cx.notify();
    }

    fn on_hub_event(&mut self, value: Value, cx: &mut Context<Self>) {
        if let Some(now) = value.get("serverNow").and_then(Value::as_f64) {
            self.clock_offset = now - chrono::Utc::now().timestamp_millis() as f64;
        }
        let t = value.get("t").and_then(Value::as_str).unwrap_or("");
        let channel = value.get("channelId").and_then(Value::as_str).map(str::to_string);
        self.widgets_on_event(t, &value, cx);
        match t {
            "ready" => {
                let id = value.get("connectionId").and_then(Value::as_str).map(str::to_string);
                let changed = id != self.connection_id;
                self.connection_id = id;
                // A fresh hub connection (not a resume) lost the seat: take it again.
                if changed && let Some(room) = self.call.as_ref().map(|c| c.channel_id.clone()) {
                    self.join_voice(room, cx);
                }
                self.online = strings(value.get("online"));
                let online = self.online.clone();
                self.msn_presence(&online, cx);
                self.set_all_session_notes(value.get("sessionNotes"));
                self.set_room_watches(value.get("watching"));
                self.forced_mutes = strings(value.get("forcedMutes"));
                self.rec_ready(&value);
                if let Some(players) = value.get("players").and_then(Value::as_object) {
                    self.players = players.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                }
                self.dev_hub_ready = true;
                self.dev_join(cx);
                if let Some(rooms) = value.get("voice").and_then(Value::as_object) {
                    self.rooms = rooms
                        .iter()
                        .map(|(id, list)| (id.clone(), serde_json::from_value(list.clone()).unwrap_or_default()))
                        .collect();
                }
                // Missed messages while away: reload the open channel.
                if let Some(open) = self.channel_id.clone() {
                    self.messages.remove(&open);
                    self.fetch_messages(open, None, cx);
                }
            }
            "presence" => {
                let online = strings(value.get("online"));
                self.msn_presence(&online, cx);
                self.online = online;
            }
            "voice-whisper" => self.on_voice_whisper(&value, cx),
            "play" => self.on_play_event(&value, cx),
            "room-watch" => self.watch_room(&value),
            "session-notes" => self.set_session_notes(channel.as_deref().unwrap_or_default(), value.get("state").cloned()),
            "recording-state" | "recording-consent" | "recording-scene" => self.on_recording_event(t, &value, cx),
            "player" => {
                if let Some(state) = value.get("state") {
                    let room = state.get("channelId").and_then(Value::as_str).or(channel.as_deref()).map(str::to_string);
                    if let Some(room) = room {
                        self.players.insert(room, state.clone());
                    }
                }
            }
            "voice" => {
                if let Some(channel) = channel {
                    let list: Vec<crate::model::VoiceParticipant> = serde_json::from_value(value["participants"].clone()).unwrap_or_default();
                    // Someone (not a bot, not us) arriving or going in our room: its cue.
                    if self.call.as_ref().is_some_and(|c| c.channel_id == channel && c.state == CallState::Connected) {
                        let seats = |l: &[crate::model::VoiceParticipant]| -> HashSet<String> { l.iter().filter(|p| !p.bot && p.id != self.me.id).map(|p| p.connection_id.clone()).collect() };
                        let before = seats(self.rooms.get(&channel).map(Vec::as_slice).unwrap_or_default());
                        let after = seats(&list);
                        if after.iter().any(|s| !before.contains(s)) {
                            crate::sounds::play("userJoin");
                        } else if before.iter().any(|s| !after.contains(s)) {
                            crate::sounds::play("userLeave");
                        }
                    }
                    self.rooms.insert(channel, list);
                    // Speak Important lifts that person's playback a little.
                    self.apply_voice_prefs();
                    self.enforce_video_lock(cx);
                }
            }
            "message" => {
                if let Ok(message) = serde_json::from_value::<Message>(value["message"].clone()) {
                    let mut message = message;
                    if message.channel_id.is_none() {
                        message.channel_id = channel;
                    }
                    crate::e2ee::decrypt_in_place(&mut message);
                    // /tts messages are read aloud to whoever has the channel open.
                    self.maybe_speak(&message, cx);
                    self.add_message(message, cx);
                }
            }
            "message-deleted" => {
                let id = value.get("id").and_then(Value::as_str).unwrap_or("");
                if let Some(channel) = channel
                    && let Some(list) = self.messages.get_mut(&channel)
                    && let Some(ix) = list.iter().position(|m| m.id == id)
                {
                    list.remove(ix);
                    if self.channel_id.as_deref() == Some(&channel) {
                        self.list.splice(ix..ix + 1, 0);
                    }
                }
            }
            "poll" => self.on_poll_event(&value, cx),
            "message-pinned" => {
                let id = value.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let pinned = value.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                self.set_pinned(&id, pinned);
            }
            "message-edited" => {
                let id = value.get("id").and_then(Value::as_str).unwrap_or("");
                if let Some(channel) = channel
                    && let Some(list) = self.messages.get_mut(&channel)
                    && let Some(ix) = list.iter().position(|m| m.id == id)
                {
                    if let Some(content) = value.get("content").and_then(Value::as_str) {
                        let (text, state) = crate::e2ee::decrypt_text(&channel, content);
                        list[ix].text = if state == crate::e2ee::Decrypted::Undecryptable { crate::i18n::t("message.e2eeUndecryptable") } else { text };
                        if state != crate::e2ee::Decrypted::Plain {
                            list[ix].e2ee = Some(if state == crate::e2ee::Decrypted::Decrypted { "decrypted" } else { "undecryptable" }.into());
                        }
                    }
                    list[ix].edited_at = value.get("editedAt").and_then(Value::as_str).map(str::to_string);
                    // Edits may carry only the parts of the payload they changed (a game's move, a
                    // post's tags): merged into what the message had; null clears it.
                    match value.get("payload") {
                        Some(Value::Null) => list[ix].payload = None,
                        Some(Value::Object(changes)) => {
                            let mut merged = list[ix].payload.clone().filter(Value::is_object).unwrap_or_else(|| Value::Object(Default::default()));
                            for (k, v) in changes {
                                merged[k] = v.clone();
                            }
                            list[ix].payload = Some(merged);
                        }
                        _ => {}
                    }
                    if self.channel_id.as_deref() == Some(&channel) {
                        self.list.splice(ix..ix + 1, 1);
                    }
                }
            }
            "reaction" => {
                let id = value.get("messageId").and_then(Value::as_str).unwrap_or("");
                let emoji = value.get("emoji").and_then(Value::as_str).unwrap_or("").to_string();
                let added = value.get("added").and_then(Value::as_bool).unwrap_or(false);
                let mine = value.get("userId").and_then(Value::as_str) == Some(self.me.id.as_str());
                // Our own change was applied when we made it.
                if mine {
                    return;
                }
                // Who it was, for the reaction viewer: a member, or the event's own `reactor`.
                let user_id = value.get("userId").and_then(Value::as_str).unwrap_or_default().to_string();
                let reactor: User = match self.member_anywhere(&user_id) {
                    Some(m) => User {
                        id: m.id.clone(),
                        username: m.username.clone(),
                        display_name: m.display_name.clone(),
                        avatar: m.avatar.clone(),
                        avatar_url: m.avatar_url.clone(),
                        color: m.color.clone(),
                        ..Default::default()
                    },
                    None => value.get("reactor").cloned().and_then(|r| serde_json::from_value(r).ok()).unwrap_or(User { id: user_id.clone(), ..Default::default() }),
                };
                if let Some(channel) = channel
                    && let Some(list) = self.messages.get_mut(&channel)
                    && let Some(ix) = list.iter().position(|m| m.id == id)
                {
                    let reactions = &mut list[ix].reactions;
                    match reactions.iter_mut().position(|r| r.emoji == emoji) {
                        Some(r) if added => {
                            reactions[r].count += 1;
                            reactions[r].mine |= mine;
                            reactions[r].users.push(reactor);
                        }
                        Some(r) => {
                            reactions[r].count = reactions[r].count.saturating_sub(1);
                            reactions[r].users.retain(|u| u.id != user_id);
                            if mine {
                                reactions[r].mine = false;
                            }
                            if reactions[r].count == 0 {
                                reactions.remove(r);
                            }
                        }
                        None if added => reactions.push(model::Reaction { emoji, count: 1, mine, users: vec![reactor] }),
                        None => {}
                    }
                    if self.channel_id.as_deref() == Some(&channel) {
                        self.list.splice(ix..ix + 1, 1);
                    }
                }
            }
            "typing" => {
                let user = value.get("userId").and_then(Value::as_str).unwrap_or("").to_string();
                let name = value.get("displayName").and_then(Value::as_str).unwrap_or("Someone").to_string();
                if let Some(channel) = channel
                    && user != self.me.id
                {
                    let list = self.typing.entry(channel).or_default();
                    list.retain(|(id, _, _)| id != &user);
                    list.push((user, name, Instant::now()));
                }
            }
            "structure" => {
                self.load_servers(cx);
                // Events follow the server's changes (setEventsRefresh in the web app).
                if let Some(server) = self.server_id.clone() {
                    self.load_events(&server, cx);
                }
            }
            "voice-evicted" => {
                if self.call.is_some() {
                    self.leave_voice(cx);
                    self.status = Some("You were removed from the voice room.".into());
                }
            }
            "dm-call" => self.on_dm_call(&value, cx),
            "tts-stop" => self.on_tts_stop(&value, cx),
            "qa" => self.on_qa(&value, cx),
            "caption" => self.on_caption(&value, cx),
            "activity" => self.on_activity(&value, cx),
            "battlemap" => self.on_battlemap(&value),
            "dnd-stash" => self.on_dnd_stash(&value, cx),
            "bot-widget" => self.on_bot_widget(&value, cx),
            // The Living Room's poses, venue and shared things, and the club's lights (use-hub.ts).
            "lounge" | "lounge-state" | "lounge-venue" | "lounge-shared" | "club" | "club-desk" | "club-fx" => {
                self.on_lounge(&value);
                self.watch_hub(&value);
                self.ic_on_event(t, &value);
            }
            "dice-roll" => {
                let channel = value.get("channelId").and_then(Value::as_str).map(String::from);
                if let Some(roll) = value.get("roll").filter(|r| r.is_object()).cloned() {
                    self.show_dice_roll(channel.as_deref(), &roll, cx);
                }
            }
            // Someone played a soundboard sound in the room you are in.
            "soundboard" => {
                let room = value.get("channelId").and_then(Value::as_str).unwrap_or_default();
                if self.call.as_ref().is_some_and(|c| c.channel_id == room)
                    && let Some(url) = value.get("url").and_then(Value::as_str).map(str::to_string)
                {
                    self.play_soundboard_url(url, cx);
                }
            }
            // Unlocked while doing something (hub `achievement`).
            "achievement" => {
                let ids: Vec<String> = value.get("ids").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
                self.announce_unlocked(ids, cx);
            }
            "voice-move" => {
                // A moderator moved us: join that room.
                if let Some(room) = value.get("channelId").and_then(Value::as_str).map(str::to_string) {
                    let name = self.channel_by_id(&room).map(|c| c.name.clone());
                    self.join_voice(room, cx);
                    self.set_notice(name.map(|n| format!("You were moved to {n}.")).unwrap_or_else(|| "You were moved to another voice channel.".into()), cx);
                }
            }
            "force-mute" => {
                if let Some(id) = value.get("userId").and_then(Value::as_str) {
                    if value.get("muted").and_then(Value::as_bool).unwrap_or(true) {
                        self.forced_mutes.insert(id.to_string());
                    } else {
                        self.forced_mutes.remove(id);
                    }
                }
                if value.get("userId").and_then(Value::as_str) == Some(self.me.id.as_str()) {
                    let muted = value.get("muted").and_then(Value::as_bool).unwrap_or(true);
                    if muted && !self.muted {
                        self.toggle_mute(cx);
                    }
                }
            }
            _ => {}
        }
    }

    fn join_voice(&mut self, channel_id: String, cx: &mut Context<Self>) {
        let Some(connection_id) = self.connection_id.clone() else {
            self.status = Some("Still connecting to Hoffle; try again in a moment.".into());
            cx.notify();
            return;
        };
        self.call = Some(Call { channel_id: channel_id.clone(), state: CallState::Joining, region: None, speaking: HashSet::new() });
        // Take the seat first: the token is tied to this connection, and other people's apps only
        // trust a LiveKit identity they can find in the room's roster.
        self.hub.send(json!({
            "t": "voice-join",
            "channelId": channel_id,
            "sfu": true,
            "muted": self.muted,
            "deafened": self.deafened,
        }));
        // Development: HOFFLE_DEV_HUB_ONLY=1 takes the seat and stops there (no voice server: a test
        // copy has none), for what only needs the seat, like the Living Room.
        if std::env::var("HOFFLE_DEV_HUB_ONLY").is_ok() {
            if let Some(call) = self.call.as_mut() {
                call.state = CallState::Connected;
            }
            cx.notify();
            return;
        }
        let people = self.rooms.get(&channel_id).map_or(0, Vec::len) + 1;
        let wanted = self.channel_by_id(&channel_id).and_then(|c| c.bitrate).unwrap_or(64_000);
        // Hoffle's 320k tier is for rooms of up to 10; bigger rooms stay at or under 192k.
        let bitrate = wanted.clamp(16_000, if people <= 10 { 320_000 } else { 192_000 });
        // Push to talk starts with the mic closed until its key is held.
        let muted = self.muted || settings::load_mic().input_mode == "ptt";
        let deafened = self.deafened;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let room = channel_id.clone();
            let token = cx
                .background_executor()
                .spawn(async move { client.voice_token(&room, &connection_id) })
                .await;
            this.update(cx, |this, cx| {
                // Left or moved on while the token was on its way.
                if this.call.as_ref().is_none_or(|c| c.channel_id != channel_id) {
                    return;
                }
                crate::trace(format!("voice token: {}", token.as_ref().map(|t| t.identity.clone()).unwrap_or_else(|e| e.to_string())));
                match token {
                    Ok(token) => {
                        // connectSfu: the grant's region, else read off the server's address.
                        let region = token.region.clone().unwrap_or_else(|| if token.url.contains("-de.") { "de".into() } else { "nl".into() });
                        if let Some(call) = this.call.as_mut() {
                            call.region = Some(region);
                        }
                        settings::apply_mic_chain(&settings::load_mic());
                        this.voice.send(VoiceCmd::Join { url: token.url, token: token.token, bitrate, muted, deafened })
                    }
                    Err(err) => {
                        this.status = Some(format!("Could not join voice: {err}").into());
                        this.leave_voice(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn leave_voice(&mut self, cx: &mut Context<Self>) {
        self.close_stage();
        self.ptt_held = false;
        self.whisper_reset();
        for (_, old) in self.videos.drain() {
            cx.drop_image(old, None);
        }
        self.offered_screens.clear();
        self.tuned_screens.clear();
        self.share.reset();
        if self.call.take().is_some() {
            crate::sounds::play("disconnect");
            self.voice.send(VoiceCmd::Leave(None));
            self.hub.send(json!({ "t": "voice-leave" }));
        }
        cx.notify();
    }

    /// The central mic gate (use-voice.ts): with push to talk the mic is live only while its key
    /// is held, otherwise while not muted.
    pub(super) fn apply_mic(&mut self) {
        settings::apply_mic_chain(&settings::load_mic());
        if self.call.is_none() {
            return;
        }
        let ptt = settings::load_mic().input_mode == "ptt";
        // A confirmed whisper opens the mic whatever mute or push to talk says (use-voice.ts micOpen).
        let on = self.extras.whisper.open() || if ptt { self.ptt_held } else { !self.muted };
        self.voice.send(VoiceCmd::Mute(!on));
    }

    /// Push to talk: the key went down or up (ticks on press and release).
    pub(super) fn set_ptt_held(&mut self, held: bool, cx: &mut Context<Self>) {
        if self.ptt_held == held {
            return;
        }
        self.ptt_held = held;
        crate::sounds::play(if held { "pttOn" } else { "pttOff" });
        self.apply_mic();
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        crate::sounds::play(if self.muted { "mute" } else { "unmute" });
        // Unmuting while deafened hears again too, as on the web.
        if !self.muted && self.deafened {
            self.deafened = false;
            self.voice.send(VoiceCmd::Deafen(false));
        }
        self.apply_mic();
        self.hub.send(json!({ "t": "voice-state", "muted": self.muted, "deafened": self.deafened }));
        cx.notify();
    }

    fn toggle_deafen(&mut self, cx: &mut Context<Self>) {
        self.deafened = !self.deafened;
        crate::sounds::play(if self.deafened { "deafen" } else { "undeafen" });
        self.voice.send(VoiceCmd::Deafen(self.deafened));
        // Deafening closes the mic; undeafening opens it only if deafen was what closed it.
        if self.deafened && !self.muted {
            self.muted = true;
            self.mute_from_deafen = true;
            self.apply_mic();
        } else if !self.deafened && self.mute_from_deafen {
            self.muted = false;
            self.mute_from_deafen = false;
            self.apply_mic();
        }
        self.hub.send(json!({ "t": "voice-state", "muted": self.muted, "deafened": self.deafened }));
        cx.notify();
    }

    fn on_voice(&mut self, event: VoiceEvent, cx: &mut Context<Self>) {
        // A picture from a camera or screen share: kept as the newest for that person, the one it
        // replaces freed from the GPU (30 a second would fill it otherwise).
        if let VoiceEvent::ScreenOffered(identity) = event {
            self.offered_screens.insert(identity);
            cx.notify();
            return;
        }
        if let VoiceEvent::Video { identity, screen, frame } = event {
            if frame.is_none() && screen {
                self.offered_screens.remove(&identity);
                if self.tuned_screens.remove(&identity) {
                    self.send_watching();
                }
            }
            let key = (identity, screen);
            let old = match frame {
                Some(frame) => self.videos.insert(key, frame),
                None => self.videos.remove(&key),
            };
            if let Some(old) = old {
                cx.drop_image(old, None);
            }
            cx.notify();
            return;
        }
        if let VoiceEvent::Sharing { screen, on } = event {
            self.on_sharing(screen, on, cx);
            return;
        }
        if let VoiceEvent::ScreenAudio(has) = event {
            self.share.has_audio = has;
            cx.notify();
            return;
        }
        // The streamer's own app hands the hub a small picture of the share for the hover card.
        if let VoiceEvent::StreamPreview { image, title } = event {
            self.hub.send(json!({ "t": "stream-preview", "image": image, "title": title }));
            return;
        }
        if let VoiceEvent::Notice(text) = event {
            self.set_notice(text, cx);
            return;
        }
        crate::trace(format!("voice: {event:?}"));
        match event {
            VoiceEvent::Connected => {
                if let Some(call) = self.call.as_mut() {
                    // Joining plays the join cue; coming back after a reconnect does not.
                    if call.state == CallState::Joining {
                        crate::sounds::play("userJoin");
                    }
                    call.state = CallState::Connected;
                }
                // People muted for this app stay unheard in the new call.
                self.apply_voice_prefs();
                // Development: send the (fake, with HOFFLE_DEV_FAKE_CAM=1) camera and screen once connected.
                if std::env::var_os("HOFFLE_DEV_CAMERA").is_some() && !self.share.camera {
                    self.toggle_camera(cx);
                }
                if std::env::var_os("HOFFLE_DEV_SCREEN").is_some() && !self.share.screen {
                    self.start_screen(cx);
                }
                // Development: HOFFLE_DEV_SHARE_STOP=<seconds> turns both off again after that long.
                if let Some(secs) = std::env::var("HOFFLE_DEV_SHARE_STOP").ok().and_then(|v| v.parse::<u64>().ok()) {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(secs)).await;
                        this.update(cx, |this, cx| {
                            if this.share.camera {
                                this.toggle_camera(cx);
                            }
                            this.stop_screen(cx);
                        })
                        .ok();
                    })
                    .detach();
                }
                // Development: HOFFLE_DEV_CAMFX=<0 blur|1 backdrops|2 fx> opens the camera effects popover.
                if let Some(tab) = std::env::var("HOFFLE_DEV_CAMFX").ok().and_then(|v| v.parse::<u8>().ok()) {
                    self.share.fx_open = true;
                    self.share.fx_tab = tab;
                }
                if std::env::var_os("HOFFLE_DEV_SHARE_SETUP").is_some() {
                    self.share.setup = true;
                }
                // Development: HOFFLE_DEV_QUIT_AFTER=<seconds> quits the way Cmd-Q does, once in a call.
                if let Some(secs) = std::env::var("HOFFLE_DEV_QUIT_AFTER").ok().and_then(|v| v.parse::<u64>().ok()) {
                    cx.spawn(async move |_, cx| {
                        cx.background_executor().timer(Duration::from_secs(secs)).await;
                        cx.update(|cx| cx.quit()).ok();
                    })
                    .detach();
                }
            }
            VoiceEvent::Reconnecting => {
                if let Some(call) = self.call.as_mut() {
                    call.state = CallState::Reconnecting;
                }
            }
            VoiceEvent::Speaking(ids) => {
                if let Some(call) = self.call.as_mut() {
                    call.speaking = ids;
                }
            }
            // Handled above.
            VoiceEvent::Video { .. } | VoiceEvent::ScreenOffered(_) | VoiceEvent::Sharing { .. } | VoiceEvent::ScreenAudio(_) | VoiceEvent::StreamPreview { .. } | VoiceEvent::Notice(_) => {}
            VoiceEvent::Error(err) => {
                self.status = Some(err.into());
                if self.call.take().is_some() {
                    self.hub.send(json!({ "t": "voice-leave" }));
                }
            }
            VoiceEvent::Disconnected(reason) => {
                if reason != "left" && self.call.take().is_some() {
                    crate::sounds::play("disconnect");
                    self.hub.send(json!({ "t": "voice-leave" }));
                    self.status = Some("Voice disconnected.".into());
                }
            }
        }
        cx.notify();
    }

    /// An absolute URL for a picture the API named, if it named one.
    fn picture(&self, url: &Option<String>) -> Option<String> {
        url.as_deref().filter(|u| !u.is_empty()).map(|u| self.client.absolute(u))
    }

    fn channel_by_id(&self, id: &str) -> Option<&Channel> {
        self.servers.iter().flat_map(|s| s.channels.iter()).find(|c| c.id == id)
    }


    pub(super) fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.leave_voice(cx);
        let client = self.client.clone();
        cx.background_executor().spawn(async move { client.logout() }).detach();
        let mut saved = crate::api::store::load();
        saved.token = None;
        crate::api::store::save(&saved);
        cx.emit(ShellEvent::SignedOut);
    }

    // ---------------------------------------------------------------- rendering






    fn reveal(&mut self, id: String, cx: &mut Context<Self>) {
        self.revealed.insert(id.clone());
        let open = self.channel_id.as_ref().and_then(|c| self.messages.get(c));
        if let Some(ix) = open.and_then(|list| list.iter().position(|m| m.id == id)) {
            self.list.splice(ix..ix + 1, 1);
        }
        cx.notify();
    }

}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}


fn strings(value: Option<&Value>) -> HashSet<String> {
    value
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

/// Whether a message names this account (@name, @everyone, @here), read the same way the body is drawn.
fn mentions(text: &str, username: &str) -> bool {
    crate::markdown::inline(text, username)
        .spans
        .iter()
        .any(|(_, span)| matches!(span, crate::markdown::Span::Mention { me: true }))
}









