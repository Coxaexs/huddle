/**
 * Schema for the Huddle D1 database.
 *
 * Migrations run on demand (once per worker isolate) rather than through a
 * separate migration step, because the production database is a local
 * `wrangler dev --persist-to state` SQLite file that nobody deploys against.
 * Every statement here must therefore stay idempotent.
 */

import { migrateProfileImages } from "./profile-media";
import { generateBotToken } from "./bot-token";

export const DEFAULT_SERVER_ID = "hangout";

/**
 * Schema version, bumped whenever a structural change is made. Persisted in
 * the `meta` table under `schema_version` so the running database always
 * reports which version its schema matches. All statements in `migrate()` stay
 * idempotent, so applying an older version to a newer DB is a no-op.
 */
export const SCHEMA_VERSION = 38;

/**
 * DM conversations live in the channels table so messages, pins and deletes all
 * work the same way. `server_id` is NOT NULL from the first schema and SQLite
 * cannot drop that, so DM channels carry this sentinel instead of a real server
 * and every server listing filters it out.
 */
export const DM_SERVER_ID = "dm";

/** Channels the original hardcoded UI shipped with, recreated as real rows. */
const SEED_CHANNELS: Array<{
  id: string;
  name: string;
  kind: "text" | "voice";
  topic: string;
}> = [
  {
    id: "general",
    name: "general",
    kind: "text",
    topic: "Plans, chaos, and whatever else",
  },
  { id: "game-night", name: "game-night", kind: "text", topic: "" },
  { id: "memes", name: "memes", kind: "text", topic: "" },
  { id: "kitchen-table", name: "Kitchen Table", kind: "voice", topic: "" },
  { id: "afk-sofa", name: "AFK Sofa", kind: "voice", topic: "" },
];

let migrated: Promise<void> | null = null;

/** Runs the schema migration once per isolate. */
export function ensureSchema(db: D1Database): Promise<void> {
  if (!migrated) {
    migrated = migrate(db).catch((error) => {
      // Let the next request retry instead of poisoning the isolate.
      migrated = null;
      throw error;
    });
  }
  return migrated;
}

async function columnNames(db: D1Database, table: string): Promise<Set<string>> {
  const columns = await db.prepare(`PRAGMA table_info(${table})`).all();
  return new Set(
    ((columns.results || []) as Array<{ name: string }>).map((c) => c.name),
  );
}

async function migrate(db: D1Database): Promise<void> {
  await db.batch([
    db.prepare(`CREATE TABLE IF NOT EXISTS messages (
        id TEXT PRIMARY KEY,
        channel TEXT NOT NULL,
        author TEXT NOT NULL,
        avatar TEXT NOT NULL,
        color TEXT NOT NULL,
        content TEXT NOT NULL,
        attachment_key TEXT,
        is_bot INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS messages_channel_time_idx ON messages(channel, created_at)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS users (
        id TEXT PRIMARY KEY,
        username TEXT NOT NULL,
        username_lower TEXT NOT NULL UNIQUE,
        display_name TEXT NOT NULL,
        password_hash TEXT NOT NULL,
        avatar TEXT NOT NULL,
        color TEXT NOT NULL,
        is_admin INTEGER NOT NULL DEFAULT 0,
        can_invite INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        last_seen_at TEXT NOT NULL
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS sessions (
        token_hash TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        created_at TEXT NOT NULL,
        expires_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS sessions_user_idx ON sessions(user_id)",
    ),
    // Fixed-window counters for login/signup throttling. One row per bucket per
    // window; `lib/rate-limit.ts` prunes expired rows opportunistically.
    db.prepare(`CREATE TABLE IF NOT EXISTS rate_limits (
        key TEXT PRIMARY KEY,
        window_start INTEGER NOT NULL,
        count INTEGER NOT NULL DEFAULT 0
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS rate_limits_window_idx ON rate_limits(window_start)",
    ),
    // One row per /ask answer, so its limits can be a true rolling window
    // (fixed windows let 3/min become 6 in a few seconds across a boundary).
    db.prepare(`CREATE TABLE IF NOT EXISTS ai_usage (
        user_id TEXT NOT NULL,
        at INTEGER NOT NULL
      )`),
    db.prepare("CREATE INDEX IF NOT EXISTS ai_usage_user_idx ON ai_usage(user_id, at)"),
    db.prepare("CREATE INDEX IF NOT EXISTS ai_usage_at_idx ON ai_usage(at)"),
    // Per-server automod rules. `config` is a JSON blob whose shape depends on
    // `kind`; lib/automod.ts is the only thing that reads it, and it validates
    // on the way out so a malformed row can never match anything.
    db.prepare(`CREATE TABLE IF NOT EXISTS automod_rules (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        kind TEXT NOT NULL,
        enabled INTEGER NOT NULL DEFAULT 1,
        action TEXT NOT NULL DEFAULT 'block',
        timeout_minutes INTEGER NOT NULL DEFAULT 0,
        config TEXT NOT NULL DEFAULT '{}',
        created_by TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS automod_rules_server_idx ON automod_rules(server_id)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS invites (
        code TEXT PRIMARY KEY,
        created_by TEXT,
        created_at TEXT NOT NULL,
        max_uses INTEGER NOT NULL DEFAULT 1,
        uses INTEGER NOT NULL DEFAULT 0,
        revoked INTEGER NOT NULL DEFAULT 0,
        note TEXT
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS servers (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        icon TEXT NOT NULL,
        color TEXT NOT NULL,
        created_by TEXT,
        created_at TEXT NOT NULL,
        position INTEGER NOT NULL DEFAULT 0
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS channels (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        kind TEXT NOT NULL DEFAULT 'text',
        topic TEXT NOT NULL DEFAULT '',
        position INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS channels_server_idx ON channels(server_id, kind, position)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS dm_members (
        channel_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        hidden_at TEXT,
        pinned_at TEXT,
        PRIMARY KEY (channel_id, user_id)
      )`),
    // Real server membership. Before this table everyone was implicitly in every
    // server; now a server only shows to people who actually belong to it.
    db.prepare(`CREATE TABLE IF NOT EXISTS server_members (
        server_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        joined_at TEXT NOT NULL,
        invite_code TEXT,
        PRIMARY KEY (server_id, user_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS server_members_user_idx ON server_members(user_id)",
    ),
    // Per-member server ordering for the rail. Each user can drag servers into
    // their own order; absent rows fall back to the global servers.position.
    db.prepare(`CREATE TABLE IF NOT EXISTS server_member_positions (
        server_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        position INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (server_id, user_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS server_member_positions_user_idx ON server_member_positions(user_id, position)",
    ),
    // Bytes one account has uploaded per UTC day (lib/upload-quota.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS upload_usage (
        user_id TEXT NOT NULL,
        day TEXT NOT NULL,
        bytes INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (user_id, day)
      )`),
    // Tiny key/value store for one-off migration flags.
    db.prepare(`CREATE TABLE IF NOT EXISTS meta (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS dm_members_user_idx ON dm_members(user_id)",
    ),
    // Friends system (pending requests, accepted friends, blocked users)
    db.prepare(`CREATE TABLE IF NOT EXISTS friendships (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        friend_id TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'pending',
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE(user_id, friend_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS friendships_user_idx ON friendships(user_id, status)",
    ),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS friendships_friend_idx ON friendships(friend_id, status)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS voice_prefs (
        user_id TEXT NOT NULL,
        target_id TEXT NOT NULL,
        volume INTEGER NOT NULL DEFAULT 100,
        muted INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (user_id, target_id)
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS server_mutes (
        target_id TEXT PRIMARY KEY,
        muted_by TEXT,
        created_at TEXT NOT NULL
      )`),
    // Welcome screen: rules (and an optional intro form) shown to people who
    // join a server after the owner switched it on.
    db.prepare(`CREATE TABLE IF NOT EXISTS server_welcome (
        server_id TEXT PRIMARY KEY,
        enabled INTEGER NOT NULL DEFAULT 0,
        enabled_at TEXT,
        rules TEXT NOT NULL DEFAULT '',
        fields TEXT NOT NULL DEFAULT '[]',
        updated_at TEXT NOT NULL
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS server_welcome_answers (
        server_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        answers TEXT NOT NULL DEFAULT '{}',
        accepted_at TEXT NOT NULL,
        PRIMARY KEY (server_id, user_id)
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS channel_reads (
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        read_at TEXT NOT NULL,
        PRIMARY KEY (user_id, channel_id)
      )`),
    // Discord-style roles: a permission bitmask (see lib/permissions.ts) plus a
    // colour that paints member names. `position` orders them; the highest one a
    // member holds wins their name colour.
    db.prepare(`CREATE TABLE IF NOT EXISTS roles (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        color TEXT NOT NULL DEFAULT '#99aab5',
        permissions INTEGER NOT NULL DEFAULT 0,
        position INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS roles_server_idx ON roles(server_id, position)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS member_roles (
        server_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        role_id TEXT NOT NULL,
        PRIMARY KEY (server_id, user_id, role_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS member_roles_user_idx ON member_roles(server_id, user_id)",
    ),
    // Per-channel permissions (lib/channel-permissions.ts): what @everyone
    // (target_id ''), a role or one member may or may not do in a channel.
    db.prepare(`CREATE TABLE IF NOT EXISTS channel_overwrites (
        channel_id TEXT NOT NULL,
        server_id TEXT NOT NULL,
        target_type TEXT NOT NULL,
        target_id TEXT NOT NULL DEFAULT '',
        allow INTEGER NOT NULL DEFAULT 0,
        deny INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (channel_id, target_type, target_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS channel_overwrites_server_idx ON channel_overwrites(server_id)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS bans (
        server_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        banned_by TEXT,
        created_at TEXT NOT NULL,
        PRIMARY KEY (server_id, user_id)
      )`),
    // Collapsible groups above channels. Channels point at one via category_id.
    db.prepare(`CREATE TABLE IF NOT EXISTS categories (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        position INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS categories_server_idx ON categories(server_id, position)",
    ),
    // Custom (uploaded) stickers, one row per sticker, grouped by server. The
    // image itself lives in R2 under `key`.
    db.prepare(`CREATE TABLE IF NOT EXISTS stickers (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        key TEXT NOT NULL,
        created_by TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS stickers_server_idx ON stickers(server_id, created_at)",
    ),
    // Emoji reactions: one row per (message, user, emoji).
    db.prepare(`CREATE TABLE IF NOT EXISTS reactions (
        message_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        emoji TEXT NOT NULL,
        created_at TEXT NOT NULL,
        PRIMARY KEY (message_id, user_id, emoji)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS reactions_message_idx ON reactions(message_id)",
    ),
    // Earlier versions of edited messages: one row per replaced text.
    db.prepare(`CREATE TABLE IF NOT EXISTS message_edits (
        id TEXT PRIMARY KEY,
        message_id TEXT NOT NULL,
        content TEXT NOT NULL,
        written_at TEXT NOT NULL,
        replaced_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS message_edits_message_idx ON message_edits(message_id, replaced_at)",
    ),
    // Scheduled events (game nights, sessions) and who is coming.
    db.prepare(`CREATE TABLE IF NOT EXISTS server_events (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        channel_id TEXT,
        title TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        starts_at TEXT NOT NULL,
        ends_at TEXT,
        created_by TEXT NOT NULL,
        created_at TEXT NOT NULL,
        reminded_at TEXT,
        started_at TEXT
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS server_events_server_idx ON server_events(server_id, starts_at)",
    ),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS server_events_starts_idx ON server_events(starts_at)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS event_rsvps (
        event_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        status TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (event_id, user_id)
      )`),
    // @mentions, written when a message names someone. Drives unread badges.
    db.prepare(`CREATE TABLE IF NOT EXISTS mentions (
        message_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        created_at TEXT NOT NULL,
        PRIMARY KEY (message_id, user_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS mentions_user_idx ON mentions(user_id, channel_id, created_at)",
    ),
    // Soundboard clips, short audio in R2 keyed by `key`, grouped by server.
    db.prepare(`CREATE TABLE IF NOT EXISTS sounds (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        emoji TEXT NOT NULL DEFAULT '🔊',
        key TEXT NOT NULL,
        created_by TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS sounds_server_idx ON sounds(server_id, created_at)",
    ),
    // Custom server emoji, written as :name: and rendered as the image.
    db.prepare(`CREATE TABLE IF NOT EXISTS emojis (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        key TEXT NOT NULL,
        created_by TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS emojis_server_idx ON emojis(server_id, name)",
    ),
    // Polls live beside the message that renders them.
    db.prepare(`CREATE TABLE IF NOT EXISTS polls (
        id TEXT PRIMARY KEY,
        message_id TEXT,
        channel_id TEXT NOT NULL,
        question TEXT NOT NULL,
        options TEXT NOT NULL,
        multi INTEGER NOT NULL DEFAULT 0,
        created_by TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS poll_votes (
        poll_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        choice INTEGER NOT NULL,
        PRIMARY KEY (poll_id, user_id, choice)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS poll_votes_poll_idx ON poll_votes(poll_id)",
    ),
    // Per-channel notification level: all | mentions | nothing, plus optional temporary mute.
    db.prepare(`CREATE TABLE IF NOT EXISTS channel_prefs (
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        level TEXT NOT NULL DEFAULT 'all',
        muted_until TEXT,
        PRIMARY KEY (user_id, channel_id)
      )`),
    // Cached link previews (title/description/image scraped from a page).
    // `data` is JSON, or empty when the page had nothing worth showing.
    db.prepare(`CREATE TABLE IF NOT EXISTS link_previews (
        url TEXT PRIMARY KEY,
        data TEXT,
        fetched_at TEXT NOT NULL
      )`),
    // A shared battlemap per voice channel. Tokens and paint strokes are JSON
    // blobs: moves fly over the socket and only land here when they settle.
    db.prepare(`CREATE TABLE IF NOT EXISTS battlemaps (
        id TEXT PRIMARY KEY,
        channel_id TEXT NOT NULL,
        name TEXT NOT NULL,
        image_key TEXT,
        grid INTEGER NOT NULL DEFAULT 20,
        rows INTEGER,
        tokens TEXT NOT NULL DEFAULT '[]',
        strokes TEXT NOT NULL DEFAULT '[]',
        active INTEGER NOT NULL DEFAULT 1,
        created_by TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS battlemaps_channel_idx ON battlemaps(channel_id, active)",
    ),
    // One shared activity surface per voice room. Each activity owns a bounded
    // JSON state; the optional secret keeps Draw & Guess prompts off viewers.
    // Conversation games (lib/games.ts): the public state rides in the
    // message payload; what players mustn't see yet (mines, hidden throws)
    // stays here, keyed by the game's message.
    // MSN contact list extras, one JSON blob per user: custom groups, who is
    // in which, and whose sign-ins shouldn't pop a toast (lib/msn-contacts.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS msn_contacts (
        user_id TEXT PRIMARY KEY,
        data TEXT NOT NULL DEFAULT '{}',
        updated_at TEXT NOT NULL
      )`),
    // Personal emoticons: a picture you type with your own shortcut, "(cat)".
    db.prepare(`CREATE TABLE IF NOT EXISTS user_emoticons (
        user_id TEXT NOT NULL,
        shortcut TEXT NOT NULL,
        upload_key TEXT NOT NULL,
        created_at TEXT NOT NULL,
        PRIMARY KEY (user_id, shortcut)
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS conversation_games (
        message_id TEXT PRIMARY KEY,
        secret TEXT NOT NULL DEFAULT '{}'
      )`),
    // Play together (lib/play-together.ts): invite cards for real games.
    db.prepare(`CREATE TABLE IF NOT EXISTS play_invites (
        message_id TEXT PRIMARY KEY,
        host_id TEXT NOT NULL,
        game TEXT NOT NULL,
        created_at TEXT NOT NULL,
        -- What the host's game mod last reported (GameParty JSON), and when (ms).
        -- Secret: only handed out, as a join plan, to people the host let in.
        party TEXT,
        party_at INTEGER
      )`),
    // A linked Steam account (lib/steam.ts). Private: never sent to others,
    // except as part of a join link the host allowed.
    db.prepare(`CREATE TABLE IF NOT EXISTS steam_links (
        user_id TEXT PRIMARY KEY,
        steam_id TEXT NOT NULL UNIQUE,
        persona TEXT NOT NULL DEFAULT '',
        linked_at TEXT NOT NULL
      )`),
    // One-time "Sign in through Steam" tickets, so linking works even when the
    // Steam page opens in a browser that isn't signed in to Hoffle.
    // Listen along (lib/listen-along.ts): who follows whose Spotify.
    db.prepare(`CREATE TABLE IF NOT EXISTS listen_along (
        listener_id TEXT PRIMARY KEY,
        host_id TEXT NOT NULL,
        since TEXT NOT NULL
      )`),
    // A shared Spotify Jam invite link per person (lib/listen-along.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS spotify_jams (
        user_id TEXT PRIMARY KEY,
        url TEXT NOT NULL,
        started_at TEXT NOT NULL
      )`),
    // Spotify track ids found by name (lib/spotify-search.ts); null = not found.
    db.prepare(`CREATE TABLE IF NOT EXISTS spotify_track_cache (
        query TEXT PRIMARY KEY,
        track_id TEXT,
        at INTEGER NOT NULL
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS steam_link_states (
        nonce TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        expires_at INTEGER NOT NULL
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS room_activities (
        channel_id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        state_json TEXT NOT NULL DEFAULT '{}',
        secret TEXT,
        created_by TEXT NOT NULL,
        created_by_name TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`),
    // Web push subscriptions, one row per browser/device a user has enabled.
    // The endpoint/auth/p256dh are what the server needs to send the push.
    db.prepare(`CREATE TABLE IF NOT EXISTS push_subscriptions (
        endpoint TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        p256dh TEXT NOT NULL,
        auth TEXT NOT NULL,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS push_subscriptions_user_idx ON push_subscriptions(user_id)",
    ),
    // A real moderation/audit trail, one row per notable server action.
    db.prepare(`CREATE TABLE IF NOT EXISTS audit_log (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        actor_id TEXT,
        actor_name TEXT NOT NULL,
        action TEXT NOT NULL,
        target_id TEXT,
        target_name TEXT,
        detail TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS audit_log_server_idx ON audit_log(server_id, created_at)",
    ),
    // Campaign presentation data is intentionally public-only. Private sheet
    // fields remain in the companion app and never enter recording payloads.
    db.prepare(`CREATE TABLE IF NOT EXISTS dnd_campaigns (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        created_by TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS dnd_campaigns_server_idx ON dnd_campaigns(server_id, name)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS campaign_characters (
        id TEXT PRIMARY KEY,
        campaign_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        character_name TEXT NOT NULL,
        portrait_key TEXT,
        artwork_key TEXT,
        class_name TEXT,
        level INTEGER,
        accent_color TEXT NOT NULL DEFAULT '#ffd67c',
        show_player_name INTEGER NOT NULL DEFAULT 0,
        public_card_json TEXT NOT NULL DEFAULT '{}',
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (campaign_id, user_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS campaign_characters_campaign_idx ON campaign_characters(campaign_id)",
    ),
    // Workers coordinate and audit recordings; media paths and large files are
    // deliberately absent. The host recorder owns those on local storage.
    db.prepare(`CREATE TABLE IF NOT EXISTS recording_sessions (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        controller_id TEXT NOT NULL,
        title TEXT NOT NULL,
        campaign_id TEXT,
        campaign_name TEXT,
        episode_number INTEGER,
        resolution TEXT NOT NULL DEFAULT '1920x1080',
        frame_rate INTEGER NOT NULL DEFAULT 30,
        theme TEXT NOT NULL DEFAULT 'tavern',
        separate_audio INTEGER NOT NULL DEFAULT 0,
        retention_days INTEGER NOT NULL DEFAULT 90,
        automatic_direction INTEGER NOT NULL DEFAULT 1,
        locked_speaker_id TEXT,
        scene TEXT NOT NULL DEFAULT 'party',
        status TEXT NOT NULL DEFAULT 'awaiting-consent',
        started_at TEXT,
        active_since_at TEXT,
        paused_at TEXT,
        stopped_at TEXT,
        accumulated_ms INTEGER NOT NULL DEFAULT 0,
        estimated_bytes INTEGER NOT NULL DEFAULT 0,
        disk_free_bytes INTEGER,
        recorder_last_seen_at TEXT,
        error TEXT,
        deleted_at TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS recording_sessions_channel_idx ON recording_sessions(channel_id, created_at)",
    ),
    db.prepare(
      `CREATE UNIQUE INDEX IF NOT EXISTS recording_sessions_one_active_idx
         ON recording_sessions(channel_id)
       WHERE status IN ('awaiting-consent','countdown','recording','paused','finalizing')`,
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS recording_participants (
        session_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        display_name TEXT NOT NULL,
        required INTEGER NOT NULL DEFAULT 1,
        decision TEXT NOT NULL DEFAULT 'pending',
        decided_at TEXT,
        joined_at TEXT,
        left_at TEXT,
        PRIMARY KEY (session_id, user_id)
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS recording_participants_session_idx ON recording_participants(session_id)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS recording_events (
        id TEXT PRIMARY KEY,
        session_id TEXT NOT NULL,
        kind TEXT NOT NULL,
        actor_id TEXT,
        at_ms INTEGER NOT NULL DEFAULT 0,
        payload_json TEXT NOT NULL DEFAULT '{}',
        automatic INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS recording_events_timeline_idx ON recording_events(session_id, at_ms, created_at)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS recording_dice_events (
        id TEXT PRIMARY KEY,
        session_id TEXT NOT NULL,
        roller_id TEXT NOT NULL,
        expression TEXT NOT NULL,
        rolls_json TEXT NOT NULL,
        modifier INTEGER NOT NULL DEFAULT 0,
        total INTEGER NOT NULL,
        roll_type TEXT NOT NULL DEFAULT 'normal',
        animation_seed TEXT NOT NULL,
        at_ms INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS recording_dice_timeline_idx ON recording_dice_events(session_id, at_ms, created_at)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS recording_outputs (
        id TEXT PRIMARY KEY,
        session_id TEXT NOT NULL,
        kind TEXT NOT NULL,
        filename TEXT NOT NULL,
        content_type TEXT NOT NULL,
        bytes INTEGER NOT NULL DEFAULT 0,
        checksum TEXT,
        completed_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS recording_outputs_session_idx ON recording_outputs(session_id)",
    ),
    // A video of a recording anyone with the link may watch (/video/<token>).
    db.prepare(`CREATE TABLE IF NOT EXISTS recording_shares (
        token TEXT PRIMARY KEY,
        session_id TEXT NOT NULL,
        filename TEXT NOT NULL,
        title TEXT NOT NULL,
        created_by TEXT NOT NULL,
        created_at TEXT NOT NULL,
        revoked_at TEXT
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS recording_shares_session_idx ON recording_shares(session_id)",
    ),
    db.prepare(`CREATE TABLE IF NOT EXISTS recorder_diagnostics (
        id TEXT PRIMARY KEY,
        session_id TEXT NOT NULL,
        level TEXT NOT NULL,
        code TEXT NOT NULL,
        message TEXT NOT NULL,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS recorder_diagnostics_session_idx ON recorder_diagnostics(session_id, created_at)",
    ),
    // Bots and integrations added to servers
    // Voice room activities a bot offers, and the one-time tickets into them (lib/bot-activities.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS bot_activities (
        application_id TEXT NOT NULL,
        name TEXT NOT NULL,
        title TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        icon TEXT NOT NULL DEFAULT '🎮',
        url TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (application_id, name)
      )`),
    // The right-click menu a bot shows on its messages (lib/bot-menus.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS bot_menus (
        application_id TEXT PRIMARY KEY,
        items TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS bot_activity_tickets (
        ticket_hash TEXT PRIMARY KEY,
        application_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        expires_at INTEGER NOT NULL
      )`),
    // Content taken down under a legal order (lib/takedowns.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS takedowns (
        id TEXT PRIMARY KEY,
        link TEXT NOT NULL,
        message_id TEXT,
        message_hidden INTEGER NOT NULL DEFAULT 0,
        file_keys TEXT NOT NULL DEFAULT '[]',
        channel_id TEXT,
        server_id TEXT,
        author TEXT,
        source TEXT NOT NULL,
        source_detail TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT 'down',
        created_at TEXT NOT NULL,
        resolved_at TEXT,
        resolved_by TEXT
      )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS blocked_uploads (
        key TEXT NOT NULL,
        takedown_id TEXT NOT NULL,
        created_at TEXT NOT NULL,
        PRIMARY KEY (key, takedown_id)
      )`),
    // Bots made in the Developer Portal (lib/applications.ts). Each server one
    // joined is a server_bots row with application_id set.
    db.prepare(`CREATE TABLE IF NOT EXISTS applications (
        id TEXT PRIMARY KEY,
        owner_id TEXT NOT NULL,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        avatar TEXT NOT NULL DEFAULT '🤖',
        token_hash TEXT NOT NULL UNIQUE,
        public INTEGER NOT NULL DEFAULT 1,
        intents INTEGER NOT NULL DEFAULT 0,
        kind TEXT NOT NULL DEFAULT 'custom',
        disabled_at TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare("CREATE INDEX IF NOT EXISTS applications_owner_idx ON applications(owner_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS server_bots (
        id TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        name TEXT NOT NULL,
        avatar TEXT NOT NULL DEFAULT '🤖',
        token TEXT NOT NULL UNIQUE,
        description TEXT NOT NULL DEFAULT '',
        kind TEXT NOT NULL DEFAULT 'custom',
        enabled INTEGER NOT NULL DEFAULT 1,
        created_by TEXT,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS server_bots_server_idx ON server_bots(server_id, enabled)",
    ),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS server_bots_token_idx ON server_bots(token)",
    ),
    // Custom user and community themes
    db.prepare(`CREATE TABLE IF NOT EXISTS custom_themes (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        base_theme TEXT NOT NULL DEFAULT 'cozy',
        colors TEXT NOT NULL,
        corners INTEGER NOT NULL DEFAULT 16,
        backdrop TEXT NOT NULL DEFAULT 'plain',
        custom_css TEXT NOT NULL DEFAULT '',
        created_by TEXT NOT NULL,
        creator_name TEXT NOT NULL DEFAULT '',
        creator_username TEXT NOT NULL DEFAULT '',
        is_public INTEGER NOT NULL DEFAULT 1,
        stars INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS custom_themes_public_idx ON custom_themes(is_public, created_at)",
    ),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS custom_themes_user_idx ON custom_themes(created_by)",
    ),
    // ---- Discord-compatible bot surface ----
    // Every object a bot can see needs a snowflake, because Discord libraries
    // parse ids as 64-bit integers. Allocated on first sight and kept here so
    // the id a bot was handed keeps resolving back to the same native row.
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_ids (
        snowflake TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        native_id TEXT NOT NULL,
        created_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE UNIQUE INDEX IF NOT EXISTS discord_ids_native_idx ON discord_ids(kind, native_id)",
    ),
    // Application commands registered by bots over /applications/{id}/commands.
    // `options` is the raw Discord option array, replayed verbatim to clients.
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_commands (
        id TEXT PRIMARY KEY,
        bot_id TEXT NOT NULL,
        server_id TEXT,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        type INTEGER NOT NULL DEFAULT 1,
        options TEXT NOT NULL DEFAULT '[]',
        default_member_permissions TEXT,
        dm_permission INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE UNIQUE INDEX IF NOT EXISTS discord_commands_scope_idx ON discord_commands(bot_id, server_id, name)",
    ),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS discord_commands_server_idx ON discord_commands(server_id)",
    ),
    // Live interactions. A bot has 3 seconds to acknowledge and 15 minutes to
    // edit, so the token outlives the request that created it and needs a home.
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_interactions (
        id TEXT PRIMARY KEY,
        token TEXT NOT NULL UNIQUE,
        bot_id TEXT NOT NULL,
        server_id TEXT,
        channel_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        command_name TEXT NOT NULL DEFAULT '',
        type INTEGER NOT NULL DEFAULT 2,
        state TEXT NOT NULL DEFAULT 'pending',
        response_message_id TEXT,
        created_at TEXT NOT NULL,
        expires_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS discord_interactions_expiry_idx ON discord_interactions(expires_at)",
    ),
  ]);

  // Columns added after the first release.
  const messageColumns = await columnNames(db, "messages");
  const messageMigrations: D1PreparedStatement[] = [];
  for (const [column, ddl] of [
    ["link", "ALTER TABLE messages ADD COLUMN link TEXT"],
    ["action_label", "ALTER TABLE messages ADD COLUMN action_label TEXT"],
    ["audio_url", "ALTER TABLE messages ADD COLUMN audio_url TEXT"],
    ["channel_id", "ALTER TABLE messages ADD COLUMN channel_id TEXT"],
    ["user_id", "ALTER TABLE messages ADD COLUMN user_id TEXT"],
    ["kind", "ALTER TABLE messages ADD COLUMN kind TEXT"],
    ["payload", "ALTER TABLE messages ADD COLUMN payload TEXT"],
    ["pinned_at", "ALTER TABLE messages ADD COLUMN pinned_at TEXT"],
    ["pinned_by", "ALTER TABLE messages ADD COLUMN pinned_by TEXT"],
    // Soft delete: open tabs need to be told to remove it, and a hard delete
    // would leave them showing a message that no longer exists.
    ["deleted_at", "ALTER TABLE messages ADD COLUMN deleted_at TEXT"],
    // The message this one is a reply to, and when it was last edited.
    ["reply_to", "ALTER TABLE messages ADD COLUMN reply_to TEXT"],
    ["edited_at", "ALTER TABLE messages ADD COLUMN edited_at TEXT"],
    // Extra attachment keys (JSON array). `attachment_key` stays as the first
    // one so older clients and existing rows keep working.
    ["attachments", "ALTER TABLE messages ADD COLUMN attachments TEXT"],
    // Thread replies carry the id of the message that started the thread;
    // channel history hides them so threads stay out of the main flow.
    ["thread_id", "ALTER TABLE messages ADD COLUMN thread_id TEXT"],
    // A bot reply to a slash command records the command it answers and the
    // display name of whoever ran it, so the original slash text need not be
    // kept as its own message.
    ["command_text", "ALTER TABLE messages ADD COLUMN command_text TEXT"],
    ["command_by", "ALTER TABLE messages ADD COLUMN command_by TEXT"],
    // Who actually sent a bot-styled post (a /roll card, a music answer). The
    // message shows the bot, but moderation and deletion need the person.
    ["sender_id", "ALTER TABLE messages ADD COLUMN sender_id TEXT"],
  ] as const) {
    if (!messageColumns.has(column)) messageMigrations.push(db.prepare(ddl));
  }
  if (messageMigrations.length) await db.batch(messageMigrations);
  await db
    .prepare(
      "CREATE INDEX IF NOT EXISTS messages_channel_id_time_idx ON messages(channel_id, created_at)",
    )
    .run();
  // Every channel load counts replies per thread root; without this it scans
  // the whole messages table.
  await db
    .prepare("CREATE INDEX IF NOT EXISTS messages_thread_idx ON messages(thread_id, created_at)")
    .run();

  // Self-hosted push: "webpush" rows are browser/UnifiedPush subscriptions,
  // "ntfy" rows are plain HTTP topics (ntfy, or any UnifiedPush endpoint).
  const pushColumns = await columnNames(db, "push_subscriptions");
  if (!pushColumns.has("kind")) {
    await db
      .prepare(
        "ALTER TABLE push_subscriptions ADD COLUMN kind TEXT NOT NULL DEFAULT 'webpush'",
      )
      .run();
  }

  const userColumns = await columnNames(db, "users");
  const userMigrations: D1PreparedStatement[] = [];
  for (const [column, ddl] of [
    ["avatar_url", "ALTER TABLE users ADD COLUMN avatar_url TEXT"],
    // Presence: online | idle | dnd | invisible, plus a free-text status.
    [
      "status",
      "ALTER TABLE users ADD COLUMN status TEXT NOT NULL DEFAULT 'online'",
    ],
    ["custom_status", "ALTER TABLE users ADD COLUMN custom_status TEXT"],
    // When the custom status clears itself (ms since epoch); null keeps it.
    ["custom_status_expires_at", "ALTER TABLE users ADD COLUMN custom_status_expires_at INTEGER"],
    ["bio", "ALTER TABLE users ADD COLUMN bio TEXT NOT NULL DEFAULT ''"],
    ["banner_url", "ALTER TABLE users ADD COLUMN banner_url TEXT"],
    ["pronouns", "ALTER TABLE users ADD COLUMN pronouns TEXT NOT NULL DEFAULT ''"],
    ["pride_badges", "ALTER TABLE users ADD COLUMN pride_badges TEXT NOT NULL DEFAULT '[]'"],
    ["spotify_activity", "ALTER TABLE users ADD COLUMN spotify_activity TEXT"],
    ["activity", "ALTER TABLE users ADD COLUMN activity TEXT"],
    ["lastfm_username", "ALTER TABLE users ADD COLUMN lastfm_username TEXT"],
    ["can_invite", "ALTER TABLE users ADD COLUMN can_invite INTEGER NOT NULL DEFAULT 0"],
    ["custom_css", "ALTER TABLE users ADD COLUMN custom_css TEXT"],
    ["custom_theme", "ALTER TABLE users ADD COLUMN custom_theme TEXT"],
    ["tagline", "ALTER TABLE users ADD COLUMN tagline TEXT NOT NULL DEFAULT ''"],
    ["social_links", "ALTER TABLE users ADD COLUMN social_links TEXT NOT NULL DEFAULT '[]'"],
    ["avatar_frame", "ALTER TABLE users ADD COLUMN avatar_frame TEXT NOT NULL DEFAULT 'none'"],
    ["profile_effect", "ALTER TABLE users ADD COLUMN profile_effect TEXT NOT NULL DEFAULT 'none'"],
    ["nameplate", "ALTER TABLE users ADD COLUMN nameplate TEXT NOT NULL DEFAULT 'none'"],
    ["profile_frame", "ALTER TABLE users ADD COLUMN profile_frame TEXT NOT NULL DEFAULT 'none'"],
    ["profile_style", "ALTER TABLE users ADD COLUMN profile_style TEXT NOT NULL DEFAULT '{}'"],
    // Set by an instance admin in /admin: the account cannot sign in or act.
    ["suspended_at", "ALTER TABLE users ADD COLUMN suspended_at TEXT"],
    ["quick_reactions", "ALTER TABLE users ADD COLUMN quick_reactions TEXT NOT NULL DEFAULT '[]'"],
    ["hidden_emojis", "ALTER TABLE users ADD COLUMN hidden_emojis TEXT NOT NULL DEFAULT '[]'"],
    // Optional recovery address (lower-cased), used for password resets.
    ["email", "ALTER TABLE users ADD COLUMN email TEXT"],
    // Set once someone clicks "Skip for now" on the add-an-email prompt.
    ["email_prompt_skipped", "ALTER TABLE users ADD COLUMN email_prompt_skipped INTEGER NOT NULL DEFAULT 0"],
    // How the account came to exist: "first" (the owner), "invite" or "open"
    // (open signup). NULL on accounts that predate the column.
    ["signup_source", "ALTER TABLE users ADD COLUMN signup_source TEXT"],
    // Salted hash of the address it signed up from, so an admin can see which
    // accounts came from the same place. The address itself is never stored.
    ["signup_ip_hash", "ALTER TABLE users ADD COLUMN signup_ip_hash TEXT"],
    ["disabled_modules", "ALTER TABLE users ADD COLUMN disabled_modules TEXT NOT NULL DEFAULT '[]'"],
    // Earned achievements the member pinned to their profile (JSON id list).
    ["achievement_showcase", "ALTER TABLE users ADD COLUMN achievement_showcase TEXT NOT NULL DEFAULT '[]'"],
    // Who may start a new conversation with this person (lib/dm-policy.ts).
    ["dm_policy", "ALTER TABLE users ADD COLUMN dm_policy TEXT NOT NULL DEFAULT 'everyone'"],
    // "simple" hides the extras (app/lib/ui-mode.ts). New accounts start there;
    // NULL is everyone from before the column, who keep the full interface.
    ["ui_mode", "ALTER TABLE users ADD COLUMN ui_mode TEXT"],
    // Where the panels sit and which widgets are pinned (lib/layout-prefs.ts).
    // NULL is the default layout.
    ["layout_prefs", "ALTER TABLE users ADD COLUMN layout_prefs TEXT"],
    // When this person said they are 18 or older, for AI features (lib/ai-age.ts).
    ["ai_adult_at", "ALTER TABLE users ADD COLUMN ai_adult_at TEXT"],
    // Quiet hours and keyword alerts (lib/notify-prefs.ts). NULL is neither.
    ["notify_prefs", "ALTER TABLE users ADD COLUMN notify_prefs TEXT"],
  ] as const) {
    if (!userColumns.has(column)) userMigrations.push(db.prepare(ddl));
  }
  if (userMigrations.length) await db.batch(userMigrations);

  // What Settings → Security shows for each signed-in device: the browser it
  // signed in from, the address, and when it was last used (updated at most
  // every ten minutes, see `currentUser`).
  const sessionColumns = await columnNames(db, "sessions");
  const sessionMigrations: D1PreparedStatement[] = [];
  for (const [column, ddl] of [
    ["user_agent", "ALTER TABLE sessions ADD COLUMN user_agent TEXT"],
    ["ip", "ALTER TABLE sessions ADD COLUMN ip TEXT"],
    ["last_used_at", "ALTER TABLE sessions ADD COLUMN last_used_at TEXT"],
  ] as const) {
    if (!sessionColumns.has(column)) sessionMigrations.push(db.prepare(ddl));
  }
  if (sessionMigrations.length) await db.batch(sessionMigrations);

  await db.batch([
    // One person may run several accounts on the same address, so not UNIQUE.
    db.prepare("DROP INDEX IF EXISTS users_email_idx"),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS users_signup_ip_idx ON users(signup_ip_hash) WHERE signup_ip_hash IS NOT NULL",
    ),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS users_email_lookup_idx ON users(email) WHERE email IS NOT NULL",
    ),
    // One-time password reset links; only the SHA-256 of the token is kept.
    db.prepare(`CREATE TABLE IF NOT EXISTS password_resets (
        token_hash TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        created_at TEXT NOT NULL,
        expires_at TEXT NOT NULL
      )`),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS password_resets_user_idx ON password_resets(user_id)",
    ),
    // An address waiting for its owner to type back the mailed code.
    db.prepare(`CREATE TABLE IF NOT EXISTS email_verifications (
        user_id TEXT PRIMARY KEY,
        email TEXT NOT NULL,
        code_hash TEXT NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        expires_at TEXT NOT NULL
      )`),
  ]);

  await db
    .prepare(`CREATE TABLE IF NOT EXISTS custom_themes (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        base_theme TEXT NOT NULL DEFAULT 'cozy',
        colors TEXT NOT NULL,
        corners INTEGER NOT NULL DEFAULT 16,
        backdrop TEXT NOT NULL DEFAULT 'plain',
        custom_css TEXT NOT NULL DEFAULT '',
        created_by TEXT NOT NULL,
        creator_name TEXT NOT NULL DEFAULT '',
        creator_username TEXT NOT NULL DEFAULT '',
        is_public INTEGER NOT NULL DEFAULT 1,
        stars INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`)
    .run();

  const channelColumns = await columnNames(db, "channels");
  if (!channelColumns.has("category_id")) {
    await db.prepare("ALTER TABLE channels ADD COLUMN category_id TEXT").run();
  }
  if (!channelColumns.has("slowmode")) {
    await db.prepare("ALTER TABLE channels ADD COLUMN slowmode INTEGER NOT NULL DEFAULT 0").run();
  }
  // Forum channels: the tags posts there can wear (lib/forum-tags.ts).
  if (!channelColumns.has("forum_tags")) {
    await db.prepare("ALTER TABLE channels ADD COLUMN forum_tags TEXT").run();
  }
  // Voice channels only; 0 means "the default" (see lib/voice-quality).
  if (!channelColumns.has("bitrate")) {
    await db.prepare("ALTER TABLE channels ADD COLUMN bitrate INTEGER NOT NULL DEFAULT 0").run();
  }
  // Voice rooms: whether the soundboard plays here (moderators can switch it off).
  if (!channelColumns.has("soundboard")) {
    await db.prepare("ALTER TABLE channels ADD COLUMN soundboard INTEGER NOT NULL DEFAULT 1").run();
  }
  // Voice rooms: preferred voice server region ("auto", "nl", "de").
  if (!channelColumns.has("rtc_region")) {
    await db.prepare("ALTER TABLE channels ADD COLUMN rtc_region TEXT NOT NULL DEFAULT 'auto'").run();
  }
  // Age-restricted: members confirm they are 18+ before the channel opens.
  if (!channelColumns.has("nsfw")) {
    await db.prepare("ALTER TABLE channels ADD COLUMN nsfw INTEGER NOT NULL DEFAULT 0").run();
  }

  // A role's icon beside member names: an emoji or an uploaded image path.
  const roleColumns = await columnNames(db, "roles");
  if (!roleColumns.has("icon")) {
    await db.prepare("ALTER TABLE roles ADD COLUMN icon TEXT").run();
  }
  // Roles members pick for themselves (lib/role-picker.ts). NULL order = not offered.
  if (!roleColumns.has("pick_order")) {
    await db.batch([
      db.prepare("ALTER TABLE roles ADD COLUMN pick_order INTEGER"),
      db.prepare("ALTER TABLE roles ADD COLUMN pick_emoji TEXT"),
      db.prepare("ALTER TABLE roles ADD COLUMN pick_note TEXT"),
    ]);
  }

  const pollColumns = await columnNames(db, "polls");
  if (!pollColumns.has("is_private")) {
    await db.prepare("ALTER TABLE polls ADD COLUMN is_private INTEGER NOT NULL DEFAULT 0").run();
  }
  if (!pollColumns.has("kind")) {
    await db.prepare("ALTER TABLE polls ADD COLUMN kind TEXT NOT NULL DEFAULT 'standard'").run();
  }
  if (!pollColumns.has("grid_json")) {
    await db.prepare("ALTER TABLE polls ADD COLUMN grid_json TEXT").run();
  }

  const serverColumns = await columnNames(db, "servers");
  const serverMigrations: D1PreparedStatement[] = [];
  for (const [column, ddl] of [
    ["icon_url", "ALTER TABLE servers ADD COLUMN icon_url TEXT"],
    ["banner_url", "ALTER TABLE servers ADD COLUMN banner_url TEXT"],
    ["is_public", "ALTER TABLE servers ADD COLUMN is_public INTEGER NOT NULL DEFAULT 0"],
    ["description", "ALTER TABLE servers ADD COLUMN description TEXT NOT NULL DEFAULT ''"],
    ["disabled_modules", "ALTER TABLE servers ADD COLUMN disabled_modules TEXT NOT NULL DEFAULT '[]'"],
    // Which home the Living Room is (lib/lounge-layouts.ts).
    ["lounge_layout", "ALTER TABLE servers ADD COLUMN lounge_layout TEXT NOT NULL DEFAULT 'classic'"],
    ["raid_mode", "ALTER TABLE servers ADD COLUMN raid_mode INTEGER NOT NULL DEFAULT 0"],
    // What an account needs before it may post here (lib/verification-level.ts).
    ["verification_level", "ALTER TABLE servers ADD COLUMN verification_level INTEGER NOT NULL DEFAULT 0"],
    // The server's custom invite code; an invites row with this code exists too.
    ["vanity_code", "ALTER TABLE servers ADD COLUMN vanity_code TEXT"],
    // What every member gets before any role: the @everyone permissions.
    ["everyone_permissions", "ALTER TABLE servers ADD COLUMN everyone_permissions INTEGER NOT NULL DEFAULT 0"],
    // Readable on the web at hoffle.online/s/... (lib/web-public.ts); off unless the owner turns it on.
    ["web_public", "ALTER TABLE servers ADD COLUMN web_public INTEGER NOT NULL DEFAULT 0"],
    // Public directory category for /discover (lib/server-templates.ts).
    ["discover_category", "ALTER TABLE servers ADD COLUMN discover_category TEXT NOT NULL DEFAULT 'community'"],
  ] as const) {
    if (!serverColumns.has(column)) serverMigrations.push(db.prepare(ddl));
  }
  if (serverMigrations.length) await db.batch(serverMigrations);
  if (!serverColumns.has("is_public")) {
    await db.prepare("UPDATE servers SET is_public = 1 WHERE id = ?").bind(DEFAULT_SERVER_ID).run();
  }

  // Invites can now target a specific server, so redeeming one joins you to it.
  const inviteColumns = await columnNames(db, "invites");
  if (!inviteColumns.has("server_id")) {
    await db.prepare("ALTER TABLE invites ADD COLUMN server_id TEXT").run();
  }
  // Account invites can pick the new member's starting theme and server.
  if (!inviteColumns.has("default_theme")) {
    await db.prepare("ALTER TABLE invites ADD COLUMN default_theme TEXT").run();
  }
  if (!inviteColumns.has("default_server_id")) {
    await db.prepare("ALTER TABLE invites ADD COLUMN default_server_id TEXT").run();
  }
  // A server invite can name the channel people land in when they join.
  if (!inviteColumns.has("channel_id")) {
    await db.prepare("ALTER TABLE invites ADD COLUMN channel_id TEXT").run();
  }

  const memberColumns = await columnNames(db, "server_members");
  if (!memberColumns.has("invite_code")) {
    await db
      .prepare("ALTER TABLE server_members ADD COLUMN invite_code TEXT")
      .run();
  }
  // Closing a DM hides it from your list (per person); messages stay.
  // Pinning keeps it pinned to the top of your DM list.
  const dmColumns = await columnNames(db, "dm_members");
  if (!dmColumns.has("hidden_at")) {
    await db.prepare("ALTER TABLE dm_members ADD COLUMN hidden_at TEXT").run();
  }
  if (!dmColumns.has("pinned_at")) {
    await db.prepare("ALTER TABLE dm_members ADD COLUMN pinned_at TEXT").run();
  }
  // Group DMs are DM channels with more than two seats; the flag keeps a group
  // that shrinks to two people from being mistaken for a 1:1 conversation.
  const channelFlags = await columnNames(db, "channels");
  if (!channelFlags.has("is_group")) {
    await db
      .prepare("ALTER TABLE channels ADD COLUMN is_group INTEGER NOT NULL DEFAULT 0")
      .run();
  }
  const prefColumns = await columnNames(db, "channel_prefs");
  if (!prefColumns.has("muted_until")) {
    await db.prepare("ALTER TABLE channel_prefs ADD COLUMN muted_until TEXT").run();
  }
  // Private notes you keep about other people (only you ever see yours).
  await db
    .prepare(`CREATE TABLE IF NOT EXISTS user_notes (
        owner_id TEXT NOT NULL,
        target_id TEXT NOT NULL,
        note TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (owner_id, target_id)
      )`)
    .run();
  // Server folders on the rail, per person: a JSON list of
  // { id, name, color, serverIds } in rail order.
  await db
    .prepare(`CREATE TABLE IF NOT EXISTS server_folders (
        user_id TEXT PRIMARY KEY,
        folders TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`)
    .run();
  // Per-server nicknames live on the membership row.
  if (!memberColumns.has("nickname")) {
    await db.prepare("ALTER TABLE server_members ADD COLUMN nickname TEXT").run();
  }
  // Timeouts: until this ISO time the member can read but not post, react or speak.
  if (!memberColumns.has("timeout_until")) {
    await db.prepare("ALTER TABLE server_members ADD COLUMN timeout_until TEXT").run();
  }
  // Per-server avatar, shown instead of the account picture in this server.
  if (!memberColumns.has("avatar_url")) {
    await db.prepare("ALTER TABLE server_members ADD COLUMN avatar_url TEXT").run();
  }

  // Feature and support requests submitted by users directly to Kiwi and Flo.
  await db
    .prepare(`CREATE TABLE IF NOT EXISTS user_requests (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        title TEXT NOT NULL,
        category TEXT NOT NULL DEFAULT 'feature',
        details TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'pending',
        response_note TEXT,
        updated_by TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )`)
    .run();
  await db
    .prepare("CREATE INDEX IF NOT EXISTS user_requests_user_idx ON user_requests(user_id)")
    .run();
  await db
    .prepare("CREATE INDEX IF NOT EXISTS user_requests_created_idx ON user_requests(created_at DESC)")
    .run();

  const recordingColumns = await columnNames(db, "recording_sessions");
  const recordingMigrations: D1PreparedStatement[] = [];
  for (const [column, ddl] of [
    [
      "active_since_at",
      "ALTER TABLE recording_sessions ADD COLUMN active_since_at TEXT",
    ],
    [
      "retention_days",
      "ALTER TABLE recording_sessions ADD COLUMN retention_days INTEGER NOT NULL DEFAULT 90",
    ],
    [
      "deleted_at",
      "ALTER TABLE recording_sessions ADD COLUMN deleted_at TEXT",
    ],
  ] as const) {
    if (!recordingColumns.has(column)) recordingMigrations.push(db.prepare(ddl));
  }
  if (recordingMigrations.length) await db.batch(recordingMigrations);

  // Fog-of-war rectangles, stored as a JSON blob alongside tokens/strokes.
  const battlemapColumns = await columnNames(db, "battlemaps");
  if (!battlemapColumns.has("fog")) {
    await db
      .prepare("ALTER TABLE battlemaps ADD COLUMN fog TEXT NOT NULL DEFAULT '[]'")
      .run();
  }
  if (!battlemapColumns.has("rows")) {
    await db
      .prepare("ALTER TABLE battlemaps ADD COLUMN rows INTEGER")
      .run();
  }
  // Combat or exploration, set by the GM (and what the call's music follows).
  if (!battlemapColumns.has("encounter")) {
    await db
      .prepare("ALTER TABLE battlemaps ADD COLUMN encounter TEXT NOT NULL DEFAULT 'exploration'")
      .run();
  }
  if (!battlemapColumns.has("hp_visibility")) {
    await db
      .prepare("ALTER TABLE battlemaps ADD COLUMN hp_visibility TEXT NOT NULL DEFAULT 'exact'")
      .run();
  }
  if (!battlemapColumns.has("areas")) {
    await db
      .prepare("ALTER TABLE battlemaps ADD COLUMN areas TEXT NOT NULL DEFAULT '[]'")
      .run();
  }
  if (!battlemapColumns.has("saved")) {
    await db
      .prepare("ALTER TABLE battlemaps ADD COLUMN saved INTEGER NOT NULL DEFAULT 0")
      .run();
  }

  // Blind DM rolls: server holds the real card so only DMs can fetch or reveal it.
  await db.batch([
    db.prepare(
      `CREATE TABLE IF NOT EXISTS blind_rolls (
        seed TEXT PRIMARY KEY,
        server_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        roller_id TEXT NOT NULL,
        card_json TEXT NOT NULL,
        created_at INTEGER NOT NULL
      )`,
    ),
    db.prepare("CREATE INDEX IF NOT EXISTS blind_rolls_server_idx ON blind_rolls(server_id, created_at)"),
    db.prepare(
      `CREATE TABLE IF NOT EXISTS dnd_party_state (
        server_id TEXT PRIMARY KEY,
        currency_json TEXT NOT NULL DEFAULT '{}',
        items_json TEXT NOT NULL DEFAULT '[]',
        quests_json TEXT NOT NULL DEFAULT '[]',
        updated_at INTEGER NOT NULL
      )`,
    ),
  ]);

  // Per-server D&D settings: rules edition for lookups, homebrew, and the
  // music a battlemap's combat and exploration switch to.
  await db
    .prepare(
      `CREATE TABLE IF NOT EXISTS server_dnd_settings (
        server_id TEXT PRIMARY KEY,
        edition TEXT NOT NULL DEFAULT '2014',
        homebrew_json TEXT,
        updated_at INTEGER NOT NULL
      )`,
    )
    .run();
  // A server's Minecraft server for the sidebar status and RCON (lib/game-server).
  await db
    .prepare(
      `CREATE TABLE IF NOT EXISTS server_game_servers (
        server_id TEXT PRIMARY KEY,
        host TEXT NOT NULL,
        port INTEGER NOT NULL DEFAULT 25565,
        rcon_port INTEGER,
        rcon_password TEXT,
        updated_at INTEGER NOT NULL
      )`,
    )
    .run();
  const dndColumns = await columnNames(db, "server_dnd_settings");
  for (const column of ["combat_music", "explore_music", "game_system", "gm_role_id"]) {
    if (!dndColumns.has(column)) {
      await db.prepare(`ALTER TABLE server_dnd_settings ADD COLUMN ${column} TEXT`).run();
    }
  }

  // Personal sound packs: a sound can be scoped to a server (shared) or to a
  // single user (their own pack). Existing rows are shared server sounds.
  const soundColumns = await columnNames(db, "sounds");
  if (!soundColumns.has("scope")) {
    await db
      .prepare("ALTER TABLE sounds ADD COLUMN scope TEXT NOT NULL DEFAULT 'server'")
      .run();
  }
  if (!soundColumns.has("owner_id")) {
    await db.prepare("ALTER TABLE sounds ADD COLUMN owner_id TEXT").run();
  }


  // Centralized tables (previously scattered across feature modules) + moderation reports
  await db.batch([
    db.prepare(`CREATE TABLE IF NOT EXISTS saved_messages (
      user_id TEXT NOT NULL,
      message_id TEXT NOT NULL,
      created_at TEXT NOT NULL,
      PRIMARY KEY (user_id, message_id)
    )`),
    // Announcement channels followed into other servers' channels (lib/channel-follows.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS channel_follows (
      source_channel_id TEXT NOT NULL,
      target_channel_id TEXT NOT NULL,
      created_by TEXT NOT NULL,
      created_at TEXT NOT NULL,
      PRIMARY KEY (source_channel_id, target_channel_id)
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS channel_follows_target_idx ON channel_follows(target_channel_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS server_recaps (
      server_id TEXT PRIMARY KEY,
      channel_id TEXT NOT NULL,
      next_at INTEGER NOT NULL,
      created_by TEXT
    )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS big_upload_grants (
      user_id TEXT PRIMARY KEY,
      granted_by TEXT,
      granted_at INTEGER NOT NULL
    )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS big_uploads (
      key TEXT PRIMARY KEY,
      upload_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      name TEXT NOT NULL,
      size INTEGER NOT NULL,
      content_type TEXT,
      created_at INTEGER NOT NULL,
      expires_at INTEGER NOT NULL,
      completed_at INTEGER
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS big_uploads_expiry_idx ON big_uploads(expires_at)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS qa_questions (
      id TEXT PRIMARY KEY,
      channel_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      author TEXT NOT NULL,
      text TEXT NOT NULL,
      created_at TEXT NOT NULL,
      answered_at TEXT,
      pinned_at TEXT,
      hidden_at TEXT
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS qa_questions_channel_idx ON qa_questions(channel_id, created_at)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS qa_votes (
      question_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      PRIMARY KEY (question_id, user_id)
    )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS scheduled_messages (
      id TEXT PRIMARY KEY,
      user_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      thread_id TEXT,
      text TEXT NOT NULL,
      due_at INTEGER NOT NULL,
      created_at TEXT NOT NULL,
      sent_at TEXT,
      message_id TEXT,
      error TEXT
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS scheduled_due_idx ON scheduled_messages(sent_at, due_at)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS digest_prefs (
      user_id TEXT PRIMARY KEY,
      mode TEXT NOT NULL,
      updated_at TEXT NOT NULL
    )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_threads (
      id TEXT PRIMARY KEY,
      channel_id TEXT NOT NULL,
      server_id TEXT NOT NULL,
      name TEXT NOT NULL,
      anchor_message_id TEXT,
      type INTEGER NOT NULL DEFAULT 11,
      auto_archive_duration INTEGER NOT NULL DEFAULT 1440,
      owner_bot_id TEXT,
      owner_user_id TEXT,
      locked INTEGER NOT NULL DEFAULT 0,
      archived INTEGER NOT NULL DEFAULT 0,
      archive_timestamp TEXT,
      created_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS discord_threads_channel_idx ON discord_threads(channel_id, archived)"),
    db.prepare("CREATE INDEX IF NOT EXISTS discord_threads_server_idx ON discord_threads(server_id, archived)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS reminders (
      id TEXT PRIMARY KEY,
      user_id TEXT NOT NULL,
      channel_id TEXT,
      text TEXT NOT NULL,
      due_at INTEGER NOT NULL,
      created_at TEXT NOT NULL,
      sent_at TEXT
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS reminders_due_idx ON reminders(sent_at, due_at)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS channel_webhooks (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      name TEXT NOT NULL,
      avatar TEXT NOT NULL DEFAULT '🪝',
      token TEXT NOT NULL,
      created_by TEXT,
      created_at TEXT NOT NULL,
      last_used_at TEXT,
      uses INTEGER NOT NULL DEFAULT 0
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS channel_webhooks_server_idx ON channel_webhooks(server_id)"),
    // RSS/Atom feeds a channel follows (lib/feeds.ts); the hub alarm polls them.
    db.prepare(`CREATE TABLE IF NOT EXISTS server_feeds (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      url TEXT NOT NULL,
      source_url TEXT NOT NULL,
      kind TEXT NOT NULL DEFAULT 'rss',
      title TEXT NOT NULL,
      seen TEXT NOT NULL DEFAULT '[]',
      created_by TEXT,
      created_at TEXT NOT NULL,
      next_check_at INTEGER NOT NULL,
      last_ok_at TEXT,
      last_post_at TEXT,
      last_error TEXT,
      failures INTEGER NOT NULL DEFAULT 0,
      posts INTEGER NOT NULL DEFAULT 0
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS server_feeds_server_idx ON server_feeds(server_id)"),
    db.prepare("CREATE INDEX IF NOT EXISTS server_feeds_due_idx ON server_feeds(next_check_at)"),
    // The secret behind each person's calendar subscription link (lib/calendar.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS calendar_tokens (
      user_id TEXT PRIMARY KEY,
      token TEXT NOT NULL UNIQUE,
      created_at TEXT NOT NULL
    )`),
    // Cards bots keep up to date for members to pin (lib/bot-widgets.ts).
    // channel_id is '' for a server-wide widget, else the room it belongs to.
    db.prepare(`CREATE TABLE IF NOT EXISTS bot_widgets (
      bot_id TEXT NOT NULL,
      server_id TEXT NOT NULL,
      name TEXT NOT NULL,
      channel_id TEXT NOT NULL DEFAULT '',
      title TEXT NOT NULL,
      sizes TEXT NOT NULL DEFAULT '["small","medium","large"]',
      webview_url TEXT,
      content TEXT NOT NULL DEFAULT '',
      embeds TEXT NOT NULL DEFAULT '[]',
      components TEXT NOT NULL DEFAULT '[]',
      updated_at TEXT NOT NULL,
      PRIMARY KEY (bot_id, server_id, name, channel_id)
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS bot_widgets_server_idx ON bot_widgets(server_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS message_reports (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      message_id TEXT NOT NULL,
      reporter_id TEXT NOT NULL,
      reason TEXT NOT NULL,
      status TEXT NOT NULL DEFAULT 'open',
      resolved_by TEXT,
      resolved_at TEXT,
      created_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS message_reports_server_idx ON message_reports(server_id, status, created_at DESC)"),
    // Earned achievements (unlike pride_badges, these are unlocked by activity).
    db.prepare(`CREATE TABLE IF NOT EXISTS user_achievements (
      user_id TEXT NOT NULL,
      achievement_id TEXT NOT NULL,
      earned_at TEXT NOT NULL,
      PRIMARY KEY (user_id, achievement_id)
    )`),
    // Cumulative lifetime voice time per user, in seconds.
    db.prepare(`CREATE TABLE IF NOT EXISTS user_voice_seconds (
      user_id TEXT PRIMARY KEY,
      seconds INTEGER NOT NULL DEFAULT 0,
      updated_at TEXT NOT NULL
    )`),
    // Milestones only the client sees happen (a theme tried, a fish caught),
    // one row per distinct value, for the explorer achievements.
    db.prepare(`CREATE TABLE IF NOT EXISTS user_achievement_marks (
      user_id TEXT NOT NULL,
      kind TEXT NOT NULL,
      value TEXT NOT NULL,
      created_at TEXT NOT NULL,
      PRIMARY KEY (user_id, kind, value)
    )`),
    // Achievement stats read a member's own messages and reactions.
    db.prepare("CREATE INDEX IF NOT EXISTS messages_user_time_idx ON messages(user_id, created_at)"),
    db.prepare("CREATE INDEX IF NOT EXISTS reactions_user_idx ON reactions(user_id)"),
    // The UTC days each person used Hoffle, for the admin Growth tab (lib/active-days.ts).
    db.prepare(`CREATE TABLE IF NOT EXISTS user_active_days (
      user_id TEXT NOT NULL,
      day TEXT NOT NULL,
      PRIMARY KEY (user_id, day)
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS user_active_days_day_idx ON user_active_days(day)"),
    // The Discord bridge (lib/discord-bridge.ts): one row per Hoffle server that
    // set it up. guild_id is filled in once someone runs /hoffle link on Discord.
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_bridges (
      server_id TEXT PRIMARY KEY,
      guild_id TEXT,
      guild_name TEXT,
      guild_icon TEXT,
      link_code TEXT,
      link_expires_at TEXT,
      linked_by TEXT,
      linked_at TEXT,
      settings TEXT NOT NULL DEFAULT '{}',
      created_by TEXT,
      created_at TEXT NOT NULL,
      updated_at TEXT NOT NULL
    )`),
    db.prepare("CREATE UNIQUE INDEX IF NOT EXISTS discord_bridges_guild_idx ON discord_bridges(guild_id) WHERE guild_id IS NOT NULL"),
    db.prepare("CREATE UNIQUE INDEX IF NOT EXISTS discord_bridges_code_idx ON discord_bridges(link_code) WHERE link_code IS NOT NULL"),
    // Which Hoffle channel mirrors which Discord channel. One partner each way.
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_bridge_channels (
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      discord_channel_id TEXT NOT NULL,
      created_at TEXT NOT NULL,
      PRIMARY KEY (server_id, channel_id)
    )`),
    db.prepare("CREATE UNIQUE INDEX IF NOT EXISTS discord_bridge_channels_discord_idx ON discord_bridge_channels(discord_channel_id)"),
    // What the bridge service last reported: its Discord app, the Discord
    // servers it is in and their channels. One row ('service').
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_bridge_service (
      id TEXT PRIMARY KEY,
      status TEXT NOT NULL,
      updated_at TEXT NOT NULL
    )`),
    // A Hoffle account linked to a Discord account (lib/discord-accounts.ts):
    // what that person says on a bridged Discord server shows as theirs here.
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_account_links (
      user_id TEXT PRIMARY KEY,
      discord_user_id TEXT NOT NULL,
      discord_name TEXT,
      linked_at TEXT NOT NULL
    )`),
    db.prepare("CREATE UNIQUE INDEX IF NOT EXISTS discord_account_links_discord_idx ON discord_account_links(discord_user_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS discord_account_codes (
      code TEXT PRIMARY KEY,
      user_id TEXT NOT NULL,
      expires_at TEXT NOT NULL
    )`),
    // People on another platform who reacted through a bridge, so a reaction
    // row (user_id 'ext:discord:<id>') can still say who it was.
    db.prepare(`CREATE TABLE IF NOT EXISTS external_actors (
      id TEXT PRIMARY KEY,
      platform TEXT NOT NULL,
      name TEXT NOT NULL,
      avatar_url TEXT,
      updated_at TEXT NOT NULL
    )`),
  ]);

  // Webhooks a bot made (and the bridge's own) are told apart from ones people made.
  const webhookColumns = await columnNames(db, "channel_webhooks");
  if (!webhookColumns.has("source")) {
    await db.prepare("ALTER TABLE channel_webhooks ADD COLUMN source TEXT").run();
  }

  // Serving a file checks whether the messages carrying it were deleted.
  await db.batch([
    db.prepare("CREATE INDEX IF NOT EXISTS messages_attachment_key_idx ON messages(attachment_key)"),
    db.prepare(
      "CREATE INDEX IF NOT EXISTS messages_extra_files_idx ON messages(id) WHERE attachments IS NOT NULL OR audio_url IS NOT NULL",
    ),
  ]);

  const appColumns = await columnNames(db, "applications");
  if (!appColumns.has("player")) {
    await db.prepare("ALTER TABLE applications ADD COLUMN player INTEGER NOT NULL DEFAULT 0").run();
  }

  const botColumns = await columnNames(db, "server_bots");
  if (!botColumns.has("application_id")) {
    await db.batch([
      db.prepare("ALTER TABLE server_bots ADD COLUMN application_id TEXT"),
      db.prepare("ALTER TABLE server_bots ADD COLUMN permissions INTEGER NOT NULL DEFAULT 0"),
      db.prepare("CREATE INDEX IF NOT EXISTS server_bots_application_idx ON server_bots(application_id)"),
    ]);
  }

  // OAuth 2.0 linked accounts & short-lived PKCE/state nonces (lib/oauth.ts).
  await db.batch([
    db.prepare(`CREATE TABLE IF NOT EXISTS oauth_accounts (
      provider TEXT NOT NULL,
      provider_user_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      email TEXT,
      display_name TEXT,
      avatar_url TEXT,
      created_at INTEGER NOT NULL,
      PRIMARY KEY (provider, provider_user_id)
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS oauth_accounts_user_idx ON oauth_accounts(user_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS oauth_states (
      state TEXT PRIMARY KEY,
      provider TEXT NOT NULL,
      mode TEXT NOT NULL,
      code_verifier TEXT NOT NULL,
      invite_code TEXT,
      user_id TEXT,
      redirect_to TEXT,
      created_at INTEGER NOT NULL,
      expires_at INTEGER NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS oauth_states_expiry_idx ON oauth_states(expires_at)"),
    // Built-in MEE6-style Community Bot (config, XP/levels, warnings, reaction role panels).
    db.prepare(`CREATE TABLE IF NOT EXISTS community_bot_config (
      server_id TEXT PRIMARY KEY,
      enabled INTEGER NOT NULL DEFAULT 0,
      bot_name TEXT NOT NULL DEFAULT 'HoffBot',
      bot_avatar TEXT NOT NULL DEFAULT '🤖',
      bot_color TEXT NOT NULL DEFAULT '#6366f1',
      plugins_json TEXT NOT NULL DEFAULT '{}',
      updated_at TEXT NOT NULL
    )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_xp (
      server_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      xp INTEGER NOT NULL DEFAULT 0,
      level INTEGER NOT NULL DEFAULT 0,
      messages INTEGER NOT NULL DEFAULT 0,
      voice_minutes INTEGER NOT NULL DEFAULT 0,
      last_xp_at INTEGER NOT NULL DEFAULT 0,
      PRIMARY KEY (server_id, user_id)
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_xp_rank_idx ON community_xp(server_id, xp DESC)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_warnings (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      moderator_id TEXT NOT NULL,
      reason TEXT NOT NULL,
      created_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_warnings_user_idx ON community_warnings(server_id, user_id, created_at DESC)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_reaction_panels (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      message_id TEXT,
      title TEXT NOT NULL,
      description TEXT NOT NULL,
      color TEXT NOT NULL DEFAULT '#6366f1',
      mode TEXT NOT NULL DEFAULT 'normal',
      style TEXT NOT NULL DEFAULT 'buttons',
      items_json TEXT NOT NULL DEFAULT '[]',
      created_at TEXT NOT NULL,
      updated_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_reaction_panels_server_idx ON community_reaction_panels(server_id)"),
    db.prepare("CREATE INDEX IF NOT EXISTS community_reaction_panels_msg_idx ON community_reaction_panels(message_id)"),
    // Community Bot Phase 2: Custom Commands, Embeds, Timers, Giveaways, Starboard, Ticketing.
    db.prepare(`CREATE TABLE IF NOT EXISTS community_custom_commands (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      trigger TEXT NOT NULL,
      response TEXT NOT NULL,
      use_embed INTEGER NOT NULL DEFAULT 0,
      embed_title TEXT,
      embed_color TEXT NOT NULL DEFAULT '#6366f1',
      grant_role_id TEXT,
      remove_role_id TEXT,
      cooldown_sec INTEGER NOT NULL DEFAULT 5,
      enabled INTEGER NOT NULL DEFAULT 1,
      uses INTEGER NOT NULL DEFAULT 0,
      created_at TEXT NOT NULL,
      updated_at TEXT NOT NULL
    )`),
    db.prepare("CREATE UNIQUE INDEX IF NOT EXISTS community_custom_commands_trigger_idx ON community_custom_commands(server_id, trigger)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_embeds (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      message_id TEXT,
      name TEXT NOT NULL,
      content TEXT NOT NULL DEFAULT '',
      embed_json TEXT NOT NULL,
      created_at TEXT NOT NULL,
      updated_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_embeds_server_idx ON community_embeds(server_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_timers (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      name TEXT NOT NULL,
      message TEXT NOT NULL,
      use_embed INTEGER NOT NULL DEFAULT 0,
      embed_color TEXT NOT NULL DEFAULT '#6366f1',
      interval_min INTEGER NOT NULL DEFAULT 60,
      enabled INTEGER NOT NULL DEFAULT 1,
      next_run_at INTEGER NOT NULL,
      last_run_at INTEGER,
      created_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_timers_due_idx ON community_timers(enabled, next_run_at)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_giveaways (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      message_id TEXT,
      prize TEXT NOT NULL,
      description TEXT NOT NULL DEFAULT '',
      winner_count INTEGER NOT NULL DEFAULT 1,
      required_role_id TEXT,
      host_id TEXT NOT NULL,
      ends_at INTEGER NOT NULL,
      ended INTEGER NOT NULL DEFAULT 0,
      winner_ids_json TEXT NOT NULL DEFAULT '[]',
      created_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_giveaways_due_idx ON community_giveaways(ended, ends_at)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_giveaway_entries (
      giveaway_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      created_at TEXT NOT NULL,
      PRIMARY KEY (giveaway_id, user_id)
    )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_starboard_posts (
      server_id TEXT NOT NULL,
      source_message_id TEXT NOT NULL,
      starboard_message_id TEXT NOT NULL,
      star_count INTEGER NOT NULL DEFAULT 0,
      created_at TEXT NOT NULL,
      PRIMARY KEY (server_id, source_message_id)
    )`),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_ticket_panels (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      channel_id TEXT NOT NULL,
      message_id TEXT,
      title TEXT NOT NULL,
      description TEXT NOT NULL,
      button_label TEXT NOT NULL DEFAULT 'Open Ticket',
      button_emoji TEXT NOT NULL DEFAULT '🎫',
      color TEXT NOT NULL DEFAULT '#6366f1',
      welcome_message TEXT NOT NULL,
      support_role_id TEXT,
      created_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_ticket_panels_server_idx ON community_ticket_panels(server_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_tickets (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      panel_id TEXT,
      channel_id TEXT NOT NULL,
      thread_id TEXT,
      opener_id TEXT NOT NULL,
      claimer_id TEXT,
      status TEXT NOT NULL DEFAULT 'open',
      subject TEXT NOT NULL DEFAULT 'Support Ticket',
      created_at TEXT NOT NULL,
      closed_at TEXT
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_tickets_server_idx ON community_tickets(server_id, status)"),
    // Community Bot Phase 3: Economy, Role Shop, Birthdays, Temp Voice Channels.
    db.prepare(`CREATE TABLE IF NOT EXISTS community_economy (
      server_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      balance INTEGER NOT NULL DEFAULT 0,
      last_daily_at INTEGER NOT NULL DEFAULT 0,
      last_work_at INTEGER NOT NULL DEFAULT 0,
      PRIMARY KEY (server_id, user_id)
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_economy_bal_idx ON community_economy(server_id, balance DESC)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_shop_items (
      id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      name TEXT NOT NULL,
      description TEXT NOT NULL DEFAULT '',
      emoji TEXT NOT NULL DEFAULT '🎁',
      price INTEGER NOT NULL DEFAULT 100,
      role_id TEXT,
      created_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_shop_server_idx ON community_shop_items(server_id)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_birthdays (
      server_id TEXT NOT NULL,
      user_id TEXT NOT NULL,
      month INTEGER NOT NULL,
      day INTEGER NOT NULL,
      last_wished_year INTEGER NOT NULL DEFAULT 0,
      PRIMARY KEY (server_id, user_id)
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS community_birthdays_md_idx ON community_birthdays(month, day)"),
    db.prepare(`CREATE TABLE IF NOT EXISTS community_temp_voice (
      channel_id TEXT PRIMARY KEY,
      server_id TEXT NOT NULL,
      owner_id TEXT NOT NULL,
      created_at TEXT NOT NULL
    )`),
    // Per-device ECDH P-256 public keys for end-to-end encrypted Direct Messages.
    // Private keys never leave the client device.
    db.prepare(`CREATE TABLE IF NOT EXISTS user_e2ee_keys (
      id TEXT PRIMARY KEY,
      user_id TEXT NOT NULL,
      public_key TEXT NOT NULL,
      fingerprint TEXT NOT NULL,
      device_label TEXT NOT NULL DEFAULT '',
      created_at TEXT NOT NULL,
      last_seen_at TEXT NOT NULL
    )`),
    db.prepare("CREATE INDEX IF NOT EXISTS user_e2ee_keys_user_idx ON user_e2ee_keys(user_id)"),
    // Zero-knowledge client-encrypted key backups (PBKDF2-SHA256 + AES-256-GCM)
    // so users can restore their DM history on new devices with their recovery passphrase.
    db.prepare(`CREATE TABLE IF NOT EXISTS user_e2ee_backups (
      user_id TEXT PRIMARY KEY,
      key_id TEXT NOT NULL,
      encrypted_backup TEXT NOT NULL,
      updated_at TEXT NOT NULL
    )`),
  ]);

  await seedDefaultServer(db);
  await backfillServerMembers(db);
  await backfillMusicBot(db);
  await backfillMusicApplication(db);
  await backfillActiveDays(db);
  await migrateProfileImages(db);
  await ensureFts(db);

  // Record which schema version this database is now on, so anyone reading it
  // (or a future migration) can tell how far along it is.
  await db
    .prepare(
      "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?)",
    )
    .bind(String(SCHEMA_VERSION))
    .run();
}

/**
 * One-time backfill: the app used to treat every account as a member of every
 * server. To preserve that on upgrade, put every existing user into every
 * existing server exactly once. The `meta` flag stops it re-adding people who
 * later leave a server.
 */
async function backfillServerMembers(db: D1Database): Promise<void> {
  const done = await db
    .prepare("SELECT value FROM meta WHERE key = 'members_backfilled'")
    .first<{ value: string }>();
  if (done) return;

  const now = new Date().toISOString();
  await db
    .prepare(
      `INSERT OR IGNORE INTO server_members (server_id, user_id, joined_at)
         SELECT s.id, u.id, ?1
           FROM servers s CROSS JOIN users u
          WHERE s.id != ?2`,
    )
    .bind(now, DM_SERVER_ID)
    .run();
  await db
    .prepare(
      "INSERT OR REPLACE INTO meta (key, value) VALUES ('members_backfilled', ?)",
    )
    .bind(now)
    .run();
}

/**
 * One-time backfill: the music bot used to be in every server without being
 * added. Now a server has it only after adding it (lib/music-bot.ts), so every
 * server that exists at upgrade gets it added once and keeps it. Servers made
 * after this start without it. The `meta` flag stops it coming back to a
 * server that later removes it.
 */
export async function backfillMusicApplication(db: D1Database): Promise<void> {
  const done = await db
    .prepare("SELECT value FROM meta WHERE key = 'music_application_backfilled'")
    .first<{ value: string }>();
  if (done) return;
  const owner = await db
    .prepare("SELECT id FROM users WHERE is_admin = 1 ORDER BY created_at LIMIT 1")
    .first<{ id: string }>();
  if (!owner) return;

  // Nobody holds this token: the owner gets a real one with Reset Token.
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(crypto.randomUUID()));
  const unusable = Array.from(new Uint8Array(digest))
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
  const id = crypto.randomUUID();
  const now = new Date().toISOString();
  await db.batch([
    db
      .prepare(
        `INSERT INTO applications (id, owner_id, name, description, avatar, token_hash, public, intents, kind, created_at)
         VALUES (?, ?, 'Hoffle Music', 'Synchronized voice audio & playback', '🎵', ?, 1, 0, 'music', ?)`,
      )
      .bind(id, owner.id, unusable, now),
    db
      .prepare("UPDATE server_bots SET application_id = ?, permissions = ? WHERE kind = 'music'")
      .bind(id, MUSIC_BOT_PERMISSIONS),
    db.prepare("INSERT OR REPLACE INTO meta (key, value) VALUES ('music_application_backfilled', ?)").bind(now),
  ]);
}

/** See channels, talk in them and read back, join voice and speak. */
export const MUSIC_BOT_PERMISSIONS =
  (1 << 30) | (1 << 13) | (1 << 16) | (1 << 22) | (1 << 23) | (1 << 24);

export async function backfillMusicBot(db: D1Database): Promise<void> {
  const done = await db
    .prepare("SELECT value FROM meta WHERE key = 'music_bot_backfilled'")
    .first<{ value: string }>();
  if (done) return;

  const { results } = await db
    .prepare(
      `SELECT s.id, s.created_by FROM servers s
        WHERE s.id != ?
          AND NOT EXISTS (SELECT 1 FROM server_bots b WHERE b.server_id = s.id AND b.kind = 'music')`,
    )
    .bind(DM_SERVER_ID)
    .all<{ id: string; created_by: string | null }>();
  const now = new Date().toISOString();
  // The check sits in each insert too, so two first requests racing through
  // here after a deploy still add one bot per server.
  const statements = (results || []).map((server) =>
    db
      .prepare(
        `INSERT INTO server_bots (id, server_id, name, avatar, token, description, kind, enabled, created_by, created_at)
         SELECT ?1, ?2, 'Hoffle Music', '🎵', ?3, 'Synchronized voice audio & playback', 'music', 1, ?4, ?5
          WHERE NOT EXISTS (SELECT 1 FROM server_bots WHERE server_id = ?2 AND kind = 'music')`,
      )
      .bind(crypto.randomUUID(), server.id, generateBotToken(), server.created_by, now),
  );
  statements.push(
    db.prepare("INSERT OR REPLACE INTO meta (key, value) VALUES ('music_bot_backfilled', ?)").bind(now),
  );
  await db.batch(statements);
}

/**
 * One-time backfill of `user_active_days` from what the database already
 * remembers: the days people posted, signed up, signed in and were last seen.
 * Days someone only read are lost, so older weeks undercount a little.
 */
export async function backfillActiveDays(db: D1Database): Promise<void> {
  const done = await db
    .prepare("SELECT value FROM meta WHERE key = 'active_days_backfilled'")
    .first<{ value: string }>();
  if (done) return;

  await db.batch([
    db.prepare(
      `INSERT OR IGNORE INTO user_active_days (user_id, day)
         SELECT DISTINCT user_id, substr(created_at, 1, 10) FROM messages
          WHERE user_id IS NOT NULL AND is_bot = 0 AND created_at LIKE '____-__-__%'`,
    ),
    db.prepare(
      `INSERT OR IGNORE INTO user_active_days (user_id, day)
         SELECT id, substr(created_at, 1, 10) FROM users WHERE created_at LIKE '____-__-__%'`,
    ),
    db.prepare(
      `INSERT OR IGNORE INTO user_active_days (user_id, day)
         SELECT id, substr(last_seen_at, 1, 10) FROM users WHERE last_seen_at LIKE '____-__-__%'`,
    ),
    db.prepare(
      `INSERT OR IGNORE INTO user_active_days (user_id, day)
         SELECT user_id, substr(created_at, 1, 10) FROM sessions WHERE created_at LIKE '____-__-__%'`,
    ),
    db.prepare(
      `INSERT OR IGNORE INTO user_active_days (user_id, day)
         SELECT user_id, substr(last_used_at, 1, 10) FROM sessions WHERE last_used_at LIKE '____-__-__%'`,
    ),
    db
      .prepare("INSERT OR REPLACE INTO meta (key, value) VALUES ('active_days_backfilled', ?)")
      .bind(new Date().toISOString()),
  ]);
}

/**
 * Recreates the original hardcoded space as real rows and adopts the messages
 * that were written before channels existed (they only carried a channel name).
 */
async function seedDefaultServer(db: D1Database): Promise<void> {
  const now = new Date().toISOString();
  const existing = await db
    .prepare("SELECT COUNT(*) AS count FROM servers")
    .first<{ count: number }>();
  if (!existing?.count) {
    await db
      .prepare(
        `INSERT OR IGNORE INTO servers (id, name, icon, color, created_by, created_at, position, is_public)
         VALUES (?, ?, ?, ?, NULL, ?, 0, 1)`,
      )
      .bind(DEFAULT_SERVER_ID, "The Hangout", "HG", "#7b63e6", now)
      .run();

    await db.batch(
      SEED_CHANNELS.map((channel, index) =>
        db
          .prepare(
            `INSERT OR IGNORE INTO channels (id, server_id, name, kind, topic, position, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)`,
          )
          .bind(
            channel.id,
            DEFAULT_SERVER_ID,
            channel.name,
            channel.kind,
            channel.topic,
            index,
            now,
          ),
      ),
    );
  }

  // Legacy rows stored the channel *name*; point them at the matching channel.
  await db
    .prepare(
      `UPDATE messages
         SET channel_id = (
           SELECT c.id FROM channels c
            WHERE c.server_id = ?1 AND c.kind = 'text' AND c.name = messages.channel
         )
       WHERE channel_id IS NULL
         AND EXISTS (
           SELECT 1 FROM channels c
            WHERE c.server_id = ?1 AND c.kind = 'text' AND c.name = messages.channel
         )`,
    )
    .bind(DEFAULT_SERVER_ID)
    .run();
}

/**
 * Initializes SQLite FTS5 full-text search indexing for messages.
 * Automatically mirrors new/edited/deleted messages and backfills existing content.
 */
async function ensureFts(db: D1Database): Promise<void> {
  try {
    await db
      .prepare(
        `CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
           id UNINDEXED,
           channel_id UNINDEXED,
           channel UNINDEXED,
           content,
           author,
           tokenize = 'porter unicode61'
         );`,
      )
      .run();

    await db
      .prepare(
        `CREATE TRIGGER IF NOT EXISTS messages_ai AFTER INSERT ON messages BEGIN
           INSERT INTO messages_fts(id, channel_id, channel, content, author)
           VALUES (new.id, new.channel_id, new.channel, new.content, new.author);
         END;`,
      )
      .run();

    await db
      .prepare(
        `CREATE TRIGGER IF NOT EXISTS messages_ad AFTER DELETE ON messages BEGIN
           DELETE FROM messages_fts WHERE id = old.id;
         END;`,
      )
      .run();

    await db
      .prepare(
        `CREATE TRIGGER IF NOT EXISTS messages_au AFTER UPDATE OF content ON messages BEGIN
           UPDATE messages_fts SET content = new.content, channel_id = new.channel_id, channel = new.channel, author = new.author
           WHERE id = new.id;
         END;`,
      )
      .run();

    await db
      .prepare(
        `INSERT INTO messages_fts(id, channel_id, channel, content, author)
         SELECT id, channel_id, channel, content, author FROM messages
         WHERE id NOT IN (SELECT id FROM messages_fts);`,
      )
      .run();
  } catch (err) {
    // If running in an in-memory mock or environment without FTS5 module, ignore gracefully
    console.warn("FTS5 initialization notice:", err);
  }
}
