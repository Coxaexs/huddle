"use client";

import type { ScreenShareQuality } from "../hooks/use-voice";
import { whisperPermissions } from "@/lib/whisper";
import {
  CriticalTimers,
  Room,
  RoomEvent,
  Track,
  VideoPreset,
  DisconnectReason,
  setLogLevel,
  type LocalTrackPublication,
  type RemoteParticipant,
  type RemoteTrack,
  type RemoteTrackPublication,
  type TrackPublishOptions,
  VideoQuality,
} from "livekit-client";
import { keepCallTimersAwake } from "./worker-timers";

// Silence verbose LiveKit websocket connection and signaling logs in console by default
try {
  setLogLevel("warn");
} catch {
  // ignore
}

/**
 * Voice through the LiveKit media server.
 *
 * The mesh makes every person upload one copy of everything per listener, which
 * is what caps a room at about eight and a screen share at a handful of
 * viewers. Here each person uploads once and the server fans it out. This file
 * only moves media; who is in the room, muted, sharing and so on still comes
 * from the hub, exactly as it does for the mesh.
 */

/**
 * "tts": text-to-speech said into the call (/say), separate from the mic.
 * "karaoke": a karaoke lead's song, lined up with their voice (see useVoice).
 */
export type SfuStreamKind = "voice" | "camera" | "screen" | "tts" | "karaoke";

export interface SfuRemoteStream {
  /** The hub connection id this media belongs to, as the identity claims it. */
  connectionId: string;
  /** The authenticated user behind the identity, to check against the roster. */
  userId: string;
  kind: SfuStreamKind;
  stream: MediaStream;
}

export type SfuPublishKind = "mic" | "camera" | "screen" | "screen-audio" | "tts" | "karaoke";

/** Track name that marks a published track as text-to-speech. */
const TTS_TRACK_NAME = "tts";
const KARAOKE_TRACK_NAME = "karaoke";
/** Longest a leave waits for the room to disconnect before giving up on it. */
const SFU_LEAVE_TIMEOUT_MS = 3000;

/** The token route's identity: `<userId>|<connectionId>`, user half server-set. */
export function parseSfuIdentity(identity: string): { userId: string; connectionId: string } | null {
  const bar = identity.lastIndexOf("|");
  if (bar <= 0 || bar === identity.length - 1) return null;
  return { userId: identity.slice(0, bar), connectionId: identity.slice(bar + 1) };
}

function kindOf(source: Track.Source, trackName = ""): SfuStreamKind | null {
  switch (source) {
    case Track.Source.Microphone:
      return "voice";
    case Track.Source.Camera:
      return "camera";
    case Track.Source.ScreenShare:
    case Track.Source.ScreenShareAudio:
      return "screen";
    default:
      return trackName === TTS_TRACK_NAME ? "tts" : trackName === KARAOKE_TRACK_NAME ? "karaoke" : null;
  }
}

/** Upload ceiling at 30 fps for each screen share height. */
const SCREEN_BITRATE_30FPS: Record<number, number> = {
  480: 1_000_000,
  720: 2_000_000,
  900: 3_000_000,
  1080: 4_000_000,
};
/** Fewer frames need fewer bits, though not proportionally fewer. */
const SCREEN_FPS_FACTOR: Record<number, number> = { 15: 0.6, 24: 0.85, 30: 1, 60: 1.5 };

/**
 * Upload ceilings for a screen share. The sender pays for the top layer plus a
 * small one; the server hands the small one to anyone whose link cannot take
 * the full picture, so one slow viewer no longer drags the sharer down.
 */
export function screenEncoding(quality: ScreenShareQuality, film: boolean) {
  const [height, fps] = quality.split("p").map(Number);
  const maxBitrate = Math.round(SCREEN_BITRATE_30FPS[height] * SCREEN_FPS_FACTOR[fps]);
  const [lowWidth, lowHeight, lowBitrate] =
    height >= 1080 ? [1280, 720, 1_000_000] : height >= 900 ? [960, 540, 700_000] : height >= 720 ? [640, 360, 400_000] : [640, 360, 300_000];
  // Film keeps the frame rate on the small layer too: a slow viewer gets a
  // softer picture, not a choppy one. A desktop can drop frames there instead.
  const lowFps = film ? fps : Math.min(fps, fps >= 60 ? 30 : 15);
  return {
    maxBitrate,
    maxFramerate: fps,
    low: new VideoPreset(lowWidth, lowHeight, Math.min(lowBitrate, maxBitrate), lowFps),
  };
}

export interface SfuHandlers {
  /** The full set of remote streams, whenever it changes. */
  onStreams: (streams: SfuRemoteStream[]) => void;
  /** A remote microphone arrived: for the speaking meter and jitter tuning. */
  onVoice: (connectionId: string, stream: MediaStream, kind: "voice" | "tts" | "karaoke") => void;
  /** The connection is gone for good — not a reconnect, not our own leave. */
  onLost: () => void;
  /** Whether this tab asked not to receive someone's camera or screen. */
  isHidden: (connectionId: string, kind: "camera" | "screen") => boolean;
  /** Whether the active user is a developer who should see verbose LiveKit logs. */
  isDev?: boolean;
}

export class SfuVoice {
  readonly room: Room;
  private readonly tracks = new Map<string, MediaStreamTrack[]>();
  private readonly streams = new Map<string, SfuRemoteStream>();
  private leaving = false;
  /** Identities our microphone is currently restricted to, while whispering. */
  private whispering: string[] | null = null;
  /**
   * Handed to LiveKit as is: it keeps this object and reads it again on every
   * resume and reconnect, so new relay logins put here are used from then on.
   */
  private readonly rtcConfig: RTCConfiguration = {};

  constructor(private readonly handlers: SfuHandlers) {
    try {
      setLogLevel(handlers.isDev ? "info" : "warn");
    } catch {
      // ignore
    }
    // The call's heartbeat keeps time in a worker, so a background tab's
    // slowed-down timers cannot make LiveKit drop and reconnect the call.
    keepCallTimersAwake(CriticalTimers);
    this.room = new Room({
      // Adaptive stream watches elements LiveKit attached itself; ours are
      // plain <video>/<audio> fed a MediaStream, so it would see nothing on
      // screen and pause every video. Dynacast is the sender-side half and
      // works on its own: layers nobody receives are not encoded at all.
      adaptiveStream: false,
      dynacast: true,
      // The hook owns every track — the mic chain, the screen capture — and
      // stops them itself. LiveKit stopping them would kill the microphone.
      stopLocalTrackOnUnpublish: false,
      disconnectOnPageLeave: true,
    });
    const room = this.room;
    room.on(RoomEvent.TrackSubscribed, (track, publication, participant) =>
      this.added(track, publication, participant));
    room.on(RoomEvent.TrackUnsubscribed, (track, publication, participant) =>
      this.removed(track, publication, participant));
    room.on(RoomEvent.ParticipantDisconnected, (participant) => this.forget(participant.identity));
    // Someone joining mid-whisper must not be handed the microphone.
    room.on(RoomEvent.ParticipantConnected, () => this.applyWhisper());
    room.on(RoomEvent.Disconnected, (reason) => {
      this.tracks.clear();
      this.streams.clear();
      this.handlers.onStreams([]);
      if (!this.leaving && reason !== DisconnectReason.CLIENT_INITIATED) this.handlers.onLost();
    });
  }

  async connect(url: string, token: string, iceServers: RTCIceServer[]): Promise<void> {
    this.rtcConfig.iceServers = iceServers;
    await this.room.connect(url, token, {
      autoSubscribe: true,
      // Our TURN relay, for networks that block LiveKit's own ports. The
      // server sends none of its own, so this replaces nothing.
      rtcConfig: this.rtcConfig,
    });
  }

  /** Fresh relay logins (minted ones run out); LiveKit uses them from its next resume. */
  setIceServers(iceServers: RTCIceServer[]): void {
    this.rtcConfig.iceServers = iceServers;
  }

  /** Puts one of our tracks in the room. */
  async publish(
    track: MediaStreamTrack,
    kind: SfuPublishKind,
    options: { bitrate?: number; red?: boolean; screen?: ScreenShareQuality; film?: boolean } = {},
  ): Promise<void> {
    const enabled = track.enabled;
    let publish: TrackPublishOptions;
    if (kind === "mic") {
      publish = {
        source: Track.Source.Microphone,
        // Same reasoning as the mesh: no DTX, and redundant packets so a lost
        // one is rebuilt instead of heard. Above 192 kbps two copies no longer
        // fit in a packet, so those rates go out without (see sfuMicPlan).
        dtx: false,
        red: options.red ?? true,
        audioPreset: { maxBitrate: options.bitrate ?? 64_000, priority: "high" },
        stopMicTrackOnMute: false,
      };
    } else if (kind === "karaoke") {
      // Music: no DTX and no redundancy to spend on it, but a music bitrate.
      publish = {
        source: Track.Source.Unknown,
        name: KARAOKE_TRACK_NAME,
        dtx: false,
        red: false,
        audioPreset: { maxBitrate: 128_000 },
      };
    } else if (kind === "tts") {
      publish = {
        source: Track.Source.Unknown,
        name: TTS_TRACK_NAME,
        dtx: false,
        red: true,
        audioPreset: { maxBitrate: 48_000 },
      };
    } else if (kind === "screen-audio") {
      publish = {
        source: Track.Source.ScreenShareAudio,
        dtx: false,
        red: false,
        audioPreset: { maxBitrate: options.bitrate ?? 128_000 },
      };
    } else if (kind === "screen") {
      const profile = screenEncoding(options.screen ?? "1080p30", options.film ?? false);
      publish = {
        source: Track.Source.ScreenShare,
        screenShareEncoding: { maxBitrate: profile.maxBitrate, maxFramerate: profile.maxFramerate },
        screenShareSimulcastLayers: [profile.low],
        simulcast: true,
        // A film has to stay smooth, so it gives up resolution first; a desktop
        // has to stay legible, so it gives up frames first.
        degradationPreference: options.film ? "maintain-framerate" : "maintain-resolution",
      };
    } else {
      publish = { source: Track.Source.Camera, simulcast: true };
    }
    await this.room.localParticipant.publishTrack(track, publish);
    // LiveKit syncs `enabled` to its own idea of mute; ours is the mic gate.
    track.enabled = enabled;
  }

  async unpublish(tracks: MediaStreamTrack[]): Promise<void> {
    for (const track of tracks) {
      const publication = this.published(track);
      if (publication?.track) {
        await this.room.localParticipant.unpublishTrack(publication.track, false).catch(() => undefined);
      }
    }
  }

  /**
   * Resolves true once LiveKit lets this connection publish, false if it still
   * may not after `timeoutMs`. Permission restored by the server arrives over
   * the signal channel, a moment after the request that asked for it returns.
   */
  whenMayPublish(timeoutMs: number): Promise<boolean> {
    const allowed = () => this.room.localParticipant.permissions?.canPublish === true;
    if (allowed()) return Promise.resolve(true);
    return new Promise((resolve) => {
      const done = (result: boolean) => {
        clearTimeout(timer);
        this.room.off(RoomEvent.ParticipantPermissionsChanged, check);
        resolve(result);
      };
      const check = () => {
        if (allowed()) done(true);
      };
      const timer = setTimeout(() => done(allowed()), timeoutMs);
      this.room.on(RoomEvent.ParticipantPermissionsChanged, check);
    });
  }

  /** Swaps a published track in place, the way RTCRtpSender.replaceTrack does. */
  async replace(from: MediaStreamTrack, to: MediaStreamTrack): Promise<void> {
    const publication = this.published(from);
    if (!publication?.track) return;
    const enabled = to.enabled;
    await publication.track.replaceTrack(to, { userProvidedTrack: true }).catch(() => undefined);
    // replaceTrack re-enables the track; a muted mic has to stay muted.
    to.enabled = enabled;
  }

  /**
   * Mirrors the mic gate into LiveKit. A disabled track still sends silence,
   * and without this the server would forward every muted mic in the room to
   * everyone else — in a big room, most of the work it does.
   */
  async setMicMuted(muted: boolean): Promise<void> {
    const track = this.room.localParticipant.getTrackPublication(Track.Source.Microphone)?.track;
    if (!track) return;
    track.mediaStreamTrack.enabled = !muted;
    if (track.isMuted === muted) return;
    await (muted ? track.mute() : track.unmute()).catch(() => undefined);
    track.mediaStreamTrack.enabled = !muted;
  }

  /**
   * Restricts our microphone to these seats (or lifts the restriction with null).
   *
   * The server enforces it: anyone else is never sent the track, so nothing a
   * modified client does could overhear. Returns whether the targets are here
   * and the restriction is in place; the caller opens the mic only after that.
   */
  whisper(connectionIds: readonly string[] | null): boolean {
    if (connectionIds === null) {
      this.whispering = null;
      this.room.localParticipant.setTrackSubscriptionPermissions(true);
      return true;
    }
    const wanted = new Set(connectionIds);
    const targets = [...this.room.remoteParticipants.values()].filter((participant) =>
      wanted.has(parseSfuIdentity(participant.identity)?.connectionId ?? ""),
    );
    if (targets.length !== wanted.size || !this.room.localParticipant.getTrackPublication(Track.Source.Microphone)?.trackSid) return false;
    this.whispering = targets.map((participant) => participant.identity);
    this.applyWhisper();
    return true;
  }

  private applyWhisper(): void {
    if (!this.whispering) return;
    const local = this.room.localParticipant;
    const micSid = local.getTrackPublication(Track.Source.Microphone)?.trackSid ?? "";
    local.setTrackSubscriptionPermissions(
      false,
      whisperPermissions(
        [...this.room.remoteParticipants.values()].map((participant) => participant.identity),
        this.whispering,
        [...local.trackPublications.values()].map((publication) => publication.trackSid),
        micSid,
      ),
    );
  }

  /**
   * Publishes the microphone again with other options. Redundancy is fixed
   * when a track is published, so this is the only way to change it; the
   * room hears a short gap. Returns false when there is nothing to republish,
   * or mid-whisper, when the microphone must not change hands.
   */
  async republishMic(options: { bitrate: number; red: boolean }): Promise<boolean> {
    const local = this.room.localParticipant.getTrackPublication(Track.Source.Microphone)?.track;
    if (!local || this.whispering) return false;
    const track = local.mediaStreamTrack;
    const muted = local.isMuted;
    await this.room.localParticipant.unpublishTrack(local, false);
    // The old one is gone by now, so a refusal here must not be the end of it.
    for (let attempt = 0; ; attempt += 1) {
      try {
        await this.publish(track, "mic", options);
        break;
      } catch (error) {
        if (attempt >= 2) throw error;
        await new Promise((resolve) => setTimeout(resolve, 300));
      }
    }
    await this.setMicMuted(muted);
    return true;
  }

  /** The RTCRtpSender carrying our microphone, for live bitrate changes. */
  micSender(): RTCRtpSender | undefined {
    return this.room.localParticipant.getTrackPublication(Track.Source.Microphone)?.track?.sender;
  }

  /** WebRTC stats for our connections to the server, for the ping readout. */
  async stats(): Promise<RTCStatsReport[]> {
    const manager = this.room.engine.pcManager;
    if (!manager) return [];
    const reports = await Promise.all(
      [manager.publisher, manager.subscriber].map((transport) =>
        transport?.getStats()?.catch(() => undefined)),
    );
    return reports.filter((report): report is RTCStatsReport => !!report);
  }

  /**
   * Stops (or resumes) the server forwarding someone's camera or screen to
   * us. The subscription stays, so the tile and its "show" button stay too.
   */
  setHidden(connectionId: string, kind: "camera" | "screen", hidden: boolean): void {
    for (const participant of this.room.remoteParticipants.values()) {
      if (parseSfuIdentity(participant.identity)?.connectionId !== connectionId) continue;
      for (const publication of participant.trackPublications.values()) {
        // A hidden screen share is silenced too, as it is in the mesh.
        if (kindOf(publication.source, publication.trackName) !== kind) continue;
        publication.setEnabled(!hidden);
      }
    }
  }

  async leave(): Promise<void> {
    this.leaving = true;
    // Bounded: a rejoin waits for this, and a disconnect that never settles
    // (dead socket, stalled server) must not keep the new connection from starting.
    let timer: ReturnType<typeof setTimeout> | undefined;
    await Promise.race([
      this.room.disconnect(false).catch(() => undefined),
      new Promise<void>((resolve) => {
        timer = setTimeout(resolve, SFU_LEAVE_TIMEOUT_MS);
      }),
    ]);
    clearTimeout(timer);
  }

  private published(track: MediaStreamTrack): LocalTrackPublication | undefined {
    for (const publication of this.room.localParticipant.trackPublications.values()) {
      if (publication.track?.mediaStreamTrack === track) return publication;
    }
    return undefined;
  }

  private key(identity: string, kind: SfuStreamKind): string {
    return `${identity}\n${kind}`;
  }

  private added(track: RemoteTrack, publication: RemoteTrackPublication, participant: RemoteParticipant) {
    const kind = kindOf(publication.source, publication.trackName);
    const who = parseSfuIdentity(participant.identity);
    if (!kind || !who) return;
    if ((kind === "camera" || kind === "screen") && this.handlers.isHidden(who.connectionId, kind)) {
      publication.setEnabled(false);
    } else if (kind === "camera" && this.room.localParticipant.identity.startsWith("recorder|")) {
      // The session recorder keeps every camera as a file: ask for the top
      // simulcast layer (left alone it got the 240x180 one, often frozen green).
      publication.setVideoQuality(VideoQuality.HIGH);
    }
    const key = this.key(participant.identity, kind);
    const list = this.tracks.get(key) ?? [];
    if (!list.includes(track.mediaStreamTrack)) list.push(track.mediaStreamTrack);
    this.tracks.set(key, list);
    const stream = this.rebuild(key, who, kind);
    if ((kind === "voice" || kind === "tts" || kind === "karaoke") && stream) this.handlers.onVoice(who.connectionId, stream, kind);
    this.emit();
  }

  private removed(track: RemoteTrack, publication: RemoteTrackPublication, participant: RemoteParticipant) {
    const kind = kindOf(publication.source, publication.trackName);
    const who = parseSfuIdentity(participant.identity);
    if (!kind || !who) return;
    const key = this.key(participant.identity, kind);
    this.tracks.set(key, (this.tracks.get(key) ?? []).filter((entry) => entry !== track.mediaStreamTrack));
    this.rebuild(key, who, kind);
    this.emit();
  }

  private forget(identity: string) {
    for (const key of [...this.tracks.keys()]) {
      if (key.startsWith(`${identity}\n`)) {
        this.tracks.delete(key);
        this.streams.delete(key);
      }
    }
    this.emit();
  }

  /**
   * A fresh MediaStream per change, not tracks added to the old one: the UI
   * keys off the object and would not notice a screen share's audio arriving
   * after its video.
   */
  private rebuild(
    key: string,
    who: { userId: string; connectionId: string },
    kind: SfuStreamKind,
  ): MediaStream | null {
    const tracks = this.tracks.get(key) ?? [];
    if (!tracks.length) {
      this.tracks.delete(key);
      this.streams.delete(key);
      return null;
    }
    const stream = new MediaStream(tracks);
    this.streams.set(key, { ...who, kind, stream });
    return stream;
  }

  private emit() {
    this.handlers.onStreams([...this.streams.values()]);
  }
}
