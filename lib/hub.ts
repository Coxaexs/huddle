/**
 * The Huddle hub: one Durable Object that every browser holds a WebSocket to.
 *
 * It owns the things that have to be the same for everyone at the same moment —
 * who is online, who is sitting in which voice room, the WebRTC signalling
 * between them, and the shared music player position that makes the seek bar
 * mean the same thing on every screen.
 *
 * Nothing here touches D1: durable data stays in the database, this object only
 * holds live state (plus the player, which is checkpointed so a hibernation or
 * restart does not silently stop the music).
 */

import { DurableObject } from "cloudflare:workers";
import { stopSharedConversion } from "./jellyfin-proxy";
import {
  applyArea,
  applyPawn,
  applyQueue,
  continueWatch,
  sanitizeAreaOp,
  sanitizeShared,
  type AreaOp,
  type Initiative,
  type PawnOp,
  type QueueOp,
  type TableArea,
  type TableCharacter,
  type TableFog,
  type TableMap,
  type TableMood,
  type TablePawn,
  type TablePing,
  type WatchQueue,
  type WatchState,
} from "./lounge-shared";
import { SYNTH_HUB_BUDGET, cleanSynthPlay } from "./gesture-synth";
import { CLUB_CHEERS, CLUB_CROWD_KINDS, cleanClubBatch, type ClubCrowdKind } from "./club-feed";
import { CLUB_DECKS_SEAT, DEFAULT_DESK, cleanClubDesk, cleanClubFx, type ClubDesk } from "./club-desk";
import { collectDueEventNotices, nextEventAlarm } from "./events";
import { can, hasPermission, Permission } from "./permissions";
import {
  applyOverwrites,
  loadOverwrites,
  mayView,
  memberAccessMany,
  type ChannelOverwrite,
  type MemberAccess,
} from "./channel-permissions";
import { initialSpeakAllowed, resolveSeatMute } from "./stage";
import { sendPushNotifications } from "./push";
import { djControl, type DjControl } from "./musicbot";
import { deliverDueReminders, nextReminderAlarm } from "./reminders";
import { deliverDueDigest, nextDigestAlarm } from "./digest";
import { addVoiceSeconds, evaluateAndAward } from "./achievements";
import { allDisabledFeatures } from "./features";
import { nextBigUploadAlarm, sweepBigUploads } from "./big-uploads";
import { deliverDueScheduled, nextScheduledAlarm } from "./scheduled";
import { clearExpiredStatuses, nextStatusExpiryAlarm } from "./status-expiry";
import { deliverDueRecaps, nextRecapAlarm } from "./recap";
import { deliverDueTimers } from "./community-bot/timers";
import { endDueGiveaways } from "./community-bot/giveaways";
import { deliverDueBirthdays } from "./community-bot/birthdays";
import { syncAllServerStats } from "./community-bot/server-stats";
import {
  maybeCreateTempVoiceChannel,
  maybeDeleteEmptyTempVoiceChannel,
} from "./community-bot/temp-voice";
import { nextFeedAlarm, pollDueFeeds } from "./feeds";
import {
  NOTES_CHUNK,
  NOTES_GRACE_MS,
  NOTES_MAX_LINES,
  postSessionRecap,
  type NoteLine,
  type SessionNotesState,
} from "./session-notes";
import { publicMessage } from "../app/api/messages/route";
import { isBlockedBetween } from "./friends";
import { MAX_WHISPER_TARGETS } from "./whisper";
import { DEFAULT_SERVER_ID, DM_SERVER_ID } from "./schema";
import { bridgedVoiceRooms } from "./discord-bridge";
import { companionInitiative, layCompanionPawns, notifyDndTable, placeCompanionPawn, tableInitiative, tableView, type CompanionInitiative, type CompanionPawn, type DndTableOp } from "./dnd-table";
import { issueResumeTicket, resumedJoinedAt, verifyResumeTicket } from "./resume-ticket";
import { liveKitClients, liveKitRooms, removeFromLiveKit, silenceInLiveKit } from "./livekit-admin";
import {
  emptySweepState,
  LIVEKIT_SWEEP_EVERY_MS,
  LIVEKIT_TOKEN_TTL_MS,
  planSweep,
  splitIdentity,
  type LiveKitSweepState,
} from "./livekit-sweep";
import {
  DEFAULT_SECOND_SCREEN_STATE,
  mergeSecondScreenState,
  SECOND_SCREEN_PAIR_TTL_MS,
  type SecondScreenState,
} from "./second-screen";
import {
  emptyPlayer,
  LIVE_OWNED_ACTIONS,
  liveTrack,
  LONG_HISTORY_LIMIT,
  playbackPosition,
  type ClientEvent,
  type LoungeVenue,
  isLoungeVenue,
  type LoungeWirePose,
  type PlayerAction,
  type PlayedTrack,
  type PlayerState,
  type RecordingState,
  type RoomWatch,
  type ServerEvent,
  type Track,
  type VoiceParticipant,
  type PlayEvent,
} from "./protocol";

export interface Attachment {
  connectionId: string;
  userId: string;
  username: string;
  displayName: string;
  avatar: string;
  avatarUrl: string | null;
  color: string;
  channelId: string | null;
  voiceChannelId: string | null;
  /** Hub-clock ms this seat was taken; null whenever voiceChannelId is null. */
  voiceJoinedAt: number | null;
  muted: boolean;
  deafened: boolean;
  important?: boolean;
  /** Holds the room's karaoke lead (see VoiceParticipant.karaokeLead). */
  karaokeLead?: boolean;
  /** Priority Speaker switched on (only ever true while priorityAllowed). */
  prioritySpeaker?: boolean;
  /** Holds PRIORITY_SPEAKER in this room's server; decided on join. */
  priorityAllowed?: boolean;
  /** Stage rooms: this seat is asking for the floor. */
  handRaised?: boolean;
  /** When the hand went up (hub clock), so hosts can take hands in order. */
  handRaisedAt?: number | null;
  /**
   * Stage rooms: this seat may be heard. Absent means "not yet decided", which
   * for a stage is the same as no: the floor is granted, never assumed.
   */
  speakAllowed?: boolean;
  /** Living room spot in the current voice room; cleared on any room change. */
  lounge?: LoungeWirePose | null;
  /** The room the whole call is hanging out in; kept on every seat so it outlives whoever chose it. */
  loungeVenue?: LoungeVenue;
  /** MediaStream ids so receivers can tell a camera from a screen share. */
  cameraStreamId: string | null;
  screenStreamId: string | null;
  /** Hub-clock ms the current screen share started. */
  screenStartedAt?: number | null;
  /** Media goes through LiveKit rather than the mesh; see VoiceParticipant.sfu. */
  sfu?: boolean;
  bot: boolean;
  recorder: boolean;
  /**
   * A socket of the Discord bridge service: a Discord person's seat (with
   * `discord`), or its monitor (without). Either sees only the voice rooms
   * paired with a Discord voice channel, and a seat may sit only in one.
   */
  bridge?: boolean;
  /** A Discord person's seat, carried in by the bridge (VoiceParticipant.discord). */
  discord?: boolean;
  /** Connected but appearing offline: left out of every presence list. */
  invisible?: boolean;
  /**
   * The music bot's light feed for a room's club (a room shard socket): it only
   * sends, so it sits in no voice room and on no roster; channelId is its room.
   */
  feed?: boolean;
  /** A room shard socket (?room=): the room's live traffic goes here, its living room poses included. */
  shard?: boolean;
  /** This seat has the club open: the music bot's lights reach it. */
  clubWatch?: boolean;
  /**
   * A dead socket whose connection resumed on a new one (see handleSocket):
   * its seat and everything keyed by its id belong to the new socket now.
   */
  replaced?: boolean;
}

/**
 * The seat a resumed connection takes over from the socket it replaces: where
 * it sits and what it is doing stay, who it is comes from the new connect.
 */
export function resumedSeat(fresh: Attachment, old: Attachment): Attachment {
  const { connectionId, userId, username, displayName, avatar, avatarUrl, color, bot, recorder, invisible, shard, feed, bridge, discord } = fresh;
  return { ...old, connectionId, userId, username, displayName, avatar, avatarUrl, color, bot, recorder, invisible, shard, feed, bridge, discord };
}

/** A name for a room's shared Jellyfin conversion. */
const newWatchSession = () => crypto.randomUUID().replace(/-/g, "").slice(0, 20);

/** A stream preview frame: a base64 JPEG data URL, about 15-30 KB at 320×180. */
const STREAM_PREVIEW_IMAGE = /^data:image\/jpeg;base64,[A-Za-z0-9+/]+=*$/;
const STREAM_PREVIEW_MAX = 80_000;

/** How long after the last track ends before the bot leaves the room. */
const IDLE_LEAVE_MS = 60_000;

/**
 * Music playing to a voice room with nobody in it stops after this long, and
 * the bot leaves with it (on Discord the bot leaves after 30 s alone).
 */
export const EMPTY_ROOM_STOP_MS = 5 * 60_000;

/**
 * Ceiling on the hub's channel-kind cache.
 *
 * Sized for "every voice channel anyone is likely to touch in one wake of the
 * object", not for the whole database: the cache is only meant to spare the hot
 * path a query, and clearing it costs at most one extra read per channel.
 */
const CHANNEL_CACHE_LIMIT = 500;
/** How long the hub trusts its list of voice rooms bridged to Discord. */
const BRIDGED_VOICE_TTL_MS = 20_000;

export class HuddleHub extends DurableObject {
  private players = new Map<string, PlayerState>();
  /** Voice room -> its last LONG_HISTORY_LIMIT plays (/longhistory), newest first. */
  private longHistory = new Map<string, PlayedTrack[]>();
  private longHistoryDirty = false;
  /** People muted for everyone, by user id. */
  private forcedMutes = new Set<string>();
  /** One public active/finalizing recording snapshot per voice channel. */
  private recordings = new Map<string, RecordingState>();
  /** Voice room -> its session notes (/recap start); persisted, the call may outlive a sleep. */
  private sessionNotes = new Map<string, SessionNotesState>();
  /** Voice room -> when its music started playing to nobody (ms); persisted, so a wake doesn't restart the clock. */
  private musicAloneSince = new Map<string, number>();
  /** Voice room -> its note lines, read back from storage on first use after a wake. */
  private readonly noteLines = new Map<string, NoteLine[]>();
  private readonly bindingsEnv: Record<string, unknown>;
  private loaded: Promise<void> | null = null;
  /** Signs resume tickets; kept in storage so it outlives a restart. */
  private resumeKey = "";
  private readonly db: D1Database | null;
  /**
   * channelId -> kind and owning server, for voice rooms only.
   *
   * Read on every voice-join and every stage mute decision, which is far too
   * hot for a query each time. A channel's kind never changes, so a cache entry
   * cannot go stale in a way that matters. Only successful lookups are stored
   * and the map is capped, so a client inventing channel ids cannot grow it
   * without bound.
   */
  private readonly channelCache = new Map<string, { kind: string; serverId: string }>();
  /**
   * userId -> the servers they belong to, so server traffic only reaches its
   * members. Filled lazily for connected people and dropped on every structure
   * change (joins, kicks, bans), which is when it can go stale.
   */
  private readonly memberships = new Map<string, Set<string>>();
  /** DM channelId -> its participants, cleared alongside memberships. */
  private readonly dmAudiences = new Map<string, Set<string>>();
  /**
   * Server channelId -> its permission overwrites ([] for none), and
   * "serverId:userId" -> that member's server-wide standing. Both are cleared on
   * every structure change: role edits, role assignments and channel
   * permission edits all publish one.
   */
  private readonly channelGates = new Map<string, ChannelOverwrite[]>();
  private readonly memberAccess = new Map<string, MemberAccess>();
  private readonly whisperBudget = new Map<string, { second: number; count: number }>();
  /**
   * The latest preview frame of each live screen share, by connection. Memory
   * only: a frame is two minutes old at most and a restart just waits for the next.
   */
  /** Each room's current watch-party film and when it started, for the channel list. */
  private readonly watchSince = new Map<string, { url: string; title: string; at: number; viewers: string[] }>();
  /** What each seat is watching (see the "watching" event); memory only, clients resend on reconnect. */
  private readonly watchingBy = new Map<string, { screens: Set<string>; party: boolean }>();
  private readonly streamPreviews = new Map<string, { image: string; title: string | null; at: number }>();
  /** userId -> when they last rang someone, to stop push-notification spam. */
  private readonly lastRing = new Map<string, number>();
  /**
   * Channel broadcasts wait on an audience lookup, so they are chained: a
   * roster snapshot must never overtake the one sent before it.
   */
  private outbox: Promise<void> = Promise.resolve();
  /** connectionId -> caption lines sent this second, to cap a chatty tab. */
  private readonly captionBudget = new Map<string, { second: number; count: number }>();
  /** When each person last had typing passed on to bots, per channel. */
  private readonly botTypingAt = new Map<string, number>();
  /** connectionId -> living room poses relayed this second. */
  private readonly loungeBudget = new Map<string, { second: number; count: number }>();
  private readonly synthBudget = new Map<string, { second: number; count: number }>();
  private readonly clubBudget = new Map<string, { second: number; count: number }>();
  /** Feed socket connectionId -> when it was last told nobody has the club open. */
  private readonly clubIdleAt = new Map<string, number>();
  /** connectionId -> light desk changes and moments sent this second. */
  private readonly clubDeskBudget = new Map<string, { second: number; count: number }>();
  /** connectionId -> the crowd's taps and cheers passed to the DJ this second. */
  private readonly clubCrowdBudget = new Map<string, { second: number; count: number }>();
  /** voice room -> its club's light desk and who last set it; persisted, like the living room's shared state. */
  private clubDesks: Record<string, { desk: ClubDesk; by: string | null }> | null = null;
  /** In-memory attachment cache to avoid O(N) structured-clone deserialization on every 10Hz frame. */
  private readonly attachmentCache = new WeakMap<WebSocket, Attachment>();
  /** voice room -> its shared living room state; persisted, since the object may sleep mid-call. */
  private loungeShared: Record<string, Record<string, unknown>> | null = null;
  /** Whether this start has armed the alarm yet (see handleSocket). */
  private alarmChecked = false;
  /** connectionId -> when they last changed shared state, to keep it from being spammed. */
  private readonly sharedAt = new Map<string, number>();
  /** voice room -> when its living room venue was last changed. */
  private readonly venueChangedAt = new Map<string, number>();

  constructor(ctx: DurableObjectState, env: unknown) {
    super(ctx, env as never);
    this.bindingsEnv = (env as Record<string, unknown> | null) ?? {};
    this.db = (env as { DB?: D1Database } | null)?.DB ?? null;
    // Answer the client keepalive ping in the runtime itself, so an idle tab's
    // ping never wakes this object from hibernation to run JS. The pong carries
    // no serverNow on purpose — the client only takes the clock from real
    // events, and ignores a missing one — so a static reply is safe.
    this.ctx.setWebSocketAutoResponse(
      new WebSocketRequestResponsePair(
        JSON.stringify({ t: "ping" }),
        JSON.stringify({ t: "pong" }),
      ),
    );
  }

  private async load(): Promise<void> {
    if (!this.loaded) {
      this.loaded = (async () => {
        const stored =
          await this.ctx.storage.get<Record<string, PlayerState>>("players");
        for (const [channelId, state] of Object.entries(stored || {})) {
          this.players.set(channelId, state);
        }
        const played =
          await this.ctx.storage.get<Record<string, PlayedTrack[]>>("longHistory");
        for (const [channelId, list] of Object.entries(played || {})) {
          this.longHistory.set(channelId, list);
        }
        const mutes = await this.ctx.storage.get<string[]>("forcedMutes");
        for (const userId of mutes || []) this.forcedMutes.add(userId);
        const recordings =
          await this.ctx.storage.get<Record<string, RecordingState>>("recordings");
        for (const [channelId, state] of Object.entries(recordings || {})) {
          this.recordings.set(channelId, state);
        }
        const notes = await this.ctx.storage.get<Record<string, SessionNotesState>>("sessionNotes");
        for (const [channelId, state] of Object.entries(notes || {})) {
          this.sessionNotes.set(channelId, state);
        }
        const alone = await this.ctx.storage.get<Record<string, number>>("musicAloneSince");
        for (const [channelId, since] of Object.entries(alone || {})) {
          this.musicAloneSince.set(channelId, since);
        }
        let resumeKey = await this.ctx.storage.get<string>("resumeKey");
        if (!resumeKey) {
          resumeKey = crypto.randomUUID() + crypto.randomUUID();
          await this.ctx.storage.put("resumeKey", resumeKey);
        }
        this.resumeKey = resumeKey;
      })().catch((error) => {
        // A failed read must not poison the object for its whole lifetime:
        // drop the cached promise so the next request retries from scratch.
        this.loaded = null;
        throw error;
      });
    }
    return this.loaded;
  }

  private async persistPlayers(): Promise<void> {
    await this.ctx.storage.put(
      "players",
      Object.fromEntries(this.players.entries()),
    );
    if (this.longHistoryDirty) {
      this.longHistoryDirty = false;
      await this.ctx.storage.put(
        "longHistory",
        Object.fromEntries(this.longHistory.entries()),
      );
    }
  }

  /** A track just left the player: into /history and /longhistory. */
  private remember(state: PlayerState, track: Track): void {
    // The melody is only for singing along while it plays.
    const { melody: _melody, ...kept } = track;
    state.history = [kept, ...(state.history || [])].slice(0, 25);
    const played: PlayedTrack = {
      title: track.title,
      artist: track.artist,
      duration: track.duration,
      pageUrl: track.pageUrl,
      playedAt: Date.now(),
    };
    this.longHistory.set(
      state.channelId,
      [played, ...(this.longHistory.get(state.channelId) || [])].slice(0, LONG_HISTORY_LIMIT),
    );
    this.longHistoryDirty = true;
  }

  // ---------------------------------------------------------------- routing

  async fetch(request: Request): Promise<Response> {
    const response = await this.route(request);
    // Broadcasts queued while handling (rosters, players) leave before we answer.
    await this.outbox;
    return response;
  }

  private async route(request: Request): Promise<Response> {
    await this.load();
    const url = new URL(request.url);

    if (url.pathname === "/socket") {
      return this.handleSocket(request, url);
    }
    if (url.pathname === "/listen") {
      return this.handleListener(request, url);
    }
    if (url.pathname === "/broadcast" && request.method === "POST") {
      const body = (await request.json()) as {
        channelId: string;
        message: unknown;
        /** User ids allowed to see it; absent means everyone (DMs use this). */
        audience?: string[] | null;
      };
      await this.publishChannelMessage(body.channelId, body.message, body.audience);
      return Response.json({ ok: true });
    }
    if (url.pathname === "/event" && request.method === "POST") {
      const body = (await request.json()) as {
        channelId: string;
        event: Record<string, unknown>;
        audience?: string[] | null;
      };
      await this.broadcastTo(
        body.channelId,
        {
          ...(body.event as object),
          channelId: body.channelId,
          serverNow: Date.now(),
        } as ServerEvent,
        { audience: body.audience },
      );
      return Response.json({ ok: true });
    }
    if (url.pathname === "/recording" && request.method === "POST") {
      const body = (await request.json()) as {
        channelId: string;
        state: RecordingState | null;
      };
      if (!body.channelId) return new Response("Bad request", { status: 400 });
      if (body.state) this.recordings.set(body.channelId, body.state);
      else this.recordings.delete(body.channelId);
      await this.ctx.storage.put(
        "recordings",
        Object.fromEntries(this.recordings.entries()),
      );
      await this.broadcastTo(body.channelId, {
        t: "recording-state",
        channelId: body.channelId,
        state: body.state,
        serverNow: Date.now(),
      });
      return Response.json({ ok: true });
    }
    if (url.pathname === "/force-mute" && request.method === "POST") {
      const body = (await request.json()) as {
        userId: string;
        muted: boolean;
      };
      if (body.muted) this.forcedMutes.add(body.userId);
      else this.forcedMutes.delete(body.userId);
      await this.ctx.storage.put("forcedMutes", [...this.forcedMutes]);

      this.broadcast({
        t: "force-mute",
        userId: body.userId,
        muted: body.muted,
        serverNow: Date.now(),
      });
      // Refresh whichever room they are sitting in.
      for (const { socket, attachment } of this.sockets()) {
        if (attachment.userId === body.userId && attachment.voiceChannelId) {
          if (body.muted) {
            attachment.important = false;
            this.saveAttachment(socket, attachment);
          }
          this.broadcastVoice(attachment.voiceChannelId);
        }
      }
      return Response.json({ ok: true });
    }
    if (url.pathname === "/move-voice" && request.method === "POST") {
      const body = (await request.json()) as {
        userId: string;
        channelId: string;
      };
      // Only tabs of that account currently sitting in a voice room get moved;
      // the client does the real join so WebRTC renegotiates for the new room.
      let moved = false;
      for (const { socket, attachment } of this.sockets()) {
        if (attachment.bot) continue;
        if (attachment.userId !== body.userId) continue;
        if (!attachment.voiceChannelId) continue;
        if (attachment.voiceChannelId === body.channelId) continue;
        try {
          socket.send(
            JSON.stringify({
              t: "voice-move",
              channelId: body.channelId,
              serverNow: Date.now(),
            } satisfies ServerEvent),
          );
          moved = true;
        } catch {
          // A socket going away will simply not be moved.
        }
      }
      return Response.json({ ok: true, moved });
    }
    if (url.pathname === "/events-changed" && request.method === "POST") {
      await this.runEvents();
      return Response.json({ ok: true });
    }
    if (url.pathname === "/voice-evict" && request.method === "POST") {
      // Moderation (a timeout or a disconnect), or someone disconnecting their
      // own seat from elsewhere: drop this user from any of these voice rooms.
      const body = (await request.json()) as {
        userId: string;
        channelIds: string[];
        reason?: "moderator" | "self";
      };
      const reason = body.reason === "self" ? "self" : "moderator";
      const rooms = new Set(body.channelIds);
      const emptied = new Set<string>();
      for (const { socket, attachment } of this.sockets()) {
        if (attachment.userId !== body.userId || !attachment.voiceChannelId) continue;
        if (!rooms.has(attachment.voiceChannelId)) continue;
        const room = attachment.voiceChannelId;
        this.saveAttachment(socket, {
          ...attachment,
          voiceChannelId: null,
          voiceJoinedAt: null,
          cameraStreamId: null,
          screenStreamId: null,
        });
        emptied.add(room);
        try {
          socket.send(
            JSON.stringify({ t: "voice-evicted", channelId: room, reason, serverNow: Date.now() } satisfies ServerEvent),
          );
        } catch {
          // Already going away.
        }
      }
      for (const room of emptied) this.broadcastVoice(room);
      // A modified client would ignore voice-evicted and keep its LiveKit
      // connection, or come back on the token it already holds.
      if (reason === "moderator") await this.removeFromLiveKitNow(body.userId, rooms);
      return Response.json({ ok: true, evicted: emptied.size });
    }
    if (url.pathname === "/presence-status" && request.method === "POST") {
      const body = (await request.json()) as { userId: string; invisible: boolean };
      for (const { socket, attachment } of this.sockets()) {
        if (attachment.userId !== body.userId || attachment.bot) continue;
        this.saveAttachment(socket, { ...attachment, invisible: body.invisible });
      }
      this.broadcastPresence();
      return Response.json({ ok: true });
    }
    if (url.pathname === "/achievement" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as { userId?: string; ids?: unknown };
      const ids = Array.isArray(body.ids) ? body.ids.filter((id): id is string => typeof id === "string").slice(0, 50) : [];
      if (body.userId && ids.length) {
        this.broadcast({ t: "achievement", ids, serverNow: Date.now() }, { audience: [body.userId] });
      }
      return Response.json({ ok: true });
    }
    if (url.pathname === "/play" && request.method === "POST") {
      // Play together: "X asks to join" for the host, "you're in" for them.
      const body = (await request.json()) as { userId?: string; event?: PlayEvent };
      if (body.userId && body.event) {
        this.broadcast({ ...body.event, t: "play", serverNow: Date.now() }, { audience: [body.userId] });
      }
      return Response.json({ ok: true });
    }
    if (url.pathname === "/member" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as { userId?: string };
      if (body.userId) {
        this.broadcast({ t: "member", userId: body.userId, serverNow: Date.now() });
      }
      return Response.json({ ok: true });
    }
    if (url.pathname === "/structure" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as { serverId?: string | null };
      // Memberships, DM rosters, channel kinds and permissions may all have changed.
      this.memberships.clear();
      this.dmAudiences.clear();
      this.channelCache.clear();
      this.channelGates.clear();
      this.memberAccess.clear();
      this.broadcast({
        t: "structure",
        ...(body.serverId ? { serverId: body.serverId } : {}),
        serverNow: Date.now(),
      });
      return Response.json({ ok: true });
    }
    if (url.pathname === "/session-notes" && request.method === "POST") {
      const body = (await request.json()) as {
        channelId: string;
        action: "start" | "stop";
        userId: string;
        userName: string;
        postChannelId?: string;
      };
      return Response.json(await this.toggleSessionNotes(body));
    }
    if (url.pathname === "/livekit-watch" && request.method === "POST") {
      // A LiveKit token was just handed out: from here on, its holder needs a
      // seat to stay in the room (see livekit-sweep.ts).
      await this.watchLiveKit(Date.now() + LIVEKIT_TOKEN_TTL_MS + 60_000);
      return Response.json({ ok: true });
    }
    if (url.pathname === "/dnd-table" && request.method === "POST") {
      return Response.json(await this.applyDndTable((await request.json()) as DndTableOp));
    }
    if (url.pathname === "/second-screen" && request.method === "GET") {
      const userId = url.searchParams.get("userId") || "";
      if (!userId) return Response.json({ state: DEFAULT_SECOND_SCREEN_STATE });
      const stored = await this.ctx.storage.get<SecondScreenState>(`secondScreen:${userId}`);
      return Response.json({ state: { ...DEFAULT_SECOND_SCREEN_STATE, ...(stored || {}) } });
    }
    if (url.pathname === "/second-screen" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as { userId?: string; patch?: unknown };
      if (!body.userId) return new Response("Missing userId", { status: 400 });
      const key = `secondScreen:${body.userId}`;
      const current = await this.ctx.storage.get<SecondScreenState>(key);
      const next = mergeSecondScreenState(current, body.patch, Date.now());
      await this.ctx.storage.put(key, next);
      this.broadcast(
        { t: "second-screen", state: next, serverNow: Date.now() },
        { audience: [body.userId] },
      );
      return Response.json({ state: next });
    }
    if (url.pathname === "/second-screen-pair" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as {
        action?: "get" | "rotate" | "resolve" | "revoke";
        userId?: string;
        token?: string;
      };
      const now = Date.now();
      if (body.action === "resolve") {
        const tok = (body.token || "").trim();
        if (!tok) return Response.json({ userId: null });
        const rec = await this.ctx.storage.get<{ userId: string; expiresAt: number }>(`secondScreenPair:${tok}`);
        if (!rec || rec.expiresAt <= now) return Response.json({ userId: null });
        return Response.json({ userId: rec.userId, expiresAt: rec.expiresAt });
      }
      if (!body.userId) return new Response("Missing userId", { status: 400 });
      const userKey = `secondScreenUserPair:${body.userId}`;
      const existing = await this.ctx.storage.get<{ token: string; expiresAt: number }>(userKey);
      if (body.action === "revoke") {
        if (existing?.token) await this.ctx.storage.delete(`secondScreenPair:${existing.token}`);
        await this.ctx.storage.delete(userKey);
        return Response.json({ ok: true });
      }
      if (body.action === "get" && existing && existing.expiresAt > now) {
        return Response.json(existing);
      }
      if (existing?.token) await this.ctx.storage.delete(`secondScreenPair:${existing.token}`);
      const token = Array.from(crypto.getRandomValues(new Uint8Array(24)), (b) => b.toString(16).padStart(2, "0")).join("");
      const expiresAt = now + SECOND_SCREEN_PAIR_TTL_MS;
      await this.ctx.storage.put(userKey, { token, expiresAt });
      await this.ctx.storage.put(`secondScreenPair:${token}`, { userId: body.userId, expiresAt });
      return Response.json({ token, expiresAt });
    }
    if (url.pathname === "/state") {
      return Response.json({
        online: this.onlineUserIds(),
        voice: this.voiceRooms(),
        players: Object.fromEntries(this.players.entries()),
        recordings: Object.fromEntries(this.recordings.entries()),
        serverNow: Date.now(),
      });
    }
    if (url.pathname === "/player" && request.method === "POST") {
      const body = (await request.json()) as {
        channelId: string;
        action: PlayerAction;
      };
      const state = await this.applyPlayerAction(body.channelId, body.action);
      return Response.json({ state, serverNow: Date.now() });
    }
    if (url.pathname === "/player-history" && request.method === "GET") {
      const channelId = url.searchParams.get("channelId") || "";
      return Response.json({ history: this.longHistory.get(channelId) || [] });
    }
    if (url.pathname === "/player" && request.method === "GET") {
      const channelId = url.searchParams.get("channelId") || "";
      return Response.json({
        state: this.players.get(channelId) || emptyPlayer(channelId),
        serverNow: Date.now(),
      });
    }
    return new Response("Not found", { status: 404 });
  }

  private async handleSocket(request: Request, url: URL): Promise<Response> {
    if (request.headers.get("upgrade") !== "websocket") {
      return new Response("Expected a WebSocket", { status: 426 });
    }
    // Once per start: make sure the alarm is set for whatever is due next
    // (the weekly digest has no other trigger to arm it).
    if (!this.alarmChecked) {
      this.alarmChecked = true;
      this.ctx.waitUntil(this.runEvents().catch(() => undefined));
    }

    // A reconnect keeps its old id when its ticket checks out, so its seat and
    // LiveKit identity carry on. After a restart nobody holds the id any more;
    // after a wifi blip this person's own dead socket still does, because the
    // hub has not seen it drop yet. That socket is retired and its seat moves
    // over, so the room never sees them leave and their call is left alone.
    const userId = url.searchParams.get("userId") || "";
    const resumeId = url.searchParams.get("resume") || "";
    const holders = resumeId ? this.sockets().filter((entry) => entry.attachment.connectionId === resumeId) : [];
    const resumable =
      Boolean(userId && resumeId) &&
      holders.every((entry) => entry.attachment.userId === userId) &&
      (await verifyResumeTicket(this.resumeKey, userId, resumeId, url.searchParams.get("ticket") || ""));

    const shardRoom = url.searchParams.get("room")?.trim().slice(0, 64) || null;
    const connId = shardRoom && resumeId ? resumeId : (resumable ? resumeId : crypto.randomUUID());
    const retired = connId === resumeId ? holders.filter((entry) => entry.attachment.userId === userId) : [];
    // The worker only passes feed=1 for the music bot (its club light feed).
    const feed = Boolean(shardRoom) && url.searchParams.get("bot") === "1" && url.searchParams.get("feed") === "1";
    const attachment: Attachment = {
      connectionId: connId,
      userId: url.searchParams.get("userId") || "",
      username: url.searchParams.get("username") || "",
      displayName: url.searchParams.get("displayName") || "",
      avatar: url.searchParams.get("avatar") || "H",
      avatarUrl: url.searchParams.get("avatarUrl") || null,
      color: url.searchParams.get("color") || "#ffd67c",
      channelId: shardRoom,
      voiceChannelId: shardRoom,
      voiceJoinedAt: shardRoom ? Date.now() : null,
      muted: false,
      deafened: false,
      cameraStreamId: null,
      screenStreamId: null,
      bot: url.searchParams.get("bot") === "1",
      recorder: url.searchParams.get("recorder") === "1",
      invisible: url.searchParams.get("invisible") === "1",
      ...(shardRoom ? { shard: true } : {}),
      // Only the worker sets these, and only for the bridge service's token.
      ...(url.searchParams.get("bridge") === "1" ? { bridge: true } : {}),
      ...(url.searchParams.get("bridge") === "1" && url.searchParams.get("discord") === "1" ? { discord: true } : {}),
    };
    if (feed) {
      Object.assign(attachment, { voiceChannelId: null, voiceJoinedAt: null, invisible: true, feed: true });
    }
    if (!attachment.userId) {
      return new Response("Unauthorized", { status: 401 });
    }
    const carried = retired.find((entry) => entry.attachment.voiceChannelId) ?? retired[0];
    if (carried && !feed) Object.assign(attachment, resumedSeat(attachment, carried.attachment));
    for (const entry of retired) {
      this.saveAttachment(entry.socket, { ...entry.attachment, replaced: true });
      try {
        entry.socket.close(4000, "Resumed on a new connection");
      } catch {
        // Already gone.
      }
    }

    const pair = new WebSocketPair();
    const [client, socket] = Object.values(pair);
    // Hibernation-aware: workerd can evict this object between messages and
    // still deliver events, so identity lives on the socket itself.
    this.ctx.acceptWebSocket(socket, [`user:${attachment.userId}`, `conn:${attachment.connectionId}`]);
    this.saveAttachment(socket, attachment);

    // A room shard knows only its own sockets, so its idea of the rooms,
    // presence and players is partial and would overwrite the main hub's in
    // the tab (older pages forward everything a shard sends). It has no
    // handshake to give: the tab is already connected to the main hub.
    if (attachment.shard) {
      this.markSeen(attachment);
      return new Response(null, { status: 101, webSocket: client });
    }

    const ready: ServerEvent = {
      t: "ready",
      connectionId: attachment.connectionId,
      resumeTicket: await issueResumeTicket(this.resumeKey, attachment.userId, attachment.connectionId),
      serverNow: Date.now(),
      online: this.onlineUserIds(),
      // Only rooms, players and recordings in places this person can see.
      voice: await this.visibleRecord(attachment, this.voiceRooms()),
      players: await this.visibleRecord(attachment, Object.fromEntries(this.players.entries())),
      forcedMutes: [...this.forcedMutes],
      recordings: await this.visibleRecord(attachment, Object.fromEntries(this.recordings.entries())),
      sessionNotes: await this.visibleRecord(attachment, Object.fromEntries(this.sessionNotes.entries())),
      watching: await this.visibleRecord(attachment, await this.roomWatches()),
    };
    socket.send(JSON.stringify(ready));
    if (!attachment.feed) this.broadcastPresence();
    this.markSeen(attachment);

    return new Response(null, { status: 101, webSocket: client });
  }

  /**
   * A bot event stream's tap on message traffic for one server. It carries no
   * attachment, so presence, voice and webSocketMessage all skip it.
   */
  private handleListener(request: Request, url: URL): Response {
    if (request.headers.get("upgrade") !== "websocket") {
      return new Response("Expected a WebSocket", { status: 426 });
    }
    const serverId = url.searchParams.get("serverId") || "";
    if (!serverId) return new Response("Bad request", { status: 400 });

    const pair = new WebSocketPair();
    const [client, socket] = Object.values(pair);
    this.ctx.acceptWebSocket(socket, [`listen:${serverId}`]);
    return new Response(null, { status: 101, webSocket: client });
  }

  private async notifyListeners(channelId: string, message: unknown): Promise<void> {
    const { serverId } = await this.channelInfo(channelId);
    if (!serverId) return;
    const listeners = this.ctx.getWebSockets(`listen:${serverId}`);
    if (!listeners.length) return;
    const payload = JSON.stringify({ t: "message", channelId, message });
    for (const socket of listeners) {
      try {
        socket.send(payload);
      } catch {
        // Closing already.
      }
    }
  }

  // ------------------------------------------------------------- websockets

  async webSocketMessage(socket: WebSocket, raw: string | ArrayBuffer) {
    await this.handleClientEvent(socket, raw);
    // Let any broadcasts this event queued go out before the handler settles.
    await this.outbox;
  }

  private async handleClientEvent(socket: WebSocket, raw: string | ArrayBuffer) {
    await this.load();
    if (typeof raw !== "string") return;

    let event: ClientEvent;
    try {
      event = JSON.parse(raw) as ClientEvent;
    } catch {
      return;
    }

    const attachment = this.readAttachment(socket);
    if (!attachment) return;

    switch (event.t) {
      case "ping":
        socket.send(JSON.stringify({ t: "pong", serverNow: Date.now() }));
        return;

      case "subscribe":
        attachment.channelId = event.channelId;
        this.saveAttachment(socket, attachment);
        return;

      case "typing": {
        // Fire-and-forget: everyone else in the channel sees it for a moment.
        if (typeof event.channelId !== "string" || !event.channelId) return;
        // Only from someone who can see the channel. Otherwise anyone could
        // make "typing…" show in any channel of any server by its id, for its
        // members and its bots (and so on Discord, through the bridge).
        const audience = await this.channelAudience(event.channelId).catch(() => null);
        if (!audience?.(attachment)) return;
        await this.broadcastTo(
          event.channelId,
          {
            t: "typing",
            channelId: event.channelId,
            userId: attachment.userId,
            displayName: attachment.displayName,
            serverNow: Date.now(),
          },
          { skipConnectionId: attachment.connectionId, allowed: audience },
        );
        // Bots hear it too (TYPING_START), at most every 8 s per person and
        // channel: the Discord bridge shows "typing…" on the Discord side.
        if (attachment.userId) {
          const key = `${event.channelId}:${attachment.userId}`;
          const now = Date.now();
          if ((this.botTypingAt.get(key) ?? 0) < now - 8000) {
            this.botTypingAt.set(key, now);
            if (this.botTypingAt.size > 2000) this.botTypingAt.clear();
            const typing = import("./discord/dispatch")
              .then(({ dispatchTyping }) => dispatchTyping(event.channelId as string, attachment.userId))
              .catch(() => undefined);
            if (typeof this.ctx?.waitUntil === "function") this.ctx.waitUntil(typing);
          }
        }
        return;
      }

      case "caption": {
        // Only to the people in the same room, only from a seat that may be
        // heard right now (not muted, not server-muted, on stage if a stage).
        const room = attachment.voiceChannelId;
        if (!room || typeof event.text !== "string") return;
        const text = event.text.trim().slice(0, 300);
        if (!text || attachment.muted || this.forcedMutes.has(attachment.userId)) return;
        if ((await this.channelInfo(room)).kind === "stage" && attachment.speakAllowed !== true) return;
        const second = Math.floor(Date.now() / 1000);
        const budget = this.captionBudget.get(attachment.connectionId);
        if (budget?.second === second) {
          if (budget.count >= 6) return;
          budget.count += 1;
        } else {
          this.captionBudget.set(attachment.connectionId, { second, count: 1 });
        }
        const payload = JSON.stringify({
          t: "caption",
          channelId: room,
          connectionId: attachment.connectionId,
          userId: attachment.userId,
          displayName: attachment.displayName,
          text,
          final: Boolean(event.final),
          serverNow: Date.now(),
        } satisfies ServerEvent);
        for (const { socket, attachment: other } of this.sockets()) {
          if (other.voiceChannelId === room && other.connectionId !== attachment.connectionId) {
            socket.send(payload);
          }
        }
        // Finished lines go into the session notes, if the room is keeping them.
        if (event.final && this.sessionNotes.has(room)) {
          await this.addNoteLine(room, { at: Date.now(), name: attachment.displayName, text });
        }
        return;
      }

      case "synth": {
        // Notes, not audio: everyone in the room plays them on their own
        // machine. Like a voice, a server-muted seat or a stage seat without
        // the floor stays silent; a stop always gets through.
        const room = attachment.voiceChannelId;
        const play = cleanSynthPlay(event);
        if (!room || !play) return;
        const sounding = play.notes.length > 0 || play.lead !== null;
        if (sounding) {
          if (this.forcedMutes.has(attachment.userId)) return;
          if ((await this.channelInfo(room)).kind === "stage" && attachment.speakAllowed !== true) return;
          const second = Math.floor(Date.now() / 1000);
          const budget = this.synthBudget.get(attachment.connectionId);
          if (budget?.second === second) {
            if (budget.count >= SYNTH_HUB_BUDGET) return;
            budget.count += 1;
          } else {
            this.synthBudget.set(attachment.connectionId, { second, count: 1 });
          }
        }
        const payload = JSON.stringify({
          t: "synth",
          channelId: room,
          connectionId: attachment.connectionId,
          userId: attachment.userId,
          displayName: attachment.displayName,
          play,
          serverNow: Date.now(),
        } satisfies ServerEvent);
        for (const { socket: other, attachment: peer } of this.sockets()) {
          if (peer.voiceChannelId === room && peer.connectionId !== attachment.connectionId) other.send(payload);
        }
        return;
      }

      case "lounge": {
        const room = attachment.voiceChannelId;
        if (!room) return;
        const num =(value: unknown, limit: number) =>
          typeof value === "number" && Number.isFinite(value) ? Math.max(-limit, Math.min(limit, value)) : null;
        // Wide enough for the biggest room (the meadow is 50 metres across; the cinema's booth sits past its back wall).
        const x = num(event.x, 26);
        const z = num(event.z, 26);
        const facing = num(event.facing, 7);
        if (x === null || z === null || facing === null) return;
        const seat = typeof event.seat === "string" && /^[a-z0-9-]{1,24}$/.test(event.seat) ? event.seat : null;
        const emote = typeof event.emote === "string" && event.emote.length <= 8 ? event.emote : undefined;
        const second = Math.floor(Date.now() / 1000);
        const budget = this.loungeBudget.get(attachment.connectionId);
        if (budget?.second === second) {
          if (budget.count >= 20) return;
          budget.count += 1;
        } else {
          this.loungeBudget.set(attachment.connectionId, { second, count: 1 });
        }
        const venue = isLoungeVenue(event.venue) && event.venue !== "lounge" ? event.venue : undefined;
        const pose: LoungeWirePose = { x, z, facing, seat, ...(venue ? { venue } : {}) };
        attachment.lounge = pose;
        this.saveAttachment(socket, attachment);
        const payload = JSON.stringify({
          t: "lounge",
          channelId: room,
          connectionId: attachment.connectionId,
          pose,
          ...(emote ? { emote } : {}),
          serverNow: Date.now(),
        } satisfies ServerEvent);
        for (const { socket: other, attachment: peer } of this.sockets()) {
          if (peer.voiceChannelId === room && peer.connectionId !== attachment.connectionId) other.send(payload);
        }
        // A cheer in the club is heard by the DJ too.
        if (emote && attachment.clubWatch && (CLUB_CHEERS as readonly string[]).includes(emote)) this.tellClubCrowd(room, attachment, "cheer");
        return;
      }

      case "club-crowd": {
        // More / Chill from someone with the club open, for Real DJ (it follows the room's mood).
        const room = attachment.voiceChannelId;
        if (!room || attachment.bot || !attachment.clubWatch) return;
        if (!(CLUB_CROWD_KINDS as readonly string[]).includes(event.kind)) return;
        this.tellClubCrowd(room, attachment, event.kind);
        return;
      }

      case "club-watch": {
        const room = attachment.voiceChannelId;
        if (!room || attachment.bot) return;
        const on = event.on === true;
        if (Boolean(attachment.clubWatch) !== on) {
          attachment.clubWatch = on;
          this.saveAttachment(socket, attachment);
        }
        if (!on) return;
        // Someone opened the club: a feed that was told nobody had starts again now.
        const wake = JSON.stringify({ t: "club-wake" } satisfies ServerEvent);
        for (const { socket: other, attachment: peer } of this.sockets()) {
          if (peer.feed && peer.channelId === room && this.clubIdleAt.has(peer.connectionId)) {
            this.clubIdleAt.delete(peer.connectionId);
            other.send(wake);
          }
        }
        // And the light desk as the room has it.
        const kept = (await this.loadClubDesks())[room];
        if (kept) socket.send(JSON.stringify({ t: "club-desk", channelId: room, desk: kept.desk, by: kept.by, serverNow: Date.now() } satisfies ServerEvent));
        return;
      }

      case "club-desk":
      case "club-fx": {
        // The light desk is whoever has the decks', or anyone's while they are free.
        const room = attachment.voiceChannelId;
        if (!room || attachment.bot) return;
        const second = Math.floor(Date.now() / 1000);
        const budget = this.clubDeskBudget.get(attachment.connectionId);
        if (budget?.second === second) {
          if (budget.count >= 16) return;
          budget.count += 1;
        } else {
          this.clubDeskBudget.set(attachment.connectionId, { second, count: 1 });
        }
        const dj = this.sockets().find(({ attachment: peer }) =>
          peer.voiceChannelId === room && !peer.bot && peer.lounge?.seat === CLUB_DECKS_SEAT && peer.lounge.venue === "club");
        const allowed = !dj || dj.attachment.connectionId === attachment.connectionId;
        const desks = await this.loadClubDesks();
        const now = Date.now();
        if (event.t === "club-fx") {
          const fx = cleanClubFx(event.fx);
          if (!fx || !allowed) return;
          const payload = JSON.stringify({ t: "club-fx", channelId: room, fx, serverNow: now } satisfies ServerEvent);
          for (const { socket: other, attachment: peer } of this.sockets()) {
            if (peer.voiceChannelId === room && !peer.bot && peer.connectionId !== attachment.connectionId) other.send(payload);
          }
          return;
        }
        const desk = cleanClubDesk(event.desk);
        if (!desk) return;
        if (!allowed) {
          // Someone else is at the decks: put this tab's desk back the way the room has it.
          const kept = desks[room] ?? { desk: DEFAULT_DESK, by: null };
          socket.send(JSON.stringify({ t: "club-desk", channelId: room, desk: kept.desk, by: kept.by, serverNow: now } satisfies ServerEvent));
          return;
        }
        const by = attachment.displayName || attachment.username || null;
        desks[room] = { desk, by };
        await this.ctx.storage.put("clubDesks", desks);
        const payload = JSON.stringify({ t: "club-desk", channelId: room, desk, by, serverNow: now } satisfies ServerEvent);
        for (const { socket: other, attachment: peer } of this.sockets()) {
          // Whoever set it has it already: an echo arriving after their next move would drag the slider back.
          if (peer.voiceChannelId === room && !peer.bot && peer.connectionId !== attachment.connectionId) other.send(payload);
        }
        return;
      }

      case "club": {
        // The music bot's lights, from its feed socket, to whoever has the club open.
        const room = attachment.channelId;
        if (!attachment.feed || !room) return;
        const batch = cleanClubBatch(event);
        if (!batch) return;
        const second = Math.floor(Date.now() / 1000);
        const budget = this.clubBudget.get(attachment.connectionId);
        if (budget?.second === second) {
          if (budget.count >= 30) return;
          budget.count += 1;
        } else {
          this.clubBudget.set(attachment.connectionId, { second, count: 1 });
        }
        const watchers = this.sockets().filter(({ attachment: peer }) => peer.clubWatch && !peer.bot && peer.voiceChannelId === room);
        if (!watchers.length) {
          const now = Date.now();
          if (now - (this.clubIdleAt.get(attachment.connectionId) ?? 0) > 2000) {
            this.clubIdleAt.set(attachment.connectionId, now);
            socket.send(JSON.stringify({ t: "club-idle" } satisfies ServerEvent));
          }
          return;
        }
        this.clubIdleAt.delete(attachment.connectionId);
        const payload = JSON.stringify({ t: "club", channelId: room, ...batch, serverNow: Date.now() } satisfies ServerEvent);
        for (const { socket: other } of watchers) other.send(payload);
        return;
      }

      case "lounge-sync": {
        const room = attachment.voiceChannelId;
        if (!room) return;
        const poses: Array<{ connectionId: string; pose: LoungeWirePose }> = [];
        if (attachment.shard) {
          // The room's shard holds the poses (they're sent here); the venue and shared state are the main hub's.
          for (const { attachment: peer } of this.sockets()) {
            if (peer.voiceChannelId === room && peer.lounge) poses.push({ connectionId: peer.connectionId, pose: peer.lounge });
          }
          socket.send(JSON.stringify({ t: "lounge-state", channelId: room, poses, shard: true, serverNow: Date.now() } satisfies ServerEvent));
          return;
        }
        const shared = (await this.loadLoungeShared())[room];
        let venue: LoungeVenue | undefined;
        for (const { attachment: peer } of this.sockets()) {
          if (peer.voiceChannelId !== room) continue;
          if (peer.lounge) poses.push({ connectionId: peer.connectionId, pose: peer.lounge });
          venue ??= peer.loungeVenue;
        }
        // A newcomer learns the room and keeps it, so it outlasts whoever chose it.
        if (venue && attachment.loungeVenue !== venue) {
          attachment.loungeVenue = venue;
          this.saveAttachment(socket, attachment);
        }
        socket.send(JSON.stringify({ t: "lounge-state", channelId: room, poses, ...(venue ? { venue } : {}), ...(shared && Object.keys(shared).length ? { shared } : {}), serverNow: Date.now() } satisfies ServerEvent));
        return;
      }

      case "lounge-venue": {
        const room = attachment.voiceChannelId;
        if (!room) return;
        const venue: LoungeVenue | null = isLoungeVenue(event.venue) ? event.venue : null;
        if (!venue) return;
        // Changing rooms moves everyone, so it cannot be spammed.
        const now = Date.now();
        if (now - (this.venueChangedAt.get(room) ?? 0) < 800) return;
        this.venueChangedAt.set(room, now);
        const payload = JSON.stringify({ t: "lounge-venue", channelId: room, venue, serverNow: now } satisfies ServerEvent);
        for (const { socket: other, attachment: peer } of this.sockets()) {
          if (peer.voiceChannelId !== room) continue;
          peer.loungeVenue = venue;
          // Everyone's spot belonged to the old room.
          peer.lounge = null;
          this.saveAttachment(other, peer);
          other.send(payload);
        }
        return;
      }

      case "lounge-set": {
        const room = attachment.voiceChannelId;
        if (!room) return;
        const key = event.key;
        if (
          key !== "watch" && key !== "queue" && key !== "initiative" && key !== "gm" && key !== "card" &&
          key !== "character" && key !== "hiddenroll" && key !== "house" && key !== "tablemap" &&
          key !== "pawn" && key !== "area" && key !== "grid" && key !== "fog" && key !== "ping" &&
          key !== "spellfx" && key !== "lounge" && key !== "loungefx"
        ) return;
        const now = Date.now();
        // Each piece on its own clock: casting sends the area and the spent slot together.
        const clock = `${attachment.connectionId}|${key}`;
        if (now - (this.sharedAt.get(clock) ?? 0) < 120) return;
        this.sharedAt.set(clock, now);
        const by = attachment.displayName || attachment.username || "Someone";
        const clean = event.value === null ? null : sanitizeShared(key, event.value, by, now);
        if (event.value !== null && clean === null) return;
        const send = (
          name:
            | "watch" | "queue" | "initiative" | "gm" | "card" | "characters" | "hiddenroll"
            | "house" | "tablemap" | "pawns" | "areas" | "grid" | "fog" | "ping"
            | "spellfx" | "lounge" | "loungefx",
          value: unknown,
          includeSender: boolean,
        ) => {
          const payload = JSON.stringify({ t: "lounge-shared", channelId: room, key: name, value, serverNow: now } satisfies ServerEvent);
          for (const { socket: other, attachment: peer } of this.sockets()) {
            if (peer.voiceChannelId !== room) continue;
            if (!includeSender && peer.connectionId === attachment.connectionId) continue;
            other.send(payload);
          }
        };
        if (key === "spellfx") {
          // A moment, like a hidden roll: everyone else sees it once; the caster drew it already.
          if (clean) {
            const payload = { ...(clean as object), by: attachment.connectionId };
            send("spellfx", payload, false);
            this.tellCompanion(attachment.userId, { type: "spellfx", room, people: this.seatedPeople(room), value: payload });
          }
          return;
        }
        if (key === "ping") {
          if (clean) {
            send("ping", clean, true);
            this.tellCompanion(attachment.userId, {
              type: "ping",
              room,
              people: this.seatedPeople(room),
              ...(clean as TablePing),
            });
          }
          return;
        }
        if (key === "loungefx") {
          // Petting the cat and the like: a moment, never stored; the one who did it saw it already.
          if (clean) send("loungefx", { ...(clean as object), by: attachment.connectionId }, false);
          return;
        }
        if (key === "hiddenroll") {
          // Never stored: it is a moment, and it carries no faces.
          if (clean) send("hiddenroll", { ...(clean as object), by: attachment.connectionId }, false);
          return;
        }
        if ((key === "pawn" || key === "area") && clean === null) return;
        const all = await this.loadLoungeShared();
        const bag = (all[room] ??= {});
        const watchBefore = bag.watch as WatchState | undefined;
        const gm = (bag.gm as { connectionId?: string } | undefined)?.connectionId;
        const gmHere = Boolean(gm && this.sockets().some(({ attachment: peer }) => peer.connectionId === gm && peer.voiceChannelId === room));
        if (key === "tablemap" || key === "grid" || key === "fog") {
          // The game master's table: while one is in the room, only they change the map, scale, and fog.
          if (gmHere && gm !== attachment.connectionId) return;
        }
        if (key === "lounge" && clean && gmHere && gm !== attachment.connectionId) {
          // The tabletop's mood is the game master's call; everyone may still work the lamps.
          (clean as { mood: string }).mood = (bag.lounge as { mood?: string } | undefined)?.mood ?? "warm";
        }
        if (key === "pawn") {
          // A pawn is its owner's to move, and the game master's while they are here.
          const pawns = (bag.pawns as Record<string, TablePawn> | undefined) ?? {};
          const next = applyPawn(pawns, clean as PawnOp, { userId: attachment.userId, name: by, isGm: gmHere && gm === attachment.connectionId }, now);
          if (!next) return;
          if (Object.keys(next).length) bag.pawns = next; else delete bag.pawns;
          await this.saveLoungeShared();
          send("pawns", next, true);
          // The companion's battle map follows the table (it ignores tables none of its players sit at).
          this.tellCompanion(attachment.userId, {
            type: "pawns",
            room,
            people: this.seatedPeople(room),
            pawns: Object.values(next),
            map: tableView(bag.tablemap as TableMap | undefined),
          });
          return;
        }
        if (key === "initiative") {
          if (clean) bag.initiative = clean; else delete bag.initiative;
          await this.saveLoungeShared();
          send("initiative", clean, true);
          const ownerOf = (connectionId: string) =>
            this.sockets().find(({ attachment: peer }) => peer.connectionId === connectionId && !peer.bot)?.attachment.userId;
          this.tellCompanion(attachment.userId, {
            type: "initiative",
            room,
            people: this.seatedPeople(room),
            value: companionInitiative(clean as Initiative | null, ownerOf),
          });
          return;
        }
        if (key === "area") {
          // A spell's area is its caster's to take off, and the game master's.
          const areas = (bag.areas as Record<string, TableArea> | undefined) ?? {};
          const next = applyArea(areas, clean as AreaOp, { userId: attachment.userId, name: by, isGm: gmHere && gm === attachment.connectionId }, now);
          if (!next) return;
          if (Object.keys(next).length) bag.areas = next; else delete bag.areas;
          await this.saveLoungeShared();
          send("areas", next, true);
          this.tellCompanion(attachment.userId, {
            type: "areas",
            room,
            people: this.seatedPeople(room),
            // An instant spell is a moment, not a template: the companion's map never keeps it.
            areas: Object.values(next).filter((area) => !area.fleeting),
          });
          return;
        }
        if (key === "queue") {
          // The watch party: anyone in the room adds and votes; the hub decides what plays.
          const roomUserIds = [
            ...new Set(
              this.sockets()
                .filter(({ attachment: peer }) => peer.voiceChannelId === room && !peer.bot)
                .map(({ attachment: peer }) => peer.userId),
            ),
          ];
          const result = applyQueue(
            (bag.queue as WatchQueue | undefined) ?? null,
            clean as QueueOp,
            { userId: attachment.userId, name: by, roomUserIds },
            (bag.watch as WatchState | undefined) ?? null,
            now,
          );
          if (!result) return;
          if (result.queue) bag.queue = result.queue; else delete bag.queue;
          if (result.watch !== undefined) {
            if (result.watch) bag.watch = continueWatch(bag.watch as WatchState | undefined, result.watch, newWatchSession);
            else delete bag.watch;
            this.endConversion(watchBefore, bag.watch as WatchState | undefined);
          }
          await this.saveLoungeShared();
          send("queue", result.queue, true);
          if (result.watch !== undefined) send("watch", result.watch, true);
          this.noteRoomWatch(room);
          return;
        }
        if (key === "character") {
          const characters = { ...((bag.characters as Record<string, unknown> | undefined) ?? {}) };
          if (clean) characters[attachment.userId] = clean; else delete characters[attachment.userId];
          bag.characters = characters;
          await this.saveLoungeShared();
          send("characters", characters, true);
          // Hit points and spent slots changed at the table reach the companion's sheet.
          if (clean) {
            this.tellCompanion(attachment.userId, { type: "character", value: clean as Record<string, unknown> });
          }
          return;
        }
        if (key === "watch") {
          const next = clean ? continueWatch(watchBefore, clean as WatchState, newWatchSession) : null;
          if (next) bag.watch = next; else delete bag.watch;
          await this.saveLoungeShared();
          send("watch", next, true);
          this.endConversion(watchBefore, next ?? undefined);
          this.noteRoomWatch(room);
          return;
        }
        if (clean) bag[key] = clean; else delete bag[key];
        await this.saveLoungeShared();
        send(key, clean, true);
        if (key === "tablemap") {
          this.tellCompanion(attachment.userId, {
            type: "tablemap",
            room,
            people: this.seatedPeople(room),
            value: clean ? { url: (clean as TableMap).url, turns: (clean as TableMap).turns, zoom: (clean as TableMap).zoom } : null,
          });
        } else if (key === "grid" && clean) {
          this.tellCompanion(attachment.userId, {
            type: "grid",
            room,
            people: this.seatedPeople(room),
            squares: (clean as { squares: number }).squares,
          });
        } else if (key === "fog") {
          this.tellCompanion(attachment.userId, {
            type: "fog",
            room,
            people: this.seatedPeople(room),
            value: (clean as TableFog | null) ?? null,
          });
        } else if (key === "lounge" && clean) {
          const l = clean as { mood: TableMood; curtains: boolean; off: string[] };
          this.tellCompanion(attachment.userId, {
            type: "mood",
            room,
            people: this.seatedPeople(room),
            mood: l.mood,
            curtains: l.curtains,
            off: l.off,
          });
        }
        return;
      }

      case "voice-join": {
        const previous = attachment.voiceChannelId;
        if (typeof event.channelId !== "string" || !(await this.mayJoinVoice(attachment, event.channelId))) {
          // Not a member (or banned): refuse the seat, and tell the tab so it
          // tears its own call down instead of waiting for peers.
          try {
            socket.send(
              JSON.stringify({
                t: "voice-evicted",
                channelId: event.channelId,
                serverNow: Date.now(),
              } satisfies ServerEvent),
            );
          } catch {
            // Going away.
          }
          return;
        }

        // One person occupies one seat: a second tab joining takes over, and
        // the others are dropped so nobody appears in the room twice.
        // A linked person's Discord seat is a second place they can be heard
        // from, not a second tab: neither one pushes the other out.
        const evicted = new Set<string>();
        if (!attachment.bot && !attachment.discord) {
          for (const entry of this.sockets()) {
            const other = entry.attachment;
            if (other.bot || other.discord) continue;
            if (other.userId !== attachment.userId) continue;
            if (other.connectionId === attachment.connectionId) continue;
            if (!other.voiceChannelId) continue;

            const room = other.voiceChannelId;
            other.voiceChannelId = null;
            other.voiceJoinedAt = null;
            other.cameraStreamId = null;
            other.screenStreamId = null;
            other.screenStartedAt = null;
            this.streamPreviews.delete(other.connectionId);
            this.watchingBy.delete(other.connectionId);
            this.saveAttachment(entry.socket, other);
            evicted.add(room);
            try {
              entry.socket.send(
                JSON.stringify({
                  t: "voice-evicted",
                  channelId: room,
                  serverNow: Date.now(),
                }),
              );
            } catch {
              // A socket going away is already leaving the room.
            }
          }
        }

        // The tab re-announcing the very seat this socket holds (it resumed
        // after a blip, see handleSocket): its call carried on, so the floor, a
        // raised hand and what it is sharing all stay as they were.
        const sameSeat =
          previous === event.channelId &&
          attachment.voiceJoinedAt != null &&
          event.since === attachment.voiceJoinedAt;
        attachment.important = false;
        attachment.karaokeLead = false;
        attachment.sfu = event.sfu === true;
        if (attachment.voiceChannelId !== event.channelId) attachment.lounge = null;
        attachment.voiceChannelId = event.channelId;
        // A re-announce of the same room (a reconnect on the same socket) keeps
        // the clock running; only a genuinely new seat starts it over.
        if (previous !== event.channelId || attachment.voiceJoinedAt == null) {
          // A seat resumed after a restart keeps its clock.
          attachment.voiceJoinedAt = resumedJoinedAt(event.since, Date.now()) ?? Date.now();
        }
        // A stage seat arrives in the audience. This is decided here, from the
        // database, rather than taken from the client: the client also mutes
        // itself on join, but a modified one simply would not, and then it would
        // be heard by the whole room.
        const info = await this.channelInfo(event.channelId);
        if (info.kind !== "stage") {
          // Not a stage, so the floor is not something anyone has to be granted.
          attachment.speakAllowed = true;
        } else if (!sameSeat) {
          attachment.speakAllowed = await this.seatMaySpeak(info.serverId, attachment.userId);
        }
        if (!sameSeat) attachment.handRaised = false;
        // Like the floor, decided from the database rather than the client.
        attachment.priorityAllowed = await this.seatMayPrioritySpeak(info.serverId, attachment.userId);
        attachment.prioritySpeaker = sameSeat && attachment.prioritySpeaker === true && attachment.priorityAllowed;
        attachment.muted = resolveSeatMute({
          kind: info.kind,
          speakAllowed: attachment.speakAllowed === true,
          requestedMuted: event.muted === true,
        });
        attachment.deafened = event.deafened === true;
        if (!sameSeat) {
          attachment.cameraStreamId = null;
          attachment.screenStreamId = null;
          attachment.screenStartedAt = null;
          this.streamPreviews.delete(attachment.connectionId);
          this.watchingBy.delete(attachment.connectionId);
        }
        this.saveAttachment(socket, attachment);

        if (previous && previous !== event.channelId) {
          this.broadcastVoice(previous);
        }
        for (const room of evicted) {
          if (room !== event.channelId && room !== previous) {
            this.broadcastVoice(room);
          }
        }
        this.broadcastVoice(event.channelId);
        // The D&D companion seats their hero at the table (and its game master behind the screen).
        if (!attachment.bot && previous !== event.channelId && typeof this.ctx?.waitUntil === "function") {
          this.ctx.waitUntil(notifyDndTable(attachment.userId, { type: "seated", room: event.channelId }));
          if (this.db) {
            const db = this.db;
            const chId = event.channelId;
            const uid = attachment.userId;
            const uname = attachment.displayName || attachment.username;
            this.ctx.waitUntil(
              maybeCreateTempVoiceChannel(db, chId, uid, uname)
                .then((created) => {
                  if (created) {
                    try {
                      socket.send(
                        JSON.stringify({
                          t: "voice-move",
                          channelId: created.channelId,
                          serverNow: Date.now(),
                        } satisfies ServerEvent),
                      );
                    } catch {
                      // Socket may have closed before move.
                    }
                  }
                })
                .catch(() => undefined),
            );
          }
        }
        return;
      }

      case "voice-leave": {
        attachment.important = false;
        attachment.karaokeLead = false;
        attachment.prioritySpeaker = false;
        const previous = attachment.voiceChannelId;
        const joinedAt = attachment.voiceJoinedAt;
        attachment.voiceChannelId = null;
        attachment.lounge = null;
        attachment.voiceJoinedAt = null;
        if (attachment.voiceChannelId === null && previous) queueMicrotask(() => void this.pruneLounge(previous));
        attachment.cameraStreamId = null;
        attachment.screenStreamId = null;
        attachment.screenStartedAt = null;
        this.streamPreviews.delete(attachment.connectionId);
        this.watchingBy.delete(attachment.connectionId);
        this.saveAttachment(socket, attachment);
        if (previous) {
          this.broadcastVoice(previous);
          if (this.db && this.participantsIn(previous).length === 0 && typeof this.ctx?.waitUntil === "function") {
            const db = this.db;
            this.ctx.waitUntil(maybeDeleteEmptyTempVoiceChannel(db, previous).catch(() => false));
          }
        }
        // Persist lifetime voice time so achievements can reward it. A missed
        // leave event just under-counts; it never over-counts.
        if (this.db && joinedAt && previous) {
          const durationMs = Date.now() - joinedAt;
          if (durationMs > 1000) {
            const db = this.db;
            const userId = attachment.userId;
            this.ctx.waitUntil(
              addVoiceSeconds(db, userId, Math.floor(durationMs / 1000))
                .then(() => evaluateAndAward(db, userId, { sources: ["voice"] }))
                .then((ids) => {
                  if (ids.length) this.broadcast({ t: "achievement", ids, serverNow: Date.now() }, { audience: [userId] });
                })
                .catch(() => undefined),
            );
          }
        }
        return;
      }

      case "voice-state": {
        if (typeof event.important === "boolean" && attachment.voiceChannelId) {
          attachment.important = event.important;
        }
        if (typeof event.prioritySpeaker === "boolean" && attachment.voiceChannelId) {
          attachment.prioritySpeaker = event.prioritySpeaker && attachment.priorityAllowed === true;
        }
        if (typeof event.muted === "boolean") {
          // A stage seat cannot unmute itself out of the audience. Without this
          // check the auto-mute on join is cosmetic: a client could skip
          // straight to `muted: false` and be heard.
          if (event.muted === false && (await this.seatIsSilenced(attachment))) {
            attachment.muted = true;
          } else {
            attachment.muted = event.muted;
          }
        }
        if (typeof event.deafened === "boolean") {
          attachment.deafened = event.deafened;
        }
        if (typeof event.handRaised === "boolean") {
          if (event.handRaised && !attachment.handRaised) attachment.handRaisedAt = Date.now();
          attachment.handRaised = event.handRaised;
          // A hand raised while unmuted makes no sense: being heard is what the
          // hand was asking for, so taking the floor lowers it.
          if (!attachment.muted && !attachment.deafened) attachment.handRaised = false;
        }
        if (attachment.muted || attachment.deafened || this.forcedMutes.has(attachment.userId)) {
          attachment.important = false;
        }
        if (event.cameraStreamId !== undefined) {
          attachment.cameraStreamId = event.cameraStreamId;
        }
        if (event.screenStreamId !== undefined) {
          if (event.screenStreamId !== attachment.screenStreamId) {
            attachment.screenStartedAt = event.screenStreamId ? Date.now() : null;
            this.streamPreviews.delete(attachment.connectionId);
          }
          attachment.screenStreamId = event.screenStreamId;
        }
        if (typeof event.sfu === "boolean") {
          attachment.sfu = event.sfu;
        }
        if (typeof event.karaokeLead === "boolean") {
          // One lead a room: two people each sending the song would play it twice, out of step.
          const room = attachment.voiceChannelId;
          const taken = Boolean(room) && [...this.sockets()].some(({ attachment: other }) =>
            other.connectionId !== attachment.connectionId && other.voiceChannelId === room && other.karaokeLead);
          attachment.karaokeLead = event.karaokeLead && Boolean(room) && !taken;
        }
        this.saveAttachment(socket, attachment);
        if (attachment.voiceChannelId) {
          this.broadcastVoice(attachment.voiceChannelId);
        }
        return;
      }

      case "stream-preview": {
        // Only a seat that is sharing its screen right now, and only a small JPEG.
        if (!attachment.voiceChannelId || !attachment.screenStreamId) return;
        if (typeof event.image !== "string" || !STREAM_PREVIEW_IMAGE.test(event.image)) return;
        if (event.image.length > STREAM_PREVIEW_MAX) return;
        const last = this.streamPreviews.get(attachment.connectionId);
        if (last && Date.now() - last.at < 20_000) return;
        const title = typeof event.title === "string" ? event.title.trim().slice(0, 80) || null : null;
        this.streamPreviews.set(attachment.connectionId, { image: event.image, title, at: Date.now() });
        return;
      }

      case "watching": {
        const room = attachment.voiceChannelId;
        if (!room) return;
        const screens = new Set(
          (Array.isArray(event.screens) ? event.screens : [])
            .filter((id): id is string => typeof id === "string" && id.length <= 64 && id !== attachment.connectionId)
            .slice(0, 24),
        );
        const party = event.party === true;
        const old = this.watchingBy.get(attachment.connectionId);
        if (old && old.party === party && old.screens.size === screens.size && [...screens].every((id) => old.screens.has(id))) return;
        if (screens.size || party) this.watchingBy.set(attachment.connectionId, { screens, party });
        else this.watchingBy.delete(attachment.connectionId);
        this.broadcastVoice(room);
        return;
      }

      case "stream-preview-get": {
        const target = typeof event.connectionId === "string" ? this.seatFor(event.connectionId) : null;
        const room = target?.attachment.voiceChannelId;
        if (!target || !room || !target.attachment.screenStreamId) return;
        // The same rule as seeing that room's voice list at all.
        const allowed = await this.channelAudience(room);
        if (!allowed(attachment)) return;
        const preview = this.streamPreviews.get(target.attachment.connectionId);
        socket.send(JSON.stringify({
          t: "stream-preview",
          connectionId: target.attachment.connectionId,
          image: preview?.image ?? null,
          title: preview?.title ?? null,
          at: preview?.at ?? 0,
        } satisfies ServerEvent));
        return;
      }

      case "stage-speaker": {
        // Addresses one seat rather than one person: the same account can be in
        // the audience on one device and on stage on another.
        const target = this.seatFor(event.connectionId);
        if (!target) return;
        const room = target.attachment.voiceChannelId;
        // Both must be in the same room, or a moderator elsewhere could reach
        // into a stage they are not watching.
        if (!room || room !== attachment.voiceChannelId) return;

        const info = await this.channelInfo(room);
        if (info.kind !== "stage") return;
        if (!(await this.seatMayPromote(info.serverId, attachment.userId))) return;

        target.attachment.speakAllowed = event.allowed;
        // Being brought up answers the raised hand.
        if (event.allowed) target.attachment.handRaised = false;
        if (!event.allowed) {
          // Taking the floor away silences the seat now rather than waiting for
          // it to co-operate, and clears the hand it was holding up.
          target.attachment.muted = true;
          target.attachment.handRaised = false;
        }
        this.saveAttachment(target.socket, target.attachment);
        this.broadcastVoice(room);
        return;
      }

      case "signal": {
        // Straight relay between two tabs in the same voice room. Anything
        // else is refused: a signal is a WebRTC offer, and a client answers an
        // offer by attaching its microphone, so relaying across rooms would let
        // anyone listen in on any call.
        const target = this.seatFor(event.to);
        if (
          !target ||
          !attachment.voiceChannelId ||
          target.attachment.voiceChannelId !== attachment.voiceChannelId
        ) {
          return;
        }
        target.socket.send(
          JSON.stringify({
            t: "signal",
            from: attachment.connectionId,
            data: event.data,
            serverNow: Date.now(),
          } satisfies ServerEvent),
        );
        return;
      }

      case "voice-whisper": {
        // A notice for each seat being whispered to, same room only. The
        // audio's privacy does not depend on this; it only labels it.
        const ids = (Array.isArray(event.to) ? event.to : [event.to])
          .filter((id): id is string => typeof id === "string")
          .slice(0, MAX_WHISPER_TARGETS);
        const payload = JSON.stringify({
          t: "voice-whisper",
          from: attachment.connectionId,
          active: event.active === true,
          serverNow: Date.now(),
        } satisfies ServerEvent);
        for (const id of new Set(ids)) {
          const target = this.seatFor(id);
          if (
            !target ||
            target.attachment.connectionId === attachment.connectionId ||
            !attachment.voiceChannelId ||
            target.attachment.voiceChannelId !== attachment.voiceChannelId
          ) {
            continue;
          }
          target.socket.send(payload);
        }
        return;
      }

      case "text-whisper": {
        // Delivered straight to the two people involved and never stored, so it
        // cannot turn up in history, search, exports, bots or the bridge.
        const wanted = [
          ...new Set(
            (Array.isArray(event.toUserIds) ? event.toUserIds : [event.toUserId]).filter(
              (id): id is string => typeof id === "string" && id !== attachment.userId,
            ),
          ),
        ].slice(0, MAX_WHISPER_TARGETS);
        if (typeof event.channelId !== "string" || !wanted.length || typeof event.text !== "string" || typeof event.id !== "string") {
          return;
        }
        const text = event.text.trim().slice(0, 2000);
        if (!text || event.id.length > 64) return;
        const second = Math.floor(Date.now() / 1000);
        const budget = this.whisperBudget.get(attachment.connectionId);
        if (budget?.second === second) {
          if (budget.count >= 3) return;
          budget.count += 1;
        } else {
          this.whisperBudget.set(attachment.connectionId, { second, count: 1 });
        }
        const allowed = await this.channelAudience(event.channelId);
        const reaches = (seat: Attachment) => !seat.bot && allowed(seat);
        const senderReaches = reaches(attachment);
        // Whispering to someone who cannot see the channel, or who is not here,
        // is refused rather than silently swallowed; so is someone either side blocked.
        const reached: Array<{ userId: string; name: string; sockets: WebSocket[] }> = [];
        const missed: string[] = [];
        for (const userId of wanted) {
          const seats = this.sockets().filter(({ attachment: seat }) => seat.userId === userId && reaches(seat));
          const blocked =
            seats.length > 0 && this.db
              ? await isBlockedBetween(this.db, attachment.userId, userId).catch(() => true)
              : false;
          if (!senderReaches || !seats.length) missed.push(userId);
          else if (!blocked) reached.push({ userId, name: seats[0].attachment.displayName, sockets: seats.map((seat) => seat.socket) });
        }
        if (!reached.length && !missed.length) return;
        const whisper = {
          t: "text-whisper",
          channelId: event.channelId,
          id: event.id,
          fromUserId: attachment.userId,
          fromName: attachment.displayName,
          toUserId: reached[0]?.userId ?? wanted[0],
          toUserIds: reached.map((person) => person.userId),
          toNames: reached.map((person) => person.name),
          text,
          undelivered: reached.length ? undefined : true,
          serverNow: Date.now(),
        } satisfies ServerEvent;
        const payload = JSON.stringify(whisper);
        const mine = this.sockets().filter(({ attachment: seat }) => seat.userId === attachment.userId);
        const send = (out: WebSocket, body: string) => {
          try {
            out.send(body);
          } catch {
            // Going away.
          }
        };
        for (const person of reached) for (const out of person.sockets) send(out, payload);
        const toSender = missed.length && reached.length ? JSON.stringify({ ...whisper, missed }) : payload;
        for (const { socket: out } of mine) send(out, toSender);
        return;
      }

      case "dm-call": {
        // A call only goes between the people in that DM, and never to (or
        // from) someone who blocked the other.
        if (typeof event.channelId !== "string" || typeof event.targetUserId !== "string") return;
        const people = await this.dmAudience(event.channelId);
        if (!people.has(attachment.userId) || !people.has(event.targetUserId)) return;
        if (
          event.action === "call" &&
          this.db &&
          (await isBlockedBetween(this.db, attachment.userId, event.targetUserId).catch(() => true))
        ) {
          return;
        }
        // Answering (or declining) on one device stops the ring on the others.
        if (event.action === "accept" || event.action === "decline") {
          for (const entry of this.sockets()) {
            if (
              entry.attachment.userId !== attachment.userId ||
              entry.attachment.connectionId === attachment.connectionId
            ) {
              continue;
            }
            try {
              entry.socket.send(
                JSON.stringify({
                  t: "dm-call",
                  channelId: event.channelId,
                  fromUserId: event.targetUserId,
                  fromDisplayName: "",
                  fromAvatar: "",
                  action: "cancel",
                  serverNow: Date.now(),
                } satisfies ServerEvent),
              );
            } catch {
              // Going away.
            }
          }
        }
        let reached = false;
        for (const entry of this.sockets()) {
          const other = entry.attachment;
          if (other.userId === event.targetUserId) {
            reached = true;
            try {
              entry.socket.send(
                JSON.stringify({
                  t: "dm-call",
                  channelId: event.channelId,
                  fromUserId: attachment.userId,
                  fromDisplayName: attachment.displayName,
                  fromAvatar: attachment.avatar,
                  fromAvatarUrl: attachment.avatarUrl,
                  action: event.action,
                  isVideo: event.isVideo,
                  serverNow: Date.now(),
                } satisfies ServerEvent),
              );
            } catch {
              // Socket already disconnected
            }
          }
        }
        // Nobody has the app open: ring their phone instead.
        const lastRing = this.lastRing.get(attachment.userId) ?? 0;
        if (!reached && event.action === "call" && this.db && Date.now() - lastRing > 10_000) {
          if (this.lastRing.size > 1000) this.lastRing.clear();
          this.lastRing.set(attachment.userId, Date.now());
          this.ctx.waitUntil(
            sendPushNotifications(this.db, [event.targetUserId], {
              title: `${attachment.displayName} is calling`,
              body: event.isVideo ? "Incoming video call on Hoffle" : "Incoming call on Hoffle",
              tag: `call-${event.channelId}`,
              urgent: true,
            }).catch(() => undefined),
          );
        }
        return;
      }

      case "player": {
        // Only someone sitting in that room (or the bot) drives its player.
        if (!attachment.bot && attachment.voiceChannelId !== event.channelId) return;
        // While the DJ booth is on air, play/pause/skip belong to the booth:
        // the room's own player stays parked and the button goes to the booth.
        const live = liveTrack(this.players.get(event.channelId));
        if (live && LIVE_OWNED_ACTIONS.has(event.action.name)) {
          const op = djControlFor(event.action.name, live.paused);
          if (op) {
            const p = djControl(event.channelId, op).catch((error) =>
              console.warn("DJ booth control failed", op, String(error)),
            );
            if (this.ctx && typeof this.ctx.waitUntil === "function") {
              this.ctx.waitUntil(p);
            }
          }
          return;
        }
        await this.applyPlayerAction(event.channelId, event.action);
        return;
      }
    }
  }

  async webSocketClose(socket: WebSocket) {
    const attachment = this.readAttachment(socket);
    // Retired by a resume: its seat and budgets are the new socket's now.
    if (attachment?.replaced) return;
    if (attachment) this.markSeen(attachment);
    if (attachment) {
      this.captionBudget.delete(attachment.connectionId);
      this.whisperBudget.delete(attachment.connectionId);
    }
    if (attachment) this.loungeBudget.delete(attachment.connectionId);
    if (attachment) this.synthBudget.delete(attachment.connectionId);
    if (attachment) this.clubBudget.delete(attachment.connectionId);
    if (attachment) this.clubIdleAt.delete(attachment.connectionId);
    if (attachment) this.clubDeskBudget.delete(attachment.connectionId);
    if (attachment) this.clubCrowdBudget.delete(attachment.connectionId);
    if (attachment) this.streamPreviews.delete(attachment.connectionId);
    if (attachment) this.watchingBy.delete(attachment.connectionId);
    if (attachment?.shard) {
      // A room shard only knows its own sockets: who is in the room and who
      // is online are the main hub's to announce, or a dropped shard socket
      // would empty the room for everyone still on the shard.
      const channelId = attachment.voiceChannelId;
      if (channelId) queueMicrotask(() => void this.pruneLounge(channelId));
    } else if (attachment?.voiceChannelId) {
      // The socket is still listed until it actually closes, so announce the
      // room on the next tick of the event loop.
      const channelId = attachment.voiceChannelId;
      queueMicrotask(() => {
        void this.pruneLounge(channelId);
        this.broadcastVoice(channelId);
        this.broadcastPresence();
      });
    } else if (!attachment?.feed) {
      queueMicrotask(() => this.broadcastPresence());
    }
  }

  async webSocketError(socket: WebSocket) {
    await this.webSocketClose(socket);
  }

  // ---------------------------------------------------------------- helpers

  /**
   * Records "last seen" when a person connects or disconnects. Skipped while
   * invisible, so the timestamp can't reveal someone who is hiding.
   */
  private markSeen(attachment: Attachment): void {
    if (!this.db || attachment.bot || attachment.invisible) return;
    this.ctx.waitUntil(
      this.db
        .prepare("UPDATE users SET last_seen_at = ? WHERE id = ?")
        .bind(new Date().toISOString(), attachment.userId)
        .run()
        .then(() => undefined, () => undefined),
    );
  }

  private readAttachment(socket: WebSocket): Attachment | null {
    const cached = this.attachmentCache.get(socket);
    if (cached) return { ...cached };
    const raw = socket.deserializeAttachment() as Attachment | null;
    if (raw) {
      this.attachmentCache.set(socket, { ...raw });
      return { ...raw };
    }
    return null;
  }

  /** The only way to write an attachment: readAttachment trusts the cache first. */
  private saveAttachment(socket: WebSocket, attachment: Attachment): void {
    this.attachmentCache.set(socket, { ...attachment });
    socket.serializeAttachment(attachment);
  }

  private sockets(): Array<{ socket: WebSocket; attachment: Attachment }> {
    const out: Array<{ socket: WebSocket; attachment: Attachment }> = [];
    for (const socket of this.ctx.getWebSockets()) {
      if (socket.readyState !== WebSocket.OPEN) continue;
      const attachment = this.readAttachment(socket);
      if (attachment && !attachment.replaced) out.push({ socket, attachment });
    }
    return out;
  }

  private socketFor(connectionId: string): WebSocket | null {
    const tagged = this.ctx.getWebSockets(`conn:${connectionId}`);
    for (const socket of tagged) {
      if (socket.readyState === WebSocket.OPEN && !this.readAttachment(socket)?.replaced) return socket;
    }
    for (const { socket, attachment } of this.sockets()) {
      if (attachment.connectionId === connectionId) return socket;
    }
    return null;
  }

  /** The socket and its attachment for a connection, or null once it has gone. */
  private seatFor(
    connectionId: string,
  ): { socket: WebSocket; attachment: Attachment } | null {
    for (const entry of this.sockets()) {
      if (entry.attachment.connectionId === connectionId) return entry;
    }
    return null;
  }

  /**
   * A voice channel's kind and owning server.
   *
   * Anything unknown answers "text", which is the safe default: it is not a
   * stage, so no seat is muted on the strength of a channel id that does not
   * exist.
   */
  private async channelInfo(channelId: string): Promise<{ kind: string; serverId: string }> {
    const cached = this.channelCache.get(channelId);
    if (cached) return cached;
    if (!this.db) return { kind: "text", serverId: "" };

    const row = await this.db
      .prepare("SELECT kind, server_id FROM channels WHERE id = ?")
      .bind(channelId)
      .first<{ kind: string; server_id: string }>()
      .catch(() => null);
    if (!row) return { kind: "text", serverId: "" };

    // Clear rather than evict: this map is tiny and a wholesale reset is easier
    // to reason about than an LRU that only ever runs under attack.
    if (this.channelCache.size >= CHANNEL_CACHE_LIMIT) this.channelCache.clear();
    const info = { kind: row.kind, serverId: row.server_id };
    this.channelCache.set(channelId, info);
    return info;
  }

  /** Loads server memberships for any connected person not yet cached. */
  private async ensureMemberships(userIds: Iterable<string>): Promise<void> {
    if (!this.db) return;
    const missing = [...new Set(userIds)].filter(
      (id) => id && !id.startsWith("bot:") && !this.memberships.has(id),
    );
    for (let i = 0; i < missing.length; i += 90) {
      const chunk = missing.slice(i, i + 90);
      const rows = await this.db
        .prepare(
          `SELECT user_id, server_id FROM server_members WHERE user_id IN (${chunk.map(() => "?").join(",")})`,
        )
        .bind(...chunk)
        .all<{ user_id: string; server_id: string }>()
        .catch(() => null);
      // A failed read leaves them uncached, which reads as "no access" now
      // and is retried on the next event.
      if (!rows) return;
      for (const id of chunk) this.memberships.set(id, new Set());
      for (const row of rows.results || []) this.memberships.get(row.user_id)?.add(row.server_id);
    }
  }

  /** A DM's participants (cached until the next structure change). */
  private async dmAudience(channelId: string): Promise<Set<string>> {
    const cached = this.dmAudiences.get(channelId);
    if (cached) return cached;
    const people = new Set<string>();
    if (!this.db) return people;
    const rows = await this.db
      .prepare("SELECT user_id FROM dm_members WHERE channel_id = ?")
      .bind(channelId)
      .all<{ user_id: string }>()
      .catch(() => null);
    if (!rows) return people;
    for (const row of rows.results || []) people.add(row.user_id);
    if (this.dmAudiences.size >= CHANNEL_CACHE_LIMIT) this.dmAudiences.clear();
    this.dmAudiences.set(channelId, people);
    return people;
  }

  /**
   * Who may see a channel's live traffic: its server's members, or a DM's
   * participants. The server-side bots (music publisher, recorder) see all.
   * An unknown channel id is treated as the home server, which is where
   * legacy name-addressed bot messages land.
   */
  private async channelAudience(channelId: string): Promise<(attachment: Attachment) => boolean> {
    // Without a database there is no membership to consult (a bare dev
    // instance, or tests): everything is one shared space, as it always was.
    if (!this.db) return () => true;
    const allowed = await this.memberAudience(channelId);
    // The Discord bridge sees the voice rooms it carries, and nothing else.
    if (!this.sockets().some((entry) => entry.attachment.bridge)) return allowed;
    const bridged = (await this.bridgedVoiceRooms()).has(channelId);
    return (attachment) => (attachment.bridge ? bridged : allowed(attachment));
  }

  /**
   * Voice rooms paired with a Discord voice channel while the bridge carries
   * voice there. Cached briefly: pairs change rarely and this is consulted on
   * every broadcast while a bridge socket is connected.
   */
  private bridgedVoice: { at: number; rooms: Set<string> } | null = null;
  private async bridgedVoiceRooms(): Promise<Set<string>> {
    if (!this.db) return new Set();
    if (this.bridgedVoice && Date.now() - this.bridgedVoice.at < BRIDGED_VOICE_TTL_MS) return this.bridgedVoice.rooms;
    const rooms = await bridgedVoiceRooms(this.db).catch(() => null);
    // A failed lookup carries nobody, and is not cached.
    if (!rooms) return new Set();
    this.bridgedVoice = { at: Date.now(), rooms };
    return rooms;
  }

  private async memberAudience(channelId: string): Promise<(attachment: Attachment) => boolean> {
    if (!this.db) return () => true;
    const info = await this.channelInfo(channelId);
    if (info.serverId === DM_SERVER_ID) {
      const people = await this.dmAudience(channelId);
      return (attachment) => attachment.bot || people.has(attachment.userId);
    }
    const serverId = info.serverId || DEFAULT_SERVER_ID;
    await this.ensureMemberships(this.sockets().map((entry) => entry.attachment.userId));
    const gate = info.serverId ? await this.channelGate(channelId) : [];
    if (!gate.length) {
      return (attachment) =>
        attachment.bot || Boolean(this.memberships.get(attachment.userId)?.has(serverId));
    }
    // Overwrites: only the connected members who can see this channel.
    const members = [...new Set(this.sockets().map((entry) => entry.attachment.userId))].filter(
      (id) => !id.startsWith("bot:") && this.memberships.get(id)?.has(serverId),
    );
    const access = await this.accessFor(serverId, members);
    const viewers = new Set(
      members.filter((id) => {
        const mine = access.get(id);
        return mine ? mayView(applyOverwrites(mine, gate, id)) : false;
      }),
    );
    return (attachment) => attachment.bot || viewers.has(attachment.userId);
  }

  /** Whether this seat may sit in a voice room: member (or DM participant), not banned. */
  private async mayJoinVoice(attachment: Attachment, channelId: string): Promise<boolean> {
    if (attachment.bridge) {
      // The monitor never sits anywhere; a Discord seat only in a bridged room.
      if (!attachment.discord || !(await this.bridgedVoiceRooms()).has(channelId)) return false;
      // Someone with no Hoffle account is the Discord channel's business.
      if (attachment.userId.startsWith("discord:")) return true;
      // A linked person also needs everything they would need in Hoffle itself.
    }
    if (attachment.bot || !this.db) return true;
    const info = await this.channelInfo(channelId);
    if (!info.serverId) return false;
    if (info.serverId === DM_SERVER_ID) {
      return (await this.dmAudience(channelId)).has(attachment.userId);
    }
    await this.ensureMemberships([attachment.userId]);
    if (!this.memberships.get(attachment.userId)?.has(info.serverId)) return false;
    if (!this.db) return true;
    const banned = await this.db
      .prepare("SELECT 1 FROM bans WHERE server_id = ? AND user_id = ?")
      .bind(info.serverId, attachment.userId)
      .first()
      .catch(() => null);
    if (banned) return false;
    // A channel with overwrites also needs them to let this member see it and connect.
    const gate = await this.channelGate(channelId);
    if (!gate.length) return true;
    const access = (await this.accessFor(info.serverId, [attachment.userId])).get(attachment.userId);
    if (!access) return false;
    const permissions = applyOverwrites(access, gate, attachment.userId);
    return mayView(permissions) && hasPermission(permissions, Permission.CONNECT);
  }

  /**
   * A server channel's permission overwrites, [] when it has none. A lookup
   * that fails reads as "@everyone may not see it" (only owners and admins
   * get through) and is not cached, so the next event retries.
   */
  private async channelGate(channelId: string): Promise<ChannelOverwrite[]> {
    const cached = this.channelGates.get(channelId);
    if (cached) return cached;
    if (!this.db) return [];
    const loaded = await loadOverwrites(this.db, [channelId]).catch(() => null);
    if (!loaded) return [{ targetType: "everyone", targetId: "", allow: 0, deny: Permission.VIEW_CHANNEL }];
    const gate = loaded.get(channelId) || [];
    if (this.channelGates.size >= CHANNEL_CACHE_LIMIT) this.channelGates.clear();
    this.channelGates.set(channelId, gate);
    return gate;
  }

  /** Server-wide standing for these members of one server (cached until the next structure change). */
  private async accessFor(serverId: string, userIds: string[]): Promise<Map<string, MemberAccess>> {
    const out = new Map<string, MemberAccess>();
    const missing: string[] = [];
    for (const id of userIds) {
      const hit = this.memberAccess.get(`${serverId}:${id}`);
      if (hit) out.set(id, hit);
      else missing.push(id);
    }
    if (missing.length && this.db) {
      const loaded = await memberAccessMany(this.db, serverId, missing).catch(() => null);
      for (const [id, access] of loaded || []) {
        if (this.memberAccess.size >= 5000) this.memberAccess.clear();
        this.memberAccess.set(`${serverId}:${id}`, access);
        out.set(id, access);
      }
    }
    return out;
  }

  /** Sends an event about one channel to everyone allowed to see that channel. */
  private async broadcastTo(
    channelId: string,
    event: ServerEvent,
    options?: {
      skipConnectionId?: string;
      audience?: string[] | null;
      /** The channel's audience, when the caller already worked it out. */
      allowed?: (attachment: Attachment) => boolean;
    },
  ): Promise<void> {
    const send = async () => {
      if (options?.audience?.length) {
        this.broadcast(event, options);
        return;
      }
      const allowed = options?.allowed ?? (await this.channelAudience(channelId));
      const payload = JSON.stringify(event);
      for (const { socket, attachment } of this.sockets()) {
        if (options?.skipConnectionId && attachment.connectionId === options.skipConnectionId) continue;
        if (!allowed(attachment)) continue;
        try {
          socket.send(payload);
        } catch {
          // A socket that fails here is already going away.
        }
      }
    };
    const next = this.outbox.then(send, send);
    this.outbox = next.catch(() => undefined);
    return next;
  }

  /** The subset of a channel-keyed record this seat may see. */
  private async visibleRecord<T>(
    attachment: Attachment,
    record: Record<string, T>,
  ): Promise<Record<string, T>> {
    const out: Record<string, T> = {};
    for (const [channelId, value] of Object.entries(record)) {
      const allowed = await this.channelAudience(channelId);
      if (allowed(attachment)) out[channelId] = value;
    }
    return out;
  }

  /** Whether this member holds SPEAK in that server. */
  private async seatMaySpeak(serverId: string, userId: string): Promise<boolean> {
    if (!this.db || !serverId) return false;
    // A permission lookup that fails is treated as "no": refusing the floor is
    // recoverable by a moderator, being heard is not.
    return can(this.db, userId, serverId, Permission.SPEAK).catch(() => false);
  }

  /** Whether this member holds PRIORITY_SPEAKER in that server. */
  private async seatMayPrioritySpeak(serverId: string, userId: string): Promise<boolean> {
    if (!this.db || !serverId) return false;
    return can(this.db, userId, serverId, Permission.PRIORITY_SPEAKER).catch(() => false);
  }

  /** Whether this seat is in a stage and not allowed to be heard. */
  private async seatIsSilenced(attachment: Attachment): Promise<boolean> {
    if (!attachment.voiceChannelId) return false;
    const info = await this.channelInfo(attachment.voiceChannelId);
    if (info.kind !== "stage") return false;
    return attachment.speakAllowed !== true;
  }

  /**
   * Whether this member may move people between the audience and the stage.
   *
   * MUTE_MEMBERS rather than SPEAK: a stage host is a moderator of the room, and
   * someone who merely has the floor should not be able to hand it out.
   */
  private async seatMayPromote(serverId: string, userId: string): Promise<boolean> {
    if (!this.db || !serverId) return false;
    return can(this.db, userId, serverId, Permission.MUTE_MEMBERS).catch(() => false);
  }

  private onlineUserIds(): string[] {
    return [
      ...new Set(
        this.sockets()
          .filter((entry) => !entry.attachment.invisible)
          .map((entry) => entry.attachment.userId),
      ),
    ];
  }

  private participantsIn(channelId: string): VoiceParticipant[] {
    const participants: VoiceParticipant[] = this.sockets()
      .filter((entry) => entry.attachment.voiceChannelId === channelId)
      .map(({ socket, attachment }) => {
        // A socket that entered voice before this field existed gets seeded
        // once here, so its timer starts now instead of reading as zero.
        if (attachment.voiceJoinedAt == null) {
          attachment.voiceJoinedAt = Date.now();
          this.saveAttachment(socket, attachment);
        }
        return {
          connectionId: attachment.connectionId,
          id: attachment.userId,
          username: attachment.username,
          displayName: attachment.displayName,
          avatar: attachment.avatar,
          avatarUrl: attachment.avatarUrl,
          color: attachment.color,
          joinedAt: attachment.voiceJoinedAt,
          muted: attachment.muted || this.forcedMutes.has(attachment.userId),
          deafened: attachment.deafened,
          serverMuted: this.forcedMutes.has(attachment.userId),
          important: Boolean(attachment.important) && !attachment.muted && !attachment.deafened && !this.forcedMutes.has(attachment.userId),
          prioritySpeaker: (attachment.prioritySpeaker && !this.forcedMutes.has(attachment.userId)) || undefined,
          priorityAllowed: attachment.priorityAllowed || undefined,
          cameraStreamId: attachment.cameraStreamId,
          screenStreamId: attachment.screenStreamId,
          screenStartedAt: attachment.screenStreamId ? attachment.screenStartedAt ?? null : null,
          screenViewers: attachment.screenStreamId ? this.viewersOf(channelId, attachment.connectionId) : undefined,
          sfu: attachment.sfu || undefined,
          karaokeLead: attachment.karaokeLead || undefined,
          bot: attachment.bot || undefined,
          recorder: attachment.recorder || undefined,
          discord: attachment.discord || undefined,
          // Stage state. Without these, clients cannot tell the stage from the
          // audience (they fell back to "unmuted means on stage"), hosts never
          // saw raised hands, and the audience video lock never engaged.
          speakAllowed: attachment.speakAllowed,
          handRaised: attachment.handRaised || undefined,
          handRaisedAt: attachment.handRaised ? attachment.handRaisedAt ?? undefined : undefined,
        };
      });
    return participants;
  }

  private voiceRooms(): Record<string, VoiceParticipant[]> {
    const rooms: Record<string, VoiceParticipant[]> = {};
    for (const { attachment } of this.sockets()) {
      if (attachment.voiceChannelId && !rooms[attachment.voiceChannelId]) {
        rooms[attachment.voiceChannelId] = this.participantsIn(
          attachment.voiceChannelId,
        );
      }
    }
    for (const [channelId, player] of this.players.entries()) {
      if (player.track && !rooms[channelId]) {
        rooms[channelId] = this.participantsIn(channelId);
      }
    }
    return rooms;
  }

  private broadcast(
    event: ServerEvent,
    options?: { skipConnectionId?: string; audience?: string[] | null },
  ): void {
    const payload = JSON.stringify(event);
    const audience = options?.audience?.length
      ? new Set(options.audience)
      : null;
    for (const { socket, attachment } of this.sockets()) {
      if (
        options?.skipConnectionId &&
        attachment.connectionId === options.skipConnectionId
      ) {
        continue;
      }
      // DM traffic reaches only the two people in the conversation.
      if (audience && !audience.has(attachment.userId)) continue;
      try {
        socket.send(payload);
      } catch {
        // A socket that fails here is already going away.
      }
    }
  }

  private broadcastPresence(): void {
    this.broadcast({
      t: "presence",
      online: this.onlineUserIds(),
      serverNow: Date.now(),
    });
  }

  private tellCompanion(userId: string, event: Parameters<typeof notifyDndTable>[1]): void {
    if (typeof this.ctx?.waitUntil === "function") {
      this.ctx.waitUntil(notifyDndTable(userId, event));
    }
  }

  /**
   * The D&D companion acting at the table for one person (lib/dnd-table.ts).
   * It goes through the same cleaning as a tab's lounge-set, into every voice
   * room that person sits in; with nobody seated there is nothing to do.
   */
  private async applyDndTable(
    body: DndTableOp,
  ): Promise<{ ok: boolean; rooms: string[]; ids?: Record<string, string>; character?: TableCharacter | null }> {
    const people = new Set([body.userId, ...("also" in body && Array.isArray(body.also) ? body.also : [])]);
    const seats = this.sockets().filter(
      ({ attachment }) => people.has(attachment.userId) && attachment.voiceChannelId && !attachment.bot && !attachment.replaced,
    );
    const rooms =
      body.op === "battlemap-sync"
        ? (this.sockets().some(({ attachment }) => attachment.voiceChannelId === body.channelId && !attachment.bot && !attachment.replaced)
            ? [body.channelId]
            : [])
        : [...new Set(seats.map(({ attachment }) => attachment.voiceChannelId as string))];
    if (body.op === "where" || !rooms.length) return { ok: true, rooms };

    const all = await this.loadLoungeShared();
    if (body.op === "character-get") {
      const myRoom = seats.find(({ attachment }) => attachment.userId === body.userId)?.attachment.voiceChannelId;
      const character = myRoom
        ? ((all[myRoom]?.characters as Record<string, TableCharacter> | undefined)?.[body.userId] ?? null)
        : null;
      return { ok: true, rooms, character };
    }

    const now = Date.now();
    const name = seats[0]?.attachment.displayName || seats[0]?.attachment.username || "Someone";
    const send = (room: string, key: string, value: unknown) => {
      const payload = JSON.stringify({ t: "lounge-shared", channelId: room, key, value, serverNow: now });
      for (const { socket, attachment: peer } of this.sockets()) {
        if (peer.voiceChannelId !== room) continue;
        try {
          socket.send(payload);
        } catch {
          // Going away.
        }
      }
    };

    const ids: Record<string, string> = {};
    for (const room of rooms) {
      const bag = (all[room] ??= {});
      const seat = seats.find(({ attachment }) => attachment.voiceChannelId === room)?.attachment;
      if (body.op === "battlemap-sync") {
        const val = body.value;
        if ("map" in val) {
          const rawMap = val.map as Record<string, unknown> | null;
          if (rawMap === null) {
            delete bag.tablemap;
            send(room, "tablemap", null);
          } else {
            const clean = sanitizeShared("tablemap", rawMap, name, now);
            if (clean) {
              bag.tablemap = clean;
              send(room, "tablemap", clean);
            }
          }
        }
        if ("fog" in val) {
          const clean = val.fog === null ? null : sanitizeShared("fog", val.fog, name, now);
          if (clean) bag.fog = clean; else delete bag.fog;
          send(room, "fog", clean);
        }
        if (typeof val.removePawnId === "string") {
          const pawns = (bag.pawns as Record<string, TablePawn> | undefined) ?? {};
          if (pawns[val.removePawnId]) {
            const { [val.removePawnId]: _gone, ...rest } = pawns;
            if (Object.keys(rest).length) bag.pawns = rest; else delete bag.pawns;
            send(room, "pawns", rest);
          }
        }
        if (Array.isArray(val.pawns)) {
          const pawns = (bag.pawns as Record<string, TablePawn> | undefined) ?? {};
          const laid = layCompanionPawns(pawns, val.pawns as CompanionPawn[], now);
          if (Object.keys(laid.pawns).length) bag.pawns = laid.pawns; else delete bag.pawns;
          send(room, "pawns", laid.pawns);
        } else if (val.pawn && typeof val.pawn === "object") {
          const pawns = (bag.pawns as Record<string, TablePawn> | undefined) ?? {};
          const placed = placeCompanionPawn(pawns, val.pawn as CompanionPawn, now);
          if (placed.id) {
            bag.pawns = placed.pawns;
            send(room, "pawns", placed.pawns);
          }
        }
        if ("initiative" in val) {
          const seatOf = (owner: string) =>
            this.sockets().find(({ attachment: peer }) => peer.userId === owner && peer.voiceChannelId === room && !peer.bot && !peer.replaced)
              ?.attachment.connectionId;
          const clean = val.initiative
            ? sanitizeShared("initiative", tableInitiative(val.initiative as CompanionInitiative, seatOf), name, now)
            : null;
          if (clean) bag.initiative = clean; else delete bag.initiative;
          send(room, "initiative", clean);
        }
        continue;
      }
      if (body.op === "pawn" || body.op === "pawns") {
        // The companion's battle map: its own checks already decided who may move what.
        const pawns = (bag.pawns as Record<string, TablePawn> | undefined) ?? {};
        let next: Record<string, TablePawn>;
        if (body.op === "pawns") {
          const laid = layCompanionPawns(pawns, body.value, now);
          next = laid.pawns;
          Object.assign(ids, laid.ids);
        } else if ("remove" in body.value) {
          if (!pawns[body.value.remove]) continue;
          const { [body.value.remove]: _gone, ...rest } = pawns;
          next = rest;
        } else {
          const placed = placeCompanionPawn(pawns, body.value, now);
          if (!placed.id) continue;
          next = placed.pawns;
          ids[body.value.id] = placed.id;
        }
        if (Object.keys(next).length) bag.pawns = next;
        else delete bag.pawns;
        send(room, "pawns", next);
        continue;
      }
      if (body.op === "initiative") {
        const seatOf = (owner: string) =>
          this.sockets().find(({ attachment: peer }) => peer.userId === owner && peer.voiceChannelId === room && !peer.bot && !peer.replaced)
            ?.attachment.connectionId;
        const clean = body.value ? sanitizeShared("initiative", tableInitiative(body.value, seatOf), name, now) : null;
        if (body.value && !clean) continue;
        if (clean) bag.initiative = clean;
        else delete bag.initiative;
        send(room, "initiative", clean);
        continue;
      }
      if (body.op === "character") {
        const clean = body.value === null ? null : sanitizeShared("character", body.value, name, now);
        if (body.value !== null && !clean) continue;
        const characters = { ...((bag.characters as Record<string, unknown> | undefined) ?? {}) };
        if (clean) characters[body.userId] = clean;
        else delete characters[body.userId];
        bag.characters = characters;
        send(room, "characters", characters);
      } else if (body.op === "gm") {
        if (!seat) continue;
        // The companion's game master runs the table while they are in the room.
        const before = bag.gm as { connectionId?: string; panels?: number; folded?: boolean } | undefined;
        if (before?.connectionId === seat.connectionId) continue;
        const clean = sanitizeShared("gm", { connectionId: seat.connectionId, name, panels: before?.panels ?? 3, folded: before?.folded ?? false }, name, now);
        if (!clean) continue;
        bag.gm = clean;
        send(room, "gm", clean);
      } else if (body.op === "tablemap") {
        if (!seat) continue;
        // The same rule as at the table: while a game master is here, only they change the map.
        const gm = (bag.gm as { connectionId?: string } | undefined)?.connectionId;
        const gmHere = Boolean(gm && this.sockets().some(({ attachment: peer }) => peer.connectionId === gm && peer.voiceChannelId === room));
        if (gmHere && gm !== seat.connectionId) continue;
        const clean = sanitizeShared("tablemap", body.value, name, now);
        if (!clean) continue;
        bag.tablemap = clean;
        send(room, "tablemap", clean);
      } else if (body.op === "grid") {
        const clean = body.value === null ? null : sanitizeShared("grid", body.value, name, now);
        if (body.value !== null && !clean) continue;
        if (clean) bag.grid = clean; else delete bag.grid;
        send(room, "grid", clean);
      } else if (body.op === "fog") {
        const clean = body.value === null ? null : sanitizeShared("fog", body.value, name, now);
        if (body.value !== null && !clean) continue;
        if (clean) bag.fog = clean; else delete bag.fog;
        send(room, "fog", clean);
      } else if (body.op === "areas") {
        const list = Array.isArray(body.value) ? body.value.slice(0, 8) : [];
        let areas: Record<string, TableArea> = {};
        for (const item of list) {
          const op = sanitizeAreaOp({ ...(item as unknown as Record<string, unknown>), op: "put" });
          if (op) {
            const next = applyArea(areas, op, { userId: body.userId, name, isGm: true }, now);
            if (next) areas = next;
          }
        }
        if (Object.keys(areas).length) bag.areas = areas; else delete bag.areas;
        send(room, "areas", areas);
      } else if (body.op === "ping") {
        const clean = sanitizeShared("ping", body.value, name, now);
        if (clean) send(room, "ping", clean);
      } else if (body.op === "card") {
        const clean = body.value === null ? null : sanitizeShared("card", body.value, name, now);
        if (body.value !== null && !clean) continue;
        if (clean) bag.card = clean; else delete bag.card;
        send(room, "card", clean);
      } else if (body.op === "mood") {
        const merged = { ...((bag.lounge as object | undefined) ?? {}), ...(body.value ?? {}) };
        const clean = sanitizeShared("lounge", merged, name, now);
        if (!clean) continue;
        bag.lounge = clean;
        send(room, "lounge", clean);
      } else if (body.op === "spellfx") {
        if (!seat) continue;
        // From their hero's pawn toward the nearest other pawn, or the middle of the table.
        const pawns = Object.values((bag.pawns as Record<string, TablePawn> | undefined) ?? {});
        const mine = pawns.find((p) => p.owner === body.userId && p.hero) ?? pawns.find((p) => p.owner === body.userId);
        const from = mine ? { x: mine.x, z: mine.z } : { x: 0, z: 1.2 };
        const others = pawns.filter((p) => p !== mine);
        const target = others.sort((a, b) => Math.hypot(a.x - from.x, a.z - from.z) - Math.hypot(b.x - from.x, b.z - from.z))[0];
        const clean = sanitizeShared("spellfx", { ...body.value, from, to: target ? { x: target.x, z: target.z } : { x: 0, z: 0 } }, name, now);
        if (!clean) continue;
        // A moment, never stored.
        send(room, "spellfx", { ...(clean as object), by: seat.connectionId });
        continue;
      }
    }
    await this.saveLoungeShared();
    return { ok: true, rooms, ...(Object.keys(ids).length ? { ids } : {}) };
  }

  /** The humans seated in a voice room (native ids), for the companion's "is this my table" check. */
  private seatedPeople(room: string): string[] {
    return [
      ...new Set(
        this.sockets()
          .filter(({ attachment: peer }) => peer.voiceChannelId === room && !peer.bot && !peer.replaced && !peer.recorder)
          .map(({ attachment: peer }) => peer.userId),
      ),
    ];
  }

  private async loadLoungeShared(): Promise<Record<string, Record<string, unknown>>> {
    this.loungeShared ??= (await this.ctx.storage.get<Record<string, Record<string, unknown>>>("loungeShared")) ?? {};
    return this.loungeShared;
  }

  private async saveLoungeShared(): Promise<void> {
    if (this.loungeShared) await this.ctx.storage.put("loungeShared", this.loungeShared);
  }

  private async loadClubDesks(): Promise<Record<string, { desk: ClubDesk; by: string | null }>> {
    this.clubDesks ??= (await this.ctx.storage.get<Record<string, { desk: ClubDesk; by: string | null }>>("clubDesks")) ?? {};
    return this.clubDesks;
  }

  /** Passes the crowd's say (a tap or a cheer) to the music bot's feed socket for the room, with how many have the club open. */
  private tellClubCrowd(room: string, from: Attachment, kind: ClubCrowdKind | "cheer"): void {
    const second = Math.floor(Date.now() / 1000);
    const budget = this.clubCrowdBudget.get(from.connectionId);
    if (budget?.second === second) {
      if (budget.count >= 4) return;
      budget.count += 1;
    } else {
      this.clubCrowdBudget.set(from.connectionId, { second, count: 1 });
    }
    const all = this.sockets();
    const feeds = all.filter(({ attachment: peer }) => peer.feed && peer.channelId === room);
    if (!feeds.length) return;
    const people = all.filter(({ attachment: peer }) => peer.clubWatch && !peer.bot && peer.voiceChannelId === room).length;
    const payload = JSON.stringify({ t: "club-crowd", kind, by: from.connectionId, people: Math.max(1, people) } satisfies ServerEvent);
    for (const { socket } of feeds) socket.send(payload);
  }

  /** Forgets a room's shared state (and its venue clock) once nobody is left in it. */
  private async pruneLounge(room: string): Promise<void> {
    for (const { attachment } of this.sockets()) if (attachment.voiceChannelId === room) return;
    this.venueChangedAt.delete(room);
    const desks = await this.loadClubDesks();
    if (desks[room]) {
      delete desks[room];
      await this.ctx.storage.put("clubDesks", desks);
    }
    const all = await this.loadLoungeShared();
    if (!all[room]) return;
    const watch = all[room].watch as WatchState | undefined;
    delete all[room];
    await this.saveLoungeShared();
    this.endConversion(watch, undefined);
    this.noteRoomWatch(room);
  }

  /** A film (or its quality) changed or ended: stop the room's old Jellyfin conversion now rather than when it times out. */
  private endConversion(before: WatchState | undefined, after: WatchState | undefined): void {
    if (!before?.session || before.session === after?.session) return;
    this.ctx.waitUntil?.(stopSharedConversion(before).catch(() => undefined));
  }

  /** Rooms people are in that have a watch party going, for a fresh connection. */
  private async roomWatches(): Promise<Record<string, RoomWatch>> {
    const all = await this.loadLoungeShared();
    const rooms = new Set(this.sockets().map(({ attachment }) => attachment.voiceChannelId).filter(Boolean));
    const out: Record<string, RoomWatch> = {};
    for (const room of rooms) {
      const watch = all[room!]?.watch as WatchState | undefined;
      if (!watch?.url) continue;
      const since = this.watchSince.get(room!);
      out[room!] = { title: watch.title || "Watch party", startedAt: since?.url === watch.url ? since.at : watch.at, viewers: this.viewersOf(room!, null) };
    }
    return out;
  }

  /** Tells everyone who can see a room when its watch party starts, changes film or ends. */
  private noteRoomWatch(room: string): void {
    const watch = this.loungeShared?.[room]?.watch as WatchState | undefined;
    const known = this.watchSince.get(room);
    const viewers = watch?.url ? this.viewersOf(room, null) : [];
    if (
      (watch?.url ?? "") === (known?.url ?? "") &&
      (watch?.title ?? "") === (known?.title ?? "") &&
      viewers.join() === (known?.viewers ?? []).join()
    ) return;
    const now = Date.now();
    let value: RoomWatch | null = null;
    if (watch?.url) {
      const at = known?.url === watch.url ? known.at : now;
      this.watchSince.set(room, { url: watch.url, title: watch.title, at, viewers });
      value = { title: watch.title || "Watch party", startedAt: at, viewers };
    } else {
      this.watchSince.delete(room);
    }
    void this.broadcastTo(room, { t: "room-watch", channelId: room, watch: value, serverNow: now });
  }

  /** Seats in a room watching one seat's screen share, or (target null) the room's watch party. */
  private viewersOf(room: string, target: string | null): string[] {
    const viewers: string[] = [];
    for (const { attachment } of this.sockets()) {
      if (attachment.voiceChannelId !== room || attachment.connectionId === target) continue;
      const watching = this.watchingBy.get(attachment.connectionId);
      if (!watching) continue;
      if (target === null ? watching.party : watching.screens.has(target)) viewers.push(attachment.connectionId);
    }
    return viewers.sort();
  }

  private broadcastVoice(channelId: string): void {
    const participants = this.participantsIn(channelId);
    void this.broadcastTo(channelId, {
      t: "voice",
      channelId,
      participants,
      serverNow: Date.now(),
    });
    // The watch party's viewers may have come or gone with this change.
    this.noteRoomWatch(channelId);
    // A seat that left (or lost the floor) may still be connected to LiveKit.
    void this.scheduleLiveKitSweep().catch(() => undefined);
    // An emptied room's notes end after a grace period (see alarm()).
    const notes = this.sessionNotes.get(channelId);
    const empty = participants.length === 0;
    if (notes && empty !== Boolean(notes.emptySince)) {
      notes.emptySince = empty ? Date.now() : null;
      void this.persistSessionNotes();
      if (empty) void this.armAlarm(Date.now() + NOTES_GRACE_MS + 1000);
    }
    // Music left playing to an empty room stops after a while (see checkMusicListeners).
    void this.checkMusicListeners(channelId).catch(() => undefined);
  }

  // ---------------------------------------------------------- session notes

  private async persistSessionNotes(): Promise<void> {
    await this.ctx.storage.put("sessionNotes", Object.fromEntries(this.sessionNotes.entries()));
  }

  private async notesFor(room: string): Promise<NoteLine[]> {
    let lines = this.noteLines.get(room);
    if (!lines) {
      const chunks = await this.ctx.storage.list<NoteLine[]>({ prefix: `notes:${room}:` });
      lines = [...chunks.entries()]
        .sort(([a], [b]) => Number(a.split(":").pop()) - Number(b.split(":").pop()))
        .flatMap(([, chunk]) => chunk);
      this.noteLines.set(room, lines);
    }
    return lines;
  }

  private async addNoteLine(room: string, line: NoteLine): Promise<void> {
    const lines = await this.notesFor(room);
    if (lines.length >= NOTES_MAX_LINES) return;
    lines.push(line);
    const chunk = Math.floor((lines.length - 1) / NOTES_CHUNK);
    await this.ctx.storage.put(`notes:${room}:${chunk}`, lines.slice(chunk * NOTES_CHUNK, (chunk + 1) * NOTES_CHUNK));
  }

  /** /recap start and stop, from the API route; only someone seated in the room may do either. */
  private async toggleSessionNotes(body: {
    channelId: string;
    action: "start" | "stop";
    userId: string;
    userName: string;
    postChannelId?: string;
  }): Promise<{ ok: true; state: SessionNotesState | null } | { ok: false; error: string }> {
    const room = body.channelId;
    const seated = this.participantsIn(room).some((person) => person.id === body.userId);
    if (!seated) return { ok: false, error: "Join the call first; notes are kept for the room you are in." };
    const current = this.sessionNotes.get(room);
    if (body.action === "start") {
      if (current) return { ok: false, error: "This call is already keeping notes. /recap stop ends them." };
      if (!body.postChannelId) return { ok: false, error: "Start the notes from the text channel the recap should go to." };
      const state: SessionNotesState = {
        startedAt: Date.now(),
        startedBy: body.userId,
        startedByName: body.userName,
        postChannelId: body.postChannelId,
        emptySince: null,
      };
      this.sessionNotes.set(room, state);
      this.noteLines.set(room, []);
      await this.persistSessionNotes();
      await this.broadcastTo(room, { t: "session-notes", channelId: room, state, serverNow: Date.now() });
      return { ok: true, state };
    }
    if (!current) return { ok: false, error: "This call is not keeping notes." };
    await this.finishSessionNotes(room);
    return { ok: true, state: null };
  }

  /** Ends a room's notes and posts the recap. */
  private async finishSessionNotes(room: string): Promise<void> {
    const state = this.sessionNotes.get(room);
    if (!state) return;
    const lines = await this.notesFor(room);
    this.sessionNotes.delete(room);
    this.noteLines.delete(room);
    await this.persistSessionNotes();
    const chunks = await this.ctx.storage.list({ prefix: `notes:${room}:` });
    if (chunks.size) await this.ctx.storage.delete([...chunks.keys()]);
    await this.broadcastTo(room, { t: "session-notes", channelId: room, state: null, serverNow: Date.now() });
    if (!this.db) return;
    const env = this.bindingsEnv as Record<string, string | undefined> & { UPLOADS?: R2Bucket };
    const roomName =
      (await this.db.prepare("SELECT name FROM channels WHERE id = ?").bind(room).first<{ name: string }>().catch(() => null))
        ?.name || "the call";
    await postSessionRecap(
      {
        db: this.db,
        uploads: env.UPLOADS,
        keys: {
          anthropicKey: env.ANTHROPIC_API_KEY,
          anthropicModel: env.ANTHROPIC_MODEL,
          geminiKey: env.GEMINI_API_KEY,
          geminiModels: env.GEMINI_MODEL,
        },
        publish: (channelId, message) => this.publishChannelMessage(channelId, message, null),
        toPublic: publicMessage,
      },
      state,
      lines,
      roomName,
    ).catch((error) => console.warn("session recap failed", error));
  }

  private broadcastPlayer(state: PlayerState): void {
    void this.broadcastTo(state.channelId, { t: "player", state, serverNow: Date.now() });
  }

  // ----------------------------------------------------------------- player

  private player(channelId: string): PlayerState {
    let state = this.players.get(channelId);
    if (!state) {
      state = emptyPlayer(channelId);
      this.players.set(channelId, state);
    }
    return state;
  }

  /**
   * Applies a player command and re-anchors the position clock. Every mutation
   * ends with a broadcast so every listener re-syncs from the same numbers.
   */
  async applyPlayerAction(
    channelId: string,
    action: PlayerAction,
  ): Promise<PlayerState> {
    await this.load();
    const state = this.player(channelId);
    const now = Date.now();
    const hadTrack = Boolean(state.track);

    /** Freeze the current position before changing anything time-related. */
    const anchor = () => {
      state.positionMs = playbackPosition(state, now);
      state.updatedAt = now;
    };

    switch (action.name) {
      case "play": {
        if (state.track && !action.startNow) {
          state.queue.push(action.track);
          break;
        }
        state.track = action.track;
        state.positionMs = 0;
        state.updatedAt = now;
        state.paused = false;
        break;
      }
      case "playnext":
        if (!state.track) {
          state.track = action.track;
          state.positionMs = 0;
          state.updatedAt = now;
          state.paused = false;
        } else {
          // Tagged for the DJ booth (see Track.playNext); the bot putting a
          // song back where it was sends playNext: false and stays untagged.
          state.queue.unshift({ playNext: true, ...action.track });
        }
        break;
      case "move": {
        const from = Math.max(0, Math.min(state.queue.length - 1, action.from));
        const to = Math.max(0, Math.min(state.queue.length - 1, action.to));
        const [moved] = state.queue.splice(from, 1);
        if (moved) {
          // The DJ booth picks its own order, so a song put first (or among
          // songs already asked for next) has to say so, see Track.playNext.
          const playNext = to === 0 || Boolean(state.queue[to]?.playNext);
          state.queue.splice(to, 0, { ...moved, playNext });
        }
        break;
      }
      case "skipto": {
        // Everything before the chosen track is dropped, like Discord does.
        const index = Math.max(0, Math.min(state.queue.length - 1, action.index));
        state.queue.splice(0, index);
        this.advance(state, now);
        break;
      }
      case "removedupes": {
        const seen = new Set<string>();
        state.queue = state.queue.filter((track) => {
          const key = `${track.title}|${track.artist}`.toLowerCase();
          if (seen.has(key)) return false;
          seen.add(key);
          return true;
        });
        break;
      }
      case "enqueueMany": {
        const tracks = action.tracks.slice(0, 500);
        if (!tracks.length) break;
        if (action.startNow || !state.track) {
          if (action.startNow) {
            if (state.track) this.remember(state, state.track);
            state.queue = [];
          }
          state.track = tracks[0];
          state.positionMs = 0;
          state.updatedAt = now;
          state.paused = false;
          state.queue.push(...tracks.slice(1));
        } else if (action.next) {
          // Ahead of what is waiting, but still in the given order.
          state.queue.unshift(...tracks.map((track) => ({ playNext: true, ...track })));
        } else {
          state.queue.push(...tracks);
        }
        break;
      }
      case "mixAdvance":
        // Ignore a late marker once someone has already skipped ahead.
        if (state.track?.id !== action.fromTrackId || !state.queue.length) break;
        this.advance(state, now);
        state.positionMs = Math.max(0, Math.round(action.positionMs));
        break;
      case "resolve": {
        const { id: _id, ...patch } = action.track;
        // Every room member gets the player state, so a melody stays small and numeric.
        if ("melody" in patch) {
          const notes = patch.melody;
          patch.melody = Array.isArray(notes) && notes.length % 3 === 0 && notes.length <= 3 * 1500
            && notes.every((n) => typeof n === "number" && Number.isFinite(n)) ? notes : null;
        }
        if (state.track?.id === action.trackId) {
          const wasPending = !state.track.audioUrl;
          state.track = { ...state.track, ...patch };
          // A placeholder starts from the top once its audio exists.
          if (wasPending && state.track.audioUrl) {
            state.positionMs = 0;
            state.updatedAt = now;
          }
        } else {
          const index = state.queue.findIndex((t) => t.id === action.trackId);
          if (index >= 0) state.queue[index] = { ...state.queue[index], ...patch };
        }
        break;
      }
      case "enqueue":
        if (!state.track) {
          state.track = action.track;
          state.positionMs = 0;
          state.updatedAt = now;
          state.paused = false;
        } else {
          state.queue.push(action.track);
        }
        break;
      case "pause":
        if (!state.paused) anchor();
        state.paused = true;
        break;
      case "resume":
        if (state.paused) {
          state.updatedAt = now;
          state.paused = false;
        }
        break;
      case "toggle":
        if (state.paused) {
          state.updatedAt = now;
          state.paused = false;
        } else {
          anchor();
          state.paused = true;
        }
        break;
      case "seek":
        state.positionMs = Math.max(0, Math.round(action.positionMs));
        state.updatedAt = now;
        break;
      case "volume":
        state.volume = Math.max(0, Math.min(100, Math.round(action.volume)));
        break;
      case "loop":
        state.loop = action.mode;
        break;
      case "shuffle":
        for (let i = state.queue.length - 1; i > 0; i--) {
          const j = Math.floor(Math.random() * (i + 1));
          [state.queue[i], state.queue[j]] = [state.queue[j], state.queue[i]];
        }
        break;
      case "clear":
        state.queue = [];
        break;
      case "remove":
        if (action.index >= 0 && action.index < state.queue.length) {
          state.queue.splice(action.index, 1);
        }
        break;
      case "stop":
        // Stop means silence, DJ set included: end the booth's set too, or
        // the room keeps playing until someone opens the booth to stop it.
        if (liveTrack(state, now)) {
          state.live = null;
          const p = djControl(channelId, "stop").catch((error) =>
            console.warn("DJ booth stop failed", String(error)),
          );
          if (this.ctx && typeof this.ctx.waitUntil === "function") {
            this.ctx.waitUntil(p);
          }
        }
        state.track = null;
        state.queue = [];
        state.positionMs = 0;
        state.updatedAt = now;
        state.paused = false;
        break;
      case "skip":
        this.advance(state, now);
        break;
      case "live":
        state.live = action.live
          ? { ...action.live, source: "dj", updatedAt: now }
          : null;
        break;
      case "ended":
        // Ignore a stale "ended" from a client that was still on the old track.
        if (state.track && state.track.id !== action.trackId) break;
        if (state.loop === "track" && state.track) {
          state.positionMs = 0;
          state.updatedAt = now;
        } else {
          this.advance(state, now);
        }
        break;
    }

    await this.persistPlayers();
    this.broadcastPlayer(state);
    // The bot joins and leaves the voice room as playback starts and stops.
    if (hadTrack !== Boolean(state.track)) this.broadcastVoice(channelId);
    await this.scheduleTrackEnd(state);
    return state;
  }

  private advance(state: PlayerState, now: number): void {
    const finished = state.track;
    if (finished) this.remember(state, finished);
    const next = state.queue.shift() || null;
    if (!next && state.loop === "queue" && finished) {
      state.track = finished;
      state.positionMs = 0;
      state.updatedAt = now;
      return;
    }
    state.track = next;
    state.positionMs = 0;
    state.updatedAt = now;
    state.paused = false;
  }

  /**
   * Server-side end-of-track: clients report `ended`, but a room where every
   * listener closed their laptop should still move on (and let the bot leave).
   */
  private async scheduleTrackEnd(state: PlayerState): Promise<void> {
    const durationMs = state.track?.duration ? state.track.duration * 1000 : 0;
    if (state.track && durationMs && !state.paused) {
      const remaining = durationMs - playbackPosition(state);
      await this.armAlarm(Date.now() + Math.max(1000, remaining + 1500));
      return;
    }
    if (!state.track) {
      await this.armAlarm(Date.now() + IDLE_LEAVE_MS);
    }
  }

  /**
   * One Durable Object has one alarm, shared by the music player and event
   * reminders. Only ever move it earlier; alarm() re-arms whatever is still due
   * later, and both jobs tolerate an early wake-up.
   */
  private async armAlarm(at: number): Promise<void> {
    const current = await this.ctx.storage.getAlarm();
    if (current === null || at < current || current < Date.now()) {
      await this.ctx.storage.setAlarm(at);
    }
  }

  /** People in a voice room: not the music bot, a recorder or the Discord bridge's monitor. */
  private listenersIn(channelId: string): number {
    return this.sockets().filter(
      ({ attachment }) =>
        attachment.voiceChannelId === channelId &&
        !attachment.bot &&
        !attachment.recorder &&
        (!attachment.bridge || Boolean(attachment.discord)),
    ).length;
  }

  /**
   * Music playing to nobody: the clock starts when the last person leaves and
   * clears when someone is back. Once the room has been empty for
   * EMPTY_ROOM_STOP_MS the player stops (a DJ set too) and the bot leaves.
   */
  private async checkMusicListeners(channelId: string, now = Date.now()): Promise<void> {
    await this.load();
    const state = this.players.get(channelId);
    const playing = Boolean(state && (state.track || liveTrack(state, now)));
    const since = this.musicAloneSince.get(channelId);
    if (!playing || this.listenersIn(channelId) > 0) {
      if (since !== undefined) {
        this.musicAloneSince.delete(channelId);
        await this.persistMusicAlone();
      }
      return;
    }
    if (since === undefined) {
      this.musicAloneSince.set(channelId, now);
      await this.persistMusicAlone();
      await this.armAlarm(now + EMPTY_ROOM_STOP_MS + 1000);
      return;
    }
    if (now - since < EMPTY_ROOM_STOP_MS) {
      await this.armAlarm(since + EMPTY_ROOM_STOP_MS + 1000);
      return;
    }
    this.musicAloneSince.delete(channelId);
    await this.persistMusicAlone();
    await this.applyPlayerAction(channelId, { name: "stop" });
  }

  private async persistMusicAlone(): Promise<void> {
    await this.ctx.storage.put("musicAloneSince", Object.fromEntries(this.musicAloneSince.entries()));
  }

  // ---------------------------------------------------------- LiveKit sweep

  /** Read from storage on first use after a wake; see livekit-sweep.ts. */
  private liveKitSweepState: LiveKitSweepState | null = null;

  /**
   * Only the main hub sees every voice seat. A room shard runs this same
   * class with a sliver of the roster, and sweeping from there would throw
   * everyone in every other room out of LiveKit.
   */
  private sweepsLiveKit(): boolean {
    const namespace = this.bindingsEnv.HUB as DurableObjectNamespace | undefined;
    if (!namespace || !liveKitClients(this.bindingsEnv).length) return false;
    return namespace.idFromName("huddle").equals(this.ctx.id);
  }

  private async liveKitState(): Promise<LiveKitSweepState> {
    if (!this.liveKitSweepState) {
      this.liveKitSweepState =
        (await this.ctx.storage.get<LiveKitSweepState>("livekitSweep")) ?? emptySweepState();
    }
    return this.liveKitSweepState;
  }

  private async saveLiveKitState(state: LiveKitSweepState): Promise<void> {
    this.liveKitSweepState = state;
    await this.ctx.storage.put("livekitSweep", state);
    if (state.dueAt) await this.armAlarm(state.dueAt);
  }

  /** The next sweep no later than `at`. */
  private sooner(state: LiveKitSweepState, at: number): number {
    return state.dueAt && state.dueAt <= at ? state.dueAt : at;
  }

  /** Someone came or went: check LiveKit agrees once the dust settles. */
  private async scheduleLiveKitSweep(): Promise<void> {
    if (!this.sweepsLiveKit()) return;
    const state = await this.liveKitState();
    const at = Date.now() + LIVEKIT_SWEEP_EVERY_MS;
    if (state.dueAt && state.dueAt <= at) return;
    await this.saveLiveKitState({ ...state, dueAt: at });
  }

  /** Keep sweeping until `until`, by when every token minted so far has run out. */
  private async watchLiveKit(until: number): Promise<void> {
    if (!this.sweepsLiveKit()) return;
    const state = await this.liveKitState();
    await this.saveLiveKitState({
      ...state,
      watchUntil: Math.max(state.watchUntil, until),
      dueAt: this.sooner(state, Date.now() + LIVEKIT_SWEEP_EVERY_MS),
    });
  }

  /** A moderator took this person out of these rooms: out of LiveKit now, and no grace while their token lives. */
  private async removeFromLiveKitNow(userId: string, rooms: Set<string>): Promise<void> {
    if (!userId || !rooms.size || !this.sweepsLiveKit()) return;
    const found = await liveKitRooms(liveKitClients(this.bindingsEnv), rooms);
    await Promise.all(
      found.flatMap((room) =>
        room.participants
          .filter((person) => splitIdentity(person.identity).userId === userId)
          .map((person) => removeFromLiveKit(room.client, room.name, person.identity)),
      ),
    );
    const state = await this.liveKitState();
    const until = Date.now() + LIVEKIT_TOKEN_TTL_MS + 60_000;
    const blocked = { ...state.blocked };
    for (const room of rooms) blocked[`${room}\n${userId}`] = until;
    await this.saveLiveKitState({
      ...state,
      blocked,
      dueAt: this.sooner(state, Date.now() + LIVEKIT_SWEEP_EVERY_MS),
    });
  }

  /** Removes LiveKit participants with no seat behind them, and silences seats that may not be heard. */
  private async runLiveKitSweep(): Promise<void> {
    if (!this.sweepsLiveKit()) return;
    const state = await this.liveKitState();
    if (!state.dueAt || Date.now() < state.dueAt - 1000) return;
    const rooms = await liveKitRooms(liveKitClients(this.bindingsEnv));
    const now = Date.now();
    const plan = planSweep(rooms, this.voiceRooms(), state, now);
    const apply = (
      targets: { room: string; identity: string }[],
      act: typeof removeFromLiveKit,
    ) =>
      targets.flatMap(({ room, identity }) =>
        rooms
          .filter((entry) => entry.name === room && entry.participants.some((person) => person.identity === identity))
          .map((entry) => act(entry.client, room, identity)),
      );
    await Promise.all([...apply(plan.remove, removeFromLiveKit), ...apply(plan.silence, silenceInLiveKit)]);
    if (plan.remove.length) {
      console.warn(`Hoffle voice: removed ${plan.remove.length} LiveKit participant(s) with no seat.`);
    }
    await this.saveLiveKitState({ ...plan.state, dueAt: plan.again ? now + LIVEKIT_SWEEP_EVERY_MS : 0 });
  }

  /** Sends due event reminders and schedules the next one. */
  private async runEvents(): Promise<void> {
    if (!this.db) return;
    const notices = await collectDueEventNotices(this.db).catch(() => []);
    for (const notice of notices) {
      await sendPushNotifications(this.db, notice.userIds, {
        title: notice.title,
        body: notice.body,
        url: notice.url,
        tag: notice.tag,
      }).catch(() => undefined);
    }
    // Reminders (/remind) ride the same alarm. Each lands in the person's
    // Notes; open tabs get it live. (Event notices used to broadcast a global
    // "structure" reload here, for nothing any client needed.)
    // Scheduled messages post as their writer, delivered straight from here
    // rather than through the hub binding (this is the hub).
    const scheduledNotes = await deliverDueScheduled(this.db, {
      publish: (channelId, message, audience) =>
        this.publishChannelMessage(channelId, message, audience),
      online: async () => this.onlineUserIds(),
    }).catch(() => []);
    await deliverDueRecaps(this.db, {
      publish: (channelId, message, audience) =>
        this.publishChannelMessage(channelId, message, audience),
    }).catch(() => undefined);
    // Community Bot recurring timers, timed giveaways, birthdays, and server stats.
    await deliverDueTimers(this.db).catch(() => 0);
    await endDueGiveaways(this.db).catch(() => 0);
    await deliverDueBirthdays(this.db).catch(() => 0);
    await syncAllServerStats(this.db, new Set(this.onlineUserIds())).catch(() => 0);
    // Followed feeds (RSS, YouTube, Reddit…) post what is new into their channel.
    const feedsOff = (await allDisabledFeatures(this.bindingsEnv as { FEATURES_DISABLED?: string; DB?: D1Database })).includes("feeds");
    if (!feedsOff) {
      await pollDueFeeds(this.db, {
        publish: (channelId, message) => this.publishChannelMessage(channelId, message),
      }).catch(() => undefined);
    }
    const reminders = [
      ...scheduledNotes,
      ...(await deliverDueReminders(this.db).catch(() => [])),
      // The weekly digest lands in Notes the same way, unless it is switched off.
      ...((await allDisabledFeatures(this.bindingsEnv as { FEATURES_DISABLED?: string; DB?: D1Database })).includes("digest")
        ? []
        : await deliverDueDigest(this.db).catch(() => [])),
    ];
    for (const reminder of reminders) {
      this.broadcast(
        {
          t: "message",
          channelId: reminder.channelId,
          message: reminder.message,
          serverNow: Date.now(),
        },
        { audience: [reminder.userId] },
      );
    }
    // Custom statuses set to clear themselves: member lists refresh that person.
    for (const userId of await clearExpiredStatuses(this.db).catch(() => [])) {
      this.broadcast({ t: "member", userId, serverNow: Date.now() });
    }
    const nextStatusExpiry = await nextStatusExpiryAlarm(this.db).catch(() => null);
    const nextEvent = await nextEventAlarm(this.db).catch(() => null);
    const nextReminder = await nextReminderAlarm(this.db).catch(() => null);
    const nextScheduled = await nextScheduledAlarm(this.db).catch(() => null);
    const nextRecap = await nextRecapAlarm(this.db).catch(() => null);
    const nextDigest = await nextDigestAlarm(this.db).catch(() => null);
    const nextFeed = feedsOff ? null : await nextFeedAlarm(this.db).catch(() => null);
    // Big uploads are deleted 12 hours after they were sent.
    const bigUploads = (this.bindingsEnv as { BIG_UPLOADS?: R2Bucket }).BIG_UPLOADS;
    if (bigUploads) await sweepBigUploads(this.db, bigUploads).catch(() => undefined);
    const nextBigUpload = bigUploads ? await nextBigUploadAlarm(this.db).catch(() => null) : null;
    const candidates = [nextEvent, nextReminder, nextScheduled, nextRecap, nextBigUpload, nextDigest, nextStatusExpiry, nextFeed].filter((at): at is number => at !== null);
    if (candidates.length) await this.armAlarm(Math.max(Math.min(...candidates), Date.now() + 1000));
  }

  /** A new channel message: to its audience, and to server bot listeners. */
  private async publishChannelMessage(
    channelId: string,
    message: unknown,
    audience?: string[] | null,
  ): Promise<void> {
    await this.broadcastTo(
      channelId,
      { t: "message", channelId, message, serverNow: Date.now() } as ServerEvent,
      { audience },
    );
    // DMs carry an audience and never reach server-scoped bot listeners.
    if (!audience?.length) await this.notifyListeners(channelId, message);
  }

  async alarm(): Promise<void> {
    await this.load();
    await this.runEvents();
    await this.runLiveKitSweep().catch((error) => console.warn("Hoffle voice: LiveKit sweep failed", error));
    const now = Date.now();
    // Calls that stayed empty past the grace period: their notes become a recap.
    for (const [room, notes] of [...this.sessionNotes.entries()]) {
      if (!notes.emptySince) continue;
      if (this.participantsIn(room).length) {
        notes.emptySince = null;
        await this.persistSessionNotes();
      } else if (now - notes.emptySince >= NOTES_GRACE_MS) {
        await this.finishSessionNotes(room);
      } else {
        await this.armAlarm(notes.emptySince + NOTES_GRACE_MS + 1000);
      }
    }
    // Music left playing to an empty room (see checkMusicListeners).
    for (const channelId of new Set([...this.players.keys(), ...this.musicAloneSince.keys()])) {
      await this.checkMusicListeners(channelId, now);
    }
    for (const state of this.players.values()) {
      if (!state.track || state.paused) continue;
      const durationMs = state.track.duration ? state.track.duration * 1000 : 0;
      if (!durationMs) continue;
      if (playbackPosition(state, now) >= durationMs) {
        await this.applyPlayerAction(state.channelId, {
          name: "ended",
          trackId: state.track.id,
        });
      }
    }
    // An early wake (an event reminder) must not lose a track still playing.
    for (const state of this.players.values()) {
      if (!state.track || state.paused || !state.track.duration) continue;
      const remaining = state.track.duration * 1000 - playbackPosition(state);
      if (remaining > 0) await this.armAlarm(Date.now() + remaining + 1500);
    }
  }
}

/** What a room's transport button means to the DJ booth while it is on air (seek, stop and ended stay ignored). */
function djControlFor(name: string, paused: boolean): DjControl | null {
  switch (name) {
    case "skip":
    case "skipto":
      return "skip";
    case "pause":
      return "pause";
    case "resume":
      return "resume";
    case "toggle":
      return paused ? "resume" : "pause";
    default:
      return null;
  }
}
