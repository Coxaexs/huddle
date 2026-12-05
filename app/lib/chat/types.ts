/** Shapes the chat shell passes around: messages, DMs, mentions, reactions. */

import type { BotComponentRow, BotEmbedData } from "../../components/bot-embeds";
import type { DndCardProps } from "../../components/dnd-card";
import type { ForwardedFromData } from "../../components/forwarded-message-card";
import type { GameState } from "@/lib/games";
import type { PublicChannel, PublicRole } from "@/lib/servers";
import type { Theme } from "@/lib/themes";
import type { Member } from "@/lib/users";
import type { TtsLanguage } from "../tts/client";

/** A file staged in the composer; images carry a data-URL preview. */
export interface PendingFile {
  id: string;
  file: File;
  preview: string | null;
  /** Image description for screen readers (alt text). */
  alt?: string;
  /** Send this photo as it is instead of scaled down. */
  original?: boolean;
}

export interface Message {
  id: string | number;
  channelId?: string | null;
  userId?: string | null;
  author: string;
  avatar: string;
  color: string;
  time: string;
  /** Your own message, shown before the server has it; its id starts with "pending-". */
  pending?: boolean;
  /** End-to-end encryption status for DM messages decrypted on this device. */
  e2ee?: "decrypted" | "undecryptable";
  /** Image descriptions by image URL. */
  imageAlts?: Record<string, string>;
  /** ISO timestamp, used to group bursts of messages from the same author. */
  createdAt?: string;
  text: string;
  bot?: boolean;
  /** On a bot reply to a slash command: what was run, and by whom. */
  commandText?: string;
  commandBy?: string;
  /** On a bot-styled post: the id of the person who sent or asked for it. */
  senderId?: string;
  image?: string;
  images?: string[];
  file?: { url: string; name: string; type: "pdf" };
  files?: Array<{ url: string; name: string; type?: string }>;
  link?: string;
  actionLabel?: string;
  audio?: string;
  kind?: string;
  pinned?: boolean;
  editedAt?: string;
  replyTo?: string;
  replyPreview?: { author: string; text: string } | null;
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
      via?: string;
    }>;
  }>;
  mentions?: string[];
  threadId?: string;
  threadCount?: number;
  payload?: {
    /** On a message a Developer Portal bot sent: that bot's id. */
    botId?: string;
    /** Sent with @silent: no pushes, pop-ups or sounds. */
    silent?: boolean;
    /** Forum posts: the tags they wear (ids from the forum's list). */
    forumTags?: string[];
    /** A copy of a post from an announcement channel this channel follows. */
    followedFrom?: { serverId: string; serverName: string; channelId: string; channelName: string; messageId: string };
    /** Voice messages: length, a precomputed waveform (0–100 bars), and the transcript once someone asked for it. */
    voice?: { durationMs?: number; waveform?: number[]; transcript?: string };
    /** In-character identity overlay while keeping real user attribution intact. */
    ic?: { name: string; portraitUrl?: string | null; color?: string | null };
    /** Theme share cards */
    themeShare?: Theme;
    /** A Messenger-style nudge: shakes the recipient's window. */
    nudge?: boolean;
    /** /tts: read aloud, in this language, to whoever has the channel open. */
    tts?: { lang: TtsLanguage; voice?: { tempo?: number; pitch?: number } };
    /** A Messenger wink: a full-window animation (MSN_WINKS id). */
    wink?: string;
    /** A conversation game (lib/games.ts), played inside this message. */
    game?: GameState;
    /** A Play together invite into a real game (lib/play-together.ts). */
    play?: import("@/lib/play-together").PlayInvite;
    /** A "Join the Jam" card: a Spotify Jam invite link (app/api/(features)/listen). */
    jam?: { host: { id: string; name: string }; url: string };
    /** A "listen along with me" invite (app/api/(features)/listen). */
    listen?: {
      host: { id: string; name: string };
      song: string;
      artist: string;
      albumArt?: string;
      trackId: string;
    };
    /** Sent automatically while its author was away (MSN auto-message). */
    autoReply?: boolean;
    /** Poll cards. */
    pollId?: string;
    pollKind?: "standard" | "when2meet";
    grid?: { days: string[]; slots: string[]; timezone?: string };
    /** /ask answers: the web results the answer cites. */
    sources?: Array<{ title: string; url: string }>;
    question?: string;
    options?: string[];
    multi?: boolean;
    voiceChannelId?: string;
    trackId?: string;
    /** Lyrics found by song name only (lyricsnow). */
    loose?: boolean;
    label?: string;
    track?: { title: string; artist?: string | null; duration?: number | null; pageUrl?: string | null } | string;
    artist?: string;
    lines?: Array<{ at: number; line: string; active: boolean }>;
    type?: string;
    name?: string;
    subtitle?: string;
    description?: string;
    facts?: Array<{ label: string; value: string }>;
    total?: number;
    expression?: string;
    details?: string[];
    /** D&D lookup cards and roll cards (see components/dnd-card.tsx);
     *  lyricsnow: "musixmatch" when the lyrics came from there. */
    source?: string;
    /** lyricsnow: Musixmatch only had a cut this many seconds long. */
    versionLength?: number;
    /** lyricsnow: a page about the lyrics where they came from. */
    sourceUrl?: string;
    page?: number;
    otherVersions?: string[];
    tags?: string[];
    abilities?: DndCardProps["abilities"];
    sections?: DndCardProps["sections"];
    image?: string;
    lookupKind?: string;
    suggestions?: string[];
    dice?: DndCardProps["dice"];
    modifier?: number;
    mode?: string;
    roller?: string;
    /** A webhook post's own picture (a bridged Discord message carries its author's). */
    avatarUrl?: string;
    webhookId?: string;
    /** Set on messages the Discord bridge carried over; `url` is the original. */
    bridge?: { platform: string; url?: string };
    /** Discord-style bot replies: embeds and button rows. */
    embeds?: BotEmbedData[];
    components?: BotComponentRow[];
    autoplay?: boolean;
    automix?: boolean;
    automix_blend_seconds?: number;
    crossfade_seconds?: number;
    audio_filter?: string | null;
    artist_diversity?: boolean;
    vibe_match?: boolean;
    wrapped?: boolean;
    plays?: number;
    unique?: number;
    hours?: number;
    topSongs?: Array<[string, number]>;
    topRequesters?: Array<[string, number]>;
    topArtist?: string | null;
    topGenre?: string | null;
    peakHour?: string | null;
    streakDays?: number;
    personality?: string | null;
    currentTrack?: any;
    queue?: any;
    totalTracks?: number;
    history?: any;
    /** music-history from /longhistory: page through up to 250 tracks. */
    long?: boolean;
    query?: string;
    forwardedFrom?: ForwardedFromData;
  };
}

export interface DmSummary {
  channelId: string;
  user: Member;
  lastMessage: string | null;
  lastAt: string | null;
  /** Closed from the list; Cmd+K or a new message brings it back. */
  hidden?: boolean;
  /** Pinned to the top of direct messages. */
  pinned?: boolean;
  pinnedAt?: string | null;
  /** Group DMs: `user` then stands for the group (id = channel id). */
  group?: {
    name: string;
    ownerId: string | null;
    members: Member[];
  };
}

/**
 * Sorts DM conversations:
 * 1. Pinned conversations come first.
 * 2. Conversations are ordered by their latest message timestamp (lastAt) descending.
 * 3. Tied pinned conversations use pinnedAt descending.
 * 4. Stable channelId tiebreak.
 */
export function compareDms(a: DmSummary, b: DmSummary): number {
  const aPinned = Boolean(a.pinned);
  const bPinned = Boolean(b.pinned);
  if (aPinned !== bPinned) {
    return aPinned ? -1 : 1;
  }
  const aTime = a.lastAt || "";
  const bTime = b.lastAt || "";
  if (aTime !== bTime) {
    return bTime.localeCompare(aTime);
  }
  if (aPinned && bPinned) {
    const aPin = a.pinnedAt || "";
    const bPin = b.pinnedAt || "";
    if (aPin !== bPin) {
      return bPin.localeCompare(aPin);
    }
  }
  return a.channelId.localeCompare(b.channelId);
}

/** One row of the mentions inbox (see /api/mentions). */
export interface MentionEntry {
  message: Message;
  channelName: string;
  channelKind: string;
  serverId: string | null;
  serverName: string | null;
  read: boolean;
}

/** An autocomplete option: a member or role after @, a channel after #. */
export type MentionOption =
  | { kind: "user"; member: Member }
  | { kind: "role"; role: PublicRole }
  | { kind: "channel"; channel: PublicChannel }
  | { kind: "broadcast"; name: "everyone" | "here" };

export type ReactionList = Array<{
  emoji: string;
  count: number;
  mine: boolean;
  users?: Array<{
    id: string;
    username: string;
    displayName: string;
    avatar: string;
    avatarUrl?: string | null;
    color: string;
    via?: string;
  }>;
}>;

/** The shell's text prompt dialog (see CustomDialog). */
export type ShowCustomPrompt = (options: {
  title: string;
  message?: string;
  defaultValue?: string;
  placeholder?: string;
  confirmText?: string;
  maxLength?: number;
  onConfirm: (val?: string) => void;
}) => void;
