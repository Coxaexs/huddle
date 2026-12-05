import { isExternalReactorId, reactorUsers } from "@/lib/reactors";
import { currentUser, unauthorized, type User } from "@/lib/auth";
import { enforceAutomod } from "@/lib/automod";
import { maybeRunCustomCommand } from "@/lib/community-bot/custom-commands";
import { awardMessageXp } from "@/lib/community-bot/levels";
import { canSeeServer, channelAccess, messageAccess } from "@/lib/access";
import { channelAudience, isDmMember, reopenDmForAll } from "@/lib/dms";
import { channelKindInfo, postableChannelKindsSql } from "@/lib/channel-kinds";
import { isBlockedBetween } from "@/lib/friends";
import { GUESTBOOK_CHANNEL_ID, GUESTBOOK_SERVER_ID } from "@/lib/guestbook";
import { dispatchMessage } from "@/lib/discord/dispatch";
import { hubState, publishMessage } from "@/lib/hub-client";
import { sendPushNotifications } from "@/lib/push";
import { keywordHit, normalizeNotifyPrefs } from "@/lib/notify-prefs";
import { isSilentPayload, takeSilent } from "@/lib/silent-messages";
import { deliverToFollowers } from "@/lib/channel-follows";
import { parseForumTags, pickPostTags, requestedTags, withPostTags } from "@/lib/forum-tags";
import { findChannel as findForumChannel } from "@/lib/servers";
import { handleMatchesName } from "@/lib/mention-handles";
import { can, canAny, hasPermission, Permission } from "@/lib/permissions";
import { CHANNEL_DEFAULTS, channelOverwritePermissions, channelViewers, mayView } from "@/lib/channel-permissions";
import { checkMemoryRateLimit, WRITE_RATE_LIMITS } from "@/lib/rate-limit";
import { evaluateAndAward, tzFromRequest } from "@/lib/achievements";
import { ensureSchema, DEFAULT_SERVER_ID, DM_SERVER_ID } from "@/lib/schema";
import { bindings, type StoredMessage } from "@/lib/storage";
import { blockIfTimedOut } from "@/lib/timeouts";
import { blockIfUnverified } from "@/lib/verification-level";
import { slowmodeResponse, slowmodeWait } from "@/lib/slowmode";
import { stripTextStyle } from "@/lib/text-style";
import { afterResponse } from "@/lib/after-response";
import { redactSecrets } from "@/lib/redact-secrets";
import { ENCRYPTED_FALLBACK_TEXT, isEncryptedContent } from "@/lib/e2ee";

export const dynamic = "force-dynamic";

/** How many messages a channel (or thread) loads at once. */
const HISTORY_LIMIT = 200;

export interface PublicMessage {
  id: string;
  channelId: string | null;
  userId: string | null;
  author: string;
  avatar: string;
  color: string;
  text: string;
  bot: boolean;
  time: string;
  createdAt: string;
  image?: string;
  /** Additional image attachments beyond `image`. */
  images?: string[];
  /** Image descriptions (alt text) by image URL. */
  imageAlts?: Record<string, string>;
  file?: { url: string; name: string; type: string };
  /** All file attachments (including PPTX, TXT, MD, ZIP, RAR, JAR, PDF, etc.). */
  files?: Array<{ url: string; name: string; type: string }>;
  link?: string;
  actionLabel?: string;
  audio?: string;
  /** Rich cards (currently "nowplaying") render instead of plain text. */
  kind?: string;
  payload?: unknown;
  pinned?: boolean;
  editedAt?: string;
  /** Id of the message this one replies to, plus a small preview of it. */
  replyTo?: string;
  replyPreview?: { author: string; text: string } | null;
  /** Emoji reactions, aggregated. `mine` is set per requesting user. */
  reactions?: Array<{
    emoji: string;
    count: number;
    mine: boolean;
    /** Who reacted, for hover tooltips. */
    users?: Array<{
      id: string;
      username: string;
      displayName: string;
      avatar: string;
      avatarUrl?: string | null;
      color: string;
      /** "discord" for a person reacting through the bridge, "bot" for a bot. */
      via?: string;
    }>;
  }>;
  /** User ids named in this message, for highlighting and unread badges. */
  mentions?: string[];
  /** Set on thread replies. */
  threadId?: string;
  /** On a thread's root message: how many replies it has. */
  threadCount?: number;
  /** On a bot answer to a slash command: the command run and who ran it. */
  commandText?: string;
  commandBy?: string;
  /** On a bot-styled post: who sent or asked for it, so they can delete it. */
  senderId?: string;
}

export function publicMessage(message: StoredMessage): PublicMessage {
  let payload: unknown;
  if (message.payload) {
    try {
      payload = JSON.parse(message.payload);
    } catch {
      payload = undefined;
    }
  }

  // Collect all uploaded attachment keys (primary key + extras)
  const allKeys: string[] = [];
  if (message.attachment_key) {
    allKeys.push(message.attachment_key);
  }
  if (message.attachments) {
    try {
      const extra = JSON.parse(message.attachments) as unknown;
      if (Array.isArray(extra)) {
        for (const k of extra) {
          if (typeof k === "string" && k.trim()) allKeys.push(k.trim());
        }
      }
    } catch {
      // Ignore JSON parse errors
    }
  }

  const imageExts = new Set(["png", "jpg", "jpeg", "gif", "webp", "avif", "svg"]);
  const imageAttachments: string[] = [];
  const fileAttachments: Array<{ url: string; name: string; type: string }> = [];

  for (const key of allKeys) {
    const url = `/hangout/api/uploads/${encodeURIComponent(key)}`;
    const filename = key.split("--").slice(1).join("--") || "file";
    const ext = filename.split(".").pop()?.toLowerCase() || "";
    if (imageExts.has(ext)) {
      imageAttachments.push(url);
    } else {
      fileAttachments.push({
        url,
        name: filename,
        type: ext === "pdf" ? "pdf" : ext || "file",
      });
    }
  }

  const primaryImage = imageAttachments[0];
  const extraImages = imageAttachments.slice(1);
  // Descriptions are stored by upload key; readers look them up by image URL.
  let imageAlts: Record<string, string> | undefined;
  const storedAlts = (payload as { imageAlts?: unknown } | undefined)?.imageAlts;
  if (storedAlts && typeof storedAlts === "object") {
    for (const [key, alt] of Object.entries(storedAlts as Record<string, unknown>)) {
      if (typeof alt !== "string" || !alt) continue;
      (imageAlts ??= {})[`/hangout/api/uploads/${encodeURIComponent(key)}`] = alt;
    }
  }
  const primaryFile = fileAttachments[0];

  return {
    id: message.id,
    channelId: message.channel_id || null,
    userId: message.user_id || null,
    author: message.author,
    avatar: message.avatar,
    color: message.color,
    text: message.content,
    bot: Boolean(message.is_bot),
    time: new Intl.DateTimeFormat("en", {
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
      timeZone: "UTC",
    }).format(new Date(message.created_at)),
    createdAt: message.created_at,
    image: primaryImage,
    file: primaryFile,
    link: message.link || undefined,
    actionLabel: message.action_label || undefined,
    audio: message.audio_url || undefined,
    kind: message.kind || undefined,
    payload,
    pinned: Boolean(message.pinned_at),
    editedAt: message.edited_at || undefined,
    replyTo: message.reply_to || undefined,
    images: extraImages.length ? extraImages : undefined,
    imageAlts,
    files: fileAttachments.length ? fileAttachments : undefined,
    threadId: message.thread_id || undefined,
    // Also on the way out, for answers stored before commands were scrubbed.
    commandText: message.command_text ? redactSecrets(message.command_text) : undefined,
    commandBy: message.command_by || undefined,
    senderId: message.is_bot ? message.sender_id || undefined : undefined,
  };
}

/** Parses the extra-attachments JSON column into public URLs. */
function extraAttachments(raw: string | null | undefined): string[] | undefined {
  if (!raw) return undefined;
  try {
    const keys = JSON.parse(raw) as unknown;
    if (!Array.isArray(keys)) return undefined;
    const urls = keys
      .filter((key): key is string => typeof key === "string")
      .map((key) => `/hangout/api/uploads/${encodeURIComponent(key)}`);
    return urls.length ? urls : undefined;
  } catch {
    return undefined;
  }
}

/** Parses `@username` tokens from message text (used for mentions). */
export function parseMentionHandles(text: string): string[] {
  const handles = new Set<string>();
  for (const match of text.matchAll(/(?:^|\s)@([a-zA-Z0-9._-]{2,32})/g)) {
    handles.add(match[1].toLowerCase());
  }
  return [...handles];
}

/**
 * Reads a channel's history. `channelId` is the modern form; `channel` (a name)
 * is still accepted because bots address channels by name.
 */
export async function GET(request: Request) {
  const db = bindings().DB;
  if (!db) return Response.json({ messages: [] });
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const params = new URL(request.url).searchParams;
  const channelId = params.get("channelId")?.slice(0, 64);
  const channelName = params.get("channel")?.slice(0, 64);
  const threadId = params.get("threadId")?.slice(0, 64);

  // DMs are for their participants, server channels for that server's
  // members (not banned). A thread is checked through its root message.
  if (threadId) {
    const access = await messageAccess(db, threadId, user, { includeDeleted: true });
    if (!access.ok) return access.response;
  } else if (channelId) {
    const access = await channelAccess(db, channelId, user);
    if (!access.ok) return access.response;
  } else if (!(await canSeeServer(db, DEFAULT_SERVER_ID, user))) {
    return unauthorized();
  }

  const columns = `id, channel_id, user_id, author, avatar, color, content, attachment_key,
                   is_bot, created_at, link, action_label, audio_url, kind, payload, pinned_at,
                   reply_to, edited_at, attachments, thread_id, command_text, command_by, sender_id`;
  const pinnedOnly = params.get("pinned") === "1";

  // Paging: `before` loads the page older than a message, `around` loads a
  // window centred on one (search results, mentions and pins jump there).
  const beforeId = params.get("before")?.slice(0, 64) || null;
  const aroundId = params.get("around")?.slice(0, 64) || null;
  const anchorId = beforeId || aroundId;
  let anchor: { created_at: string } | null = null;
  if (anchorId && channelId && !threadId) {
    anchor = await db
      .prepare("SELECT created_at FROM messages WHERE id = ? AND channel_id = ?")
      .bind(anchorId, channelId)
      .first<{ created_at: string }>();
    if (!anchor) return Response.json({ messages: [], hasMore: false });
  }

  const scope = threadId
    ? { where: "thread_id = ? AND deleted_at IS NULL", bind: [threadId] as string[] }
    : channelId
      ? {
          where: `channel_id = ? AND deleted_at IS NULL AND thread_id IS NULL ${pinnedOnly ? "AND pinned_at IS NOT NULL" : ""}`,
          bind: [channelId] as string[],
        }
      : {
          where: "channel = ? AND channel_id IS NULL AND deleted_at IS NULL",
          bind: [channelName || "general"] as string[],
        };

  // Take the *newest* page and flip it back into reading order. Selecting
  // ASC would return the oldest 200, so once a channel passed that many
  // messages every new one became invisible after a reload.
  let rows: StoredMessage[];
  let hasMore = false;
  let hasNewer = false;
  if (anchor && aroundId) {
    const half = Math.floor(HISTORY_LIMIT / 2);
    const [older, newer] = await Promise.all([
      db
        .prepare(
          `SELECT ${columns} FROM messages WHERE ${scope.where} AND created_at <= ?
            ORDER BY created_at DESC LIMIT ${half + 1}`,
        )
        .bind(...scope.bind, anchor.created_at)
        .all(),
      db
        .prepare(
          `SELECT ${columns} FROM messages WHERE ${scope.where} AND created_at > ?
            ORDER BY created_at ASC LIMIT ${half + 1}`,
        )
        .bind(...scope.bind, anchor.created_at)
        .all(),
    ]);
    const olderRows = (older.results || []) as unknown as StoredMessage[];
    const newerRows = (newer.results || []) as unknown as StoredMessage[];
    hasMore = olderRows.length > half;
    hasNewer = newerRows.length > half;
    rows = [...olderRows.slice(0, half).reverse(), ...newerRows.slice(0, half)];
  } else {
    const result = await db
      .prepare(
        `SELECT ${columns} FROM messages WHERE ${scope.where}
          ${anchor ? "AND created_at < ?" : ""}
          ORDER BY created_at DESC LIMIT ${HISTORY_LIMIT + 1}`,
      )
      .bind(...scope.bind, ...(anchor ? [anchor.created_at] : []))
      .all();
    const page = (result.results || []) as unknown as StoredMessage[];
    hasMore = page.length > HISTORY_LIMIT;
    rows = page.slice(0, HISTORY_LIMIT).reverse();
  }

  const stored = rows;
  const messages = stored.map(publicMessage);
  await decorateMessages(db, user.id, stored, messages);

  return Response.json({ messages, hasMore, hasNewer });
}

/**
 * Runs `${sql} (?, ?, …)` over `ids`, chunked to stay under D1's ~100 bound
 * variable limit, and concatenates the rows.
 */
async function queryByIds<T>(
  db: D1Database,
  sql: string,
  ids: string[],
  suffix = "",
): Promise<T[]> {
  const out: T[] = [];
  for (let i = 0; i < ids.length; i += 90) {
    const chunk = ids.slice(i, i + 90);
    const rows = await db
      .prepare(`${sql} (${chunk.map(() => "?").join(",")}) ${suffix}`)
      .bind(...chunk)
      .all();
    out.push(...((rows.results || []) as T[]));
  }
  return out;
}

/**
 * Attaches reactions, reply previews and mentions to a page of messages in a
 * few batch queries rather than one per row.
 */
async function decorateMessages(
  db: D1Database,
  userId: string,
  stored: StoredMessage[],
  messages: PublicMessage[],
): Promise<void> {
  if (!messages.length) return;
  const ids = messages.map((m) => m.id);

  const [reactionRows, mentionRows, threadRows] = await Promise.all([
    queryByIds<{
      message_id: string;
      emoji: string;
      user_id: string;
      username: string;
      display_name: string;
      avatar: string;
      avatar_url: string | null;
      color: string;
    }>(
      db,
      // LEFT JOIN: a bot or a Discord person (through the bridge) reacts
      // without an account; reactorUsers below names them.
      `SELECT r.message_id, r.emoji, r.user_id,
              u.username, u.display_name, u.avatar, u.avatar_url, u.color
         FROM reactions r
         LEFT JOIN users u ON u.id = r.user_id
        WHERE r.message_id IN`,
      ids,
    ),
    queryByIds<{ message_id: string; user_id: string }>(
      db,
      "SELECT message_id, user_id FROM mentions WHERE message_id IN",
      ids,
    ),
    queryByIds<{ thread_id: string; count: number }>(
      db,
      `SELECT thread_id, COUNT(*) AS count FROM messages
        WHERE deleted_at IS NULL AND thread_id IN`,
      ids,
      "GROUP BY thread_id",
    ),
  ]);
  const threadCounts = new Map(threadRows.map((r) => [r.thread_id, r.count]));
  const otherReactors = await reactorUsers(
    db,
    reactionRows.filter((row) => !row.username && isExternalReactorId(row.user_id)).map((row) => row.user_id),
  );

  // Aggregate reactions per message + emoji, keeping the list of who reacted.
  const byMessage = new Map<
    string,
    Map<
      string,
      {
        count: number;
        mine: boolean;
        users: Array<{
          id: string;
          username: string;
          displayName: string;
          avatar: string;
          avatarUrl?: string | null;
          color: string;
          via?: string;
        }>;
      }
    >
  >();
  for (const row of reactionRows) {
    const emojis = byMessage.get(row.message_id) || new Map();
    const entry = emojis.get(row.emoji) || {
      count: 0,
      mine: false,
      users: [],
    };
    const other = row.username ? null : otherReactors.get(row.user_id);
    // A row whose account is gone (and is not a bot or bridged person) is not shown.
    if (!row.username && !other) continue;
    entry.count += 1;
    if (row.user_id === userId) entry.mine = true;
    entry.users.push(
      other ?? {
        id: row.user_id,
        username: row.username,
        displayName: row.display_name,
        avatar: row.avatar,
        avatarUrl: row.avatar_url,
        color: row.color,
      },
    );
    emojis.set(row.emoji, entry);
    byMessage.set(row.message_id, emojis);
  }
  const mentionsByMessage = new Map<string, string[]>();
  for (const row of mentionRows) {
    const list = mentionsByMessage.get(row.message_id) || [];
    list.push(row.user_id);
    mentionsByMessage.set(row.message_id, list);
  }

  // Reply previews: resolve parents (mostly present in this same page).
  const inPage = new Map(stored.map((m) => [m.id, m]));
  const missing = [
    ...new Set(
      messages
        .map((m) => m.replyTo)
        .filter((id): id is string => Boolean(id) && !inPage.has(id as string)),
    ),
  ];
  const fetched = new Map<string, { author: string; content: string; channel_id: string | null }>();
  if (missing.length) {
    const rows = await queryByIds<{
      id: string;
      author: string;
      content: string;
      channel_id: string | null;
    }>(db, "SELECT id, author, content, channel_id FROM messages WHERE deleted_at IS NULL AND id IN", missing);
    for (const row of rows) {
      fetched.set(row.id, { author: row.author, content: row.content, channel_id: row.channel_id });
    }
  }

  for (const message of messages) {
    const emojis = byMessage.get(message.id);
    if (emojis) {
      message.reactions = [...emojis.entries()].map(([emoji, v]) => ({
        emoji,
        count: v.count,
        mine: v.mine,
        users: v.users,
      }));
    }
    const mentions = mentionsByMessage.get(message.id);
    if (mentions) message.mentions = mentions;
    const threadCount = threadCounts.get(message.id);
    if (threadCount) message.threadCount = threadCount;
    if (message.replyTo) {
      const parent = inPage.get(message.replyTo) || fetched.get(message.replyTo);
      // A reply only ever quotes its own channel; a parent from anywhere else
      // would show words the reader may not be allowed to see.
      const sameChannel = parent && (parent.channel_id ?? null) === (message.channelId ?? null);
      message.replyPreview = parent && sameChannel
        ? {
            author: parent.author,
            text: isEncryptedContent(parent.content)
              ? ENCRYPTED_FALLBACK_TEXT
              : stripTextStyle(parent.content).slice(0, 120),
          }
        : null;
    }
  }
}

/**
 * Payload fields only Hoffle itself writes: which bot or webhook sent a message,
 * the picture a webhook used, and the Discord bridge's marker. A person's own
 * message never carries them, or anyone could post a fake DISCORD tag or make
 * the bridge take their message for its own echo.
 */
const SERVER_PAYLOAD_FIELDS = ["webhookId", "botId", "avatarUrl", "bridge"];

function withoutServerFields(payload: unknown): unknown {
  if (!payload || typeof payload !== "object" || Array.isArray(payload)) return payload;
  const copy = { ...(payload as Record<string, unknown>) };
  for (const key of SERVER_PAYLOAD_FIELDS) delete copy[key];
  return copy;
}

export interface PostBody {
  channelId?: string;
  channel?: string;
  content?: string;
  attachmentKey?: string;
  link?: string;
  actionLabel?: string;
  audio?: string;
  kind?: string;
  payload?: unknown;
  /** Id of a message in the same channel this one replies to. */
  replyTo?: string;
  /** Whether a reply pings the replied-to message author (defaults to true). */
  replyMention?: boolean;
  /** Extra uploaded keys beyond `attachmentKey`. */
  attachmentKeys?: string[];
  /** Posting into a thread: the id of the message that started it. */
  threadId?: string;
  /** Apps answer in-channel as a bot; this is a private Huddle, so any
   *  signed-in member may do it (that is what /roll and /watch use). */
  asBot?: boolean;
  botName?: string;
  botAvatar?: string;
  /** When a bot message answers a slash command: the command and who ran it. */
  commandText?: string;
  commandBy?: string;
  /** Optional in-character identity attached by the sender while keeping user_id intact. */
  asCharacter?: { name?: string; portraitUrl?: string | null; color?: string | null };
}

export async function POST(request: Request) {
  const db = bindings().DB;
  if (!db) {
    return Response.json(
      { error: "Message storage is not connected." },
      { status: 503 },
    );
  }
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);
  const body = (await request.json()) as PostBody;
  const rate = checkMemoryRateLimit(
    body.asBot ? WRITE_RATE_LIMITS.botReply : WRITE_RATE_LIMITS.message,
    user.id,
  );
  if (!rate.allowed) {
    return Response.json(
      {
        error: `You're sending messages too fast. Wait ${rate.retryAfter}s and try again.`,
        retryAfter: rate.retryAfter,
      },
      { status: 429, headers: { "retry-after": String(rate.retryAfter) } },
    );
  }

  return postMessageAs(db, user, body, {
    origin: new URL(request.url).origin,
    tzOffset: tzFromRequest(request),
  });
}

/** What a message post needs from outside: the hub, when it posts for you. */
export interface PostOptions {
  origin?: string;
  /** Delivers the new message live; defaults to the hub over its binding. */
  publish?: typeof publishMessage;
  /** Who is online, for @here; defaults to asking the hub. */
  online?: () => Promise<string[]>;
  /** The poster's minutes east of UTC, for time-of-day achievements. */
  tzOffset?: number;
}

/**
 * Posts a message as `user`, with every check a typed message gets
 * (membership, bans, timeouts, blocks, automod) plus mentions and pushes.
 * Scheduled messages come through here when they fall due.
 */
export async function postMessageAs(
  db: D1Database,
  user: User,
  body: PostBody,
  options: PostOptions = {},
): Promise<Response> {
  // "@silent hi" posts "hi" without pinging anyone, like Discord.
  const { content, silent: silentPrefix } = takeSilent(body.content?.trim() || "");
  const silent = silentPrefix || isSilentPayload(body.payload);
  const refused = refusedPost(body);
  if (refused) return Response.json({ error: refused }, { status: 400 });
  // The first key stays in attachment_key; any extras go to the JSON column,
  // so existing rows and older clients keep rendering the same way.
  const allKeys = [
    ...(body.attachmentKey ? [body.attachmentKey] : []),
    ...(Array.isArray(body.attachmentKeys) ? body.attachmentKeys : []),
  ]
    .filter((key): key is string => typeof key === "string" && key.length > 0)
    .slice(0, 10)
    .map((key) => key.slice(0, 240));
  const attachmentKey = allKeys[0] || null;
  const extraKeys = allKeys.slice(1);
  const hasPayloadForward = Boolean(
    body.payload &&
      typeof body.payload === "object" &&
      "forwardedFrom" in (body.payload as Record<string, unknown>),
  );
  if (!content && !attachmentKey && !hasPayloadForward) {
    return Response.json({ error: "A message cannot be empty." }, { status: 400 });
  }
  // A server mute covers text-to-speech: no /tts message, so nobody's browser
  // spends anything reading one aloud.
  if (body.payload && typeof body.payload === "object" && "tts" in (body.payload as Record<string, unknown>)) {
    const serverMuted = await db
      .prepare("SELECT 1 FROM server_mutes WHERE target_id = ?")
      .bind(user.id)
      .first();
    if (serverMuted) {
      return Response.json(
        { error: "A moderator muted you, so /tts is off too." },
        { status: 403 },
      );
    }
  }

  // Resolve the channel, falling back to the home server's #general.
  let channelId = body.channelId?.slice(0, 64) || null;
  let channelName = body.channel?.slice(0, 64) || "general";
  let audience: string[] | null = null;
  let serverId: string | null = null;
  /** The kind of channel posted in (announcements go out to their followers). */
  let postedKind: string | null = null;
  /** This member's permissions in the channel, or null when it has no overwrites. */
  let here: number | null = null;
  if (channelId) {
    const channel = await db
      .prepare(
        `SELECT name, kind, server_id, slowmode FROM channels WHERE id = ? AND kind IN (${postableChannelKindsSql()})`,
      )
      .bind(channelId)
      .first<{ name: string; kind: string; server_id: string; slowmode: number | null }>();
    if (!channel) {
      return Response.json({ error: "That channel is gone." }, { status: 404 });
    }
    serverId = channel.server_id;
    postedKind = channel.kind;
    if (channel.kind === "dm") {
      if (!(await isDmMember(db, channelId, user.id))) return unauthorized();
      audience = await channelAudience(db, channelId);
      if (audience) {
        const others = audience.filter((id) => id !== user.id);
        for (const otherId of others) {
          if (await isBlockedBetween(db, user.id, otherId)) {
            return Response.json(
              { error: "You cannot message this user." },
              { status: 403 },
            );
          }
        }
      }
      // A new message brings a closed conversation back into both lists.
      await reopenDmForAll(db, channelId);
    } else {
      // Only members post, and banned members cannot post at all.
      if (!(await canSeeServer(db, channel.server_id, user))) {
        return Response.json(
          { error: "You are not a member of this server." },
          { status: 403 },
        );
      }
      // Channel permissions: a channel this member cannot see is gone, and
      // posting, thread replies and files each need their permission there.
      here = await channelOverwritePermissions(db, user.id, channelId, channel.server_id);
      const allowed = here ?? CHANNEL_DEFAULTS;
      if (!mayView(allowed)) {
        return Response.json({ error: "That channel is gone." }, { status: 404 });
      }
      if (!hasPermission(allowed, body.threadId ? Permission.SEND_MESSAGES_IN_THREADS : Permission.SEND_MESSAGES)) {
        return Response.json({ error: "You can't send messages in this channel." }, { status: 403 });
      }
      if (attachmentKey && !hasPermission(allowed, Permission.ATTACH_FILES)) {
        return Response.json({ error: "You can't upload files in this channel." }, { status: 403 });
      }
      const timedOut = await blockIfTimedOut(db, channelId, user.id);
      if (timedOut) return timedOut;
      const unverified = await blockIfUnverified(db, channel.server_id, user);
      if (unverified) return unverified;

      // Slowmode: one post per cooldown in the channel itself. Thread replies
      // and bot/command replies are not counted; moderators are exempt.
      if (channel.slowmode && !body.threadId && !body.asBot) {
        const wait = await slowmodeWait(db, channelId, user.id, channel.slowmode);
        if (
          wait > 0 &&
          !(await canAny(db, user.id, channel.server_id, Permission.MANAGE_MESSAGES, Permission.MANAGE_CHANNELS))
        ) {
          return slowmodeResponse(wait);
        }
      }

      // The hoffle.online guestbook takes visitors through /api/guestbook;
      // through here, only its moderators may post.
      if (channel.server_id === GUESTBOOK_SERVER_ID) {
        const member = await db
          .prepare("SELECT 1 FROM server_members WHERE server_id = ? AND user_id = ?")
          .bind(GUESTBOOK_SERVER_ID, user.id)
          .first();
        if (!member) return unauthorized();
      }

      // An announcement channel is a read-only feed for everyone without
      // MANAGE_MESSAGES, which is what separates it from a text channel.
      // Threads under an announcement are where members discuss it, so
      // replies there stay open to everyone.
      if (channelKindInfo(channel.kind).moderatorOnlyPosting && !body.threadId) {
        const mayPost = await can(db, user.id, serverId, Permission.MANAGE_MESSAGES);
        if (!mayPost) {
          return Response.json(
            { error: "Only moderators can post announcements here." },
            { status: 403 },
          );
        }
      }
    }
    channelName = channel.name;
  } else {
    if (!(await canSeeServer(db, DEFAULT_SERVER_ID, user))) return unauthorized();
    const channel = await db
      .prepare(
        "SELECT id FROM channels WHERE server_id = ? AND kind = 'text' AND name = ?",
      )
      .bind(DEFAULT_SERVER_ID, channelName)
      .first<{ id: string }>();
    channelId = channel?.id || null;
  }

  // A reply or thread reply must point into this same channel, so a stray id
  // cannot pull another conversation's text into a preview.
  let replyTo = body.replyTo?.slice(0, 64) || null;
  let replyAuthorId: string | null = null;
  if (replyTo && channelId) {
    const parent = await db
      .prepare("SELECT sender_id FROM messages WHERE id = ? AND channel_id = ? AND deleted_at IS NULL")
      .bind(replyTo, channelId)
      .first<{ sender_id: string | null }>();
    if (!parent) replyTo = null;
    else replyAuthorId = parent.sender_id || null;
  }
  const threadId = body.threadId?.slice(0, 64) || null;
  if (threadId) {
    const root = channelId
      ? await db
          .prepare("SELECT 1 FROM messages WHERE id = ? AND channel_id = ? AND thread_id IS NULL")
          .bind(threadId, channelId)
          .first()
      : null;
    if (!root) {
      return Response.json({ error: "That thread is gone." }, { status: 404 });
    }
  }
  // A forwarded card is rebuilt from the original message, which the sender
  // must be able to read; nothing about it is taken from the client.
  let payload = withoutServerFields(body.payload);
  if (hasPayloadForward) {
    const forwarded = await forwardedCard(
      db,
      (body.payload as { forwardedFrom?: { id?: unknown } }).forwardedFrom?.id,
      user,
    );
    if (!forwarded) {
      return Response.json({ error: "That message can't be forwarded." }, { status: 403 });
    }
    payload = { ...(body.payload as Record<string, unknown>), forwardedFrom: forwarded };
  }
  payload = withImageAlts(payload, allKeys);
  if (silent) {
    payload = { ...(payload && typeof payload === "object" && !Array.isArray(payload) ? payload : {}), silent: true };
  }
  if (body.asCharacter && typeof body.asCharacter === "object" && !body.asBot) {
    const icName = typeof body.asCharacter.name === "string" ? body.asCharacter.name.trim().slice(0, 48) : "";
    if (icName) {
      const rawPortrait = typeof body.asCharacter.portraitUrl === "string" ? body.asCharacter.portraitUrl.trim() : "";
      const safePortrait =
        rawPortrait.startsWith("/hangout/api/uploads/") ||
        rawPortrait.startsWith("/api/uploads/") ||
        /^https:\/\/[^\s]+$/i.test(rawPortrait)
          ? rawPortrait.slice(0, 300)
          : null;
      const rawColor = typeof body.asCharacter.color === "string" ? body.asCharacter.color.trim() : "";
      const safeColor = /^#[0-9a-fA-F]{6}$/.test(rawColor) ? rawColor : null;
      payload = {
        ...(payload && typeof payload === "object" && !Array.isArray(payload) ? payload : {}),
        ic: { name: icName, portraitUrl: safePortrait, color: safeColor },
      };
    }
  }
  // A forum post wears the tags its author picked from the forum's list;
  // tags anywhere else are dropped.
  const askedTags = requestedTags(payload);
  if (askedTags) {
    const forum = channelId && !threadId ? await findForumChannel(db, channelId) : null;
    const available = forum?.kind === "forum" ? parseForumTags(forum.forum_tags) : [];
    const moderator =
      forum?.kind === "forum"
        ? await canAny(db, user.id, forum.server_id, Permission.MANAGE_MESSAGES, Permission.MANAGE_CHANNELS)
        : false;
    payload = withPostTags(payload, available.length ? pickPostTags(askedTags, available, moderator) : []);
  }

  const stored: StoredMessage = {
    id: crypto.randomUUID(),
    channel: channelName,
    channel_id: channelId,
    user_id: body.asBot ? null : user.id,
    author: body.asBot ? botName(body.botName) : user.display_name,
    avatar: body.asBot
      ? body.botAvatar?.trim().slice(0, 4) || "✦"
      : user.avatar,
    color: body.asBot ? "#b8a6ff" : user.color,
    content:
      content ||
      (hasPayloadForward
        ? "Forwarded a message"
        : /\.(png|jpe?g|gif|webp|avif|svg)$/i.test(attachmentKey || "")
          ? "Shared an image"
          : attachmentKey?.toLowerCase().endsWith(".pdf")
            ? "Shared a PDF document"
            : /\.(mp4|webm|mov|m4v|ogv|mkv)$/i.test(attachmentKey || "")
              ? "Shared a video"
              : /\.(mp3|wav|ogg|m4a|aac|flac|opus)$/i.test(attachmentKey || "")
                ? "Shared an audio file"
                : attachmentKey
                  ? "Shared a file"
                  : "Shared an attachment"),
    attachment_key: attachmentKey,
    is_bot: body.asBot ? 1 : 0,
    created_at: new Date().toISOString(),
    link: safeLink(body.link),
    action_label: body.actionLabel?.trim().slice(0, 80) || null,
    audio_url: safeAudio(body.audio),
    kind: body.kind?.trim().slice(0, 32) || null,
    payload: payload ? JSON.stringify(stripServerOnly(payload)).slice(0, 8000) : null,
    reply_to: replyTo,
    attachments: extraKeys.length ? JSON.stringify(extraKeys) : null,
    thread_id: threadId,
    // Command attribution only makes sense on a bot answer, and it always
    // names the person who really sent it.
    command_text: body.asBot ? redactSecrets(body.commandText?.trim() || "").slice(0, 200) || null : null,
    command_by: body.asBot ? user.display_name : null,
    sender_id: user.id,
  };

  // Resolve @mentions before writing anything: automod needs the count, and a
  // refused message must leave no row behind. A handle can be a username or a
  // role name; a role expands to its members.
  const handles = content && !isEncryptedContent(content) ? parseMentionHandles(content) : [];
  let mentionedIds: string[] = [];
  if (handles.length && channelId) {
    const placeholders = handles.map(() => "?").join(",");
    const [userRows, roleRows] = await Promise.all([
      // Only people who can see this channel can be mentioned (and pushed).
      serverId && !audience
        ? db
            .prepare(
              `SELECT u.id FROM users u
                 JOIN server_members m ON m.user_id = u.id AND m.server_id = ?
                WHERE u.username_lower IN (${placeholders})`,
            )
            .bind(serverId, ...handles)
            .all()
        : db
            .prepare(`SELECT id FROM users WHERE username_lower IN (${placeholders})`)
            .bind(...handles)
            .all(),
      // Role names can hold spaces, so they're matched by handle in JS
      // ("Game Master" is written @Game-Master).
      serverId
        ? db
            .prepare(
              `SELECT mr.user_id AS id, r.name AS name
                 FROM roles r
                 JOIN member_roles mr ON mr.role_id = r.id
                WHERE r.server_id = ?`,
            )
            .bind(serverId)
            .all()
        : Promise.resolve({ results: [] as Array<{ id: string; name: string }> }),
    ]);
    const roleMemberIds = ((roleRows.results || []) as Array<{ id: string; name: string }>)
      .filter((row) => handles.some((handle) => handleMatchesName(handle, row.name)))
      .map((row) => row.id);
    // @everyone pings every member of the server; @here only those online.
    // Both need MENTION_EVERYONE, and mean nothing in DMs.
    const wantsEveryone = handles.includes("everyone");
    const wantsHere = handles.includes("here");
    let broadcastIds: string[] = [];
    if (
      (wantsEveryone || wantsHere) &&
      serverId &&
      !audience &&
      (here !== null
        ? hasPermission(here, Permission.MENTION_EVERYONE)
        : await can(db, user.id, serverId, Permission.MENTION_EVERYONE))
    ) {
      const members = await db
        .prepare("SELECT user_id FROM server_members WHERE server_id = ?")
        .bind(serverId)
        .all<{ user_id: string }>();
      broadcastIds = (members.results || []).map((row) => row.user_id);
      if (!wantsEveryone) {
        const online = new Set(
          options.online ? await options.online() : (await hubState())?.online || [],
        );
        broadcastIds = broadcastIds.filter((id) => online.has(id));
      }
    }
    mentionedIds = [
      ...new Set([
        ...(userRows.results || []).map((r) => (r as { id: string }).id),
        ...roleMemberIds,
        ...broadcastIds,
      ]),
    ].filter((id) => id !== user.id && (!audience || audience.includes(id)));
    // Nobody gets pinged (or a push) from a channel they cannot see.
    if (here !== null && serverId && channelId && mentionedIds.length) {
      mentionedIds = await channelViewers(db, channelId, serverId, mentionedIds);
    }
  }

  // ---- Automod ------------------------------------------------------------
  // Skipped for DMs (a server's rules must not police a private conversation)
  // and for anyone who can moderate — otherwise the first thing a keyword rule
  // does is lock an admin out of their own server. Bot-flagged posts come from
  // a member's browser, so they still get the keyword and mention rules.
  if (serverId && !audience) {
    const refused = await enforceAutomod(db, {
      serverId,
      channelId,
      userId: user.id,
      text: stored.content,
      mentionCount: mentionedIds.length,
      asBot: Boolean(body.asBot),
      mayModerate: () => can(db, user.id, serverId!, Permission.MODERATE),
    });
    if (refused) return refused;
  }

  await db
    .prepare(
      `INSERT INTO messages
       (id, channel, channel_id, user_id, author, avatar, color, content, attachment_key,
        is_bot, created_at, link, action_label, audio_url, kind, payload, reply_to, attachments,
        thread_id, command_text, command_by, sender_id)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    )
    .bind(
      stored.id,
      stored.channel,
      stored.channel_id,
      stored.user_id,
      stored.author,
      stored.avatar,
      stored.color,
      stored.content,
      stored.attachment_key,
      stored.is_bot,
      stored.created_at,
      stored.link,
      stored.action_label,
      stored.audio_url,
      stored.kind,
      stored.payload,
      stored.reply_to,
      stored.attachments,
      stored.thread_id,
      stored.command_text,
      stored.command_by,
      stored.sender_id,
    )
    .run();

  // Grant any achievements this message unlocked (e.g. message-count tiers).
  // Best effort: a failure here never stops the message itself.
  let newAchievements: string[] = [];
  try {
    newAchievements = await evaluateAndAward(db, user.id, {
      sources: ["messages", "days"],
      tzOffset: options.tzOffset,
    });
  } catch {
    // Ignored.
  }

  const message = publicMessage(stored);

  // A reply mentions the original message author unless the sender turned it off.
  if (
    replyTo &&
    body.replyMention !== false &&
    replyAuthorId &&
    replyAuthorId !== user.id &&
    (!audience || audience.includes(replyAuthorId)) &&
    !mentionedIds.includes(replyAuthorId)
  ) {
    const canSee =
      serverId && channelId && !audience
        ? (await channelViewers(db, channelId, serverId, [replyAuthorId])).includes(replyAuthorId)
        : true;
    if (canSee) mentionedIds.push(replyAuthorId);
  }

  // Record the mentions resolved before the insert. Doing it here keeps the
  // write after the message row exists, so an automod refusal above cannot
  // leave orphaned mention rows behind.
  if (mentionedIds.length && channelId) {
    await db.batch(
      mentionedIds.map((id) =>
        db
          .prepare(
            "INSERT OR IGNORE INTO mentions (message_id, user_id, channel_id, created_at) VALUES (?, ?, ?, ?)",
          )
          .bind(stored.id, id, channelId, stored.created_at),
      ),
    );
    message.mentions = mentionedIds;
  }

  // Resolve the reply preview for the pushed event, if any.
  if (stored.reply_to) {
    const parent = await db
      .prepare("SELECT author, content FROM messages WHERE id = ?")
      .bind(stored.reply_to)
      .first<{ author: string; content: string }>();
    if (parent) {
      message.replyPreview = {
        author: parent.author,
        text: isEncryptedContent(parent.content)
          ? ENCRYPTED_FALLBACK_TEXT
          : stripTextStyle(parent.content).slice(0, 120),
      };
    }
  }

  await (options.publish ?? publishMessage)(channelId || channelName, message, audience);

  // Connected Discord bots see the same message. This runs after the hub
  // publish so a slow or absent gateway never delays the sender's own tabs.
  afterResponse(dispatchMessage("MESSAGE_CREATE", stored, { origin: options.origin }));
  // Built-in Community Bot XP & leveling + custom commands (human messages in server channels only).
  if (!body.asBot && serverId && serverId !== DM_SERVER_ID && channelId) {
    afterResponse(
      awardMessageXp(db, {
        serverId,
        channelId,
        userId: user.id,
        displayName: user.display_name,
        username: user.username,
      }).catch(() => null),
    );
    afterResponse(
      maybeRunCustomCommand(db, {
        serverId,
        channelId,
        userId: user.id,
        username: user.username,
        displayName: user.display_name,
        content: stored.content,
      }).catch(() => false),
    );
  }
  // A post in an announcement channel goes out to every channel following it.
  if (postedKind === "announcement" && channelId && !threadId) {
    afterResponse(deliverToFollowers(db, channelId, stored).catch(() => 0));
  }

  const pushTargets = new Set<string>();
  if (message.mentions) {
    for (const id of message.mentions) pushTargets.add(id);
  }
  if (audience) {
    for (const id of audience) {
      if (id !== user.id) pushTargets.add(id);
    }
  }
  // Someone's keyword was said: it notifies them the way a mention would.
  const keywordTargets =
    serverId && channelId && !audience && !silent && stored.content
      ? await keywordListeners(db, serverId, channelId, user.id, stripTextStyle(stored.content))
      : [];
  for (const id of keywordTargets) pushTargets.add(id);
  // A silent message still counts as unread and as a mention, but pushes no one.
  if (pushTargets.size > 0 && !silent) {
    // Filter pushTargets by per-channel or per-server notification levels and temporary mutes.
    const targetIds = Array.from(pushTargets);
    const channelKey = stored.channel_id || "";
    const serverKey = serverId ? `server:${serverId}` : "";
    const mentionsSet = new Set([...(message.mentions || []), ...keywordTargets]);

    try {
      const placeholders = targetIds.map(() => "?").join(",");
      const prefRows = await db
        .prepare(
          `SELECT user_id, channel_id, level, muted_until FROM channel_prefs WHERE user_id IN (${placeholders}) AND channel_id IN (?, ?)`,
        )
        .bind(...targetIds, channelKey, serverKey)
        .all<{ user_id: string; channel_id: string; level: string; muted_until?: string | null }>();

      const nowIso = new Date().toISOString();
      const userPrefs = new Map<string, { channelLevel?: string; serverLevel?: string; isMuted?: boolean }>();

      for (const row of prefRows.results || []) {
        let entry = userPrefs.get(row.user_id);
        if (!entry) {
          entry = {};
          userPrefs.set(row.user_id, entry);
        }
        const isTempMuted = Boolean(row.muted_until && row.muted_until > nowIso);
        if (row.channel_id === channelKey) {
          entry.channelLevel = row.level;
          if (isTempMuted) entry.isMuted = true;
        } else if (row.channel_id === serverKey) {
          entry.serverLevel = row.level;
          if (isTempMuted) entry.isMuted = true;
        }
      }

      for (const tid of targetIds) {
        const pref = userPrefs.get(tid);
        if (pref?.isMuted) {
          pushTargets.delete(tid);
          continue;
        }
        const effectiveLevel = pref?.channelLevel || pref?.serverLevel || "all";
        if (effectiveLevel === "nothing") {
          pushTargets.delete(tid);
        } else if (effectiveLevel === "mentions") {
          if (!mentionsSet.has(tid)) {
            pushTargets.delete(tid);
          }
        }
      }
    } catch {
      // In case of query failure, proceed with default pushTargets
    }

    if (pushTargets.size > 0) {
      // Awaited: a Worker may drop un-awaited work once the response is sent,
      // which silently lost these notifications. sendPushNotifications never throws.
      await sendPushNotifications(db, Array.from(pushTargets), {
        title: stripTextStyle(stored.author),
        body: isEncryptedContent(stored.content)
          ? "New encrypted message"
          : stored.content
            ? stripTextStyle(stored.content).slice(0, 120)
            : "Shared an attachment",
        url: `/hangout`,
        tag: `msg-${stored.channel_id || stored.channel}`,
      });
    }
  }

  return Response.json({ message, newAchievements }, { status: 201 });
}

/** At most this many keyword matches are notified per message. */
const KEYWORD_PUSH_LIMIT = 25;

/**
 * Members of the server who asked to hear about a word in this message and
 * can see the channel it was said in. Never the author. Best effort: a failed
 * lookup notifies nobody.
 */
async function keywordListeners(
  db: D1Database,
  serverId: string,
  channelId: string,
  authorId: string,
  text: string,
): Promise<string[]> {
  try {
    const rows = await db
      .prepare(
        `SELECT u.id, u.notify_prefs FROM users u
           JOIN server_members m ON m.user_id = u.id
          WHERE m.server_id = ? AND u.id != ? AND u.notify_prefs LIKE '%"keywords":["%'`,
      )
      .bind(serverId, authorId)
      .all<{ id: string; notify_prefs: string | null }>();
    const hits = (rows.results || [])
      .filter((row) => keywordHit(normalizeNotifyPrefs(row.notify_prefs), text) !== null)
      .map((row) => row.id)
      .slice(0, KEYWORD_PUSH_LIMIT);
    // A private channel's words stay with the people who can read it.
    return hits.length ? await channelViewers(db, channelId, serverId, hits) : [];
  } catch {
    return [];
  }
}

/** The names a signed-in member's browser may post bot answers under. */
// "Huddle Bot" is the old name, still on older messages and older bot builds.
const BOT_NAMES = new Set(["Music + Watch", "D&D Bot", "Hoffle Bot", "Huddle Bot"]);

function botName(raw: string | undefined): string {
  const name = raw?.trim() || "";
  return BOT_NAMES.has(name) ? name : "Hoffle Bot";
}

/**
 * Kinds the server creates itself (games, polls, AI answers, system notices)
 * cannot be posted from a browser, or anyone could fake one.
 */
function refusedPost(body: PostBody): string | null {
  const kind = body.kind?.trim() || "";
  if (kind === "game" || kind === "play" || kind === "listen" || kind === "jam" || kind === "poll" || kind === "ai" || kind.startsWith("system")) {
    return "That kind of message can't be posted directly.";
  }
  return null;
}

/**
 * Image descriptions arrive keyed by upload key: keep only this message's own
 * attachments, as trimmed text, and drop the field when nothing is left.
 */
function withImageAlts(payload: unknown, keys: string[]): unknown {
  if (!payload || typeof payload !== "object" || Array.isArray(payload)) return payload;
  const { imageAlts: raw, ...rest } = payload as Record<string, unknown>;
  if (raw === undefined) return payload;
  const alts: Record<string, string> = {};
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    for (const key of keys) {
      const alt = (raw as Record<string, unknown>)[key];
      if (typeof alt === "string" && alt.trim()) alts[key] = alt.trim().slice(0, 1000);
    }
  }
  if (Object.keys(alts).length) return { ...rest, imageAlts: alts };
  return Object.keys(rest).length ? rest : undefined;
}

/** Only web links and Hoffle's own pages make it onto a message button. */
function safeLink(raw: string | undefined): string | null {
  const value = raw?.trim().slice(0, 1000) || "";
  if (!value) return null;
  if (value.startsWith("/hangout/")) return value;
  try {
    const url = new URL(value);
    return url.protocol === "https:" || url.protocol === "http:" ? url.toString() : null;
  } catch {
    return null;
  }
}

/**
 * Audio plays from our own uploads only. An outside URL would be fetched by
 * every reader's browser, handing their IP address to whoever posted it.
 */
function safeAudio(raw: string | undefined): string | null {
  const value = raw?.trim().slice(0, 1000) || "";
  return /^\/hangout\/api\/uploads\/[^/?#]+$/.test(value) ? value : null;
}

/**
 * Drops payload fields only the server may set: the verified-roll mark, and a
 * voice message's transcript (written by /api/stt/transcribe).
 */
function stripServerOnly(payload: unknown): unknown {
  if (!payload || typeof payload !== "object" || Array.isArray(payload)) return payload;
  const copy = { ...(payload as Record<string, unknown>) };
  delete copy.verified;
  if (copy.voice && typeof copy.voice === "object" && !Array.isArray(copy.voice)) {
    const voice = { ...(copy.voice as Record<string, unknown>) };
    delete voice.transcript;
    copy.voice = voice;
  }
  return copy;
}

/** A forwarded card built from the stored original, if `user` may read it. */
async function forwardedCard(
  db: D1Database,
  rawId: unknown,
  user: { id: string; is_admin?: number },
): Promise<Record<string, unknown> | null> {
  if (typeof rawId !== "string" || !rawId) return null;
  const original = await db
    .prepare(
      `SELECT m.id, m.channel_id, m.user_id, m.author, m.avatar, m.color, m.content,
              m.attachment_key, m.attachments, m.is_bot, m.created_at,
              u.username, u.avatar_url
         FROM messages m
         LEFT JOIN users u ON u.id = m.user_id
        WHERE m.id = ? AND m.deleted_at IS NULL`,
    )
    .bind(rawId.slice(0, 64))
    .first<StoredMessage & { username: string | null; avatar_url: string | null }>();
  if (!original?.channel_id) return null;
  const access = await channelAccess(db, original.channel_id, user);
  if (!access.ok) return null;
  const server = access.channel.isDm
    ? null
    : await db
        .prepare("SELECT name FROM servers WHERE id = ?")
        .bind(access.channel.serverId)
        .first<{ name: string }>();
  const shown = publicMessage({ ...original, channel: "" });
  return {
    id: original.id,
    author: original.author,
    userId: original.user_id || null,
    username: original.username || undefined,
    avatar: original.avatar,
    avatarUrl: original.avatar_url || null,
    color: original.color,
    text: isEncryptedContent(original.content) ? ENCRYPTED_FALLBACK_TEXT : original.content,
    image: shown.image,
    images: shown.images,
    file: shown.file,
    channelName: access.channel.isDm ? undefined : access.channel.name,
    serverName: server?.name,
    createdAt: original.created_at,
  };
}
