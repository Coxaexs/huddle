//! The parts of Hoffle's wire types (lib/protocol.ts, lib/servers.ts, app/api/messages) this client reads.
//! Every field is defaulted so a newer server that adds or drops one does not break parsing.

use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct User {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub avatar: String,
    pub avatar_url: Option<String>,
    pub color: String,
    /// The reactions in this account's message toolbar.
    pub quick_reactions: Vec<String>,
    /// A Hoffle-wide admin: every permission in every server.
    pub is_admin: bool,
    pub custom_status: Option<serde_json::Value>,
    /// Only on your own account.
    pub email: Option<String>,
    /// "Skip for now" on the add-an-email prompt (components/email-prompt.tsx).
    pub email_prompt_skipped: bool,
    /// Joined with just a name (components/guest-banner.tsx).
    pub is_guest: bool,
    /// What they are doing (playing…), set by hand or detected.
    pub activity: Option<serde_json::Value>,
    pub lastfm_username: Option<String>,
    /// Features hidden on this account (Appearance → Extras → Features).
    pub disabled_modules: Vec<String>,
    /// Your own cosmetics (nameplate, avatar frame, name style): shown on your footer card.
    pub nameplate: String,
    pub avatar_frame: String,
    pub profile_style: Option<serde_json::Value>,
    /// "simple" or "full" (users.ui_mode): which interface this account uses.
    pub ui_mode: Option<String>,
    /// The site lets this account make invites wherever it is (user.canInvite).
    pub can_invite: bool,
    pub pronouns: String,
    pub tagline: String,
    pub bio: String,
    pub banner_url: Option<String>,
    pub created_at: String,
    /// Up to four ids from PRIDE_BADGES, public on the profile.
    pub pride_badges: Vec<String>,
    pub social_links: Vec<SocialLink>,
}

/// lib/users.ts PRIDE_BADGES: id, label, short label, flag stripes top to bottom.
pub const PRIDE_BADGES: [(&str, &str, &str, &[&str]); 9] = [
    ("trans", "Transgender", "TRANS", &["#5bcffa", "#f5abb9", "#ffffff"]),
    ("pride", "LGBTQ+ Pride", "PRIDE", &["#e40303", "#ff8c00", "#ffed00", "#008026", "#24408e", "#732982"]),
    ("nonbinary", "Nonbinary", "ENBY", &["#fff430", "#ffffff", "#9c59d1", "#2d2d2d"]),
    ("bisexual", "Bisexual", "BI", &["#d60270", "#9b4f96", "#0038a8"]),
    ("lesbian", "Lesbian", "LESBIAN", &["#d52d00", "#ff9a56", "#ffffff", "#d362a4", "#a30262"]),
    ("gay", "Gay", "GAY", &["#078d70", "#98e8c1", "#ffffff", "#7bade2", "#3d1a78"]),
    ("pansexual", "Pansexual", "PAN", &["#ff218c", "#ffd800", "#21b1ff"]),
    ("asexual", "Asexual", "ACE", &["#2d2d2d", "#a3a3a3", "#ffffff", "#800080"]),
    ("intersex", "Intersex", "INTERSEX", &["#ffd800", "#7902aa"]),
];

impl User {
    pub fn name(&self) -> &str {
        if self.display_name.is_empty() { &self.username } else { &self.display_name }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub icon_url: Option<String>,
    pub banner_url: Option<String>,
    pub is_public: bool,
    pub channels: Vec<Channel>,
    pub categories: Vec<Category>,
    pub owner_id: Option<String>,
    pub everyone_permissions: u64,
    pub roles: Vec<Role>,
    /// Modules switched off for this server (their commands leave the / menu).
    pub disabled_modules: Vec<String>,
    /// False when this server uses another bot's player.
    pub music_bot: Option<bool>,
    /// The server's own invite code, when it has one.
    pub vanity_code: Option<String>,
    /// Shown in the public directory.
    pub description: Option<String>,
    /// Open channels readable at hoffle.online/s/….
    pub web_public: bool,
    /// Raid Lockdown: invite and directory joins paused.
    pub raid_mode: bool,
    /// 0 none, 1 low, 2 medium, 3 high.
    pub verification_level: i64,
    /// When the server was made (profile card: "Est. …").
    pub created_at: String,
    /// Public directory category (DISCOVER_CATEGORIES); empty means community.
    pub discover_category: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub permissions: u64,
    pub color: String,
    pub position: i64,
    /// An emoji, or an image URL (lib/role-icon.ts).
    pub icon: Option<String>,
    /// Offered on the welcome screen / Pick your roles (lib/role-picker.ts).
    pub pick: Option<RolePickInfo>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RolePickInfo {
    pub emoji: String,
    pub note: String,
    pub order: i64,
}

/// lib/permissions.ts flags this client checks.
pub mod permission {
    pub const ADMINISTRATOR: u64 = 1 << 0;
    pub const CREATE_INVITES: u64 = 1 << 8;
    pub const MANAGE_MESSAGES: u64 = 1 << 21;
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Channel {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub kind: String,
    pub topic: String,
    pub position: i64,
    pub category_id: Option<String>,
    pub private: bool,
    /// Voice rooms: the most each speaker sends, in bits per second.
    pub bitrate: Option<u64>,
    pub nsfw: bool,
    pub slowmode: Option<i64>,
    pub soundboard: Option<bool>,
    pub rtc_region: Option<String>,
    /// A forum's tags (lib/forum-tags.ts): `{id, name, emoji?, moderated?}`.
    pub forum_tags: Vec<serde_json::Value>,
}

impl Channel {
    /// Rooms you join rather than read. Everything else opens as a conversation.
    pub fn is_voice(&self) -> bool {
        matches!(self.kind.as_str(), "voice" | "stage")
    }
    /// Kinds whose page is not a message list (forums, boards, docs…): shown, but opened in the web app.
    pub fn is_text(&self) -> bool {
        matches!(self.kind.as_str(), "text" | "announcement" | "" )
    }
    /// The Lucide icon the web uses for this kind (app/components/chat/channel-kind.tsx).
    pub fn icon(&self) -> &'static str {
        match self.kind.as_str() {
            "announcement" => "radio",
            "forum" => "message-square",
            "voice" => "volume-2",
            "stage" => "users",
            _ => "hash",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub position: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Message {
    pub id: String,
    /// A bot's link under the message ("Open on 5e.tools ↗"), and what its button says.
    pub link: Option<String>,
    pub action_label: Option<String>,
    pub channel_id: Option<String>,
    pub user_id: Option<String>,
    pub author: String,
    pub avatar: String,
    pub avatar_url: Option<String>,
    pub color: String,
    pub text: String,
    pub bot: bool,
    pub created_at: String,
    pub image: Option<String>,
    pub images: Vec<String>,
    pub files: Vec<FileRef>,
    pub kind: Option<String>,
    pub edited_at: Option<String>,
    pub reply_preview: Option<ReplyPreview>,
    /// The message this one answers.
    pub reply_to: Option<String>,
    pub reactions: Vec<Reaction>,
    pub thread_id: Option<String>,
    pub thread_count: Option<u32>,
    pub command_text: Option<String>,
    pub command_by: Option<String>,
    /// On a bot-styled post: who sent it (they may delete it).
    pub sender_id: Option<String>,
    pub payload: Option<serde_json::Value>,
    /// A voice message's sound file.
    pub audio: Option<String>,
    /// Descriptions of its pictures, by picture URL (`/hangout/api/uploads/<key>`).
    pub image_alts: std::collections::HashMap<String, String>,
    pub pinned: bool,
    /// DMs: "decrypted" or "undecryptable" once the end-to-end text was opened (not sent by the server).
    pub e2ee: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileRef {
    pub url: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplyPreview {
    pub author: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Reaction {
    pub emoji: String,
    pub count: u32,
    pub mine: bool,
    /// Who reacted, for the reaction viewer.
    pub users: Vec<User>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceParticipant {
    pub id: String,
    pub connection_id: String,
    pub display_name: String,
    pub username: String,
    pub avatar: String,
    pub avatar_url: Option<String>,
    pub color: String,
    pub muted: bool,
    pub deafened: bool,
    pub bot: bool,
    /// The recorder service's seat (it is left out of who gets recorded).
    pub recorder: bool,
    /// Hub-clock ms the seat was taken.
    pub joined_at: f64,
    pub screen_stream_id: Option<String>,
    pub camera_stream_id: Option<String>,
    /// "Speak important", muted for everyone by a moderator, and Priority Speaker (on, and allowed).
    pub important: bool,
    pub server_muted: bool,
    pub priority_speaker: bool,
    pub priority_allowed: bool,
    /// Set by the hub in stage rooms: false for the audience, whose camera and screen are not shown.
    pub speak_allowed: Option<bool>,
    /// Connection ids tuned in to this seat's screen share.
    pub screen_viewers: Vec<String>,
}

impl VoiceParticipant {
    pub fn name(&self) -> &str {
        if self.display_name.is_empty() { &self.username } else { &self.display_name }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessagePage {
    pub messages: Vec<Message>,
    pub has_more: bool,
}


/// A message's time the way the browser shows it (formatClientTime, `hour: "numeric"`): "1:45 PM"
/// in en-US, "13:45" (and "2:28", no leading zero) in the 24-hour locales.
pub fn client_time(value: &str) -> String {
    let Some(t) = parse_time(value) else { return String::new() };
    let local = t.with_timezone(&chrono::Local);
    if twelve_hour() { local.format("%-I:%M %p").to_string() } else { local.format("%-H:%M").to_string() }
}

fn twelve_hour() -> bool {
    use std::sync::OnceLock;
    static TWELVE: OnceLock<bool> = OnceLock::new();
    *TWELVE.get_or_init(|| {
        let locale = std::env::var("HOFFLE_LOCALE").ok().or_else(sys_locale::get_locale).unwrap_or_default().replace('_', "-");
        ["en-US", "en-CA", "en-AU", "en-NZ", "en-IN", "en-PH"].iter().any(|l| locale.starts_with(l)) || locale == "en"
    })
}

/// toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" [, year] }) in the
/// system's locale, for the languages Hoffle ships.
pub fn long_date(when: &chrono::DateTime<chrono::Local>, with_year: bool) -> String {
    let locale = std::env::var("HOFFLE_LOCALE").ok().or_else(sys_locale::get_locale).unwrap_or_default().replace('_', "-");
    let base = locale.split('-').next().unwrap_or("en").to_string();
    let (chrono_locale, pattern, year_pattern) = match base.as_str() {
        "tr" => (chrono::Locale::tr_TR, "%-d %B %A", "%-d %B %Y %A"),
        "de" => (chrono::Locale::de_DE, "%A, %-d. %B", "%A, %-d. %B %Y"),
        "fr" => (chrono::Locale::fr_FR, "%A %-d %B", "%A %-d %B %Y"),
        "es" => (chrono::Locale::es_ES, "%A, %-d de %B", "%A, %-d de %B de %Y"),
        "pt" => (chrono::Locale::pt_BR, "%A, %-d de %B", "%A, %-d de %B de %Y"),
        "nl" => (chrono::Locale::nl_NL, "%A %-d %B", "%A %-d %B %Y"),
        _ => (chrono::Locale::en_US, "%A, %B %-d", "%A, %B %-d, %Y"),
    };
    when.format_localized(if with_year { year_pattern } else { pattern }, chrono_locale).to_string()
}

pub fn parse_time(value: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value).ok().map(|t| t.with_timezone(&chrono::Utc))
}


#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Member {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub nickname: Option<String>,
    pub avatar: String,
    pub avatar_url: Option<String>,
    pub server_avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub color: String,
    pub status: String,
    pub custom_status: Option<serde_json::Value>,
    pub tagline: String,
    pub nameplate: String,
    pub avatar_frame: String,
    pub social_links: Vec<SocialLink>,
    pub profile_style: Option<serde_json::Value>,
    pub last_seen_at: String,
    /// Role ids by server id.
    pub role_ids: serde_json::Value,
    pub bio: String,
    pub pronouns: Option<String>,
    pub created_at: String,
    pub is_admin: bool,
    pub global_name: Option<String>,
    /// Art and a glow around the profile card (ProfileFrameArt).
    pub profile_frame: Option<String>,
    /// An effect playing over the profile card (ProfileEffect).
    pub profile_effect: Option<String>,
    pub pride_badges: Vec<String>,
    /// What they share: a game or app, and a song (profile card).
    pub activity: Option<serde_json::Value>,
    pub spotify_activity: Option<serde_json::Value>,
    /// The invite they came in with, when known (server settings → Members).
    pub joined_via: Option<JoinedVia>,
    /// When their timeout here ends (ISO), if they have one.
    pub timeout_until: Option<String>,
    /// Up to five achievements they pinned to their profile.
    pub achievement_showcase: Vec<String>,
    /// A Hoffle admin let them make invites anywhere.
    pub can_invite: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JoinedVia {
    pub code: String,
    pub creator_username: Option<String>,
    pub creator_name: Option<String>,
}

impl Member {
    pub fn name(&self) -> &str {
        self.nickname.as_deref().filter(|n| !n.is_empty()).unwrap_or(if self.display_name.is_empty() { &self.username } else { &self.display_name })
    }
    pub fn picture(&self) -> Option<&str> {
        self.server_avatar_url.as_deref().or(self.avatar_url.as_deref()).filter(|u| !u.is_empty())
    }
    /// The second line under an online member: their custom status text.
    pub fn status_text(&self) -> Option<String> {
        match &self.custom_status {
            Some(serde_json::Value::String(s)) if !s.is_empty() => Some(s.clone()),
            Some(serde_json::Value::Object(o)) => o.get("text").and_then(|t| t.as_str()).filter(|t| !t.is_empty()).map(str::to_string),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DmConversation {
    pub channel_id: String,
    pub user: User,
    pub last_message: String,
    pub last_at: String,
    pub hidden: bool,
    pub pinned: bool,
    /// Group DMs: `user` then stands for the group (its id is the channel's).
    pub group: Option<DmGroup>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SocialLink {
    pub platform: String,
    pub url: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DmGroup {
    pub name: String,
    pub owner_id: Option<String>,
    pub members: Vec<User>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ReadState {
    pub unread: bool,
    pub count: u32,
    pub mentions: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Friend {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub avatar: String,
    pub avatar_url: Option<String>,
    pub color: String,
    pub custom_status: Option<serde_json::Value>,
    /// What they share: a game or app ({kind, name, details, startedAt, updatedAt, manual}) and a song.
    pub activity: Option<serde_json::Value>,
    pub spotify_activity: Option<serde_json::Value>,
}

impl Friend {
    pub fn name(&self) -> &str {
        if self.display_name.is_empty() { &self.username } else { &self.display_name }
    }
    pub fn status_text(&self) -> Option<String> {
        match &self.custom_status {
            Some(serde_json::Value::String(s)) if !s.is_empty() => Some(s.clone()),
            Some(serde_json::Value::Object(o)) => o.get("text").and_then(|t| t.as_str()).filter(|t| !t.is_empty()).map(str::to_string),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FriendsData {
    pub friends: Vec<Friend>,
    pub incoming: Vec<Friend>,
    pub outgoing: Vec<Friend>,
    pub blocked: Vec<Friend>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Emoji {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mutuals {
    pub servers: Vec<MutualServer>,
    pub friends: Vec<User>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MutualServer {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub icon_url: Option<String>,
    pub color: String,
}
