"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import {
  heard,
  type ClientEvent,
  type CharacterPresentation,
  type CharacterReveal,
  type DiceRollEvent,
  type PlayerState,
  type RecordingState,
  type RoomWatch,
  type ServerEvent,
  type VoiceParticipant,
} from "@/lib/protocol";
import { basePath } from "../lib/client";
import type { SessionNotesState } from "@/lib/session-notes";
import { pruneStreamPreviews } from "../lib/stream-preview";
import { ROSTER_GRACE_MS, withRosterGrace } from "../lib/roster-grace";
import { shardEventAllowed, shardRetryMs } from "../lib/room-shard";
import { receiveBotWidget } from "../lib/widget-store";
import { relayToOverlay } from "../lib/desktop-overlay";
import { rememberSecretRoll } from "@/lib/secret-roll";

export interface HubState {
  connected: boolean;
  connectionId: string | null;
  /** Counts hub sessions; a resumed connection keeps its id but bumps this. */
  session: number;
  online: Set<string>;
  voice: Record<string, VoiceParticipant[]>;
  players: Record<string, PlayerState>;
  recordings: Record<string, RecordingState>;
  /** Calls keeping session notes for a recap (/recap start). */
  sessionNotes: Record<string, SessionNotesState>;
  /** Voice rooms with a watch party on their screen. */
  watching: Record<string, RoomWatch>;
  /** People muted for everyone. */
  forcedMutes: Set<string>;
}

interface HubHandlers {
  /** This account unlocked achievements (from any tab or the server). */
  onAchievement?: (ids: string[]) => void;
  onMessage?: (channelId: string, message: unknown) => void;
  onSignal?: (from: string, data: unknown) => void;
  /** A seat in our voice room began or ended whispering to this tab. */
  onVoiceWhisper?: (from: string, active: boolean) => void;
  /** A text whisper to or from this account, to show and never store. */
  onTextWhisper?: (whisper: Extract<ServerEvent, { t: "text-whisper" }>) => void;
  onStructureChange?: (serverId?: string) => void;
  /** One person's profile or presence changed. */
  onMember?: (userId: string) => void;
  onMessageDeleted?: (channelId: string, id: string) => void;
  onMessagePinned?: (channelId: string, id: string, pinned: boolean) => void;
  onMessageEdited?: (
    channelId: string,
    id: string,
    content: string | undefined,
    editedAt: string | undefined,
    /** Bot edits can change embeds and buttons too; absent for plain edits. */
    payload?: unknown,
  ) => void;
  onReaction?: (
    channelId: string,
    messageId: string,
    emoji: string,
    userId: string,
    added: boolean,
    /** Sent when the reactor is not a member: a bot, or a Discord person via the bridge. */
    reactor?: {
      id: string;
      username: string;
      displayName: string;
      avatar: string;
      avatarUrl?: string | null;
      color: string;
      via?: string;
    },
  ) => void;
  onSoundboard?: (channelId: string, url: string, name: string, by: string) => void;
  /** An administrator force-stopped /tts and /say in this channel. */
  onTtsStop?: (channelId: string, by: string) => void;
  onTyping?: (channelId: string, userId: string, displayName: string) => void;
  /** Live captions from someone in your voice room. */
  onCaption?: (event: {
    channelId: string;
    connectionId: string;
    displayName: string;
    text: string;
    final: boolean;
  }) => void;
  onPoll?: (
    channelId: string,
    pollId: string,
    counts: number[],
    voterLists?: Array<Array<{ id: string; name: string }>>,
  ) => void;
  onBattlemap?: (
    channelId: string,
    payload: {
      action: string;
      map?: unknown;
      token?: unknown;
      tokens?: unknown;
      tokenId?: string;
      stroke?: unknown;
      strokes?: unknown;
      fog?: unknown;
      areas?: unknown;
      ping?: unknown;
      scenes?: unknown;
      hpVisibility?: "exact" | "tier" | "hidden";
      encounter?: "combat" | "exploration";
    },
  ) => void;
  onActivity?: (
    channelId: string,
    payload: { action: "update" | "close"; activity?: unknown },
  ) => void;
  onDiceRoll?: (channelId: string, roll: DiceRollEvent) => void;
  /** A chapter or highlight marker set in a room's recording. */
  onRecordingMarker?: (
    channelId: string,
    payload: { sessionId: string; marker: { id: string; kind: "chapter" | "highlight"; name: string; atMs: number } },
  ) => void;
  onCharacterPresentation?: (
    channelId: string,
    payload: {
      sessionId: string;
      action: "updated" | "reveal" | "clear";
      presentation?: CharacterPresentation;
      reveal?: CharacterReveal;
    },
  ) => void;
  /** This tab lost voice because the account joined from elsewhere. */
  onVoiceEvicted?: (reason?: "moderator" | "self") => void;
  /** A moderator moved this account into another voice channel. */
  onVoiceMove?: (channelId: string) => void;
  /** DM call signaling (incoming call, accepted, declined, cancelled). */
  onDmCall?: (payload: {
    channelId: string;
    fromUserId: string;
    fromDisplayName: string;
    fromAvatar: string;
    fromAvatarUrl?: string | null;
    action: "call" | "accept" | "decline" | "cancel";
    isVideo?: boolean;
  }) => void;
}

/**
 * One WebSocket to the hub for the whole app: presence, live messages, voice
 * rooms, WebRTC signalling and the shared player all arrive on it.
 *
 * `serverNow` on every event gives us the hub's clock; the offset it implies is
 * what makes playback positions line up between people whose laptops disagree
 * about the time.
 */
export function useHub(enabled: boolean, handlers: HubHandlers) {
  const [state, setState] = useState<HubState>({
    connected: false,
    connectionId: null,
    session: 0,
    online: new Set(),
    voice: {},
    players: {},
    recordings: {},
    sessionNotes: {},
    watching: {},
    forcedMutes: new Set(),
  });

  const socketRef = useRef<WebSocket | null>(null);
  const roomSocketRef = useRef<WebSocket | null>(null);
  const activeRoomRef = useRef<string | null>(null);
  const clockOffsetRef = useRef(0);
  const handlersRef = useRef(handlers);
  handlersRef.current = handlers;
  /** The id and ticket to ask for back on the next connect. */
  const resumeRef = useRef<{ connectionId: string; ticket: string } | null>(null);
  /** Rosters as the hub last reported them, before any grace is applied. */
  const freshVoiceRef = useRef<Record<string, VoiceParticipant[]>>({});
  /** The roster from before a reconnect, and until when it still counts. */
  const graceRef = useRef<{ voice: Record<string, VoiceParticipant[]>; until: number } | null>(null);
  const shownVoiceRef = useRef<Record<string, VoiceParticipant[]>>({});

  const shardRetryRef = useRef<{ timer?: number; attempt: number }>({ attempt: 0 });
  /** The connection id the shard socket was opened under. */
  const shardIdRef = useRef<string | null>(null);

  const connectRoomShard = useCallback((channelId: string | null) => {
    if (typeof window === "undefined") return;
    // Open under the id this tab has now; a main reconnect that got a new id reopens it.
    const resumeId = resumeRef.current?.connectionId ?? null;
    if (
      activeRoomRef.current === channelId &&
      shardIdRef.current === resumeId &&
      roomSocketRef.current &&
      roomSocketRef.current.readyState <= WebSocket.OPEN
    ) {
      return;
    }
    window.clearTimeout(shardRetryRef.current.timer);
    if (activeRoomRef.current !== channelId) shardRetryRef.current.attempt = 0;
    if (roomSocketRef.current) {
      try {
        roomSocketRef.current.onclose = null;
        roomSocketRef.current.onerror = null;
        roomSocketRef.current.onmessage = null;
        roomSocketRef.current.close();
      } catch {}
      roomSocketRef.current = null;
    }
    activeRoomRef.current = channelId;
    if (!channelId) return;
    try {
      const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
      const resume = resumeRef.current;
      shardIdRef.current = resume?.connectionId ?? null;
      const params = new URLSearchParams({ room: channelId });
      if (resume) {
        params.set("resume", resume.connectionId);
        params.set("ticket", resume.ticket);
      }
      const rs = new WebSocket(`${protocol}//${window.location.host}${basePath}/api/realtime?${params.toString()}`);
      // Only the room's own traffic: the roster and the rest are the main hub's (see room-shard.ts).
      rs.onmessage = (ev) => {
        if (shardEventAllowed(ev.data)) socketRef.current?.onmessage?.(ev);
      };
      // The shard holds the room's living room poses: ask it who is where as soon as it's up.
      rs.onopen = () => {
        shardRetryRef.current.attempt = 0;
        try { rs.send(JSON.stringify({ t: "lounge-sync" } satisfies ClientEvent)); } catch {}
      };
      rs.onerror = () => {
        try { rs.close(); } catch {}
      };
      // Leaving or moving detaches this handler first, so a close here is a
      // drop (a restart, a network blip): come back while still in the room.
      rs.onclose = () => {
        if (roomSocketRef.current !== rs) return;
        roomSocketRef.current = null;
        const retry = shardRetryRef.current;
        window.clearTimeout(retry.timer);
        retry.timer = window.setTimeout(() => {
          if (activeRoomRef.current === channelId) connectRoomShard(channelId);
        }, shardRetryMs(retry.attempt++));
      };
      roomSocketRef.current = rs;
    } catch {
      roomSocketRef.current = null;
    }
  }, []);

  const send = useCallback((event: ClientEvent) => {
    if (event.t === "voice-join") {
      connectRoomShard(event.channelId);
    } else if (event.t === "voice-leave") {
      connectRoomShard(null);
    }
    // Who is where: the poses from the room's shard, the venue and shared state from the main hub.
    if (event.t === "lounge-sync" && roomSocketRef.current?.readyState === WebSocket.OPEN) {
      roomSocketRef.current.send(JSON.stringify(event));
    }
    if (
      (event.t === "lounge" || event.t === "synth" || event.t === "caption" || event.t === "club-watch" || event.t === "club-desk" || event.t === "club-fx" || event.t === "club-crowd") &&
      roomSocketRef.current?.readyState === WebSocket.OPEN
    ) {
      roomSocketRef.current.send(JSON.stringify(event));
      return true;
    }
    const socket = socketRef.current;
    if (socket?.readyState === WebSocket.OPEN) {
      socket.send(JSON.stringify(event));
      return true;
    }
    return false;
  }, [connectRoomShard]);

  /** The hub's idea of "now", in this browser's terms. */
  const serverNow = useCallback(() => Date.now() + clockOffsetRef.current, []);

  useEffect(() => {
    if (!enabled) return;
    let disposed = false;
    let retry: number | undefined;
    let heartbeat: number | undefined;
    let attempt = 0;
    /** When anything last arrived, and when the oldest unanswered ping left. */
    let lastMessageAt = 0;
    let pingSentAt = 0;
    let probe: number | undefined;
    let graceTimer: number | undefined;

    const connect = () => {
      if (disposed) return;
      window.clearTimeout(retry);
      window.clearTimeout(probe);
      const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
      const resume = resumeRef.current;
      const query = resume
        ? `?resume=${encodeURIComponent(resume.connectionId)}&ticket=${encodeURIComponent(resume.ticket)}`
        : "";
      const socket = new WebSocket(
        `${protocol}//${window.location.host}${basePath}/api/realtime${query}`,
      );
      socketRef.current = socket;

      socket.onopen = () => {
        attempt = 0;
        lastMessageAt = Date.now();
        pingSentAt = 0;
        setState((current) => ({ ...current, connected: true }));
        heartbeat = window.setInterval(() => {
          // A ping that went a whole beat without any reply means the socket
          // is half-open (a phone that slept, a network that changed under
          // it): readyState still says OPEN, but nothing will ever arrive.
          if (pingSentAt && lastMessageAt < pingSentAt) {
            restart();
            return;
          }
          if (send({ t: "ping" })) pingSentAt = Date.now();
        }, 25_000);
      };

      socket.onmessage = (event) => {
        lastMessageAt = Date.now();
        let payload: ServerEvent;
        try {
          payload = JSON.parse(event.data as string) as ServerEvent;
        } catch {
          return;
        }
        if ("serverNow" in payload && payload.serverNow) {
          clockOffsetRef.current = payload.serverNow - Date.now();
        }

        switch (payload.t) {
          case "ready": {
            resumeRef.current = payload.resumeTicket
              ? { connectionId: payload.connectionId, ticket: payload.resumeTicket }
              : null;
            freshVoiceRef.current = payload.voice;
            // Coming back from a drop: cover the people not reconnected yet.
            const previous = shownVoiceRef.current;
            graceRef.current = Object.keys(previous).length
              ? { voice: previous, until: Date.now() + ROSTER_GRACE_MS }
              : null;
            window.clearTimeout(graceTimer);
            if (graceRef.current) {
              graceTimer = window.setTimeout(() => {
                graceRef.current = null;
                setState((current) => ({ ...current, voice: freshVoiceRef.current }));
              }, ROSTER_GRACE_MS);
            }
            setState((current) => ({
              connected: true,
              connectionId: payload.connectionId,
              session: current.session + 1,
              online: new Set(payload.online),
              voice: withRosterGrace(payload.voice, graceRef.current?.voice ?? null),
              // Players as the room hears them (the DJ booth while it's live).
              players: Object.fromEntries(
                Object.entries(payload.players).map(([id, player]) => [id, heard(player)]),
              ),
              recordings: payload.recordings || {},
              sessionNotes: payload.sessionNotes || {},
              watching: payload.watching || {},
              forcedMutes: new Set(payload.forcedMutes || []),
            }));
            break;
          }
          case "presence":
            setState((current) => ({
              ...current,
              online: new Set(payload.online),
            }));
            break;
          case "voice": {
            freshVoiceRef.current = {
              ...freshVoiceRef.current,
              [payload.channelId]: payload.participants,
            };
            // Hover-card frames of shares that have ended are dropped.
            pruneStreamPreviews(new Set(
              Object.values(freshVoiceRef.current).flat()
                .filter((person) => person.screenStreamId)
                .map((person) => person.connectionId),
            ));
            const grace = graceRef.current && Date.now() < graceRef.current.until ? graceRef.current.voice : null;
            setState((current) => ({
              ...current,
              voice: withRosterGrace(freshVoiceRef.current, grace),
            }));
            break;
          }
          case "player":
            setState((current) => ({
              ...current,
              players: {
                ...current.players,
                [payload.state.channelId]: heard(payload.state),
              },
            }));
            break;
          case "recording-state":
            setState((current) => {
              const recordings = { ...current.recordings };
              if (payload.state) recordings[payload.channelId] = payload.state;
              else delete recordings[payload.channelId];
              return { ...current, recordings };
            });
            break;
          case "session-notes":
            setState((current) => {
              const sessionNotes = { ...current.sessionNotes };
              if (payload.state) sessionNotes[payload.channelId] = payload.state;
              else delete sessionNotes[payload.channelId];
              return { ...current, sessionNotes };
            });
            break;
          case "recording-consent":
            setState((current) => {
              const recording = current.recordings[payload.channelId];
              if (!recording || recording.id !== payload.sessionId) return current;
              return {
                ...current,
                recordings: {
                  ...current.recordings,
                  [payload.channelId]: {
                    ...recording,
                    consents: recording.consents.map((consent) =>
                      consent.userId === payload.consent.userId
                        ? payload.consent
                        : consent,
                    ),
                  },
                },
              };
            });
            break;
          case "recording-scene":
            setState((current) => {
              const recording = current.recordings[payload.channelId];
              if (!recording || recording.id !== payload.sessionId) return current;
              return {
                ...current,
                recordings: {
                  ...current.recordings,
                  [payload.channelId]: { ...recording, scene: payload.scene },
                },
              };
            });
            break;
          case "dice-roll":
            handlersRef.current.onDiceRoll?.(payload.channelId, payload.roll);
            window.dispatchEvent(new CustomEvent("huddle-dice-roll", { detail: payload.roll }));
            break;
          case "recording-marker":
            handlersRef.current.onRecordingMarker?.(payload.channelId, {
              sessionId: payload.sessionId,
              marker: payload.marker,
            });
            break;
          case "character-presentation":
            handlersRef.current.onCharacterPresentation?.(payload.channelId, {
              sessionId: payload.sessionId,
              action: payload.action,
              presentation: payload.presentation,
              reveal: payload.reveal,
            });
            break;
          case "message":
            handlersRef.current.onMessage?.(payload.channelId, payload.message);
            relayToOverlay(payload);
            break;
          case "signal":
            handlersRef.current.onSignal?.(payload.from, payload.data);
            break;
          case "voice-whisper":
            handlersRef.current.onVoiceWhisper?.(payload.from, payload.active);
            break;
          case "text-whisper":
            handlersRef.current.onTextWhisper?.(payload);
            break;
          case "structure":
            handlersRef.current.onStructureChange?.(payload.serverId);
            break;
          case "member":
            handlersRef.current.onMember?.(payload.userId);
            break;
          case "message-deleted":
            handlersRef.current.onMessageDeleted?.(payload.channelId, payload.id);
            relayToOverlay(payload);
            break;
          case "message-pinned":
            handlersRef.current.onMessagePinned?.(
              payload.channelId,
              payload.id,
              payload.pinned,
            );
            break;
          case "message-edited":
            relayToOverlay(payload);
            handlersRef.current.onMessageEdited?.(
              payload.channelId,
              payload.id,
              payload.content,
              payload.editedAt,
              payload.payload,
            );
            break;
          case "reaction":
            handlersRef.current.onReaction?.(
              payload.channelId,
              payload.messageId,
              payload.emoji,
              payload.userId,
              payload.added,
              payload.reactor,
            );
            break;
          case "tts-stop":
            handlersRef.current.onTtsStop?.(payload.channelId, payload.by);
            break;
          case "soundboard":
            handlersRef.current.onSoundboard?.(
              payload.channelId,
              payload.url,
              payload.name,
              payload.by,
            );
            break;
          case "qa":
            // Read by the open Q&A panel / stage banner (see use-qa).
            window.dispatchEvent(new CustomEvent("huddle-qa", { detail: payload }));
            break;
          case "caption":
            handlersRef.current.onCaption?.(payload);
            break;
          case "synth":
            // Played by SynthJamAudio (see synth-jam.ts).
            window.dispatchEvent(new CustomEvent("huddle-synth", { detail: payload }));
            break;
          case "room-watch":
            setState((current) => {
              const watching = { ...current.watching };
              if (payload.watch) watching[payload.channelId] = payload.watch;
              else delete watching[payload.channelId];
              return { ...current, watching };
            });
            break;
          case "stream-preview":
            // Read by the hover card's preview store (see stream-preview.ts).
            window.dispatchEvent(new CustomEvent("huddle-stream-preview", { detail: payload }));
            break;
          case "lounge":
          case "lounge-state":
          case "lounge-venue":
          case "lounge-shared":
            // Read by the living room (see use-living-room).
            window.dispatchEvent(new CustomEvent("huddle-lounge", { detail: payload }));
            break;
          case "club":
          case "club-desk":
          case "club-fx":
            // The club's lights (a dozen times a second) and its light desk: read by club-lights.ts.
            window.dispatchEvent(new CustomEvent("huddle-club", { detail: payload }));
            break;
          case "typing":
            handlersRef.current.onTyping?.(
              payload.channelId,
              payload.userId,
              payload.displayName,
            );
            break;
          case "poll":
            handlersRef.current.onPoll?.(
              payload.channelId,
              payload.pollId,
              payload.counts,
              (payload as { voterLists?: Array<Array<{ id: string; name: string }>> }).voterLists,
            );
            break;
          case "battlemap": {
            const bmPayload = payload as {
              channelId: string;
              action: string;
              map?: unknown;
              token?: unknown;
              tokens?: unknown;
              tokenId?: string;
              stroke?: unknown;
              strokes?: unknown;
              fog?: unknown;
              areas?: unknown;
              ping?: unknown;
              scenes?: unknown;
              hpVisibility?: "exact" | "tier" | "hidden";
              encounter?: "combat" | "exploration";
            };
            handlersRef.current.onBattlemap?.(bmPayload.channelId, {
              action: bmPayload.action,
              map: bmPayload.map,
              token: bmPayload.token,
              tokens: bmPayload.tokens,
              tokenId: bmPayload.tokenId,
              stroke: bmPayload.stroke,
              strokes: bmPayload.strokes,
              encounter: bmPayload.encounter,
              // Without this, every fog edit cleared every player's fog.
              fog: bmPayload.fog,
              areas: bmPayload.areas,
              ping: bmPayload.ping,
              scenes: bmPayload.scenes,
              hpVisibility: bmPayload.hpVisibility,
            });
            break;
          }
          case "activity":
            handlersRef.current.onActivity?.(payload.channelId, {
              action: payload.action,
              activity: payload.activity,
            });
            break;
          case "force-mute":
            setState((current) => {
              const forcedMutes = new Set(current.forcedMutes);
              if (payload.muted) forcedMutes.add(payload.userId);
              else forcedMutes.delete(payload.userId);
              return { ...current, forcedMutes };
            });
            break;
          case "achievement":
            handlersRef.current.onAchievement?.(payload.ids);
            break;
          case "play":
            // Play together prompts listen for this (app/components/play-prompts.tsx).
            window.dispatchEvent(new CustomEvent("hoffle:play", { detail: payload }));
            break;
          case "bot-widget":
            receiveBotWidget(payload);
            break;
          case "voice-evicted":
            handlersRef.current.onVoiceEvicted?.(payload.reason);
            break;
          case "voice-move":
            handlersRef.current.onVoiceMove?.(payload.channelId);
            break;
          case "dm-call":
            handlersRef.current.onDmCall?.(payload);
            break;
          case "blind-roll":
            rememberSecretRoll(payload.seed, payload.card as Record<string, unknown>);
            break;
          case "dnd-stash":
            window.dispatchEvent(new CustomEvent("hoffle:dnd-stash", { detail: payload }));
            break;
          default:
            break;
        }
      };

      const reconnect = () => {
        window.clearInterval(heartbeat);
        setState((current) => ({ ...current, connected: false }));
        if (disposed) return;
        attempt += 1;
        // Every second or so for the first half minute, which covers a server
        // restart; then back off. Jitter keeps a room from arriving in lockstep.
        const delay = attempt <= 30 ? 800 + Math.random() * 400 : Math.min(15_000, 1000 * 2 ** (attempt - 30));
        retry = window.setTimeout(connect, delay);
      };

      socket.onclose = reconnect;
      socket.onerror = () => socket.close();
    };

    /**
     * Drop the current socket and dial again right now. Closing a dead socket
     * can take minutes to report back through onclose, so detach it first
     * rather than waiting for that.
     */
    const restart = () => {
      const socket = socketRef.current;
      if (socket) {
        socket.onopen = null;
        socket.onclose = null;
        socket.onerror = null;
        socket.onmessage = null;
        socket.close();
      }
      window.clearInterval(heartbeat);
      setState((current) => ({ ...current, connected: false }));
      attempt = 0;
      connect();
    };

    /**
     * Coming back to the page (switching back from another app on a phone,
     * reopening a laptop, the network returning) is exactly when the socket is
     * most likely dead. Skip the backoff, and check a socket that claims to be
     * open with a ping it has a few seconds to answer. The voice seat hangs
     * off this connection, so every second here is a second out of the call.
     */
    const wake = () => {
      if (disposed || document.visibilityState !== "visible") return;
      const socket = socketRef.current;
      if (!socket || socket.readyState === WebSocket.CLOSED || socket.readyState === WebSocket.CLOSING) {
        restart();
        return;
      }
      if (socket.readyState !== WebSocket.OPEN) return;
      const sentAt = Date.now();
      if (!send({ t: "ping" })) return;
      window.clearTimeout(probe);
      probe = window.setTimeout(() => {
        if (socketRef.current === socket && lastMessageAt < sentAt) restart();
      }, 4000);
    };

    connect();
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("pageshow", wake);
    window.addEventListener("online", wake);

    return () => {
      disposed = true;
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("pageshow", wake);
      window.removeEventListener("online", wake);
      window.clearTimeout(retry);
      window.clearTimeout(probe);
      window.clearTimeout(graceTimer);
      window.clearInterval(heartbeat);
      window.clearTimeout(shardRetryRef.current.timer);
      activeRoomRef.current = null;
      if (roomSocketRef.current) roomSocketRef.current.onclose = null;
      roomSocketRef.current?.close();
      roomSocketRef.current = null;
      socketRef.current?.close();
      socketRef.current = null;
    };
  }, [enabled, send]);

  shownVoiceRef.current = state.voice;
  return { ...state, send, serverNow };
}
