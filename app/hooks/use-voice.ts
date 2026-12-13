"use client";

import { createSpeakingStore } from "../lib/speaking-store";
import { setStreamerSharing } from "../lib/streamer-mode";
import { installIdlePause, setIdlePauseCallActive } from "../lib/idle-pause";
import { inTauriShell, installTauriHotkeys, tellTauriInCall } from "../lib/tauri-shell";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ClientEvent, VoiceParticipant } from "@/lib/protocol";
import { apiFetch } from "../lib/client";
import { cameraConstraints, unlockAudio } from "../lib/devices";
import { isTypingTarget, matchesCombo } from "../lib/hotkeys";
import { HEAD_RECENTER_EVENT, headTrackingPossible, type HeadTrackingStatus } from "../lib/head-tracking";
import { webcamHeadTrackingPossible } from "../lib/webcam-head-tracking";
import { privateAddress, turnOnly } from "../lib/ice";
import type { SfuVoice, SfuPublishKind, SfuRemoteStream, SfuStreamKind } from "../lib/sfu-voice";
import { MAX_WHISPER_TARGETS } from "@/lib/whisper";

export type HeadTrackingSource = "airpods" | "webcam";
export type SpatialOutput = "headphones" | "speakers";
import { nativePlatform } from "../lib/native-voice";
import { cancelScreenEcho, type ScreenEcho } from "../lib/screen-echo";
import { desktopAppAudio, shellCapturesShareAudio } from "../lib/app-audio";
import { startScreenPreviewCapture } from "../lib/stream-preview";
import { VOICE_BITRATE_HIFI_PEOPLE, clampVoiceBitrate, roomVoiceBitrate } from "@/lib/voice-quality";
import { isScreenQuality, screenConstraints, type ScreenShareQuality } from "../lib/screen-quality";
import { SFU_SCREEN_AUDIO_BITRATE, screenAudioBitrate, sfuMicPlan, voiceBitrate } from "../lib/voice-bitrate";
import { shapeOpusSend, tuneAudioSender, tuneOpusSdp } from "../lib/opus-tuning";
import { SELF_SPEAKER, VoiceQosMonitor, readSample, type QosSdpShape } from "../lib/voice-qos";
import { HIFI_POLL_MS, HifiLossWatch } from "../lib/voice-hifi";
import { micOpen, mutedAfterForcedMute, readSelfDeafen, readSelfMute, saveSelfDeafen, saveSelfMute } from "../lib/self-mute";
import {
  isMusicBot,
  gainedPublish,
  mayPublish as mayPublishFrom,
  meshFallbackBlocked,
  meshIcePolicy,
  meshPeers,
  meshPlan,
  rejoinKind,
  SFU_RETRY_MS,
  splitEarlySignals,
  videoAllowedFrom,
  watchdogGraceMs,
  watchdogVerdict,
  weCall,
} from "../lib/voice-mesh";
import {
  MIC_STATE_EVENT,
  MIC_SETTINGS_EVENT,
  openMicrophone,
  silentMicChain,
  readMicSettings,
  writeMicSettings,
  type MicChain,
  type MicSettings,
  type MicTelemetry,
} from "../lib/mic-chain";
import { musicOutputLatency, subscribeKaraokeTap, subscribeMusicStream } from "../lib/music-tap";
import {
  playMuteSound,
  playUnmuteSound,
  playDeafenSound,
  playUndeafenSound,
  playScreenShareStartSound,
  playScreenShareStopSound,
  playUserJoinSound,
  playUserLeaveSound,
  playVoiceDisconnectSound,
  playPttOnSound,
  playPttOffSound,
  playCameraOnSound,
  playCameraOffSound,
} from "../lib/audio-cues";
import {
  createVirtualBackgroundPipeline,
  type BackgroundMode,
  type VirtualBackgroundController,
} from "../lib/virtual-background";

export type { BackgroundMode };
export * from "../lib/screen-quality";
export { screenAudioBitrate, voiceBitrate } from "../lib/voice-bitrate";
export { MESH_FALLBACK_MAX_PEERS, meshFallbackBlocked, videoAllowedFrom } from "../lib/voice-mesh";

/** No seats latched for a whisper; one shared empty list keeps state updates stable. */
const NO_SEATS: string[] = [];

export interface VoiceLatencyStats {
  rttMs: number;
  jitterMs: number;
  packetLoss: number;
  quality: "excellent" | "good" | "poor";
}

interface SignalPayload {
  kind: "offer" | "answer" | "candidate" | "video-pause" | "stream-watch";
  description?: RTCSessionDescriptionInit;
  candidate?: RTCIceCandidateInit;
  /** video-pause: which of the sender's videos this viewer does not want sent. */
  paused?: VideoPause;
  /** stream-watch: whether this viewer is actively watching the streamer's screen. */
  watching?: boolean;
}

/** A viewer's choice to stop receiving someone's camera or screen share. */
export interface VideoPause {
  camera: boolean;
  screen: boolean;
}

const NO_PAUSE: VideoPause = { camera: false, screen: false };

/** What the relay check learned, for the voice settings panel. */
export type RelayState =
  | "unknown"
  | "checking"
  | "ok"
  | "no-turn"
  | "unreachable"
  | "private";

export interface RelayStatus {
  state: RelayState;
  /** One line, written to be read by a person, not a log. */
  detail: string;
  /** The relay address the server handed us, when there was one. */
  address?: string;
  checkedAt?: number;
}

/**
 * Asks the configured TURN servers for a relay candidate, which is what ICE
 * does for two people who cannot reach each other directly.
 *
 * It has to be gathered rather than guessed: a browser finishes a handshake
 * through a relay that carries nothing, so the only honest test is to look at
 * what the relay hands back. Nothing back means it refused us or is
 * unreachable; a private address means it is advertising an address on the
 * wrong side of its own NAT, which no peer can send to.
 */
async function gatherRelay(
  servers: RTCIceServer[],
  timeoutMs = 6000,
): Promise<{ relay: { address: string; port: number } | null; error: string }> {
  const peer = new RTCPeerConnection({ iceServers: servers, iceTransportPolicy: "relay" });
  let failure = "";
  // Attached before the offer, so the first refusal is not missed.
  peer.onicecandidateerror = (event) => {
    const details = event as RTCPeerConnectionIceErrorEvent;
    failure = details.errorCode
      ? `${details.errorCode} ${details.errorText || ""}${details.url ? ` from ${details.url}` : ""}`.trim()
      : "";
  };
  try {
    peer.createDataChannel("relay-check");
    await peer.setLocalDescription(await peer.createOffer());
    return await new Promise((resolve) => {
      const finish = (relay: { address: string; port: number } | null) => {
        window.clearTimeout(timer);
        peer.onicecandidate = null;
        peer.onicegatheringstatechange = null;
        peer.onicecandidateerror = null;
        resolve({ relay, error: failure });
      };
      const timer = window.setTimeout(() => finish(null), timeoutMs);
      peer.onicecandidate = (event) => {
        const candidate = event.candidate;
        if (!candidate || candidate.type !== "relay") return;
        finish({ address: candidate.address || "", port: candidate.port || 0 });
      };
      // Gathering can end without a relay candidate — an unreachable server
      // finishes this way — so do not sit out the full timeout.
      peer.onicegatheringstatechange = () => {
        if (peer.iceGatheringState === "complete") finish(null);
      };
    });
  } catch {
    return { relay: null, error: failure };
  } finally {
    peer.close();
  }
}

interface UseVoiceOptions {
  connectionId: string | null;
  /** Bumps on every hub session, including one that resumed the same id. */
  session?: number;
  /** Every live voice room, keyed by channel id, as the hub sees them. */
  rooms: Record<string, VoiceParticipant[]>;
  send: (event: ClientEvent) => boolean;
  /** Each voice channel's bitrate ceiling, keyed by channel id. */
  roomBitrates?: Record<string, number>;
  /** Whether the active user is a developer who sees verbose LiveKit logs. */
  isDev?: boolean;
  /**
   * Whether this tab is signed in yet. The relay list waits for it; leave it
   * out where the page has its own credentials (the recorder).
   */
  signedIn?: boolean;
}



/** One remote person's stream. `kind` is set where the sender's stream id cannot be matched (LiveKit). */
/** /say limits: up to 200 characters at a time, queued back to back. */
export const SAY_MAX_CHARS = 200;
const SAY_MAX_SECONDS = 25;
/** Most speech that may be waiting to play, so nobody can queue minutes of it. */
const SAY_MAX_BACKLOG_SECONDS = 30;
/** Breath between queued /says. */
const SAY_GAP_SECONDS = 0.3;

export interface RemoteVoiceStream {
  connectionId: string;
  stream: MediaStream;
  kind?: SfuStreamKind;
}


/**
 * The LiveKit client is most of the voice code, and only people who join a
 * room need it: fetched alongside the first voice token, not on page load.
 */
let sfuModule: Promise<typeof import("../lib/sfu-voice")> | null = null;
const loadSfu = () => (sfuModule ??= import("../lib/sfu-voice"));

/** /api/voice/ice. `expiresAt` is set when the relay logins are minted per person. */
interface IceList {
  iceServers: RTCIceServer[];
  source?: string;
  note?: string;
  expiresAt?: number;
}

/** Fetch new relay logins when the old ones have less than this left (and on joining). */
const ICE_REFRESH_MARGIN_MS = 2 * 60 * 60_000;

/** LiveKit's address and a token for one room, or null when this instance has none. */
async function sfuGrant(
  channelId: string,
  connectionId: string,
  regionOverride?: "nl" | "de",
  /** Ask the server to give the live connection its publish rights back in place. */
  restore?: boolean,
): Promise<{ url: string; token: string; region?: "nl" | "de"; restored?: boolean } | null> {
  void loadSfu().catch(() => undefined);
  try {
    const params = new URLSearchParams({
      channelId,
      connectionId,
    });
    if (regionOverride) params.set("region", regionOverride);
    if (restore) params.set("restore", "1");
    const data = await apiFetch<{ enabled?: boolean; url?: string; token?: string; region?: "nl" | "de"; restored?: boolean }>(
      `/api/voice/token?${params.toString()}`,
    );
    return data.enabled && data.url && data.token
      ? { url: data.url, token: data.token, region: data.region, restored: data.restored === true }
      : null;
  } catch {
    return null;
  }
}


/** How long a restored publish permission may take to reach this connection. */
const SFU_RESTORE_WAIT_MS = 4_000;

/** Signals held for a seat the roster has not shown yet; older ones are dropped. */
const EARLY_SIGNAL_LIMIT = 50;


/**
 * iOS (Safari, and the app's WKWebView) interrupts every AudioContext of a page
 * that leaves the screen. iPadOS reports itself as a Mac, hence the touch check.
 */
function interruptsHiddenAudio(): boolean {
  if (nativePlatform() === "ios") return true;
  if (typeof navigator === "undefined") return false;
  return (
    /iPad|iPhone|iPod/.test(navigator.userAgent) ||
    (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1)
  );
}



/**
 * Voice: through the LiveKit media server when this instance has one, and
 * peer-to-peer meshed otherwise.
 *
 * In the mesh everyone connects directly to everyone else and the hub only
 * carries the handshake. Who calls whom is decided by comparing connection
 * ids, which keeps both sides from offering at the same time.
 *
 * With LiveKit, two seats that both announced `sfu` meet only there; the mesh
 * still reaches everyone else — the music bot, an older client, or a seat
 * whose LiveKit connection failed — so a mixed room never splits in two.
 */
export function useVoice({
  connectionId,
  session = 0,
  rooms,
  send,
  roomBitrates,
  isDev,
  signedIn = true,
}: UseVoiceOptions) {
  const isDevRef = useRef(isDev);
  isDevRef.current = isDev;
  const [channelId, setChannelId] = useState<string | null>(null);
  /** The channel's own setting, and how many people (bots aside) share the room. */
  const roomSetting = clampVoiceBitrate(channelId ? roomBitrates?.[channelId] : undefined);
  const roomPeople = channelId ? (rooms[channelId] || []).filter((person) => !person.bot).length : 0;
  /** What the mesh may spend per copy: the setting, minus its top rates in a big room. */
  const roomBitrate = roomVoiceBitrate(roomSetting, roomPeople);
  /** For peers set up inside callbacks, which would otherwise see a stale value. */
  const roomBitrateRef = useRef(roomBitrate);
  roomBitrateRef.current = roomBitrate;
  /**
   * The microphone through the media server (see sfuMicPlan). `hifiBarred` is
   * set once this seat has had to give up the rates above 192 kbps, because
   * the room grew past ten or its link lost packets. It holds until the seat
   * rejoins or the channel's setting changes: every switch publishes the
   * microphone again, so it must not go back and forth.
   */
  const [hifiBarred, setHifiBarred] = useState(false);
  const micPlan = sfuMicPlan(roomSetting, roomPeople, hifiBarred);
  const micPlanRef = useRef(micPlan);
  micPlanRef.current = micPlan;
  /** Whether the published microphone carries redundancy; null until it is published. */
  const micRedundantRef = useRef<boolean | null>(null);
  const micRepublishingRef = useRef(false);
  const roomCrowded = roomPeople > VOICE_BITRATE_HIFI_PEOPLE;
  // A new room, or a new setting, is a fresh start; a crowd bars the seat again at once.
  useEffect(() => {
    setHifiBarred(roomCrowded);
    // Not keyed on the crowd: a room that thins out again does not lift the bar.
  }, [channelId, roomSetting]);
  useEffect(() => {
    if (roomCrowded) setHifiBarred(true);
  }, [roomCrowded]);
  const [muted, setMuted] = useState(false);
  const mutedRef = useRef(false);
  mutedRef.current = muted;
  /**
   * The mute you chose yourself. `muted` is that plus whatever a stage, a server
   * mute or deafening imposed; those belong to the room, so only this one
   * follows you to the next room.
   */
  const selfMutedRef = useRef(false);
  useEffect(() => {
    selfMutedRef.current = readSelfMute();
    if (selfMutedRef.current) setMuted(true);
  }, []);
  /**
   * Stage rooms only: this tab's hand is up, asking for the floor. Purely a
   * signal to the hosts — it never changes whether the mic is live, which stays
   * governed by `muted`.
   */
  const [handRaised, setHandRaised] = useState(false);
  const [tableMode, setTableModeState] = useState(() => {
    try { return typeof window !== "undefined" && localStorage.getItem("huddle-table-mode") === "on"; }
    catch { return false; }
  });
  const [tableHostId, setTableHostId] = useState("");
  // Head tracking only works in the desktop shell, so remember the wish, not the result.
  const [headTracking, setHeadTrackingState] = useState(() => {
    try { return typeof window !== "undefined" && localStorage.getItem("huddle-head-tracking") === "on"; }
    catch { return false; }
  });
  const [headTrackingStatus, setHeadTrackingStatus] = useState<{ status: HeadTrackingStatus; live: boolean }>(
    { status: "unsupported", live: false },
  );
  // Resolved after mount so the server and the first client render agree.
  const [headTrackingOffered, setHeadTrackingOffered] = useState(false);
  const [airpodsOffered, setAirpodsOffered] = useState(false);
  useEffect(() => {
    const airpods = headTrackingPossible();
    setAirpodsOffered(airpods);
    setHeadTrackingOffered(airpods || webcamHeadTrackingPossible());
  }, []);
  // Null until chosen: then AirPods where the desktop shell can read them, else the webcam.
  // An explicit AirPods choice is honoured everywhere and never falls back to the camera.
  const [storedHeadTrackingSource, setHeadTrackingSourceState] = useState<HeadTrackingSource | null>(() => {
    try {
      const stored = typeof window !== "undefined" ? localStorage.getItem("huddle-head-tracking-source") : null;
      return stored === "webcam" || stored === "airpods" ? stored : null;
    } catch { return null; }
  });
  const headTrackingSource: HeadTrackingSource = storedHeadTrackingSource ?? (airpodsOffered ? "airpods" : "webcam");
  const setHeadTrackingSource = useCallback((source: HeadTrackingSource) => {
    setHeadTrackingSourceState(source);
    setHeadTrackingStatus({ status: "unsupported", live: false });
    try { localStorage.setItem("huddle-head-tracking-source", source); } catch { /* Session only. */ }
  }, []);
  const [spatialOutput, setSpatialOutputState] = useState<SpatialOutput>(() => {
    try { return typeof window !== "undefined" && localStorage.getItem("huddle-spatial-output") === "speakers" ? "speakers" : "headphones"; }
    catch { return "headphones"; }
  });
  const setSpatialOutput = useCallback((output: SpatialOutput) => {
    setSpatialOutputState(output);
    try { localStorage.setItem("huddle-spatial-output", output); } catch { /* Session only. */ }
  }, []);
  const [tableSeatPans, setTableSeatPans] = useState<Record<string, number>>({});
  const [tableWidth, setTableWidth] = useState(1);
  // Share one observed join order between the preview and actual playback.
  const tableOrderRef = useRef<{ channelId: string | null; ids: string[] }>({ channelId: null, ids: [] });
  if (tableOrderRef.current.channelId !== channelId) tableOrderRef.current = { channelId, ids: [] };
  const tableIds = (channelId ? rooms[channelId] ?? [] : [])
    .filter((p) => !p.bot && !p.recorder && p.connectionId !== connectionId).map((p) => p.connectionId);
  const tableSeatOrder = tableOrderRef.current.ids.filter((id) => tableIds.includes(id));
  for (const id of tableIds) if (!tableSeatOrder.includes(id)) tableSeatOrder.push(id);
  tableOrderRef.current.ids = tableSeatOrder;
  const setHeadTracking = useCallback((enabled: boolean) => {
    setHeadTrackingState(enabled);
    if (!enabled) setHeadTrackingStatus({ status: "unsupported", live: false });
    try { localStorage.setItem("huddle-head-tracking", enabled ? "on" : "off"); } catch { /* Session only. */ }
  }, []);
  const onHeadTracking = useCallback((status: HeadTrackingStatus, live: boolean) => {
    setHeadTrackingStatus({ status, live });
  }, []);
  const recenterHead = useCallback(() => {
    window.dispatchEvent(new Event(HEAD_RECENTER_EVENT));
  }, []);
  const setTableMode = useCallback((enabled: boolean) => {
    setTableModeState(enabled);
    try { localStorage.setItem("huddle-table-mode", enabled ? "on" : "off"); } catch { /* Session only. */ }
  }, []);
  useEffect(() => {
    setTableHostId("");
    setTableSeatPans({});
  }, [channelId]);
  /** Push-to-talk: when on, the mic is open only while the PTT key is held. */
  const [pushToTalk, setPushToTalkState] = useState(
    () =>
      typeof window !== "undefined" &&
      window.localStorage.getItem("huddle-ptt") === "on",
  );
  const [pttKey, setPttKeyState] = useState(
    () =>
      (typeof window !== "undefined" &&
        window.localStorage.getItem("huddle-ptt-key")) ||
      "Space",
  );
  const [pttHeld, setPttHeld] = useState(false);
  // Whispering: the mic goes to a few seats only. `whisperTarget` is the seat
  // armed to be whispered to, `whisperHeld` whether the key or button is down,
  // `whisperLatched` the seats a tap left whispering (several: a game master
  // telling two players at once), and `whisperRouted` the seats the audio is
  // confirmed restricted to. The mic opens only once the restriction is in
  // place, never before.
  const [whisperKey, setWhisperKeyState] = useState(() => {
    try {
      return (typeof window !== "undefined" && window.localStorage.getItem("huddle-whisper-key")) || "";
    } catch {
      return "";
    }
  });
  const [whisperTarget, setWhisperTarget] = useState<string | null>(null);
  const [whisperHeld, setWhisperHeld] = useState(false);
  /** Seats a whisper was left running to (a tap, not a hold) until stopped: the way it works on a phone. */
  const [whisperLatched, setWhisperLatched] = useState<string[]>(NO_SEATS);
  const [whisperRouted, setWhisperRouted] = useState<string[] | null>(null);
  /** Seats whispering to us right now, by connection id, until the time given. */
  const [whisperedBy, setWhisperedBy] = useState<Record<string, number>>({});
  /** The mic each mesh sender carried before a whisper, to put back afterwards. */
  const whisperSendersRef = useRef(new Map<RTCRtpSender, MediaStreamTrack>());
  const whisperEpochRef = useRef(0);
  /** Toggle shortcuts, stored as `Ctrl+Shift+KeyM` style combos. */
  const [muteKey, setMuteKeyState] = useState(
    () =>
      (typeof window !== "undefined" &&
        window.localStorage.getItem("huddle-mute-key")) ||
      "Ctrl+Shift+KeyM",
  );
  const [deafenKey, setDeafenKeyState] = useState(
    () =>
      (typeof window !== "undefined" &&
        window.localStorage.getItem("huddle-deafen-key")) ||
      "Ctrl+Shift+KeyD",
  );
  const [deafened, setDeafened] = useState(false);
  const deafenedRef = useRef(false);
  deafenedRef.current = deafened;
  /** The deafen you chose yourself, which follows you the way `selfMutedRef` does. */
  const selfDeafenedRef = useRef(false);
  useEffect(() => {
    selfDeafenedRef.current = readSelfDeafen();
    if (!selfDeafenedRef.current) return;
    setDeafened(true);
    setMuted(true);
    mutedByDeafenRef.current = !selfMutedRef.current;
  }, []);
  /** Muted for everyone by someone else; you cannot undo it yourself. */
  const [forcedMute, setForcedMuteState] = useState(false);
  // Use the server's echoed state so failed sends/reconnects cannot leave a stale toggle.
  const ownSeat = channelId && connectionId
    ? rooms[channelId]?.find((person) => person.connectionId === connectionId)
    : undefined;
  const important = Boolean(ownSeat?.important);
  /** This seat sends the room the song in time with its singing (see the karaoke lead below). */
  const karaokeLead = Boolean(ownSeat?.karaokeLead);
  /** Priority Speaker: the hub sets both from this member's PRIORITY_SPEAKER. */
  const prioritySpeaker = Boolean(ownSeat?.prioritySpeaker);
  const priorityAllowed = Boolean(ownSeat?.priorityAllowed);
  const togglePrioritySpeaker = useCallback(() => {
    if (!channelId || !priorityAllowed) return;
    send({ t: "voice-state", prioritySpeaker: !prioritySpeaker });
  }, [channelId, priorityAllowed, prioritySpeaker, send]);
  const toggleImportant = useCallback(() => {
    if (!channelId || muted || deafened || forcedMute) return;
    send({ t: "voice-state", important: !important });
  }, [channelId, muted, deafened, forcedMute, important, send]);
  // Not state: the 200ms level poll would re-render every consumer of this hook.
  const [speakingStore] = useState(createSpeakingStore);
  const [remoteStreams, setRemoteStreams] = useState<
    Array<{ connectionId: string; stream: MediaStream }>
  >([]);
  /** Media from the LiveKit room, before it is checked against the roster. */
  const [sfuStreams, setSfuStreams] = useState<SfuRemoteStream[]>([]);
  /** This seat is in the LiveKit room (or joining it). */
  const [sfuMode, setSfuMode] = useState(false);
  const sfuModeRef = useRef(false);
  const [voiceRegion, setVoiceRegion] = useState<"nl" | "de" | null>(null);
  const voiceRegionRef = useRef<"nl" | "de" | null>(null);
  const sfuRef = useRef<SfuVoice | null>(null);
  /** Pending retry of a lost LiveKit connection in a room too big to mesh. */
  const sfuRetryTimerRef = useRef<number | undefined>(undefined);
  /** Set once connectSfu exists; dropToMesh is declared before it. */
  const retrySfuRef = useRef<() => void>(() => undefined);
  /**
   * Everything remote, mesh and LiveKit together. A LiveKit identity is only
   * believed when the roster has that connection under the same user: the
   * token route fixes the user half, so nobody can appear as someone else.
   */
  const roster = channelId ? rooms[channelId] : undefined;
  const allRemoteStreams = useMemo((): RemoteVoiceStream[] => {
    const trusted = sfuStreams.filter((entry) => {
      const person = (roster || []).find(
        (seat) =>
          seat.connectionId === entry.connectionId &&
          (seat.id === entry.userId || (seat.recorder === true && entry.userId === "recorder")),
      );
      if (!person) return false;
      return (entry.kind !== "camera" && entry.kind !== "screen") || videoAllowedFrom(person);
    });
    const meshed = remoteStreams.filter((entry) => {
      const person = (roster || []).find((seat) => seat.connectionId === entry.connectionId);
      if (!person) return false;
      return entry.stream.getVideoTracks().length === 0 || videoAllowedFrom(person);
    });
    return [
      ...meshed,
      ...trusted.map(({ connectionId: id, stream, kind }) => ({ connectionId: id, stream, kind })),
    ];
  }, [remoteStreams, sfuStreams, roster]);
  const [screenSharing, setScreenSharing] = useState(false);
  // Streamer Mode's "automatically while I share my screen".
  useEffect(() => {
    setStreamerSharing(screenSharing);
  }, [screenSharing]);
  const [screenShareAudio, setScreenShareAudioState] = useState<boolean>(() => {
    if (typeof window === "undefined") return true;
    return localStorage.getItem("huddle:screenshare-audio") !== "false";
  });
  const [screenAudioMuted, setScreenAudioMuted] = useState(false);
  const [hasScreenAudio, setHasScreenAudio] = useState(false);

  const setScreenShareAudio = useCallback((enabled: boolean) => {
    setScreenShareAudioState(enabled);
    try {
      localStorage.setItem("huddle:screenshare-audio", String(enabled));
    } catch {}
  }, []);

  const toggleScreenAudio = useCallback(() => {
    const stream = screenStreamRef.current;
    if (!stream) return;
    const audioTracks = stream.getAudioTracks();
    if (audioTracks.length === 0) return;
    const nextEnabled = !audioTracks[0].enabled;
    audioTracks.forEach((track) => {
      track.enabled = nextEnabled;
    });
    setScreenAudioMuted(!nextEnabled);
  }, []);

  const [cameraOn, setCameraOn] = useState(false);
  /** Your own video, so you can see what everyone else is seeing. */
  const [localVideos, setLocalVideos] = useState<
    Array<{ kind: "camera" | "screen"; stream: MediaStream }>
  >([]);
  const [screenQuality, setScreenQualityState] = useState<ScreenShareQuality>(() => {
    if (typeof window === "undefined") return "1080p30";
    try {
      const saved = localStorage.getItem("huddle:screenshare-quality");
      return isScreenQuality(saved) ? saved : "1080p30";
    } catch {
      return "1080p30";
    }
  });
  const setScreenQuality = useCallback((quality: ScreenShareQuality) => {
    setScreenQualityState(quality);
    try {
      localStorage.setItem("huddle:screenshare-quality", quality);
    } catch {}
  }, []);
  const screenQualityRef = useRef(screenQuality);
  screenQualityRef.current = screenQuality;
  /**
   * Film mode: smooth motion over crisp text. The encoder drops resolution
   * before frames, and slow viewers get a softer picture rather than a choppy one.
   */
  const [screenFilm, setScreenFilmState] = useState<boolean>(() => {
    if (typeof window === "undefined") return false;
    try {
      return localStorage.getItem("huddle:screenshare-film") === "true";
    } catch {
      return false;
    }
  });
  const setScreenFilm = useCallback((enabled: boolean) => {
    setScreenFilmState(enabled);
    try {
      localStorage.setItem("huddle:screenshare-film", String(enabled));
    } catch {}
  }, []);
  const screenFilmRef = useRef(screenFilm);
  screenFilmRef.current = screenFilm;
  const [micSettings, setMicSettingsState] = useState<MicSettings>(() =>
    readMicSettings(),
  );
  const [error, setError] = useState("");
  /** Per-peer RTCPeerConnection state, so tiles can say "connecting". */
  const [peerStates, setPeerStates] = useState<Record<string, string>>({});
  /** Connections actually receiving us, which is what the uplink pays for. */
  const listenerCount = Object.values(peerStates).filter((state) => state === "connected").length;

  /**
   * The input chain. `localStreamRef` below holds its *processed* output, which
   * is what peers receive; the raw microphone is only reachable through here,
   * so this is also the only thing that can release the device.
   */
  const micChainRef = useRef<MicChain | null>(null);
  /**
   * Whether the microphone should currently be live, mirrored from the gate
   * effect below. A new track starts enabled, and nothing re-runs that effect
   * when one is swapped in, so a replacement has to be told directly — without
   * this, changing your microphone quietly undoes a server mute.
   */
  const micGateRef = useRef(true);
  /**
   * A copy of the raw microphone that goes on the wire instead of the processed
   * track while its Web Audio graph is not running — which a phone may do to a
   * hidden app, and without this, switching apps would silently mute you. It
   * is strictly a stand-in: the raw capture has no auto-gain or gate, so the
   * room hears you noticeably quieter on it.
   */
  const backgroundMicRef = useRef<MediaStreamTrack | null>(null);
  /** Every track that mute, deafen and push-to-talk must switch together. */
  const micTracks = useCallback(
    (): MediaStreamTrack[] => [
      ...(localStreamRef.current?.getAudioTracks() || []),
      ...(backgroundMicRef.current ? [backgroundMicRef.current] : []),
    ],
    [],
  );
  /**
   * Level readings arrive twenty times a second. Holding them in state would
   * re-render the whole app at 20 Hz, so they live in a ref and the meters that
   * want them subscribe for themselves.
   */
  const micTelemetryRef = useRef<MicTelemetry | null>(null);
  const micListenersRef = useRef(new Set<(telemetry: MicTelemetry) => void>());
  const localStreamRef = useRef<MediaStream | null>(null);
  const screenStreamRef = useRef<MediaStream | null>(null);
  /** What makes the published screen audio: the echo canceller, or the desktop app's per-app capture. */
  const screenAudioRef = useRef<ScreenEcho | null>(null);
  /** Stops the preview frames your screen share sends for the hover card. */
  const screenPreviewStopRef = useRef<(() => void) | null>(null);
  const cameraStreamRef = useRef<MediaStream | null>(null);
  const rawCameraStreamRef = useRef<MediaStream | null>(null);
  const cameraBgPipelineRef = useRef<VirtualBackgroundController | null>(null);
  const [cameraBackground, setCameraBackgroundState] = useState<BackgroundMode>(() => {
    if (typeof localStorage === "undefined") return "none";
    return (localStorage.getItem("huddle_camera_bg") as BackgroundMode) || "none";
  });
  const cameraBackgroundRef = useRef<BackgroundMode>(cameraBackground);
  cameraBackgroundRef.current = cameraBackground;

  const [cameraBlurAmount, setCameraBlurAmountState] = useState<number>(() => {
    if (typeof localStorage === "undefined") return 14;
    const v = parseInt(localStorage.getItem("huddle_camera_blur_amount") || "14", 10);
    return isNaN(v) ? 14 : Math.max(4, Math.min(36, v));
  });
  const cameraBlurAmountRef = useRef<number>(cameraBlurAmount);
  cameraBlurAmountRef.current = cameraBlurAmount;

  const [cameraBackgroundImage, setCameraBackgroundImageState] = useState<string>(() => {
    if (typeof localStorage === "undefined") return "preset:cyberpunk";
    return localStorage.getItem("huddle_camera_bg_image") || "preset:cyberpunk";
  });
  const cameraBackgroundImageRef = useRef<string>(cameraBackgroundImage);
  cameraBackgroundImageRef.current = cameraBackgroundImage;
  const peersRef = useRef(new Map<string, RTCPeerConnection>());
  /**
   * Videos each remote viewer asked us not to send them. Enforced at the
   * sender (encodings switched off), so the bytes really stop — hiding the
   * picture on the viewer's side alone would still spend their data.
   */
  const pausedByPeerRef = useRef(new Map<string, VideoPause>());
  /** Videos this tab asked each remote person to stop sending. */
  const [hiddenVideo, setHiddenVideoState] = useState<Record<string, VideoPause>>({});
  const hiddenVideoRef = useRef(hiddenVideo);
  hiddenVideoRef.current = hiddenVideo;

  /** Active viewers of this user's screen share (by connectionId). */
  const [streamWatchers, setStreamWatchers] = useState<string[]>([]);
  /** Real-time WebRTC round-trip latency, jitter and packet loss. */
  const [latency, setLatency] = useState<VoiceLatencyStats>({
    rttMs: 0,
    jitterMs: 0,
    packetLoss: 0,
    quality: "excellent",
  });
  const pendingCandidatesRef = useRef(new Map<string, RTCIceCandidateInit[]>());
  // Empty until /api/voice/ice answers: direct calls are relay-only anyway, and
  // a public STUN server would only hand this person's address to a third party.
  const iceServersRef = useRef<RTCIceServer[]>([]);
  /**
   * Direct connections go through the TURN relay only (see meshIcePolicy).
   * Until the server's list says it has no relay, assume it does: a call that
   * cannot connect yet beats one that hands out this machine's address.
   */
  const hasRelayRef = useRef(true);
  /** When the relay logins in iceServersRef run out (epoch ms); 0 for fixed ones. */
  const iceExpiresAtRef = useRef(0);
  const [iceExpiresAt, setIceExpiresAt] = useState(0);
  const takeIce = useCallback((data: IceList) => {
    if (data.iceServers?.length) iceServersRef.current = data.iceServers;
    iceExpiresAtRef.current = data.expiresAt || 0;
    setIceExpiresAt(iceExpiresAtRef.current);
    hasRelayRef.current = turnOnly(iceServersRef.current).length > 0;
  }, []);
  const audioContextRef = useRef<AudioContext | null>(null);
  const analysersRef = useRef(new Map<string, AnalyserNode>());
  const channelIdRef = useRef<string | null>(null);
  const restartedRef = useRef(new Set<string>());
  const negotiateRef = useRef<
    (remoteId: string, peer: RTCPeerConnection) => Promise<void>
  >(async () => {});
  /** Our account id, as our own seat in the roster gives it. */
  const myUserIdRef = useRef<string | undefined>(undefined);
  /** The other seats in our room as the last join/leave chime saw them. */
  const heardSeatsRef = useRef<{ room: string; seats: Set<string> } | null>(null);
  /** Signals that arrived before this tab finished joining. */
  const earlySignalsRef = useRef<Array<{ from: string; raw: unknown; at: number }>>(
    [],
  );
  /**
   * The hub connection id this tab last announced itself with. When the socket
   * reconnects (a laptop lid, a wifi blip) the hub has already dropped the old
   * connection from the room, so the join has to be announced again with the
   * new id — otherwise this tab sits in voice locally while being invisible to
   * everyone else.
   */
  const announcedConnectionRef = useRef<string | null>(null);
  /** The hub session that announcement went out on. */
  const announcedSessionRef = useRef(0);
  /** When each peer connection was (re)built, so the watchdog can spot stalls. */
  const peerSinceRef = useRef(new Map<string, number>());
  /** Latest roster, readable from the watchdog without re-subscribing. */
  const roomsRef = useRef(rooms);
  roomsRef.current = rooms;

  /**
   * Per-link quality of service for the mesh (see voice-qos): the monitor
   * moves each voice sender's bitrate itself, and asks for DTX or redundancy
   * through `applySdp`. Those live in the far side's description, so the wish
   * is kept here, applied to every description that peer sends, and a fresh
   * round of negotiation is started to bring one in.
   */
  const qosShapeRef = useRef(new Map<string, QosSdpShape>());
  /** The microphone's senders to one peer: audio that is not the screen share's. */
  const voiceTransceivers = useCallback((peer: Pick<RTCPeerConnection, "getTransceivers">) => {
    const screen = screenStreamRef.current?.getAudioTracks() || [];
    return peer
      .getTransceivers()
      .filter((transceiver) => {
        const track = transceiver.sender.track;
        return track?.kind === "audio" && !screen.includes(track);
      });
  }, []);
  const [qos] = useState(
    () =>
      new VoiceQosMonitor({
        voiceSenders: (remoteId) => {
          const peer = peersRef.current.get(remoteId);
          return peer ? voiceTransceivers(peer).map((transceiver) => transceiver.sender) : [];
        },
        applySdp: async (remoteId, shape) => {
          const peer = peersRef.current.get(remoteId);
          if (!peer) return true;
          // The bots are our own server on a wired link, and only ever answer.
          const person = (roomsRef.current[channelIdRef.current || ""] || []).find(
            (entry) => entry.connectionId === remoteId,
          );
          if (person?.bot) return true;
          if (peer.connectionState !== "connected" || peer.signalingState !== "stable") return false;
          qosShapeRef.current.set(remoteId, shape);
          await negotiateRef.current(remoteId, peer);
          return true;
        },
      }),
  );
  /** A peer's description as we apply it: with our QoS wishes for that link written in. */
  const shapeRemote = useCallback(
    (remoteId: string, peer: RTCPeerConnection, description: RTCSessionDescriptionInit) => {
      const shape = qosShapeRef.current.get(remoteId);
      if (!shape) return description;
      const mids = voiceTransceivers(peer).flatMap((transceiver) => (transceiver.mid ? [transceiver.mid] : []));
      return shapeOpusSend(description, { ...shape, mids });
    },
    [voiceTransceivers],
  );
  /** Only the music bot sends real stereo, so only its connection asks for it. */
  const wantsStereo = useCallback(
    (remoteId: string) => isMusicBot(roomsRef.current[channelIdRef.current ?? ""] ?? [], remoteId),
    [],
  );
  /** Lets the replay effect call the handler without depending on its identity. */
  const handleSignalRef = useRef<(from: string, raw: unknown) => void>(() => {});
  /** Bumped by every join and leave; a join that is no longer the latest bails. */
  const joinSeqRef = useRef(0);
  channelIdRef.current = channelId;

  // Central mic gate: the track is live only when not force-muted and either
  // (push-to-talk held) or (not muted). Runs after any of those change so it
  // reconciles the direct track toggles elsewhere.
  useEffect(() => {
    // A confirmed whisper opens the mic whatever mute or push-to-talk says;
    // a server mute still wins.
    const on = micOpen({ forcedMute, whispering: whisperRouted !== null, pushToTalk, pttHeld, muted });
    micGateRef.current = on;
    micTracks().forEach((track) => (track.enabled = on));
    void sfuRef.current?.setMicMuted(!on);
  }, [channelId, pushToTalk, pttHeld, muted, forcedMute, micTracks, sfuMode, whisperRouted]);

  // The seats we should be whispering to right now, as a stable key ("" for
  // none): the latched ones, plus the one a button is held on. Holding and
  // latching are the same whisper, so passing from one to the other must not
  // restart the routing below.
  const whisperWanted = channelId
    ? [...new Set([...whisperLatched, ...(whisperHeld && whisperTarget ? [whisperTarget] : [])])].sort().join(",")
    : "";

  // Whisper routing. Restrict where the microphone goes first, then open it
  // (the gate above reads `whisperRouted`); on release close it first, then
  // lift the restriction, so nothing is ever heard by the wrong ears.
  useEffect(() => {
    if (!whisperWanted) return;
    const here = new Set((roomsRef.current[channelId || ""] || []).map((person) => person.connectionId));
    const targets = whisperWanted.split(",").filter((id) => here.has(id));
    if (!targets.length) return;
    const chosen = new Set(targets);
    let cancelled = false;
    let routed = false;
    const epoch = ++whisperEpochRef.current;
    const sfu = sfuRef.current;
    const restricted = sfu ? sfu.whisper(targets) : true;
    if (!restricted) return;
    // Peer-to-peer: every peer but the targets stops being sent the mic.
    for (const [remoteId, peer] of peersRef.current) {
      if (chosen.has(remoteId)) continue;
      for (const sender of peer.getSenders()) {
        const mic = sender.track;
        if (mic?.kind !== "audio" || !micTracks().includes(mic)) continue;
        whisperSendersRef.current.set(sender, mic);
        void sender.replaceTrack(null).catch(() => undefined);
      }
    }
    // Give the restriction a moment to reach the server before any sound leaves.
    const open = window.setTimeout(() => {
      if (cancelled) return;
      routed = true;
      setWhisperRouted(targets);
      send({ t: "voice-whisper", to: targets, active: true });
    }, sfu ? 120 : 0);
    return () => {
      cancelled = true;
      window.clearTimeout(open);
      setWhisperRouted(null);
      if (routed) send({ t: "voice-whisper", to: targets, active: false });
      // The gate closes with the state change; lift the restriction after it.
      window.setTimeout(() => {
        // Pressed again in the meantime: that whisper owns the restriction now.
        if (whisperEpochRef.current !== epoch) return;
        sfuRef.current?.whisper(null);
        for (const [sender, mic] of whisperSendersRef.current) {
          if (!sender.track) void sender.replaceTrack(mic).catch(() => undefined);
        }
        whisperSendersRef.current.clear();
      }, 200);
    };
  }, [channelId, whisperWanted, micTracks, send, sfuMode]);

  // A whisper key (off until chosen) holds the whisper to the armed seat. Typing
  // in a box never counts, so the key can be a letter.
  useEffect(() => {
    if (!whisperKey || !channelId) return;
    const typing = (target: EventTarget | null) => {
      const el = target as HTMLElement | null;
      return !!el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName));
    };
    const down = (event: KeyboardEvent) => {
      if (event.code !== whisperKey || event.repeat || typing(event.target)) return;
      event.preventDefault();
      setWhisperHeld(true);
    };
    const up = (event: KeyboardEvent) => {
      if (event.code === whisperKey) setWhisperHeld(false);
    };
    const blur = () => setWhisperHeld(false);
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", blur);
      setWhisperHeld(false);
    };
  }, [whisperKey, channelId]);

  // Escape ends a latched whisper.
  useEffect(() => {
    if (!whisperLatched.length) return;
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") setWhisperLatched(NO_SEATS);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [whisperLatched]);

  // Leaving the room, or the armed seat leaving it, ends the whisper.
  useEffect(() => {
    if (!channelId) {
      setWhisperHeld(false);
      setWhisperLatched(NO_SEATS);
      setWhisperTarget(null);
      setWhisperedBy({});
      return;
    }
    const here = new Set((rooms[channelId] || []).map((person) => person.connectionId));
    setWhisperTarget((current) => (current && !here.has(current) ? null : current));
    setWhisperLatched((current) => (current.every((id) => here.has(id)) ? current : current.filter((id) => here.has(id))));
    setWhisperedBy((current) => {
      const next = Object.fromEntries(Object.entries(current).filter(([id]) => here.has(id)));
      return Object.keys(next).length === Object.keys(current).length ? current : next;
    });
  }, [channelId, rooms]);

  /**
   * Brings the microphone at the media server in line with the plan. The
   * bitrate changes live. Redundancy is fixed when a track is published, so a
   * change of it publishes the microphone again: a short gap in this seat's
   * voice, which is why the plan only ever changes it for a reason that lasts.
   */
  const syncSfuMic = useCallback(() => {
    const sfu = sfuRef.current;
    const sender = sfu?.micSender();
    if (!sfu || !sender || micRedundantRef.current === null) return;
    const plan = micPlanRef.current;
    if (plan.redundant === micRedundantRef.current) {
      // Called on a timer too, so only touch the sender when the figure moved.
      if (sender.getParameters().encodings[0]?.maxBitrate !== plan.bitrate) void tuneAudioSender(sender, plan.bitrate);
      return;
    }
    if (micRepublishingRef.current) return;
    micRepublishingRef.current = true;
    void sfu
      .republishMic({ bitrate: plan.bitrate, red: plan.redundant })
      .then((done) => {
        if (!done || sfuRef.current !== sfu) return;
        micRedundantRef.current = plan.redundant;
        // A mute or push-to-talk press that landed in the gap found no
        // microphone to act on, so the gate is applied again now.
        void sfu.setMicMuted(!micGateRef.current);
      })
      .catch((error) => {
        console.warn("Huddle voice: could not republish the microphone.", error);
      })
      .finally(() => {
        micRepublishingRef.current = false;
      });
  }, []);

  // While the microphone goes out without redundancy, every lost packet is
  // heard. So its link is watched, and one that starts losing packets takes
  // the seat back to 192 kbps with redundancy for the rest of its stay. The
  // same tick retries a change of plan that could not be made at once.
  useEffect(() => {
    if (!channelId || !sfuMode) return;
    const watch = new HifiLossWatch();
    let watched: RTCRtpSender | undefined;
    const timer = window.setInterval(() => {
      syncSfuMic();
      const sender = sfuRef.current?.micSender();
      if (!sender || micRedundantRef.current !== false) {
        watched = undefined;
        return;
      }
      if (sender !== watched) {
        watch.reset();
        watched = sender;
      }
      void sender
        .getStats()
        .then((report) => {
          if (watched === sender && watch.absorb(readSample(report))) setHifiBarred(true);
        })
        .catch(() => undefined);
    }, HIFI_POLL_MS);
    return () => window.clearInterval(timer);
  }, [channelId, sfuMode, syncSfuMic]);

  // Re-spend the uplink whenever the room or what we send changes: see
  // voiceBitrate. Encoder bitrate changes apply live, without renegotiating.
  const sendingVideo = cameraOn || screenSharing;
  useEffect(() => {
    if (!channelId) return;
    // The voice figure is what a healthy link gets; the QoS monitor spends
    // less on the ones that are losing packets (see voice-qos).
    qos.setTarget(voiceBitrate(listenerCount, sendingVideo, roomBitrate));
    const screen = new Set(screenStreamRef.current?.getAudioTracks() || []);
    for (const peer of peersRef.current.values()) {
      for (const sender of peer.getSenders()) {
        if (sender.track?.kind !== "audio" || !screen.has(sender.track)) continue;
        void tuneAudioSender(sender, screenAudioBitrate(listenerCount));
      }
    }
    // Through the media server the voice is uploaded once, whoever listens,
    // so it keeps the channel's ceiling (see sfuMicPlan).
    syncSfuMic();
  }, [channelId, listenerCount, sendingVideo, roomBitrate, sfuMode, qos, micPlan.bitrate, micPlan.redundant, syncSfuMic]);

  /**
   * Follow the server's view of this seat's microphone.
   *
   * The hub decides who may be heard in a stage, and refuses to record a seat
   * without the floor as unmuted. A client that skipped its own auto-mute would
   * otherwise sit there with a live microphone whose audio every peer is
   * already dropping, so adopt the server's answer instead.
   *
   * Scoped to `speakAllowed === false` on purpose. Only there is the mismatch
   * unresolvable — everywhere else the server will agree with us once the
   * broadcast catches up, and re-muting would fight the user's own click.
   */
  useEffect(() => {
    if (!channelId) return;
    const mine = (rooms[channelId] || []).find(
      (person) => person.connectionId === connectionId,
    );
    if (!mine) return;
    if (mine.speakAllowed !== false || !mine.muted || muted) return;
    setMuted(true);
  }, [rooms, channelId, connectionId, muted]);

  // Errors are meant to be noticed, not to linger: a one-off network blip or
  // a blocked camera must not leave a scary banner up until the next join.
  useEffect(() => {
    if (!error) return;
    const timer = window.setTimeout(() => setError(""), 8000);
    return () => window.clearTimeout(timer);
  }, [error]);

  // Push-to-talk keyboard binding (works while the window is focused; the
  // desktop app relays a global hotkey to pttPress/pttRelease below).
  useEffect(() => {
    if (!pushToTalk || !channelId) return;
    const down = (event: KeyboardEvent) => {
      if (event.code === pttKey && !event.repeat) {
        event.preventDefault();
        setPttHeld(true);
      }
    };
    const up = (event: KeyboardEvent) => {
      if (event.code === pttKey) setPttHeld(false);
    };
    // Desktop shell: the key is watched system-wide and relayed as press and
    // release, so PTT keeps working while you're in a game.
    const relay = (event: Event) => {
      const action = (event as CustomEvent<string>).detail;
      if (action === "ptt-down") setPttHeld(true);
      else if (action === "ptt-up") setPttHeld(false);
    };
    const shell = (
      window as unknown as {
        huddle?: { setPushToTalkKey?: (code: string) => Promise<boolean> };
      }
    ).huddle;
    void shell?.setPushToTalkKey?.(pttKey);
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    window.addEventListener("huddle-hotkey", relay);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("huddle-hotkey", relay);
      void shell?.setPushToTalkKey?.("");
      setPttHeld(false);
    };
  }, [pushToTalk, channelId, pttKey]);

  // Desktop shell: only keep the window running at full speed while in a call.
  // Idle, a hidden or minimised window should rest, or it burns battery for nothing.
  // The shells also hold back a self-update restart while the call lasts.
  useEffect(() => {
    const shell = (window as unknown as { huddle?: { setInCall?: (on: boolean) => void } }).huddle;
    shell?.setInCall?.(Boolean(channelId));
    tellTauriInCall(Boolean(channelId));
    setIdlePauseCallActive(Boolean(channelId));
    return () => {
      shell?.setInCall?.(false);
      tellTauriInCall(false);
      setIdlePauseCallActive(false);
    };
  }, [channelId]);

  // The Tauri shell sends its global mute shortcut as its own event; hand it to the app as the DOM event Electron's shell sends.
  useEffect(() => installTauriHotkeys(), []);

  // Looping animations rest while the window is in the background outside a call.
  useEffect(() => installIdlePause(), []);

  /** Signal to a streamer that we are watching or stopped watching their screen. */
  const signalStreamWatch = useCallback(
    (streamerConnectionId: string, watching: boolean) => {
      if (!connectionId) return;
      send({
        t: "signal",
        to: streamerConnectionId,
        data: { kind: "stream-watch", watching } satisfies SignalPayload,
      });
    },
    [connectionId, send],
  );

  /** Who is watching our screen share right now: the hub counts seats that tuned in. */
  const effectiveStreamWatchers = useMemo(() => {
    if (!screenSharing) return [];
    const me = ((channelId && rooms[channelId]) || []).find((p) => p.connectionId === connectionId);
    return me?.screenViewers ?? [];
  }, [screenSharing, channelId, rooms, connectionId]);

  /** Real-time WebRTC stats polling: ping, jitter, packet loss. */
  useEffect(() => {
    if (!channelId) {
      setLatency({ rttMs: 0, jitterMs: 0, packetLoss: 0, quality: "excellent" });
      return;
    }

    const pollStats = async () => {
      let totalRtt = 0;
      let rttCount = 0;
      let maxJitter = 0;
      let totalLost = 0;
      let totalRecv = 0;

      // In SFU mode the call runs over LiveKit's own connections to the
      // server; the mesh peers (if any) are only the stragglers.
      const statSets: RTCStatsReport[] = [];
      if (sfuMode && sfuRef.current) {
        statSets.push(...(await sfuRef.current.stats().catch(() => [])));
      }
      for (const peer of peersRef.current.values()) {
        if (peer.connectionState !== "connected") continue;
        try {
          statSets.push(await peer.getStats());
        } catch {
          // Closed peer
        }
      }

      for (const stats of statSets) {
        for (const report of stats.values()) {
          if (report.type === "candidate-pair" && (report.state === "succeeded" || report.nominated)) {
            const rtt =
              typeof report.currentRoundTripTime === "number"
                ? report.currentRoundTripTime * 1000
                : typeof report.roundTripTime === "number"
                  ? report.roundTripTime * 1000
                  : null;
            if (rtt !== null && rtt > 0) {
              totalRtt += rtt;
              rttCount++;
            }
          }
          if (report.type === "inbound-rtp") {
            if (typeof report.jitter === "number") {
              maxJitter = Math.max(maxJitter, report.jitter * 1000);
            }
            if (typeof report.packetsLost === "number" && typeof report.packetsReceived === "number") {
              totalLost += report.packetsLost;
              totalRecv += report.packetsReceived;
            }
          }
        }
      }

      const rttMs = rttCount > 0 ? Math.round(totalRtt / rttCount) : 0;
      const jitterMs = Math.round(maxJitter);
      const packetLoss = totalRecv > 0 ? Math.round((totalLost / (totalLost + totalRecv)) * 100) : 0;
      const quality = rttMs < 75 && packetLoss < 2 ? "excellent" : rttMs < 160 && packetLoss < 5 ? "good" : "poor";

      // Same numbers: keep the old object so nothing re-renders for a no-op tick.
      setLatency((current) =>
        current.rttMs === rttMs &&
        current.jitterMs === jitterMs &&
        current.packetLoss === packetLoss &&
        current.quality === quality
          ? current
          : { rttMs, jitterMs, packetLoss, quality },
      );
    };

    void pollStats();
    const timer = setInterval(() => {
      void pollStats();
    }, 2500);

    return () => clearInterval(timer);
  }, [channelId, sfuMode]);

  const setPushToTalk = useCallback((enabled: boolean) => {
    setPushToTalkState(enabled);
    window.localStorage.setItem("huddle-ptt", enabled ? "on" : "off");
    if (!enabled) setPttHeld(false);
  }, []);
  const setPttKey = useCallback((code: string) => {
    setPttKeyState(code);
    window.localStorage.setItem("huddle-ptt-key", code);
  }, []);
  const setWhisperKey = useCallback((code: string) => {
    setWhisperKeyState(code);
    try {
      window.localStorage.setItem("huddle-whisper-key", code);
    } catch {
      // Not remembered across restarts.
    }
  }, []);
  /** Starts whispering to one seat (a held button); `whisperEnd` stops it. */
  const whisperStart = useCallback((connectionId: string) => {
    setWhisperTarget(connectionId);
    setWhisperHeld(true);
  }, []);
  const whisperEnd = useCallback(() => setWhisperHeld(false), []);
  /**
   * Keeps whispering to a seat after the finger lifts; the same call again
   * takes it back out. Tapping more seats whispers to them all together.
   */
  const whisperLatch = useCallback((connectionId: string) => {
    setWhisperHeld(false);
    setWhisperTarget(connectionId);
    setWhisperLatched((current) =>
      current.includes(connectionId)
        ? current.filter((id) => id !== connectionId)
        : current.length >= MAX_WHISPER_TARGETS ? current : [...current, connectionId],
    );
  }, []);
  /** Ends any whisper, held or latched. */
  const whisperStop = useCallback(() => {
    setWhisperHeld(false);
    setWhisperLatched(NO_SEATS);
  }, []);
  /** The hub says a seat started or stopped whispering to us. */
  const handleWhisper = useCallback((from: string, active: boolean) => {
    setWhisperedBy((current) => {
      if (!active) {
        if (!(from in current)) return current;
        const { [from]: _gone, ...rest } = current;
        return rest;
      }
      return { ...current, [from]: Date.now() };
    });
  }, []);
  const pttPress = useCallback(() => setPttHeld(true), []);
  const pttRelease = useCallback(() => setPttHeld(false), []);

  const [relay, setRelay] = useState<RelayStatus>({
    state: "unknown",
    detail: "Not checked yet. Join a voice room to test the relay.",
  });
  /** Bumped when the ICE configuration arrives, so the check can wait for it. */
  const [iceGeneration, setIceGeneration] = useState(0);
  const iceLoaded = iceGeneration > 0;

  // The sign-in screen mounts this hook too, and the list is for signed-in
  // people only: asking there was refused and never asked again, so a tab
  // that signed in stayed on public STUN, without our relay, until a reload.
  useEffect(() => {
    if (!signedIn || iceLoaded) return;
    let cancelled = false;
    /**
     * The relay list decides whether people behind strict networks can be heard
     * at all. A failed fetch used to leave this tab on public STUN with nothing
     * to show for it, so retry, and say so in the console where a self-hoster
     * will look.
     */
    const load = async () => {
      for (let attempt = 0; attempt < 3; attempt += 1) {
        try {
          const data = await apiFetch<IceList>("/api/voice/ice");
          if (cancelled) return;
          takeIce(data);
          if (data.source === "default" || data.note) {
            console.warn(
              `Huddle voice: ${data.note || "no TURN server is configured."}`,
            );
          }
          if (!hasRelayRef.current) {
            console.warn(
              "Huddle voice: with no TURN relay, direct calls show each person's IP address to the others.",
            );
          }
          setIceGeneration((current) => current + 1);
          return;
        } catch (error) {
          if (attempt === 2) {
            console.warn(
              "Huddle voice: the ICE server list did not load, so direct calls cannot connect until a reload.",
              error,
            );
          } else {
            await new Promise((resolve) =>
              window.setTimeout(resolve, 750 * (attempt + 1)),
            );
          }
        }
      }
    };
    void load();
    return () => {
      cancelled = true;
    };
  }, [signedIn, iceLoaded, takeIce]);

  // Minted relay logins run out (see /api/voice/ice). Fetch new ones ahead of
  // that and hand them to the connections already up, so a call that outlives
  // its login (someone parked in a room for a day) reconnects with ones the
  // relay still takes. takeIce moves iceExpiresAt on, which re-arms this.
  useEffect(() => {
    if (!iceExpiresAt) return;
    let timer = 0;
    const refresh = () => {
      apiFetch<IceList>("/api/voice/ice")
        .then((data) => {
          takeIce(data);
          for (const peer of peersRef.current.values()) {
            try {
              peer.setConfiguration({ ...peer.getConfiguration(), iceServers: iceServersRef.current });
            } catch {
              // Closing; its replacement is built with the new list.
            }
          }
          sfuRef.current?.setIceServers(iceServersRef.current);
        })
        .catch(() => {
          timer = window.setTimeout(refresh, 5 * 60_000);
        });
    };
    timer = window.setTimeout(refresh, Math.max(60_000, iceExpiresAt - ICE_REFRESH_MARGIN_MS - Date.now()));
    return () => window.clearTimeout(timer);
  }, [iceExpiresAt, takeIce]);

  /**
   * Gathers a relay candidate and reports what came back. Worth doing because
   * every way a relay fails is silent: calls connect, and then one pair hears
   * nothing while everyone else is fine.
   */
  const checkRelay = useCallback(async () => {
    const turn = turnOnly(iceServersRef.current);
    if (!turn.length) {
      setRelay({
        state: "no-turn",
        detail:
          "No TURN server is configured. Voice still works for most people, but anyone behind a strict network will not be able to hear everyone.",
        checkedAt: Date.now(),
      });
      return;
    }

    setRelay({ state: "checking", detail: "Asking the relay for an address…" });
    const { relay: granted, error } = await gatherRelay(turn);
    if (!granted) {
      setRelay({
        state: "unreachable",
        detail: `The relay did not answer${
          error ? ` (${error})` : ""
        }. Until it does, people behind strict networks cannot reach each other.`,
        checkedAt: Date.now(),
      });
      // A configured relay that does not answer is a misconfiguration someone
      // has to fix, and the only clue otherwise is a friend who cannot hear
      // another friend. A relay that was never configured is a documented
      // default, so that one stays in the panel rather than nagging.
      setError(
        "Your voice relay is not answering, so friends on strict networks cannot hear each other. Check the TURN server and the ports it needs.",
      );
      return;
    }

    const address = `${granted.address}:${granted.port}`;
    const bad = privateAddress(granted.address);
    if (bad) {
      setRelay({
        state: "private",
        detail: `The relay handed out ${address}, which is ${bad}. Its external-ip does not match its public address, so no peer can reach it.`,
        address,
        checkedAt: Date.now(),
      });
      setError(
        "Your voice relay handed out a private address, so nobody can connect through it. Set external-ip in the coturn config.",
      );
      return;
    }

    setRelay({
      state: "ok",
      detail: `Relay reachable at ${address}.`,
      address,
      checkedAt: Date.now(),
    });
  }, []);

  // The answer changes with the network, so ask once per call rather than once
  // per page: a laptop that moved to another wifi is a different question.
  useEffect(() => {
    if (!channelId || !iceGeneration) return;
    void checkRelay();
  }, [channelId, iceGeneration, checkRelay]);

  /** Watches a stream's level so the UI can show who is talking. */
  const watchLevel = useCallback((id: string, stream: MediaStream) => {
    try {
      audioContextRef.current ||= new AudioContext();
      const context = audioContextRef.current;
      const source = context.createMediaStreamSource(stream);
      const analyser = context.createAnalyser();
      analyser.fftSize = 512;
      source.connect(analyser);
      analysersRef.current.set(id, analyser);
    } catch {
      // Level metering is cosmetic; ignore browsers that refuse.
    }
  }, []);

  useEffect(() => {
    if (!channelId) return;
    const buffer = new Uint8Array(256);
    const songHeardAt = new Map<string, number>();
    const timer = window.setInterval(() => {
      const loud = new Set<string>();
      let loudest: string | null = null;
      let loudestPeak = 8;
      for (const [id, analyser] of analysersRef.current.entries()) {
        analyser.getByteTimeDomainData(buffer);
        let peak = 0;
        for (const sample of buffer) peak = Math.max(peak, Math.abs(sample - 128));
        // A karaoke song is no one speaking; it only counts as arriving.
        if (id.endsWith(":karaoke")) {
          if (peak > 2) songHeardAt.set(id.slice(0, -":karaoke".length), Date.now());
          continue;
        }
        if (peak > 8) loud.add(id.replace(/:tts$/, ""));
        if (peak > loudestPeak && !id.endsWith(":tts")) {
          loudestPeak = peak;
          loudest = id;
        }
      }
      // Songs heard in the last three seconds (a gap between songs is not a lost one).
      const audible = [...songHeardAt].filter(([, at]) => Date.now() - at < 3000).map(([id]) => id).sort().join(",");
      setAudibleSongs((previous) => (previous === audible ? previous : audible));
      // Your own tile reads the input chain instead of a second analyser: it
      // already decided whether this is speech, and it decided on the audio
      // everyone else is actually receiving. Mute and push-to-talk live further
      // downstream than the chain does, so ask the track whether it is actually
      // sending rather than trusting the level alone.
      const own = micTelemetryRef.current;
      const sending = localStreamRef.current?.getAudioTracks()[0]?.enabled;
      if (sending && own && own.gateOpen && own.outputDb > -50) loud.add("self");
      const say = ttsOutRef.current;
      if (say && say.context.currentTime < say.endsAt) loud.add("self");
      speakingStore.set(loud);
      // Whoever holds the floor: us if we are talking at all, since that is
      // the only voice our uplink carries.
      qos.setActiveSpeaker(loud.has("self") ? SELF_SPEAKER : loudest);
    }, 200);
    return () => window.clearInterval(timer);
  }, [channelId]);

  /**
   * Opens the microphone with the saved input settings and wires its telemetry
   * up. The caller owns the returned chain and must stop it.
   */
  const openMicChain = useCallback(async (): Promise<MicChain> => {
    let chain: MicChain;
    try {
      chain = await openMicrophone();
    } catch {
      // No microphone (refused, withdrawn while the tab was in the background,
      // or none plugged in): join listen-only rather than not at all.
      setError("No microphone access — you are in voice listen-only. Allow the mic and rejoin to talk.");
      return silentMicChain();
    }
    chain.onTelemetry((telemetry) => {
      micTelemetryRef.current = telemetry;
      for (const listener of micListenersRef.current) listener(telemetry);
    });
    chain.setTuneKey(tuneKeyRef.current.key, tuneKeyRef.current.shift);
    chain.setTuneSong(tuneSongRef.current.id, tuneSongRef.current.melody);
    const clock = tuneClockRef.current;
    if (clock) chain.setTuneClock(clock.positionMs + (clock.playing ? performance.now() - clock.at : 0), clock.playing);
    chain.setKaraokeMusic(karaokeMusicRef.current, musicOutputLatency());
    return chain;
  }, []);

  /**
   * The key of the song playing in the room, for the singing voice (see
   * MicChain.setTuneKey). Kept here so a new chain (another mic, a rejoin)
   * starts in it too.
   */
  const tuneKeyRef = useRef<{ key: string | null; shift: number }>({ key: null, shift: 0 });
  const setTuneKey = useCallback((key: string | null, shift = 0) => {
    tuneKeyRef.current = { key, shift };
    micChainRef.current?.setTuneKey(key, shift);
  }, []);
  /** The same for the song itself and its melody (MicChain.setTuneSong). */
  const tuneSongRef = useRef<{ id: string | null; melody: readonly number[] | null }>({ id: null, melody: null });
  const setTuneSong = useCallback((id: string | null, melody: readonly number[] | null) => {
    tuneSongRef.current = { id, melody };
    micChainRef.current?.setTuneSong(id, melody);
  }, []);
  /** And where in the song the room is (MicChain.setTuneClock); `at` is performance.now(). */
  const tuneClockRef = useRef<{ positionMs: number; at: number; playing: boolean } | null>(null);
  const setTuneClock = useCallback((positionMs: number, playing: boolean) => {
    tuneClockRef.current = { positionMs, at: performance.now(), playing };
    micChainRef.current?.setTuneClock(positionMs, playing);
  }, []);

  /**
   * Karaoke lead. Everyone hears the bot a moment after it plays and a singer
   * a moment after *they* heard it, so a singer always trails the song for the
   * rest of the room. The fix is to let the singer be the clock: while the
   * room is in karaoke mode and you sing with the singing voice on, you take
   * the room's lead (one at a time; the hub decides) and send the song as you
   * hear it on a track of its own, lined up with your voice. Listeners play it
   * in place of the bot, at the bot's volume, only while it actually arrives
   * (see RemoteVoiceAudio). Through the voice server only: the mesh would need
   * every peer renegotiated for the extra track. The song comes from your own
   * playback (its karaoke tap), never the bot's stream opened a second time.
   */
  const [roomKaraoke, setRoomKaraoke] = useState(false);
  /** Connections whose karaoke song is really arriving with sound (comma-joined, for cheap compares). */
  const [audibleSongs, setAudibleSongs] = useState("");
  const [musicStream, setMusicStreamState] = useState<MediaStream | null>(null);
  useEffect(() => subscribeMusicStream(setMusicStreamState), []);
  const [karaokeTap, setKaraokeTapState] = useState<MediaStream | null>(null);
  useEffect(() => subscribeKaraokeTap(setKaraokeTapState), []);
  const leadTaken = Boolean(
    channelId && rooms[channelId]?.some((person) => person.karaokeLead && person.connectionId !== connectionId),
  );
  const wantKaraokeLead = Boolean(
    channelId && roomKaraoke && sfuMode && musicStream && micSettings.voiceEffect === "singer" && micSettings.karaokeLead
      && !muted && !deafened && !forcedMute
      // A mic without Web Audio has no song track to send.
      && micChainRef.current?.karaoke,
  );
  useEffect(() => {
    if (!channelId) return;
    if (wantKaraokeLead && !karaokeLead && !leadTaken) send({ t: "voice-state", karaokeLead: true });
    else if (!wantKaraokeLead && karaokeLead) send({ t: "voice-state", karaokeLead: false });
  }, [channelId, wantKaraokeLead, karaokeLead, leadTaken, send]);
  const karaokeMusicRef = useRef<MediaStream | null>(null);
  /** The song track as published, to take back when the lead ends (or the mic or server changes). */
  const karaokePubRef = useRef<{ sfu: SfuVoice; track: MediaStreamTrack } | null>(null);
  const syncKaraokeTrack = useCallback((on: boolean) => {
    const sfu = sfuRef.current;
    const track = on && sfu && sfuModeRef.current ? micChainRef.current?.karaoke?.getAudioTracks()[0] ?? null : null;
    const published = karaokePubRef.current;
    if (published && (published.track !== track || published.sfu !== sfu)) {
      karaokePubRef.current = null;
      void published.sfu.unpublish([published.track]).catch(() => undefined);
    }
    if (track && sfu && !karaokePubRef.current) {
      karaokePubRef.current = { sfu, track };
      void sfu.publish(track, "karaoke").catch(() => {
        if (karaokePubRef.current?.track === track) karaokePubRef.current = null;
      });
    }
  }, []);
  useEffect(() => {
    // Sent only once the hub has made us the lead, so the room never hears two
    // songs, and only while the song really flows in: a silent song track
    // would only teach listeners to wait for it.
    const on = karaokeLead && wantKaraokeLead;
    const stream = on ? karaokeTap : null;
    karaokeMusicRef.current = stream;
    micChainRef.current?.setKaraokeMusic(stream, musicOutputLatency());
    syncKaraokeTrack(Boolean(stream));
    if (!on) return;
    // Headphones change mid-song, and a new mic brings a new song track; check now and then.
    const timer = window.setInterval(() => {
      micChainRef.current?.setKaraokeMusic(karaokeMusicRef.current, musicOutputLatency());
      syncKaraokeTrack(Boolean(karaokeMusicRef.current));
    }, 3000);
    return () => window.clearInterval(timer);
  }, [karaokeLead, wantKaraokeLead, karaokeTap, syncKaraokeTrack]);
  useEffect(() => () => syncKaraokeTrack(false), [syncKaraokeTrack]);

  /** Lets the settings meters watch the live input without re-rendering the app. */
  const subscribeMicTelemetry = useCallback(
    (listener: (telemetry: MicTelemetry) => void) => {
      micListenersRef.current.add(listener);
      return () => {
        micListenersRef.current.delete(listener);
      };
    },
    [],
  );

  /**
   * Changes an input setting mid-call. These go straight into the running
   * worklet: rebuilding the track instead would renegotiate every peer, and the
   * room would hear a dropout every time someone nudged a slider.
   */
  const setMicSettings = useCallback((next: Partial<MicSettings>) => {
    const before = readMicSettings();
    const merged = writeMicSettings(next);
    setMicSettingsState(merged);
    micChainRef.current?.update(next);
    // Echo cancellation lives inside the capture itself, and browsers will not
    // reliably retune that on a running track, so it takes a fresh one. That
    // is the same swap as changing microphone: a blip, not a renegotiation.
    if (merged.echoCancellation !== before.echoCancellation && micChainRef.current) {
      void switchMicrophoneRef.current();
    }
  }, []);
  const switchMicrophoneRef = useRef<() => Promise<void>>(async () => {});

  // The same, from outside the voice settings (requestMicSettings).
  useEffect(() => {
    const onRequest = (event: Event) => setMicSettings((event as CustomEvent<Partial<MicSettings>>).detail || {});
    window.addEventListener(MIC_SETTINGS_EVENT, onRequest);
    return () => window.removeEventListener(MIC_SETTINGS_EVENT, onRequest);
  }, [setMicSettings]);

  /**
   * Switches our camera/screen senders to one peer on or off to match what that
   * peer asked for. Senders have no encodings until negotiation finishes, so
   * this is re-run after every offer/answer as well.
   */
  const applyVideoPause = useCallback(async (remoteId: string) => {
    const peer = peersRef.current.get(remoteId);
    if (!peer) return;
    const wanted = pausedByPeerRef.current.get(remoteId) || NO_PAUSE;
    const camera = cameraStreamRef.current?.getTracks() || [];
    const screen = screenStreamRef.current?.getTracks() || [];
    for (const sender of peer.getSenders()) {
      const track = sender.track;
      if (!track) continue;
      const which = camera.includes(track) ? "camera" : screen.includes(track) ? "screen" : null;
      if (!which) continue;
      const params = sender.getParameters();
      if (!params.encodings?.length) continue;
      const active = !wanted[which];
      if (params.encodings.every((encoding) => encoding.active === active)) continue;
      params.encodings = params.encodings.map((encoding) => ({ ...encoding, active }));
      await sender.setParameters(params).catch(() => undefined);
    }
  }, []);

  /** Stop (or resume) receiving one person's camera or screen share. */
  const setVideoHidden = useCallback(
    (remoteId: string, which: keyof VideoPause, hidden: boolean) => {
      const next = { ...(hiddenVideoRef.current[remoteId] || NO_PAUSE), [which]: hidden };
      hiddenVideoRef.current = { ...hiddenVideoRef.current, [remoteId]: next };
      setHiddenVideoState(hiddenVideoRef.current);
      sfuRef.current?.setHidden(remoteId, which, hidden);
      send({
        t: "signal",
        to: remoteId,
        data: { kind: "video-pause", paused: next } satisfies SignalPayload,
      });
    },
    [send],
  );

  const closePeer = useCallback((remoteId: string) => {
    const peer = peersRef.current.get(remoteId);
    peer?.close();
    peersRef.current.delete(remoteId);
    qos.unregisterPeer(remoteId);
    qosShapeRef.current.delete(remoteId);
    setStreamWatchers((prev) => prev.filter((id) => id !== remoteId));
    // A rebuilt connection starts sending again until the viewer re-asks,
    // which it does as soon as the new connection is up.
    pausedByPeerRef.current.delete(remoteId);
    restartedRef.current.delete(remoteId);
    setPeerStates((current) => {
      const next = { ...current };
      delete next[remoteId];
      return next;
    });
    pendingCandidatesRef.current.delete(remoteId);
    analysersRef.current.delete(remoteId);
    setRemoteStreams((current) =>
      current.filter((entry) => entry.connectionId !== remoteId),
    );
  }, []);

  const createPeer = useCallback(
    (remoteId: string) => {
      const existing = peersRef.current.get(remoteId);
      if (existing) return existing;

      const person = (roomsRef.current[channelIdRef.current || ""] || []).find(
        (entry) => entry.connectionId === remoteId,
      );
      const iceTransportPolicy = meshIcePolicy(person, hasRelayRef.current);
      const peer = new RTCPeerConnection({
        iceServers: iceServersRef.current,
        iceTransportPolicy,
      });
      peersRef.current.set(remoteId, peer);
      peerSinceRef.current.set(remoteId, Date.now());
      qos.registerPeer(remoteId, peer);

      for (const own of localStreamRef.current?.getTracks() || []) {
        // Someone joining while we are in the background gets the raw copy too.
        const track = own.kind === "audio" && backgroundMicRef.current ? backgroundMicRef.current : own;
        const sender = peer.addTrack(track, localStreamRef.current as MediaStream);
        if (track.kind === "audio") {
          void tuneAudioSender(sender, voiceBitrate(
            peersRef.current.size,
            Boolean(cameraStreamRef.current || screenStreamRef.current),
            roomBitrateRef.current,
          ));
        }
      }
      for (const track of screenStreamRef.current?.getTracks() || []) {
        const sender = peer.addTrack(track, screenStreamRef.current as MediaStream);
        if (track.kind === "audio") {
          void tuneAudioSender(sender, screenAudioBitrate(peersRef.current.size));
        }
      }
      for (const track of cameraStreamRef.current?.getTracks() || []) {
        peer.addTrack(track, cameraStreamRef.current as MediaStream);
      }

      peer.onicecandidate = (event) => {
        if (!event.candidate) return;
        // The browser should only gather relays under that policy; a webview
        // that ignores it still does not get to post our address.
        if (iceTransportPolicy === "relay" && event.candidate.type !== "relay") return;
        send({
          t: "signal",
          to: remoteId,
          data: {
            kind: "candidate",
            candidate: event.candidate.toJSON(),
          } satisfies SignalPayload,
        });
      };

      peer.ontrack = (event) => {
        const [stream] = event.streams;
        if (!stream) return;
        setRemoteStreams((current) => {
          const exists = current.some(
            (entry) =>
              entry.connectionId === remoteId && entry.stream.id === stream.id,
          );
          return exists ? current : [...current, { connectionId: remoteId, stream }];
        });
        if (event.track.kind === "audio") watchLevel(remoteId, stream);
      };

      peer.onconnectionstatechange = () => {
        setPeerStates((current) => ({
          ...current,
          [remoteId]: peer.connectionState,
        }));
        // Re-state what we don't want from them on every (re)connection.
        const hidden = hiddenVideoRef.current[remoteId];
        if (peer.connectionState === "connected" && hidden && (hidden.camera || hidden.screen)) {
          send({
            t: "signal",
            to: remoteId,
            data: { kind: "video-pause", paused: hidden } satisfies SignalPayload,
          });
        }
        if (peer.connectionState === "closed") closePeer(remoteId);
      };

      peer.onicecandidateerror = (event) => {
        // ICE reports a relay it could not use here, long before anything a
        // person could see. Without this a broken TURN server is just silence.
        const details = event as RTCPeerConnectionIceErrorEvent;
        if (!details.errorCode) return;
        console.warn(
          `Huddle voice: ICE could not use ${details.url || "a candidate"} (${details.errorCode} ${
            details.errorText || ""
          })`.trim(),
        );
      };

      peer.oniceconnectionstatechange = () => {
        if (peer.iceConnectionState !== "failed") return;
        // A restart only flags the next offer: without one actually going out,
        // nothing happens on the wire at all. If we are mid-handshake there is
        // no offer to hang it on, so rebuild from scratch instead.
        if (!restartedRef.current.has(remoteId) && peer.signalingState === "stable") {
          restartedRef.current.add(remoteId);
          try {
            peer.restartIce();
          } catch {
            closePeer(remoteId);
            return;
          }
          void negotiateRef.current(remoteId, peer).catch(() => closePeer(remoteId));
          return;
        }
        setError(
          "Could not reach someone in this room. Your network is blocking the direct connection and the relay could not take over.",
        );
        closePeer(remoteId);
      };

      return peer;
    },
    [closePeer, send, watchLevel],
  );

  const handleSignal = useCallback(
    async (from: string, raw: unknown) => {
      // Signalling can beat this tab's own join by a hair on a fast network.
      // Hold anything early and replay it once we are in the room, rather than
      // dropping it — a dropped offer means that pair never connects at all.
      //
      // Only a seat in this room may negotiate with us: answering an offer
      // attaches the microphone, so an offer from anyone else would let them
      // listen in. A seat the roster has not caught up with yet is held too and
      // replayed once it appears (see the roster effect below).
      const inRoom = (roomsRef.current[channelIdRef.current || ""] || []).some(
        (person) => person.connectionId === from,
      );
      if (!channelIdRef.current || !inRoom) {
        const held = earlySignalsRef.current;
        held.push({ from, raw, at: Date.now() });
        // Bounded, so a stream of junk signals cannot grow memory forever.
        if (held.length > EARLY_SIGNAL_LIMIT) held.splice(0, held.length - EARLY_SIGNAL_LIMIT);
        return;
      }
      const data = raw as SignalPayload;

      if (data.kind === "stream-watch") {
        setStreamWatchers((prev) => {
          const next = new Set(prev);
          if (data.watching) next.add(from);
          else next.delete(from);
          return Array.from(next);
        });
        return;
      }

      if (data.kind === "video-pause") {
        pausedByPeerRef.current.set(from, {
          camera: data.paused?.camera === true,
          screen: data.paused?.screen === true,
        });
        if (data.paused?.screen === true) {
          setStreamWatchers((prev) => prev.filter((id) => id !== from));
        }
        await applyVideoPause(from);
        return;
      }

      // Negotiate only with the seats the roster meshes us with. Anyone else's
      // offer would have us attach the microphone and upload to them, which in
      // a big LiveKit room is the whole room uploading to one modified client.
      const meshed = meshPeers(
        roomsRef.current[channelIdRef.current || ""] || [],
        connectionId || "",
        sfuModeRef.current,
      ).some((person) => person.connectionId === from);
      if (!meshed) return;

      // An offer for a peer that has gone bad means the other side rebuilt the
      // connection; throw ours away so the fresh handshake can land.
      const existing = peersRef.current.get(from);
      if (
        existing &&
        data.kind === "offer" &&
        (existing.connectionState === "failed" ||
          existing.connectionState === "closed")
      ) {
        closePeer(from);
      }

      const peer = createPeer(from);

      try {
        if (data.kind === "offer" && data.description) {
          // Two tabs can offer at once — a reconnect, or the watchdog on both
          // sides deciding a pair is slow. One side has to give way, and it has
          // to be the same side every time or both keep losing: the peer with
          // the higher id plays polite and rolls its own offer back, while the
          // other keeps the offer it already sent.
          if (peer.signalingState === "have-local-offer") {
            const polite = Boolean(connectionId && connectionId > from);
            if (!polite) return;
            await peer.setLocalDescription({ type: "rollback" });
          }
          await peer.setRemoteDescription(shapeRemote(from, peer, data.description));
          for (const candidate of pendingCandidatesRef.current.get(from) || []) {
            await peer.addIceCandidate(candidate).catch(() => undefined);
          }
          pendingCandidatesRef.current.delete(from);
          const answer = tuneOpusSdp(await peer.createAnswer(), { stereo: wantsStereo(from) });
          await peer.setLocalDescription(answer);
          send({
            t: "signal",
            to: from,
            data: { kind: "answer", description: answer } satisfies SignalPayload,
          });

          // An answer can only carry the media the offer asked for. If we are
          // already sending video that has no m-line yet — a camera or screen
          // that was live before this person arrived — it needs its own round.
          const unsent = peer
            .getTransceivers()
            .some(
              (transceiver) =>
                transceiver.sender.track &&
                transceiver.currentDirection !== "sendrecv" &&
                transceiver.currentDirection !== "sendonly",
            );
          if (unsent) {
            await negotiateRef.current(from, peer).catch(() => undefined);
          }
          await applyVideoPause(from);
        } else if (data.kind === "answer" && data.description) {
          await peer.setRemoteDescription(shapeRemote(from, peer, data.description));
          await applyVideoPause(from);
          for (const candidate of pendingCandidatesRef.current.get(from) || []) {
            await peer.addIceCandidate(candidate).catch(() => undefined);
          }
          pendingCandidatesRef.current.delete(from);
        } else if (data.kind === "candidate" && data.candidate) {
          if (peer.remoteDescription) {
            await peer.addIceCandidate(data.candidate).catch(() => undefined);
          } else {
            // Candidates can beat the offer; hold them until there is a target.
            const queued = pendingCandidatesRef.current.get(from) || [];
            queued.push(data.candidate);
            pendingCandidatesRef.current.set(from, queued);
          }
        }
      } catch {
        // A failed handshake drops that one peer, not the whole room.
        closePeer(from);
      }
    },
    [applyVideoPause, closePeer, connectionId, createPeer, send, wantsStereo],
  );
  handleSignalRef.current = handleSignal;

  /** Builds the connection and sends the opening offer. */
  const callPeer = useCallback(
    (remoteId: string) => {
      const peer = createPeer(remoteId);
      peerSinceRef.current.set(remoteId, Date.now());
      void (async () => {
        try {
          const offer = tuneOpusSdp(await peer.createOffer(), { stereo: wantsStereo(remoteId) });
          await peer.setLocalDescription(offer);
          send({
            t: "signal",
            to: remoteId,
            data: { kind: "offer", description: offer } satisfies SignalPayload,
          });
        } catch {
          closePeer(remoteId);
        }
      })();
    },
    [closePeer, createPeer, send, wantsStereo],
  );

  /**
   * Leaves LiveKit and carries on over the mesh. Telling the hub is what makes
   * the LiveKit seats start calling this one directly. In a big room it stays
   * on LiveKit and retries instead (see MESH_FALLBACK_MAX_PEERS).
   */
  const dropToMesh = useCallback((reason?: string) => {
    const sfu = sfuRef.current;
    sfuRef.current = null;
    void sfu?.leave();
    setSfuStreams([]);
    if (!sfuModeRef.current) return;
    const room = channelIdRef.current;
    if (room && meshFallbackBlocked(roomsRef.current[room] || [], connectionId)) {
      // Too many people to call directly: stay a LiveKit seat, so nobody starts
      // meshing with this one, and try the server again shortly.
      window.clearTimeout(sfuRetryTimerRef.current);
      sfuRetryTimerRef.current = window.setTimeout(() => retrySfuRef.current(), SFU_RETRY_MS);
      setError("Lost the voice server. Reconnecting…");
      return;
    }
    sfuModeRef.current = false;
    setSfuMode(false);
    if (channelIdRef.current) {
      send({ t: "voice-state", sfu: false });
      if (reason) setError(reason);
    }
  }, [connectionId, send]);

  /**
   * Text-to-speech said into the call (/say). It goes out as its own track,
   * not through the mic, so it works without a microphone and while muted.
   * You hear it too, a little quieter, the way you would hear yourself talk.
   */
  const ttsOutRef = useRef<{
    context: AudioContext;
    destination: MediaStreamAudioDestinationNode;
    publishedTo: SfuVoice | null;
    endsAt: number;
    playing: Set<AudioBufferSourceNode>;
  } | null>(null);
  const forcedMuteRef = useRef(false);
  forcedMuteRef.current = forcedMute;
  /** Cuts off whatever /say is still playing. */
  const stopSpeaking = useCallback(() => {
    const out = ttsOutRef.current;
    if (!out) return;
    for (const source of out.playing) {
      try { source.stop(); } catch { /* already ended */ }
    }
    out.playing.clear();
    out.endsAt = out.context.currentTime;
  }, []);
  // A moderator's server mute silences /say as well, mid-sentence included.
  // Listeners also drop a server-muted seat's /say track on their side.
  useEffect(() => {
    if (forcedMute) stopSpeaking();
  }, [forcedMute, stopSpeaking]);
  const speakIntoCall = useCallback(
    async (audio: Float32Array, sampleRate: number): Promise<"sent" | "no-call" | "no-server" | "server-muted" | "busy" | "too-long"> => {
      if (!channelIdRef.current) return "no-call";
      if (forcedMuteRef.current) return "server-muted";
      if (audio.length / sampleRate > SAY_MAX_SECONDS) return "too-long";
      const queued = ttsOutRef.current;
      // /says queue back to back, up to a cap, so nobody can talk over a room for minutes.
      if (queued && queued.endsAt - queued.context.currentTime > SAY_MAX_BACKLOG_SECONDS) return "busy";
      const sfu = sfuRef.current;
      // The mesh would need every peer connection renegotiated for one more
      // track; /say waits for the voice server instead.
      if (!sfuModeRef.current || !sfu) return "no-server";
      let out = ttsOutRef.current;
      if (!out) {
        const context = new AudioContext();
        out = { context, destination: context.createMediaStreamDestination(), publishedTo: null, endsAt: 0, playing: new Set() };
        ttsOutRef.current = out;
      }
      await out.context.resume().catch(() => undefined);
      if (out.publishedTo !== sfu) {
        await sfu.publish(out.destination.stream.getAudioTracks()[0], "tts");
        out.publishedTo = sfu;
      }
      const buffer = out.context.createBuffer(1, audio.length, sampleRate);
      buffer.copyToChannel(new Float32Array(audio), 0);
      const source = out.context.createBufferSource();
      source.buffer = buffer;
      source.connect(out.destination);
      const monitor = out.context.createGain();
      monitor.gain.value = 0.6;
      source.connect(monitor).connect(out.context.destination);
      const startAt = Math.max(
        out.context.currentTime + 0.05,
        out.endsAt > out.context.currentTime ? out.endsAt + SAY_GAP_SECONDS : 0,
      );
      const playing = out.playing;
      playing.add(source);
      source.onended = () => playing.delete(source);
      source.start(startAt);
      out.endsAt = startAt + buffer.duration;
      return "sent";
    },
    [],
  );
  useEffect(() => () => {
    void ttsOutRef.current?.context.close().catch(() => undefined);
    ttsOutRef.current = null;
  }, []);

  /**
   * Publishes everything this tab is sending into a LiveKit room. Tracks that
   * are already published are left as they are, so this is safe to repeat.
   */
  const publishLocal = useCallback(async (sfu: SfuVoice) => {
    // A timed-out member may listen but not publish, so one refusal is not
    // a reason to give up on the room.
    const publish = (
      track: MediaStreamTrack,
      kind: SfuPublishKind,
      options?: Parameters<SfuVoice["publish"]>[2],
    ) =>
      sfu.publish(track, kind, options).catch((publishError) => {
        console.warn("Huddle voice: LiveKit would not take a track.", publishError);
      });
    const mic = backgroundMicRef.current ?? localStreamRef.current?.getAudioTracks()[0];
    if (mic) {
      const plan = micPlanRef.current;
      await publish(mic, "mic", { bitrate: plan.bitrate, red: plan.redundant });
      micRedundantRef.current = plan.redundant;
      await sfu.setMicMuted(!micGateRef.current);
    }
    for (const track of screenStreamRef.current?.getTracks() || []) {
      await (track.kind === "video"
        ? publish(track, "screen", { screen: screenQualityRef.current, film: screenFilmRef.current })
        : publish(track, "screen-audio", { bitrate: SFU_SCREEN_AUDIO_BITRATE }));
    }
    for (const track of cameraStreamRef.current?.getVideoTracks() || []) {
      await publish(track, "camera");
    }
  }, []);

  /** Joins the LiveKit room and puts everything this tab is sending into it. */
  const connectSfu = useCallback(
    async (grant: { url: string; token: string; region?: "nl" | "de" }) => {
      const activeRegion = grant.region || (grant.url.includes("-de.") ? "de" : "nl");
      voiceRegionRef.current = activeRegion;
      setVoiceRegion(activeRegion);
      const room = channelIdRef.current;
      let SfuVoiceClass: typeof SfuVoice;
      try {
        ({ SfuVoice: SfuVoiceClass } = await loadSfu());
      } catch {
        sfuModule = null;
        if (channelIdRef.current === room) {
          dropToMesh("Could not load the voice server client, so this call uses direct connections.");
        }
        return;
      }
      // Left (or moved) while the client was loading.
      if (channelIdRef.current !== room) return;
      const prevSfu = sfuRef.current;
      const sfu = new SfuVoiceClass({
        onStreams: (streams) => {
          if (sfuRef.current === sfu) setSfuStreams(streams);
        },
        onVoice: (remoteId, stream, kind) => {
          // /say speech lights its speaker's tile too, so everyone can see who it is.
          if (kind === "tts" || kind === "karaoke") {
            watchLevel(`${remoteId}:${kind}`, stream);
            return;
          }
          watchLevel(remoteId, stream);
        },
        onLost: () => {
          if (sfuRef.current === sfu) {
            dropToMesh("Lost the voice server, so this call switched to direct connections.");
          }
        },
        isHidden: (remoteId, kind) => hiddenVideoRef.current[remoteId]?.[kind] === true,
        isDev: isDevRef.current,
      });
      sfuRef.current = sfu;
      if (prevSfu) {
        await prevSfu.leave();
        if (channelIdRef.current !== room || sfuRef.current !== sfu) return;
      }
      try {
        await sfu.connect(grant.url, grant.token, iceServersRef.current);
      } catch {
        if (sfuRef.current === sfu) {
          dropToMesh("Could not reach the voice server, so this call uses direct connections.");
        }
        return;
      }
      if (sfuRef.current !== sfu) {
        void sfu.leave();
        return;
      }
      await publishLocal(sfu);
    },
    [dropToMesh, publishLocal, watchLevel],
  );

  // One more go at LiveKit for a seat that lost it in a room too big to mesh.
  // A refusal goes back through dropToMesh, which schedules the next attempt,
  // or meshes after all if the room has shrunk meanwhile.
  // LiveKit only lets a seat publish when it may be heard (see the token
  // route). Brought on stage, or a server mute lifted: the token route gives
  // the live connection its publish rights back, and the tracks LiveKit
  // dropped are published again with nobody's audio interrupted. Only when
  // that does not take (not connected yet, or the region did not answer) does
  // it fall back to a fresh token and a reconnect.
  const mayPublishRef = useRef<boolean | null>(null);
  useEffect(() => {
    const mine = channelId
      ? (rooms[channelId] || []).find((person) => person.connectionId === connectionId)
      : undefined;
    const mayPublish = mayPublishFrom(mine);
    const before = mayPublishRef.current;
    mayPublishRef.current = mayPublish;
    if (!gainedPublish(before, mayPublish)) return;
    if (!channelId || !connectionId || !sfuModeRef.current) return;
    const room = channelId;
    void sfuGrant(room, connectionId, undefined, true).then(async (grant) => {
      const current = () => channelIdRef.current === room && sfuModeRef.current;
      if (!grant || !current()) return;
      const sfu = sfuRef.current;
      if (grant.restored && sfu && (await sfu.whenMayPublish(SFU_RESTORE_WAIT_MS))) {
        if (sfuRef.current === sfu && current()) await publishLocal(sfu);
        return;
      }
      if (current()) void connectSfu(grant);
    });
  }, [rooms, channelId, connectionId, connectSfu, publishLocal]);

  retrySfuRef.current = () => {
    const room = channelIdRef.current;
    if (!room || !connectionId || !sfuModeRef.current || sfuRef.current) return;
    void sfuGrant(room, connectionId).then((grant) => {
      if (channelIdRef.current !== room || !sfuModeRef.current || sfuRef.current) return;
      if (grant) {
        setError("");
        void connectSfu(grant);
      } else {
        dropToMesh("Could not reach the voice server, so this call uses direct connections.");
      }
    });
  };

  /** Offer to everyone already in the room whose id sorts below ours. */
  useEffect(() => {
    if (!channelId || !connectionId) return;
    const plan = meshPlan(rooms[channelId] || [], connectionId, sfuMode, peersRef.current.keys());
    for (const remoteId of plan.wait) {
      // They place the call. Start their clock so the watchdog waits a
      // sensible while before stepping in, instead of offering instantly.
      if (!peerSinceRef.current.has(remoteId)) peerSinceRef.current.set(remoteId, Date.now());
    }
    for (const remoteId of plan.call) callPeer(remoteId);
    for (const remoteId of plan.close) closePeer(remoteId);
  }, [rooms, channelId, connectionId, callPeer, closePeer, sfuMode]);

  // Replay anything that arrived a moment before we were ready to handle it.
  useEffect(() => {
    if (!channelId) return;
    const roster = new Set((rooms[channelId] || []).map((person) => person.connectionId));
    const { ready, keep } = splitEarlySignals(earlySignalsRef.current, roster, Date.now());
    earlySignalsRef.current = keep;
    for (const entry of ready) void handleSignalRef.current(entry.from, entry.raw);
  }, [channelId, rooms]);

  /**
   * Re-announce the voice join whenever the hub connection id changes.
   *
   * The hub keys voice seats by connection id. When the WebSocket reconnects
   * (a laptop lid, a wifi blip) the hub has already dropped the old connection
   * from the room, so this tab is sitting in voice locally while being
   * invisible to everyone else — the classic "I'm in the room but nobody can
   * hear me, refresh fixes it" state. Sending voice-join again with the new id
   * puts the seat back. It also covers a join whose initial send failed
   * because the socket was briefly down.
   *
   * On a real reconnect everyone else rebuilds their peer against the new id,
   * so tear down our side and re-mesh immediately instead of waiting for the
   * watchdog: stale peer connections would otherwise swallow the fresh offers.
   */
  useEffect(() => {
    if (!channelId || !connectionId) return;
    const kind = rejoinKind(
      { connectionId: announcedConnectionRef.current, session: announcedSessionRef.current },
      connectionId,
      session,
    );
    if (kind === "none") return;
    const wasAnnounced = kind !== "first";
    // Carry the seat's clock and state over, so a server restart does not
    // reset the call timer or unmute anyone. The hub ignores these on a
    // genuinely new seat's first join.
    const mine = wasAnnounced
      ? (roomsRef.current[channelId] || []).find(
          (person) => person.connectionId === announcedConnectionRef.current,
        )
      : undefined;
    const joined = send({
      t: "voice-join",
      channelId,
      sfu: sfuModeRef.current || undefined,
      since: mine?.joinedAt,
      muted: wasAnnounced ? selfMutedRef.current || deafenedRef.current : undefined,
      deafened: wasAnnounced ? deafenedRef.current : undefined,
    });
    if (!joined) return;
    announcedConnectionRef.current = connectionId;
    announcedSessionRef.current = session;
    if (kind === "resume") {
      // Resumed after a restart or a blip: same seat, same LiveKit identity,
      // same peer ids. At most the hub forgot us, so tell it what we are
      // sharing again and leave every media connection alone.
      announceVideoRef.current();
      return;
    }
    // The first announcement is meshed by the roster effect; only a reconnect
    // needs the teardown + rebuild here.
    if (!wasAnnounced) return;

    // The LiveKit identity names the old connection, which nobody can match
    // any more, so rejoin under the new one.
    if (sfuModeRef.current) {
      void sfuGrant(channelId, connectionId).then((grant) => {
        if (channelIdRef.current !== channelId || !sfuModeRef.current) return;
        if (grant) void connectSfu(grant);
        else dropToMesh("Could not rejoin the voice server, so this call uses direct connections.");
      });
    }

    for (const remoteId of [...peersRef.current.keys()]) closePeer(remoteId);
    peerSinceRef.current.clear();
    restartedRef.current.clear();

    // Re-mesh with the same caller rule the roster effect uses.
    const plan = meshPlan(roomsRef.current[channelId] || [], connectionId, sfuModeRef.current, []);
    // They place the call; start their clock so the watchdog waits.
    for (const remoteId of plan.wait) peerSinceRef.current.set(remoteId, Date.now());
    for (const remoteId of plan.call) callPeer(remoteId);
  }, [channelId, connectionId, session, send, closePeer, callPeer, connectSfu, dropToMesh]);

  /**
   * Watchdog: a mesh call can lose a single pair — an offer that never landed,
   * or a connection that failed after a network blip — and nothing else would
   * ever rebuild it, because the roster has not changed. That is the state
   * where people say "I cannot hear them" and a refresh fixes it.
   *
   * Every few seconds, rebuild any connection that is missing, failed, or has
   * been trying for too long.
   */
  useEffect(() => {
    if (!channelId || !connectionId) return;
    const timer = window.setInterval(() => {
      for (const person of meshPeers(roomsRef.current[channelId] || [], connectionId, sfuModeRef.current)) {
        const remoteId = person.connectionId;
        // Mirrors the roster effect's rule, so both agree on who dials. The
        // side that would normally place the call retries first; the other
        // waits longer, so a pair does not both re-offer at the same moment.
        const callsFirst = weCall(connectionId, person);
        const now = Date.now();
        const verdict = watchdogVerdict({
          callsFirst,
          state: peersRef.current.get(remoteId)?.connectionState ?? null,
          since: peerSinceRef.current.get(remoteId) ?? 0,
          now,
        });
        if (verdict === "call") {
          callPeer(remoteId);
        } else if (verdict === "healthy") {
          // Healthy again: allow a future ICE restart if it drops later.
          restartedRef.current.delete(remoteId);
          peerSinceRef.current.set(remoteId, now);
        } else if (verdict === "close") {
          closePeer(remoteId);
          peerSinceRef.current.set(remoteId, now - watchdogGraceMs(callsFirst));
        }
      }
    }, 4000);
    return () => window.clearInterval(timer);
  }, [channelId, connectionId, callPeer, closePeer]);

  // Someone joining or leaving the room chimes. The roster is compared seat by
  // seat, a moment after it settles: a reconnect that drops and restores a seat
  // (or swaps our own connection id) is silent, and a leave and a join landing
  // together still sound. Our own seats, bots and recorders never chime.
  useEffect(() => {
    if (!channelId) {
      heardSeatsRef.current = null;
      return;
    }
    const roster = rooms[channelId] || [];
    // Kept across reconnects, while the old seat lingers and the new one has not arrived.
    const me = roster.find((person) => person.connectionId === connectionId)?.id ?? myUserIdRef.current;
    myUserIdRef.current = me;
    const seats = new Set(
      roster
        .filter((person) => !person.bot && !person.recorder && person.connectionId !== connectionId && person.id !== me)
        .map((person) => person.connectionId),
    );
    const heard = heardSeatsRef.current;
    // Whoever is already here when we arrive was here first.
    if (!heard || heard.room !== channelId) {
      heardSeatsRef.current = { room: channelId, seats };
      return;
    }
    const timer = window.setTimeout(() => {
      const joined = [...seats].some((id) => !heard.seats.has(id));
      const left = [...heard.seats].some((id) => !seats.has(id));
      heardSeatsRef.current = { room: channelId, seats };
      if (joined) playUserJoinSound();
      else if (left) playUserLeaveSound();
    }, 250);
    return () => window.clearTimeout(timer);
  }, [channelId, rooms, connectionId]);

  // Push to talk ticks on press and release.
  const pttHeardRef = useRef(false);
  useEffect(() => {
    const live = pttHeld && pushToTalk && Boolean(channelId);
    if (live === pttHeardRef.current) return;
    pttHeardRef.current = live;
    if (!channelId) return;
    if (live) playPttOnSound();
    else playPttOffSound();
  }, [pttHeld, pushToTalk, channelId]);

  // Camera on/off, but not the camera going off because we left.
  const cameraHeardRef = useRef(false);
  useEffect(() => {
    if (cameraOn === cameraHeardRef.current) return;
    cameraHeardRef.current = cameraOn;
    if (!channelId) return;
    if (cameraOn) playCameraOnSound();
    else playCameraOffSound();
  }, [cameraOn, channelId]);

  const negotiatePeer = useCallback(
    async (remoteId: string, peer: RTCPeerConnection) => {
      if (peer.signalingState !== "stable") return;
      const offer = tuneOpusSdp(await peer.createOffer(), { stereo: wantsStereo(remoteId) });
      await peer.setLocalDescription(offer);
      send({
        t: "signal",
        to: remoteId,
        data: { kind: "offer", description: offer } satisfies SignalPayload,
      });
    },
    [send, wantsStereo],
  );
  negotiateRef.current = negotiatePeer;

  /** Publishes which of your streams is the camera and which is the screen. */
  const announceVideoRef = useRef<() => void>(() => {});
  const announceVideo = useCallback(() => {
    send({
      t: "voice-state",
      cameraStreamId: cameraStreamRef.current?.id || null,
      screenStreamId: screenStreamRef.current?.id || null,
    });
    setLocalVideos(
      [
        cameraStreamRef.current
          ? { kind: "camera" as const, stream: cameraStreamRef.current }
          : null,
        screenStreamRef.current
          ? { kind: "screen" as const, stream: screenStreamRef.current }
          : null,
      ].filter(Boolean) as Array<{
        kind: "camera" | "screen";
        stream: MediaStream;
      }>,
    );
  }, [send]);
  announceVideoRef.current = announceVideo;

  const stopScreenShare = useCallback(() => {
    const stream = screenStreamRef.current;
    if (!stream) return;
    const trackIds = new Set(stream.getTracks().map((track) => track.id));
    void sfuRef.current?.unpublish(stream.getTracks());
    stream.getTracks().forEach((track) => track.stop());
    screenAudioRef.current?.stop();
    screenAudioRef.current = null;
    screenPreviewStopRef.current?.();
    screenPreviewStopRef.current = null;
    screenStreamRef.current = null;
    setScreenSharing(false);
    setHasScreenAudio(false);
    setScreenAudioMuted(false);
    playScreenShareStopSound();
    announceVideo();
    window.dispatchEvent(new Event("huddle-audio-recover"));
    for (const [remoteId, peer] of peersRef.current) {
      for (const sender of peer.getSenders()) {
        if (sender.track && trackIds.has(sender.track.id)) peer.removeTrack(sender);
      }
      void negotiatePeer(remoteId, peer).catch(() => closePeer(remoteId));
    }
  }, [announceVideo, closePeer, negotiatePeer]);

  const stopCamera = useCallback(() => {
    cameraBgPipelineRef.current?.stop();
    cameraBgPipelineRef.current = null;
    rawCameraStreamRef.current?.getTracks().forEach((track) => track.stop());
    rawCameraStreamRef.current = null;
    const stream = cameraStreamRef.current;
    if (!stream) return;
    const trackIds = new Set(stream.getTracks().map((track) => track.id));
    void sfuRef.current?.unpublish(stream.getTracks());
    stream.getTracks().forEach((track) => track.stop());
    cameraStreamRef.current = null;
    setCameraOn(false);
    announceVideo();
    for (const [remoteId, peer] of peersRef.current) {
      for (const sender of peer.getSenders()) {
        if (sender.track && trackIds.has(sender.track.id)) peer.removeTrack(sender);
      }
      void negotiatePeer(remoteId, peer).catch(() => closePeer(remoteId));
    }
  }, [announceVideo, closePeer, negotiatePeer]);

  const startCamera = useCallback(async () => {
    if (!channelIdRef.current) {
      setError("Join a voice channel before turning your camera on.");
      return;
    }
    stopCamera();
    try {
      const rawStream = await navigator.mediaDevices.getUserMedia({
        video: cameraConstraints(),
      });
      rawCameraStreamRef.current = rawStream;

      let stream: MediaStream = rawStream;
      const currentBg = cameraBackgroundRef.current;
      if (currentBg !== "none") {
        const pipeline = createVirtualBackgroundPipeline(
          rawStream,
          currentBg,
          cameraBlurAmountRef.current,
          cameraBackgroundImageRef.current
        );
        cameraBgPipelineRef.current = pipeline;
        stream = pipeline.outputStream;
      }

      cameraStreamRef.current = stream;
      setCameraOn(true);
      announceVideo();
      rawStream.getVideoTracks()[0]?.addEventListener("ended", stopCamera, {
        once: true,
      });
      for (const [remoteId, peer] of peersRef.current) {
        for (const track of stream.getTracks()) peer.addTrack(track, stream);
        await negotiatePeer(remoteId, peer);
      }
      for (const track of stream.getVideoTracks()) {
        await sfuRef.current?.publish(track, "camera").catch(() => undefined);
      }
    } catch (cameraError) {
      if ((cameraError as DOMException)?.name !== "NotAllowedError") {
        setError("Your camera could not start. Another app may be using it.");
      } else {
        setError("Camera access was blocked. Allow it in your browser settings.");
      }
    }
  }, [announceVideo, negotiatePeer, stopCamera]);

  const setCameraBackground = useCallback(async (mode: BackgroundMode) => {
    setCameraBackgroundState(mode);
    cameraBackgroundRef.current = mode;
    try {
      localStorage.setItem("huddle_camera_bg", mode);
    } catch {
      // ignore
    }
    const rawStream = rawCameraStreamRef.current;
    if (!rawStream || !cameraStreamRef.current) return;

    if (cameraBgPipelineRef.current) {
      cameraBgPipelineRef.current.setMode(mode);
    } else if (mode !== "none") {
      const pipeline = createVirtualBackgroundPipeline(
        rawStream,
        mode,
        cameraBlurAmountRef.current,
        cameraBackgroundImageRef.current
      );
      cameraBgPipelineRef.current = pipeline;
      const newTrack = pipeline.outputStream.getVideoTracks()[0];
      const oldTrack = cameraStreamRef.current.getVideoTracks()[0];
      cameraStreamRef.current = pipeline.outputStream;
      if (newTrack && oldTrack) {
        await sfuRef.current?.replace(oldTrack, newTrack);
        for (const peer of peersRef.current.values()) {
          for (const sender of peer.getSenders()) {
            if (sender.track && sender.track.kind === "video" && sender.track.id === oldTrack.id) {
              await sender.replaceTrack(newTrack).catch(() => undefined);
            }
          }
        }
      }
    }
  }, []);

  const setCameraBlurAmount = useCallback((amount: number) => {
    const clamped = Math.max(4, Math.min(36, amount));
    setCameraBlurAmountState(clamped);
    cameraBlurAmountRef.current = clamped;
    try {
      localStorage.setItem("huddle_camera_blur_amount", clamped.toString());
    } catch {
      // ignore
    }
    cameraBgPipelineRef.current?.setBlurAmount(clamped);
  }, []);

  const setCameraBackgroundImage = useCallback((imageId: string) => {
    setCameraBackgroundImageState(imageId);
    cameraBackgroundImageRef.current = imageId;
    try {
      localStorage.setItem("huddle_camera_bg_image", imageId);
    } catch {
      // ignore
    }
    cameraBgPipelineRef.current?.setBackgroundImage(imageId);
  }, []);

  /**
   * Swaps the microphone without dropping the call: the new track replaces the
   * old one in every peer connection, so nobody hears a reconnect.
   */
  const switchMicrophone = useCallback(async () => {
    if (!localStreamRef.current) return;
    try {
      const replacement = await openMicChain();
      const track = replacement.stream.getAudioTracks()[0];
      if (!track) {
        replacement.stop();
        return;
      }
      track.enabled = micGateRef.current;

      const sending = backgroundMicRef.current ?? localStreamRef.current.getAudioTracks()[0];
      if (sending) await sfuRef.current?.replace(sending, track);
      for (const peer of peersRef.current.values()) {
        for (const sender of peer.getSenders()) {
          if (sender.track?.kind === "audio") {
            await sender.replaceTrack(track).catch(() => undefined);
          }
        }
      }
      // The background copy belonged to the old device.
      backgroundMicRef.current?.stop();
      backgroundMicRef.current = null;
      // Stop the old chain only once the new track is live everywhere, and stop
      // the *chain* rather than the track: the raw device is inside it, and a
      // microphone nobody released is a light that never goes out.
      micChainRef.current?.stop();
      micChainRef.current = replacement;
      localStreamRef.current = replacement.stream;
      setMicSettingsState(readMicSettings());
    } catch {
      setError("That microphone could not be opened.");
    }
  }, [openMicChain]);
  switchMicrophoneRef.current = switchMicrophone;

  /**
   * The capture device actually live in this call — which, after an unplug,
   * may be the system default rather than the saved choice. Null out of a call.
   */
  const activeMicrophone = useCallback((): { deviceId: string; ended: boolean } | null => {
    const track = micChainRef.current?.raw.getAudioTracks()[0];
    if (!track) return null;
    return { deviceId: track.getSettings().deviceId || "", ended: track.readyState === "ended" };
  }, []);

  /**
   * Coming back from another app on a phone. While the browser sat in the
   * background the OS suspended every AudioContext (so the processed mic track
   * went silent), may have paused the remote audio elements, and on some
   * phones ended the microphone capture outright. None of that recovers by
   * itself, so you would be "in" the room with nobody hearing anybody.
   *
   * The seat itself is restored by useHub reconnecting and the re-announce
   * effect above; this puts the audio back.
   */
  useEffect(() => {
    if (!channelId) return;
    // Points every peer's mic sender that currently carries `from` at `to`.
    const swapMic = (from: MediaStreamTrack, to: MediaStreamTrack) => {
      const swaps: Promise<void>[] = [];
      if (sfuRef.current) swaps.push(sfuRef.current.replace(from, to));
      for (const peer of peersRef.current.values()) {
        for (const sender of peer.getSenders()) {
          if (sender.track === from) swaps.push(sender.replaceTrack(to).catch(() => undefined));
        }
      }
      return Promise.all(swaps);
    };
    // The processed track has stopped (or, on iOS, is about to): send the raw
    // microphone, which the OS keeps capturing, instead. You lose auto-gain,
    // RNNoise and the gate meanwhile.
    const toRawMic = () => {
      const chain = micChainRef.current;
      const processed = localStreamRef.current?.getAudioTracks()[0];
      const raw = chain?.raw.getAudioTracks()[0];
      if (backgroundMicRef.current || !chain?.processing || !processed) return;
      if (!raw || raw.readyState === "ended") return;
      const copy = raw.clone();
      copy.enabled = micGateRef.current;
      backgroundMicRef.current = copy;
      void swapMic(processed, copy);
    };
    // Back again: return to the processed track, but only once its graph is
    // actually running, or we would trade a working mic for a silent one.
    const toProcessedMic = () => {
      const copy = backgroundMicRef.current;
      const processed = localStreamRef.current?.getAudioTracks()[0];
      if (!copy || !processed || !micChainRef.current?.live) return;
      backgroundMicRef.current = null;
      processed.enabled = copy.enabled;
      void swapMic(copy, processed).then(() => copy.stop());
    };
    const wakeAudio = () => {
      micChainRef.current?.resume();
      void audioContextRef.current?.resume().catch(() => undefined);
      unlockAudio();
      toProcessedMic();
      // resume() settles asynchronously; look again once it has had a moment.
      window.setTimeout(toProcessedMic, 300);
    };
    // Only iOS has to be pre-empted: WebKit interrupts a hidden page's audio
    // and may not run this script again until it is back, so the swap has to
    // happen on the way out. Everywhere else the processed track keeps flowing
    // in the background (Android's foreground service keeps the whole page
    // alive), and swapping anyway is what made you drop in volume the moment
    // you switched apps. There, the raw mic only stands in for a graph that
    // has actually stopped, which the chain announces.
    const leaving = () => {
      if (interruptsHiddenAudio()) toRawMic();
    };
    const onHidden = () => {
      if (document.visibilityState === "hidden") leaving();
    };
    const onMicState = () => {
      if (micChainRef.current?.live) toProcessedMic();
      else toRawMic();
    };
    const onVisible = () => {
      if (document.visibilityState !== "visible") return;
      wakeAudio();
      // Playback may still be refused until a real touch, so take the first one.
      window.addEventListener("pointerdown", wakeAudio, { once: true, capture: true });
      const raw = micChainRef.current?.raw.getAudioTracks()[0];
      if (raw && raw.readyState === "ended") void switchMicrophone();
    };
    if (document.visibilityState === "hidden") leaving();
    document.addEventListener("visibilitychange", onHidden);
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("pagehide", leaving);
    window.addEventListener("pageshow", onVisible);
    window.addEventListener(MIC_STATE_EVENT, onMicState);
    // Starting or stopping a screen capture (and plugging or unplugging a
    // device) can make the OS reset its audio devices underneath the page: the
    // mic ends and every AudioContext stalls, so nobody hears anybody. Look
    // again a moment after, since the reset lands a beat after the event.
    let recoverTimer: number | undefined;
    const recover = () => {
      window.clearTimeout(recoverTimer);
      recoverTimer = window.setTimeout(() => {
        wakeAudio();
        const raw = micChainRef.current?.raw.getAudioTracks()[0];
        if (raw && raw.readyState === "ended") void switchMicrophone();
      }, 500);
    };
    window.addEventListener("huddle-audio-recover", recover);
    navigator.mediaDevices?.addEventListener?.("devicechange", recover);
    return () => {
      window.clearTimeout(recoverTimer);
      window.removeEventListener("huddle-audio-recover", recover);
      navigator.mediaDevices?.removeEventListener?.("devicechange", recover);
      document.removeEventListener("visibilitychange", onHidden);
      window.removeEventListener("pagehide", leaving);
      window.removeEventListener(MIC_STATE_EVENT, onMicState);
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("pageshow", onVisible);
      window.removeEventListener("pointerdown", wakeAudio, { capture: true });
    };
  }, [channelId, switchMicrophone]);

  const startScreenShare = useCallback(
    async (quality: ScreenShareQuality = screenQuality, withAudio?: boolean, film: boolean = screenFilm) => {
      if (!channelIdRef.current) {
        setError("Join a voice channel before sharing your screen.");
        return;
      }
      if (typeof navigator.mediaDevices?.getDisplayMedia !== "function") {
        setError(
          inTauriShell()
            ? "Screen sharing is not available in the Hoffle Lite app. Use the Hoffle desktop app or a browser to share your screen."
            : "This browser cannot share your screen.",
        );
        return;
      }
      stopScreenShare();
      const shouldShareAudio = withAudio !== undefined ? withAudio : screenShareAudio;
      try {
        const profile = screenConstraints(quality);
        let stream: MediaStream;
        // A shell that captures the audio per app itself gets asked for it
        // below; the browser then only supplies the video.
        if (shouldShareAudio && !(await shellCapturesShareAudio())) {
          try {
            stream = await navigator.mediaDevices.getDisplayMedia({
              video: {
                width: { ideal: profile.width, max: profile.width },
                height: { ideal: profile.height, max: profile.height },
                frameRate: { ideal: profile.frameRate, max: profile.frameRate },
              },
              // Desktop/app audio rides along with the video. Echo cancellation
              // and friends are for voices: on game or music audio they pump and
              // smear, so they are off here.
              audio: {
                echoCancellation: false,
                noiseSuppression: false,
                autoGainControl: false,
                // Keep hearing it yourself while it is shared.
                suppressLocalAudioPlayback: false,
                // Leave this page's own playback (everyone's voices) out of
                // system audio, or the room hears itself. Chromium only, and
                // an audio router defeats it; cancelScreenEcho covers that.
                restrictOwnAudio: true,
              } as MediaTrackConstraints,
              // Chromium hints: offer "Share system audio" for whole screens and
              // pre-tick the audio box for tabs. Ignored where unsupported.
              systemAudio: "include",
              windowAudio: "system",
            } as DisplayMediaStreamOptions);
          } catch (audioErr) {
            if ((audioErr as DOMException)?.name === "NotAllowedError") {
              throw audioErr;
            }
            try {
              stream = await navigator.mediaDevices.getDisplayMedia({
                video: {
                  width: { ideal: profile.width, max: profile.width },
                  height: { ideal: profile.height, max: profile.height },
                  frameRate: { ideal: profile.frameRate, max: profile.frameRate },
                },
                audio: true,
              });
            } catch (fallbackErr) {
              if ((fallbackErr as DOMException)?.name === "NotAllowedError") {
                throw fallbackErr;
              }
              stream = await navigator.mediaDevices.getDisplayMedia({
                video: {
                  width: { ideal: profile.width, max: profile.width },
                  height: { ideal: profile.height, max: profile.height },
                  frameRate: { ideal: profile.frameRate, max: profile.frameRate },
                },
              });
            }
          }
        } else {
          stream = await navigator.mediaDevices.getDisplayMedia({
            video: {
              width: { ideal: profile.width, max: profile.width },
              height: { ideal: profile.height, max: profile.height },
              frameRate: { ideal: profile.frameRate, max: profile.frameRate },
            },
          });
        }
        // The desktop apps capture the audio per app, which leaves the room's
        // own voices out entirely (app-audio.ts). Anywhere else, take
        // them back out of the browser's capture before it goes anywhere;
        // screen-echo.ts explains why the browser cannot do it alone.
        const rawAudio = stream.getAudioTracks()[0];
        const shared = rawAudio
          ? await cancelScreenEcho(rawAudio)
          : shouldShareAudio
            ? await desktopAppAudio(stream.getVideoTracks()[0])
            : null;
        if (shared) {
          screenAudioRef.current = shared;
          stream = new MediaStream([...stream.getVideoTracks(), shared.track]);
        }
        // Tells the encoder what it is looking at: a film wants smooth motion,
        // a desktop wants legible text. Applies to the mesh as well.
        const video = stream.getVideoTracks()[0];
        if (video) video.contentHint = film ? "motion" : "detail";
        screenStreamRef.current = stream;
        setScreenQuality(quality);
        setScreenFilm(film);
        setScreenSharing(true);
        const audioTracks = stream.getAudioTracks();
        setHasScreenAudio(audioTracks.length > 0);
        window.dispatchEvent(new Event("huddle-audio-recover"));
        setScreenAudioMuted(false);
        playScreenShareStartSound();
        // Publishes the stream id and puts it in your own view.
        announceVideo();
        screenPreviewStopRef.current?.();
        screenPreviewStopRef.current = startScreenPreviewCapture(stream, (image, title) => {
          send({ t: "stream-preview", image, title });
        });
        stream.getVideoTracks()[0].addEventListener("ended", stopScreenShare, {
          once: true,
        });
        for (const [remoteId, peer] of peersRef.current) {
          for (const track of stream.getTracks()) {
            const sender = peer.addTrack(track, stream);
            if (track.kind === "audio") {
              await tuneAudioSender(sender, screenAudioBitrate(peersRef.current.size));
            }
          }
          await negotiatePeer(remoteId, peer);
        }
        for (const track of stream.getTracks()) {
          await sfuRef.current
            ?.publish(
              track,
              track.kind === "video" ? "screen" : "screen-audio",
              { screen: quality, film, bitrate: SFU_SCREEN_AUDIO_BITRATE },
            )
            .catch(() => undefined);
        }
      } catch (shareError) {
        if ((shareError as DOMException)?.name !== "NotAllowedError") {
          setError("Screen sharing could not start. Try a lower quality setting.");
        } else if (inTauriShell() && /Mac/i.test(navigator.platform)) {
          // The Mac webview refuses screen capture outright instead of asking.
          setError("The Hoffle Lite app cannot share your screen on this computer. Use the Hoffle desktop app or a browser to share.");
        }
      }
    },
    [announceVideo, negotiatePeer, screenFilm, screenQuality, screenShareAudio, send, setScreenFilm, setScreenQuality, stopScreenShare],
  );

  // Sent back to a stage audience: everyone else already drops this seat's
  // video (videoAllowedFrom), so stop sending it rather than stream to nobody.
  useEffect(() => {
    if (!channelId || (!screenSharing && !cameraOn)) return;
    const mine = (rooms[channelId] || []).find((person) => person.connectionId === connectionId);
    if (!mine || videoAllowedFrom(mine)) return;
    if (screenSharing) stopScreenShare();
    if (cameraOn) stopCamera();
  }, [rooms, channelId, connectionId, screenSharing, cameraOn, stopScreenShare, stopCamera]);

  /** Switching rooms skips the disconnect sound: the new room's join plays instead. */
  const leave = useCallback((options?: { switching?: boolean }) => {
    joinSeqRef.current += 1;
    if (channelIdRef.current && options?.switching !== true) playVoiceDisconnectSound();
    // First, so the screen and camera below are not unpublished one by one.
    const sfu = sfuRef.current;
    sfuRef.current = null;
    void sfu?.leave();
    window.clearTimeout(sfuRetryTimerRef.current);
    sfuModeRef.current = false;
    setSfuMode(false);
    voiceRegionRef.current = null;
    setVoiceRegion(null);
    setSfuStreams([]);
    stopScreenShare();
    stopCamera();
    for (const remoteId of [...peersRef.current.keys()]) closePeer(remoteId);
    // Stopping the chain releases the raw capture too. Stopping only the tracks
    // on localStreamRef would leave the microphone open forever.
    micChainRef.current?.stop();
    micChainRef.current = null;
    backgroundMicRef.current?.stop();
    backgroundMicRef.current = null;
    micTelemetryRef.current = null;
    localStreamRef.current?.getTracks().forEach((track) => track.stop());
    localStreamRef.current = null;
    analysersRef.current.clear();
    peerSinceRef.current.clear();
    earlySignalsRef.current = [];
    announcedConnectionRef.current = null;
    setRemoteStreams([]);
    hiddenVideoRef.current = {};
    setHiddenVideoState({});
    speakingStore.set(new Set());
    // A raised hand belongs to the room you raised it in, so it does not follow
    // you into the next one.
    setHandRaised(false);
    setStreamWatchers([]);
    setLatency({ rttMs: 0, jitterMs: 0, packetLoss: 0, quality: "excellent" });
    channelIdRef.current = null;
    // A stage's or a server's mute ended with the room, so show what the next
    // join will really do.
    if (!deafenedRef.current) setMuted(selfMutedRef.current);
    setChannelId(null);
    setLocalVideos([]);
    send({ t: "voice-leave" });
  }, [closePeer, send, stopCamera, stopScreenShare]);

  const join = useCallback(
    async (nextChannelId: string, options?: { startMuted?: boolean }) => {
      setError("");
      // Re-selecting the room you are already in is a no-op: the stage view owns
      // "leave" now (an explicit Disconnect button), so a click never drops you.
      if (channelIdRef.current === nextChannelId) return;
      // Some Linux WebKitGTK builds (Ubuntu's and Debian's among them) have no
      // WebRTC at all, so Hoffle Native there cannot call. Say so instead of
      // taking a seat nobody would ever hear.
      if (typeof RTCPeerConnection === "undefined") {
        const shell = (window as { huddle?: { native?: boolean; platform?: string } }).huddle;
        setError(
          shell?.native && shell.platform === "linux"
            ? "Voice calls don't work in Hoffle Native on Linux yet: this system's web engine has no WebRTC. Use the Hoffle desktop app or a browser for calls."
            : "This browser can't make voice calls (it has no WebRTC). Try another browser or the Hoffle desktop app.",
        );
        return;
      }
      if (channelIdRef.current) leave({ switching: true });
      // Two quick joins race through the awaits below; only the latest may
      // finish, and a superseded one must release the microphone it opened.
      const attempt = ++joinSeqRef.current;

      try {
        const chain = await openMicChain();
        if (attempt !== joinSeqRef.current) {
          chain.stop();
          return;
        }
        // Joining is a real gesture, which is the only moment a phone will let
        // us start playing everyone else's audio.
        unlockAudio();
        // Minted relay logins run out (see /api/voice/ice), and a tab left open
        // past that would join with ones the relay refuses.
        if (iceExpiresAtRef.current && iceExpiresAtRef.current - Date.now() < ICE_REFRESH_MARGIN_MS) {
          await apiFetch<IceList>("/api/voice/ice").then(takeIce).catch(() => undefined);
        }
        // LiveKit or mesh is decided before entering the room, so neither this
        // tab nor anyone else starts meshing with a seat about to be in
        // LiveKit. The identity carries the hub connection, so without one
        // there would be nothing to match the media to.
        const grant = connectionId ? await sfuGrant(nextChannelId, connectionId) : null;
        if (attempt !== joinSeqRef.current) {
          chain.stop();
          return;
        }
        // No LiveKit right now, but the room is too big to mesh into: take a
        // LiveKit seat anyway and keep trying, rather than have everyone call us.
        const awaitSfu =
          grant === null && meshFallbackBlocked(rooms[nextChannelId] || [], connectionId);
        sfuModeRef.current = grant !== null || awaitSfu;
        setSfuMode(grant !== null || awaitSfu);
        micChainRef.current = chain;
        // Peers get the processed track; the raw capture stays inside the chain.
        localStreamRef.current = chain.stream;
        // A stage opens you in the audience, and a mute or deafen you set
        // yourself stays set. The central mic gate further down keys off this
        // state, so setting it here is what actually keeps the microphone closed
        // rather than merely showing a muted icon.
        const startDeafened = selfDeafenedRef.current;
        const selfOrStageMuted = options?.startMuted === true || selfMutedRef.current || startDeafened;
        const startMuted = selfOrStageMuted || forcedMuteRef.current;
        setMuted(startMuted);
        setDeafened(startDeafened);
        // Undeafening gives the mic back only if deafening is all that closed it.
        mutedByDeafenRef.current = startDeafened && !selfMutedRef.current && options?.startMuted !== true;
        // Set the ref before announcing the join. React updates it on the next
        // render, which can lose a race with the first offer coming back.
        channelIdRef.current = nextChannelId;
        setChannelId(nextChannelId);
        // Record which connection id we announced with. If the send fails (the
        // socket is briefly down) the ref stays unset, and the re-announce
        // effect below fires the join again once a connection id exists.
        if (send({ t: "voice-join", channelId: nextChannelId, sfu: grant || awaitSfu ? true : undefined })) {
          announcedConnectionRef.current = connectionId;
        }
        if (grant) void connectSfu(grant);
        else if (awaitSfu) {
          setError("Could not reach the voice server. Retrying…");
          window.clearTimeout(sfuRetryTimerRef.current);
          sfuRetryTimerRef.current = window.setTimeout(() => retrySfuRef.current(), SFU_RETRY_MS);
        }
        // Tell the room about the opening mute, or it would list this seat as
        // "on stage" until the user touched a control. A server mute alone is
        // not announced: the hub already lists a server-muted seat as muted,
        // and announcing it would leave the seat muted once the mute is lifted.
        if (selfOrStageMuted) send({ t: "voice-state", muted: true, ...(startDeafened ? { deafened: true } : {}) });
        playUserJoinSound();
      } catch {
        setError(
          "Microphone access was blocked. Allow it in your browser settings to join voice.",
        );
      }
    },
    [connectionId, connectSfu, leave, openMicChain, rooms, send, takeIce],
  );

  /** Seamlessly migrate to another voice server region without leaving the room. */
  const switchRegion = useCallback(
    async (targetRegion?: "nl" | "de") => {
      const room = channelIdRef.current;
      if (!room || !connectionId || !sfuModeRef.current) return;
      const grant = await sfuGrant(room, connectionId, targetRegion);
      if (!grant) {
        setError("Could not switch voice server. The server was unreachable.");
        return;
      }
      setError("");
      await connectSfu(grant);
    },
    [connectionId, connectSfu],
  );

  /** Applied when someone server-mutes or unmutes you: stops or restores the microphone. */
  const setForcedMute = useCallback((next: boolean) => {
    forcedMuteRef.current = next;
    setForcedMuteState(next);
    const mine = channelIdRef.current
      ? (roomsRef.current[channelIdRef.current] || []).find(
          (person) => person.connectionId === connectionId,
        )
      : undefined;
    const nextMuted = mutedAfterForcedMute({
      forcedMute: next,
      selfMuted: selfMutedRef.current,
      deafened: deafenedRef.current,
      speakAllowed: mine?.speakAllowed,
    });
    mutedRef.current = nextMuted;
    setMuted(nextMuted);
    const on = micOpen({ forcedMute: next, whispering: whisperRouted !== null, pushToTalk, pttHeld, muted: nextMuted });
    micGateRef.current = on;
    micTracks().forEach((track) => {
      track.enabled = on;
    });
    void sfuRef.current?.setMicMuted(!on);
    if (!next && channelIdRef.current) {
      send({ t: "voice-state", muted: nextMuted });
    }
  }, [connectionId, micTracks, pttHeld, pushToTalk, send, whisperRouted]);

  const toggleMute = useCallback(() => {
    if (forcedMute) return;
    const next = !muted;
    micTracks().forEach((track) => {
      track.enabled = !next;
    });
    setMuted(next);
    selfMutedRef.current = next;
    saveSelfMute(next);
    if (next) {
      playMuteSound();
    } else {
      playUnmuteSound();
    }
    // When unmuting while deafened, also undeafen (matching Discord behavior)
    if (!next && deafened) {
      setDeafened(false);
      selfDeafenedRef.current = false;
      saveSelfDeafen(false);
      playUndeafenSound();
      // Taking the floor answers your own request, so the hand comes down.
      setHandRaised(false);
      send({ t: "voice-state", muted: false, deafened: false, handRaised: false });
    } else {
      if (!next) setHandRaised(false);
      send({ t: "voice-state", muted: next, ...(next ? {} : { handRaised: false }) });
    }
  }, [forcedMute, muted, deafened, handRaised, send, micTracks]);

  /**
   * Raise or lower this tab's hand in a stage room.
   *
   * Deliberately refuses while unmuted: if the mic is already live you have the
   * floor, so there is nothing to ask for, and a raised hand next to a speaking
   * person reads as a bug.
   */
  const toggleHand = useCallback(() => {
    if (!channelId || forcedMute) return;
    if (!handRaised && !muted && !deafened) return;
    const next = !handRaised;
    setHandRaised(next);
    send({ t: "voice-state", handRaised: next });
  }, [channelId, forcedMute, handRaised, muted, deafened, send]);

  /**
   * Move a stage seat on or off the stage.
   *
   * The hub re-checks the caller's permission, so a client that calls this
   * without MUTE_MEMBERS is ignored rather than obeyed.
   */
  const setStageSpeaker = useCallback(
    (targetConnectionId: string, allowed: boolean) => {
      send({ t: "stage-speaker", connectionId: targetConnectionId, allowed });
    },
    [send],
  );

  /** Set when deafening is what muted the mic, so undeafening can open it again. */
  const mutedByDeafenRef = useRef(false);
  const toggleDeafen = useCallback(() => {
    const next = !deafened;
    setDeafened(next);
    selfDeafenedRef.current = next;
    saveSelfDeafen(next);
    if (next) {
      playDeafenSound();
    } else {
      playUndeafenSound();
    }
    // Deafening also mutes you, and undeafening gives the mic back when
    // deafening is what took it, the way Discord does it. The mic gate effect
    // turns the track back on from `muted`.
    if (next) {
      mutedByDeafenRef.current = !muted;
      if (!muted) {
        micTracks().forEach((track) => {
          track.enabled = false;
        });
        setMuted(true);
      }
      send({ t: "voice-state", deafened: true, muted: true });
      return;
    }
    const reopen = mutedByDeafenRef.current && muted && !forcedMute;
    mutedByDeafenRef.current = false;
    if (reopen) {
      setMuted(false);
      setHandRaised(false);
      send({ t: "voice-state", deafened: false, muted: false, handRaised: false });
      return;
    }
    send({ t: "voice-state", deafened: false, muted });
  }, [deafened, muted, forcedMute, send, micTracks]);

  /**
   * The Settings mic check: deafen (and so mute) while you listen to yourself,
   * then put back exactly what was there. Toggling deafen off leaves you muted,
   * so a plain toggle there and back would not restore an open mic.
   */
  const micTestHeld = useRef<{ muted: boolean } | null>(null);
  const holdForMicTest = useCallback((active: boolean) => {
    if (active) {
      if (micTestHeld.current || deafenedRef.current) return;
      micTestHeld.current = { muted };
      setDeafened(true);
      setMuted(true);
      send({ t: "voice-state", deafened: true, muted: true });
      return;
    }
    const held = micTestHeld.current;
    if (!held) return;
    micTestHeld.current = null;
    const stayMuted = held.muted || forcedMute;
    setDeafened(false);
    setMuted(stayMuted);
    send({ t: "voice-state", deafened: false, muted: stayMuted });
  }, [muted, forcedMute, send]);

  const setMuteKey = useCallback((combo: string) => {
    setMuteKeyState(combo);
    window.localStorage.setItem("huddle-mute-key", combo);
  }, []);
  const setDeafenKey = useCallback((combo: string) => {
    setDeafenKeyState(combo);
    window.localStorage.setItem("huddle-deafen-key", combo);
  }, []);

  /**
   * Mute and deafen shortcuts. They only apply while you are in a room, and
   * never while you are typing, so a single-key combo cannot fire mid-message.
   * On the desktop app the global accelerator is swallowed by Electron before
   * it reaches here, so the two cannot both fire for one press.
   */
  useEffect(() => {
    if (!channelId) return;
    const onKey = (event: KeyboardEvent) => {
      if (isTypingTarget(event.target)) return;
      if (muteKey && matchesCombo(event, muteKey)) {
        event.preventDefault();
        toggleMute();
        return;
      }
      if (deafenKey && matchesCombo(event, deafenKey)) {
        event.preventDefault();
        toggleDeafen();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [channelId, muteKey, deafenKey, toggleMute, toggleDeafen]);

  useEffect(() => () => {
    void sfuRef.current?.leave();
    sfuRef.current = null;
    localStreamRef.current?.getTracks().forEach((track) => track.stop());
    screenStreamRef.current?.getTracks().forEach((track) => track.stop());
    screenAudioRef.current?.stop();
    screenPreviewStopRef.current?.();
    screenPreviewStopRef.current = null;
    cameraStreamRef.current?.getTracks().forEach((track) => track.stop());
    for (const peer of peersRef.current.values()) peer.close();
    peersRef.current.clear();
    qos.destroy();
    void audioContextRef.current?.close();
  }, [qos]);

  return {
    important,
    toggleImportant,
    prioritySpeaker,
    priorityAllowed,
    togglePrioritySpeaker,
    tableSeatOrder,
    tableSeatPans,
    setTableSeatPans,
    tableWidth,
    setTableWidth,
    headTracking,
    setHeadTracking,
    headTrackingOffered,
    airpodsOffered,
    headTrackingSource,
    setHeadTrackingSource,
    spatialOutput,
    setSpatialOutput,
    headTrackingStatus,
    onHeadTracking,
    recenterHead,
    tableMode,
    setTableMode,
    tableHostId,
    setTableHostId,
    channelId,
    muted,
    forcedMute,
    setForcedMute,
    deafened,
    /** Stage rooms only: this tab wants the floor. */
    handRaised,
    toggleHand,
    /** Videos this tab chose not to receive, by connection id. */
    hiddenVideo,
    setVideoHidden,
    /** Stage rooms: move a seat on or off the stage. Moderator-only, rechecked by the hub. */
    setStageSpeaker,
    speakingStore,
    remoteStreams: allRemoteStreams,
    /** This seat's media goes through the LiveKit server rather than the mesh. */
    sfuMode,
    peerStates,
    screenSharing,
    streamViewers: effectiveStreamWatchers,
    signalStreamWatch,
    latency,
    isSfu: sfuMode,
    /** Active LiveKit SFU server region ("nl" or "de"), or null if meshed. */
    voiceRegion,
    /** Seamlessly switch between voice server regions without leaving the room. */
    switchRegion,
    screenShareAudio,
    setScreenShareAudio,
    hasScreenAudio,
    screenAudioMuted,
    toggleScreenAudio,
    screenQuality,
    setScreenQuality,
    screenFilm,
    setScreenFilm,
    startScreenShare,
    stopScreenShare,
    cameraOn,
    cameraBackground,
    setCameraBackground,
    cameraBlurAmount,
    setCameraBlurAmount,
    cameraBackgroundImage,
    setCameraBackgroundImage,
    startCamera,
    stopCamera,
    switchMicrophone,
    activeMicrophone,
    micSettings,
    setMicSettings,
    setTuneKey,
    setRoomKaraoke,
    audibleSongs,
    setTuneSong,
    setTuneClock,
    karaokeLead,
    subscribeMicTelemetry,
    localVideos,
    error,
    setError,
    /** What the relay check found, and a way to ask again. */
    relay,
    recheckRelay: checkRelay,
    join,
    leave,
    toggleMute,
    toggleDeafen,
    holdForMicTest,
    handleSignal,
    pushToTalk,
    pttKey,
    pttHeld,
    muteKey,
    deafenKey,
    setMuteKey,
    setDeafenKey,
    setPushToTalk,
    setPttKey,
    pttPress,
    pttRelease,
    /** Whisper: hold to send the mic to one seat only (see lib/whisper.ts). */
    whisperKey,
    setWhisperKey,
    whisperTarget,
    whisperHeld,
    /** The seats the audio is confirmed restricted to, while whispering. */
    whisperRouted,
    /** Seats whispering to this tab right now, by connection id. */
    whisperedBy,
    /** The seats taps left whispering, until `whisperStop`. */
    whisperLatched,
    whisperStart,
    whisperEnd,
    whisperLatch,
    whisperStop,
    handleWhisper,
    /** /say: speaks synthesized audio into the call as this seat. */
    speakIntoCall,
    /** Cuts off this seat's /say mid-sentence (an admin's /ttsstop). */
    stopSpeaking,
    /** Whether another /say fits in the queue (checked before spending CPU on it). */
    canSpeak: () => {
      const out = ttsOutRef.current;
      return !out || out.endsAt - out.context.currentTime <= SAY_MAX_BACKLOG_SECONDS;
    },
  };
}

/** Everything useVoice hands back; the shell's panels take it as their `voice` prop. */
export type VoiceApi = ReturnType<typeof useVoice>;
