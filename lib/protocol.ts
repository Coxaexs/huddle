/** Wire types shared by the Huddle hub (Durable Object) and the browser. */

import type { ClubBatch, ClubCrowdKind } from "./club-feed";
import type { ClubDesk, ClubFx } from "./club-desk";
import type { SynthPlay } from "./gesture-synth";
import type { SessionNotesState } from "./session-notes";
import type { SecondScreenState } from "./second-screen";

/** Which room a lounge pose is in; absent means the living room, as before venues existed. */
export type LoungeVenue = "lounge" | "cinema" | "tabletop" | "boardhall" | "meadow" | "club";
export const LOUNGE_VENUES: readonly LoungeVenue[] = ["lounge", "cinema", "tabletop", "boardhall", "meadow", "club"];
export const isLoungeVenue = (value: unknown): value is LoungeVenue => typeof value === "string" && (LOUNGE_VENUES as readonly string[]).includes(value);
export interface LoungeWirePose { x: number; z: number; facing: number; seat: string | null; venue?: LoungeVenue }

export interface PresenceUser {
  id: string;
  username: string;
  displayName: string;
  avatar: string;
  avatarUrl?: string | null;
  color: string;
}

export interface VoiceParticipant extends PresenceUser {
  /** Per-tab id: the same person can be in voice from two devices. */
  connectionId: string;
  /**
   * Hub-clock milliseconds when this seat was taken. Clients tick it against
   * the hub's `serverNow` to show how long someone has been in the room, so it
   * has to be the hub's number rather than each browser's own clock.
   */
  joinedAt: number;
  muted: boolean;
  deafened: boolean;
  /** Muted for the whole Huddle by someone, not just for themselves. */
  serverMuted?: boolean;
  /**
   * This person's hand is up in a stage channel: they would like the floor.
   *
   * Only meaningful in a stage room, which is the one kind with an audience.
   * It rides the existing voice-state broadcast rather than getting its own
   * message, so it reaches every client without new plumbing.
   */
  handRaised?: boolean;
  /**
   * Whether this seat may be heard in a stage room.
   *
   * Decided by the server on join, from the member's SPEAK permission, and
   * changed afterwards only by a moderator. Clients read it to decide whether
   * to offer an unmute control; they never get to decide it themselves.
   */
  speakAllowed?: boolean;
  /** Hub-clock ms the hand went up; hosts take raised hands in this order. */
  handRaisedAt?: number;
  /** Speaker requests centred playback with a modest volume boost. */
  important?: boolean;
  /**
   * Priority Speaker is on: while this seat talks, listeners lower everyone
   * else. Only set when the member holds PRIORITY_SPEAKER (the hub checks).
   */
  prioritySpeaker?: boolean;
  /** This seat holds PRIORITY_SPEAKER here, so its client may offer the toggle. */
  priorityAllowed?: boolean;
  /**
   * MediaStream ids for this person's video, so receivers can tell a camera
   * from a screen share without inspecting the tracks.
   */
  cameraStreamId?: string | null;
  screenStreamId?: string | null;
  /** Hub-clock ms the current screen share started; null when not sharing. */
  screenStartedAt?: number | null;
  /** Seats (connection ids) in the room watching this person's screen share right now. */
  screenViewers?: string[];
  /**
   * This seat sends and receives through the LiveKit media server. Two such
   * seats never connect directly; anyone else (bots, older clients, a client
   * whose LiveKit connection failed) is still reached peer-to-peer.
   */
  sfu?: boolean;
  /** True for the music bot, which has no microphone. */
  bot?: boolean;
  /** Recorder bots are always labelled independently from ordinary bots. */
  recorder?: boolean;
  /**
   * Someone in the paired Discord voice channel, carried in by the Discord
   * bridge (their own seat and their own LiveKit track). `id` is their linked
   * Hoffle account, or `discord:<snowflake>` when they have none.
   */
  discord?: boolean;
  /**
   * Karaoke lead: this seat sends the room's song with its voice on top, in
   * time, so listeners play that instead of the bot. One seat per room.
   */
  karaokeLead?: boolean;
}

export type RecordingStatus =
  | "awaiting-consent"
  | "countdown"
  | "recording"
  | "paused"
  | "finalizing"
  | "completed"
  | "failed"
  | "cancelled";

export type RecordingScene =
  | "party"
  | "speaker"
  | "battlemap"
  | "split"
  | "intermission";

export interface RecordingConsent {
  userId: string;
  displayName: string;
  required: boolean;
  decision: "pending" | "accepted" | "declined" | "withdrawn";
  decidedAt: string | null;
}

/** Public, path-free recording state safe to send to every room participant. */
export interface RecordingState {
  id: string;
  channelId: string;
  serverId: string;
  title: string;
  campaign: string | null;
  episodeNumber: number | null;
  status: RecordingStatus;
  scene: RecordingScene;
  resolution: "1920x1080" | "1280x720";
  frameRate: 30 | 60;
  theme: "tavern" | "parchment" | "minimal" | "arcane" | "noir";
  separateAudio: boolean;
  retentionDays: number;
  automaticDirection: boolean;
  lockedSpeakerId: string | null;
  startedAt: string | null;
  pausedAt: string | null;
  stoppedAt: string | null;
  elapsedMs: number;
  recorderHealthy: boolean;
  recorderLastSeenAt: string | null;
  estimatedBytes: number;
  diskFreeBytes: number | null;
  error: string | null;
  controllerId: string;
  consents: RecordingConsent[];
  updatedAt: string;
}

export interface DiceRollEvent {
  expression: string;
  dice: Array<{
    sides: number;
    rolls: Array<{ value: number; kept: boolean }>;
    sign: 1 | -1;
    /** Vampire V5 Hunger dice: drawn red (see lib/v5-dice.ts). */
    hunger?: boolean;
  }>;
  modifier: number;
  /** A V5 roll's is its successes. */
  total: number;
  /** Optional check/save label (e.g. "Stealth", "Initiative", "Dexterity Save"). */
  label?: string;
  /** Shown in place of "TOTAL n" when set: a V5 roll's "3 SUCCESSES · MESSY CRITICAL". */
  summary?: string;
  roller: { id: string; displayName: string };
  rollType: "normal" | "advantage" | "disadvantage" | "critical-damage";
  animationSeed: string;
  theme?: string;
  themeColor?: string;
  material?: "plastic" | "metal" | "wood" | "glass";
  texture?: string;
  /**
   * A /gmroll as everyone but the roller gets it: the dice without their
   * faces, and no total (see lib/secret-roll.ts).
   */
  masked?: boolean;
}

export interface CharacterPresentation {
  userId: string;
  playerName: string | null;
  characterName: string;
  portraitUrl: string | null;
  artworkUrl: string | null;
  className: string | null;
  level: number | null;
  accentColor: string;
  publicCard: Array<{ label: string; value: string }>;
}

export interface CharacterReveal {
  id: string;
  sessionId: string;
  userId: string;
  mode: "portrait" | "compact" | "sheet" | "spell" | "ability" | "item";
  title: string;
  imageUrl: string | null;
  fields: Array<{ label: string; value: string }>;
  durationMs: number;
}

/**
 * The audioUrl of a song the music bot already has on disk: it plays its own
 * file, so no YouTube stream is looked up. A browser cannot fetch one of these.
 */
export const LIBRARY_AUDIO = "library:";

export function isLibraryAudio(url: string | null | undefined): boolean {
  return Boolean(url?.startsWith(LIBRARY_AUDIO));
}

/**
 * A YouTube or Spotify page. The music bot hands any other link straight to
 * yt-dlp, so these are the only links it is given as a song to save.
 */
export function isSongLink(value: string): boolean {
  try {
    const { protocol, hostname } = new URL(value);
    return (
      /^https?:$/.test(protocol) &&
      /^(?:(?:www|m|music)\.)?(?:youtube\.com|youtu\.be)$|^open\.spotify\.com$/.test(hostname)
    );
  } catch {
    return false;
  }
}

export interface Track {
  id: string;
  title: string;
  artist: string;
  thumbnail: string | null;
  duration: number | null;
  /** Empty until the bot resolves a queued placeholder (see `query`). */
  audioUrl: string;
  pageUrl: string | null;
  requestedBy: string;
  /** Search the bot resolves this placeholder from, just before it plays. */
  query?: string;
  /** The saved playlist this track was queued from. */
  playlist?: { name: string; cover: string | null } | null;
  /** Transition out of this track into the next (the bot's mixer spec). */
  mix?: Record<string, unknown> | null;
  /**
   * Someone asked to hear it next (/playnext). The DJ booth picks its own
   * order from the queue, so it needs telling that this one is not up to it.
   */
  playNext?: boolean;
  /**
   * The song's key in Camelot ("8A"), when the music bot knows it; the
   * singing voice pulls singers onto its notes (public/tune-worklet.js).
   */
  key?: string | null;
  /** How far the song is played off its key, in semitones (the DJ booth's pitch faders). */
  keyShift?: number;
  /**
   * The original singer's notes, flat [startMs, endMs, midi, ...] in song
   * time, when the bot has read them off the vocal stem: the singing voice
   * pulls you onto the one you mean (public/tune-worklet.js).
   */
  melody?: number[] | null;
  /** The room is in karaoke mode (the bot plays the song without its vocals), as the bot reports it. */
  karaoke?: boolean;
}

/**
 * What an outside source (the bot's DJ booth) has on air. While it is set the
 * room hears that instead of the hub's own track, which waits paused.
 */
export interface LiveTrack {
  id: string;
  title: string;
  artist: string;
  thumbnail: string | null;
  duration: number | null;
  /** Position (ms) as of `updatedAt`, like the player's own clock. */
  positionMs: number;
  updatedAt: number;
  paused: boolean;
  source: "dj";
  /** As Track.key, Track.keyShift and Track.karaoke. */
  key?: string | null;
  keyShift?: number;
  karaoke?: boolean;
  /** As Track.pageUrl and Track.query: which song this is, so its lyrics and word timing can be found. */
  pageUrl?: string | null;
  query?: string | null;
}

export interface PlayerState {
  channelId: string;
  track: Track | null;
  /** Set while the DJ booth is on air; see heard(). */
  live?: LiveTrack | null;
  queue: Track[];
  /** Most recent first; what /history lists. */
  history: Track[];
  paused: boolean;
  /** Playback position (ms) as of `updatedAt`. */
  positionMs: number;
  updatedAt: number;
  volume: number;
  loop: "off" | "track" | "queue";
}

/** One line of /longhistory; kept apart from PlayerState so it is never broadcast. */
export interface PlayedTrack {
  title: string;
  artist: string;
  duration: number | null;
  pageUrl: string | null;
  /** When it left the player (ms). */
  playedAt: number;
}

/** How many plays /longhistory remembers per room. */
export const LONG_HISTORY_LIMIT = 250;

export function emptyPlayer(channelId: string): PlayerState {
  return {
    channelId,
    track: null,
    queue: [],
    history: [],
    paused: false,
    positionMs: 0,
    updatedAt: Date.now(),
    volume: 100,
    loop: "off",
  };
}

/**
 * Where the track should be right now. The hub only stores a position plus the
 * timestamp it was taken, so every listener derives the same clock.
 */
/**
 * The player as the room hears it: the DJ booth's track while it is on air,
 * else the hub's own. Its track has no audio, so nobody plays it locally (the
 * bot streams the booth).
 */
export function heard(state: PlayerState, now?: number): PlayerState;
export function heard(state: PlayerState | null | undefined, now?: number): PlayerState | null;
export function heard(state: PlayerState | null | undefined, now = Date.now()): PlayerState | null {
  const live = liveTrack(state, now);
  if (!state || !live) return state ?? null;
  return {
    ...state,
    track: {
      id: live.id,
      title: live.title,
      artist: live.artist,
      thumbnail: live.thumbnail,
      duration: live.duration,
      audioUrl: "",
      pageUrl: live.pageUrl ?? null,
      ...(live.query ? { query: live.query } : {}),
      requestedBy: "DJ booth",
      key: live.key ?? null,
      keyShift: live.keyShift ?? 0,
      karaoke: live.karaoke === true,
    },
    paused: live.paused,
    positionMs: live.positionMs,
    updatedAt: live.updatedAt,
  };
}

/**
 * The booth re-sends its track at least every 20 s. One not heard from in two
 * minutes is a booth that died without handing the room back: ignore it.
 */
export const LIVE_STALE_MS = 120_000;

export function liveTrack(
  state: PlayerState | null | undefined,
  now = Date.now(),
): LiveTrack | null {
  const live = state?.live;
  return live && now - live.updatedAt < LIVE_STALE_MS ? live : null;
}

/** Transport controls that belong to the DJ booth while it is on air ("stop" ends the set from the hub). */
export const LIVE_OWNED_ACTIONS: ReadonlySet<PlayerAction["name"]> = new Set([
  "pause", "resume", "toggle", "seek", "skip", "skipto", "ended",
]);

export function playbackPosition(state: PlayerState, now = Date.now()): number {
  if (!state.track) return 0;
  if (state.paused) return state.positionMs;
  return state.positionMs + Math.max(0, now - state.updatedAt);
}

/** What the channel list shows of a room's watch party: the film and since when. */
export interface RoomWatch {
  title: string;
  /** Hub-clock ms this film started. */
  startedAt: number;
  /** Seats (connection ids) with the film on a screen right now. */
  viewers: string[];
}

export type ClientEvent =
  | { t: "subscribe"; channelId: string }
  | {
      t: "voice-join";
      channelId: string;
      sfu?: boolean;
      /** Resuming after a reconnect: the seat's previous clock and state. */
      since?: number;
      muted?: boolean;
      deafened?: boolean;
    }
  | { t: "voice-leave" }
  | {
      t: "voice-state";
      important?: boolean;
      /** Priority Speaker on or off; ignored without the permission. */
      prioritySpeaker?: boolean;
      muted?: boolean;
      deafened?: boolean;
      /** Stage only: whether this person's hand is up. */
      handRaised?: boolean;
      cameraStreamId?: string | null;
      screenStreamId?: string | null;
      /** Dropped back to peer-to-peer after the media server failed. */
      sfu?: boolean;
      /** Take or give up the room's karaoke lead (granted only while nobody else holds it). */
      karaokeLead?: boolean;
    }
  | { t: "signal"; to: string; data: unknown }
  /**
   * Whispering: this seat's microphone is going to these seats in the room
   * and nobody else. Only a notice, so the listeners can say who is whispering;
   * the audio itself is kept private by the media path (see lib/whisper.ts).
   */
  | { t: "voice-whisper"; to: string | string[]; active: boolean }
  /** Text whisper: a line only the sender and the people named see, never stored. */
  | { t: "text-whisper"; channelId: string; toUserId?: string; toUserIds?: string[]; text: string; id: string }
  | {
      /**
       * A moderator putting a stage seat on stage, or taking it off.
       *
       * Addressed by connection rather than user so it moves one seat: the same
       * person may be in the audience on one device and on stage on another.
       */
      t: "stage-speaker";
      connectionId: string;
      allowed: boolean;
    }
  | { t: "player"; channelId: string; action: PlayerAction }
  | { t: "typing"; channelId: string }
  /** Live captions: what this seat's own browser heard it say. */
  | { t: "caption"; text: string; final: boolean }
  /** Gesture Synth: the chord and melody this seat's hands are playing now (see gesture-synth.ts). */
  | { t: "synth"; notes: number[]; lead: number | null; sound: string; bright: number; label: string }
  /** Living room: where this seat is standing or sitting, and an optional emote. */
  | { t: "lounge"; x: number; z: number; facing: number; seat: string | null; venue?: LoungeVenue; emote?: string }
  /** Living room: ask the hub where everyone in your voice room is. */
  | { t: "lounge-sync" }
  /** Living room: pick the room the whole call hangs out in (living room, cinema, tabletop). */
  | { t: "lounge-venue"; venue: LoungeVenue }
  /** The club: this seat has it open, so send it the music bot's lights (sent again now and then). */
  | { t: "club-watch"; on: boolean }
  /** The music bot's light feed for the room's club (from its feed socket only; see club-feed.ts). */
  | ({ t: "club" } & ClubBatch)
  /** The club's light desk, from whoever has the decks (anyone while they are free); see club-desk.ts. */
  | { t: "club-desk"; desk: ClubDesk }
  /** A moment from the light desk's buttons. */
  | { t: "club-fx"; fx: ClubFx }
  /** The club: a tap of "More" or "Chill" for the DJ (Real DJ follows the room's mood; see club.Crowd in the bot). */
  | { t: "club-crowd"; kind: ClubCrowdKind }
  /** Living room: put up or clear a piece of the room's shared state (see lounge-shared.ts). */
  /** A small JPEG of this seat's own screen share, for the "Streaming Now" hover card. */
  | { t: "stream-preview"; image: string; title?: string | null }
  /** What this seat is watching: whose screen shares (by seat), and the room's watch party. */
  | { t: "watching"; screens: string[]; party: boolean }
  /** Ask for a streamer's latest preview frame; answered to this socket only. */
  | { t: "stream-preview-get"; connectionId: string }
  | { t: "lounge-set"; key: "watch" | "queue" | "initiative" | "gm" | "card" | "character" | "hiddenroll" | "house" | "tablemap" | "pawn" | "area" | "grid" | "fog" | "ping" | "spellfx" | "lounge" | "loungefx"; value: unknown }
  | {
      t: "dm-call";
      channelId: string;
      targetUserId: string;
      action: "call" | "accept" | "decline" | "cancel";
      isVideo?: boolean;
    }
  | { t: "ping" };

export type PlayerAction =
  | { name: "play"; track: Track; startNow?: boolean }
  | { name: "enqueue"; track: Track }
  /** A whole playlist at once; `startNow` replaces what is playing, `next` queues it ahead of the rest, in order. */
  | { name: "enqueueMany"; tracks: Track[]; startNow?: boolean; next?: boolean }
  /** The bot's mixer played a transition: the next track is already running. */
  | { name: "mixAdvance"; fromTrackId: string; positionMs: number }
  /** Fills in a placeholder's audio once the bot has looked it up. */
  | { name: "resolve"; trackId: string; track: Partial<Track> }
  | { name: "playnext"; track: Track }
  | { name: "move"; from: number; to: number }
  | { name: "skipto"; index: number }
  | { name: "removedupes" }
  | { name: "pause" }
  | { name: "resume" }
  | { name: "toggle" }
  | { name: "skip" }
  | { name: "stop" }
  | { name: "seek"; positionMs: number }
  | { name: "volume"; volume: number }
  | { name: "loop"; mode: PlayerState["loop"] }
  | { name: "shuffle" }
  | { name: "clear" }
  | { name: "remove"; index: number }
  | { name: "ended"; trackId: string }
  /** The DJ booth's on-air track (null when the booth hands the room back). */
  | { name: "live"; live: Omit<LiveTrack, "updatedAt"> | null };

export type ServerEvent =
  | {
      /** A streamer's latest preview frame (image null: none yet), answering stream-preview-get. */
      t: "stream-preview";
      connectionId: string;
      image: string | null;
      title: string | null;
      at: number;
    }
  | {
      /** Stage Q&A: one question's new state, or null with removedId. */
      t: "qa";
      channelId: string;
      question: import("./qa").QaQuestion | null;
      removedId?: string;
      serverNow: number;
    }
  | {
      /** Living room: one seat moved (pose null: left the room). */
      t: "lounge";
      channelId: string;
      connectionId: string;
      pose: LoungeWirePose | null;
      emote?: string;
      serverNow: number;
    }
  | {
      /** Living room: everyone placed in your voice room, answering lounge-sync. */
      t: "lounge-state";
      channelId: string;
      poses: Array<{ connectionId: string; pose: LoungeWirePose }>;
      /** From the room's shard: the poses alone (the venue and shared state come from the main hub's answer). */
      shard?: true;
      /** The room the call is in; absent means the living room. */
      venue?: LoungeVenue;
      /** The room's shared state: watch, initiative, gm, card and characters (a map by user). */
      shared?: Record<string, unknown>;
      serverNow: number;
    }
  | {
      /** Living room: one piece of shared state changed (null: cleared). */
      t: "lounge-shared";
      channelId: string;
      key: "watch" | "queue" | "initiative" | "gm" | "card" | "characters" | "hiddenroll" | "house" | "tablemap" | "pawns" | "areas" | "grid" | "fog" | "ping" | "spellfx" | "lounge" | "loungefx";
      value: unknown;
      serverNow: number;
    }
  | {
      /** Living room: the call moved to another room, for everyone. */
      t: "lounge-venue";
      channelId: string;
      venue: LoungeVenue;
      serverNow: number;
    }
  | ({
      /** The club's lights: a batch of the music bot's light frames for your voice room. */
      t: "club";
      channelId: string;
      serverNow: number;
    } & ClubBatch)
  /** The club's light desk as it is now: on any change, and to whoever opens the club. */
  | { t: "club-desk"; channelId: string; desk: ClubDesk; by: string | null; serverNow: number }
  /** A moment from the light desk, for everyone in the club but whoever pressed it. */
  | { t: "club-fx"; channelId: string; fx: ClubFx; serverNow: number }
  /** To the music bot's feed socket: nobody has the club open (club-idle), or now somebody does (club-wake). */
  | { t: "club-idle" }
  | { t: "club-wake" }
  /** To the music bot's feed socket: someone in the club wants more, or calmer, or cheered (an emote); `people` have it open. */
  | { t: "club-crowd"; kind: ClubCrowdKind | "cheer"; by: string; people: number }
  | {
      /** Gesture Synth: what one seat in your voice room is playing (no notes: stopped). */
      t: "synth";
      channelId: string;
      connectionId: string;
      userId: string;
      displayName: string;
      play: SynthPlay;
      serverNow: number;
    }
  | {
      /** Live captions from a seat in your voice room. */
      t: "caption";
      channelId: string;
      connectionId: string;
      userId: string;
      displayName: string;
      text: string;
      final: boolean;
      serverNow: number;
    }
  | {
      t: "ready";
      connectionId: string;
      /** Hand back with ?resume=<connectionId>&ticket= to keep this id. */
      resumeTicket?: string;
      serverNow: number;
      online: string[];
      voice: Record<string, VoiceParticipant[]>;
      players: Record<string, PlayerState>;
      forcedMutes: string[];
      recordings: Record<string, RecordingState>;
      /** Calls keeping session notes (/recap start). */
      sessionNotes?: Record<string, SessionNotesState>;
      /** Voice rooms with a watch party on their screen. */
      watching?: Record<string, RoomWatch>;
    }
  | {
      /** A voice room's watch party started, changed film, or ended (null). */
      t: "room-watch";
      channelId: string;
      watch: RoomWatch | null;
      serverNow: number;
    }
  | { t: "presence"; online: string[]; serverNow: number }
  | { t: "message"; channelId: string; message: unknown; serverNow: number }
  | {
      t: "voice";
      channelId: string;
      participants: VoiceParticipant[];
      serverNow: number;
    }
  | {
      t: "recording-state";
      channelId: string;
      state: RecordingState | null;
      serverNow: number;
    }
  | {
      t: "session-notes";
      channelId: string;
      state: SessionNotesState | null;
      serverNow: number;
    }
  | {
      t: "recording-consent";
      channelId: string;
      sessionId: string;
      consent: RecordingConsent;
      serverNow: number;
    }
  | {
      t: "recording-scene";
      channelId: string;
      sessionId: string;
      scene: RecordingScene;
      automatic: boolean;
      serverNow: number;
    }
  | {
      t: "recording-marker";
      channelId: string;
      sessionId: string;
      marker: { id: string; kind: "chapter" | "highlight"; name: string; atMs: number };
      serverNow: number;
    }
  | {
      t: "recording-heartbeat";
      channelId: string;
      sessionId: string;
      healthy: boolean;
      estimatedBytes: number;
      diskFreeBytes: number | null;
      serverNow: number;
    }
  | {
      t: "dice-roll";
      channelId: string;
      roll: DiceRollEvent;
      serverNow: number;
    }
  | {
      t: "character-presentation";
      channelId: string;
      sessionId: string;
      action: "updated" | "reveal" | "clear";
      presentation?: CharacterPresentation;
      reveal?: CharacterReveal;
      serverNow: number;
    }
  | { t: "signal"; from: string; data: unknown; serverNow: number }
  | { t: "voice-whisper"; from: string; active: boolean; serverNow: number }
  | {
      t: "text-whisper";
      channelId: string;
      id: string;
      fromUserId: string;
      fromName: string;
      /** The first person it reached (older clients read only this). */
      toUserId: string;
      /** Everyone it reached, with their names, so each sees who else heard it. */
      toUserIds: string[];
      toNames: string[];
      text: string;
      /** Nobody received it: the people are not here, or cannot see this channel. */
      undelivered?: boolean;
      /** Sent to the sender only: those it did not reach. */
      missed?: string[];
      serverNow: number;
    }
  | { t: "player"; state: PlayerState; serverNow: number }
  /** Servers, channels or roles changed; `serverId` when it was one server. */
  | { t: "structure"; serverId?: string; serverNow: number }
  /** One person's profile or presence changed. */
  | { t: "member"; userId: string; serverNow: number }
  | { t: "message-deleted"; channelId: string; id: string; serverNow: number }
  | {
      t: "message-pinned";
      channelId: string;
      id: string;
      pinned: boolean;
      serverNow: number;
    }
  | {
      t: "message-edited";
      channelId: string;
      id: string;
      /** Absent when a bot edit changed only the embeds or buttons. */
      content?: string;
      editedAt?: string;
      /** Set when a bot edit replaced the message's embeds or buttons. */
      payload?: unknown;
      serverNow: number;
    }
  | {
      t: "reaction";
      channelId: string;
      messageId: string;
      emoji: string;
      userId: string;
      added: boolean;
      /** Who it was, when not a member: a bot, or a Discord person via the bridge. */
      reactor?: {
        id: string;
        username: string;
        displayName: string;
        avatar: string;
        avatarUrl?: string | null;
        color: string;
        via?: string;
      };
      serverNow: number;
    }
  | {
      /** An administrator force-stopped /tts and /say in this channel. */
      t: "tts-stop";
      channelId: string;
      by: string;
      serverNow: number;
    }
  | {
      t: "soundboard";
      channelId: string;
      url: string;
      name: string;
      by: string;
      serverNow: number;
    }
  | {
      t: "typing";
      channelId: string;
      userId: string;
      displayName: string;
      serverNow: number;
    }
  | {
      t: "poll";
      channelId: string;
      pollId: string;
      counts: number[];
      voters: number;
      serverNow: number;
    }
  | {
      /** Shared battlemap: opened, closed, a token moved, paint added. */
      t: "battlemap";
      channelId: string;
      action:
        | "open"
        | "close"
        | "token"
        | "tokens"
        | "token-removed"
        | "hp-visibility"
        | "fog"
        | "areas"
        | "ping"
        | "scenes"
        | "stroke"
        | "cleared"
        | "encounter";
      encounter?: "combat" | "exploration";
      map?: unknown;
      token?: unknown;
      tokens?: unknown;
      tokenId?: string;
      fog?: unknown;
      areas?: unknown;
      ping?: unknown;
      scenes?: unknown;
      hpVisibility?: "exact" | "tier" | "hidden";
      stroke?: unknown;
      strokes?: unknown;
      serverNow: number;
    }
  | {
      /** Blind GM roll secret card pushed strictly to server DMs. */
      t: "blind-roll";
      channelId: string;
      seed: string;
      card: unknown;
      serverNow: number;
    }
  | {
      /** Shared party loot/currency/quest board state update. */
      t: "dnd-stash";
      serverId: string;
      channelId?: string;
      state: unknown;
      serverNow: number;
    }
  | {
      /** The activity surface shared by everyone in a voice room. */
      t: "activity";
      channelId: string;
      action: "update" | "close";
      activity?: unknown;
      serverNow: number;
    }
  | { t: "force-mute"; userId: string; muted: boolean; serverNow: number }
  | {
      /** This tab was dropped from voice because the same account joined
       *  from somewhere else, or (`reason`) a moderator or you yourself
       *  disconnected it. */
      t: "voice-evicted";
      channelId: string;
      reason?: "moderator" | "self";
      serverNow: number;
    }
  | {
      /** A moderator moved this account into another voice channel; the tab
       *  should join `channelId` for real (renegotiating WebRTC). */
      t: "voice-move";
      channelId: string;
      serverNow: number;
    }
  | { t: "notice"; text: string; serverNow: number }
  /** This account just unlocked these achievements (ids from achievement-defs). */
  | { t: "achievement"; ids: string[]; serverNow: number }
  /** Play together (lib/play-together.ts), for one person only. */
  | ({ t: "play"; serverNow: number } & PlayEvent)
  /** A bot widget in one of your servers changed or went away (lib/bot-widgets.ts). */
  | {
      t: "bot-widget";
      serverId: string;
      widget?: import("./bot-widgets").BotWidget;
      removed?: { key: string; channelId: string | null | "*" };
      serverNow: number;
    }
  | {
      /** Direct message call signaling between caller and callee. */
      t: "dm-call";
      channelId: string;
      fromUserId: string;
      fromDisplayName: string;
      fromAvatar: string;
      fromAvatarUrl?: string | null;
      action: "call" | "accept" | "decline" | "cancel";
      isVideo?: boolean;
      serverNow: number;
    }
  | { t: "second-screen"; state: SecondScreenState; serverNow: number }
  | { t: "pong"; serverNow: number };

/**
 * Play together events. "ask" goes to the host when someone asks to join;
 * "answer" goes to that person when the host lets them in or turns them down.
 */
export type PlayEvent =
  | { kind: "ask"; messageId: string; channelId: string; game: string; from: { id: string; name: string } }
  | { kind: "answer"; messageId: string; channelId: string; game: string; host: string; accepted: boolean }
  /** Listen along: someone started or stopped following your Spotify. */
  | { kind: "listen"; from: { id: string; name: string }; on: boolean };
