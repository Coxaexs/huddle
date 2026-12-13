"use client";

import { useSpeaking } from "@/app/lib/speaking-store";
import { useEffect, useMemo, useRef, useState } from "react";
import type { Battlemap, MapStroke, MapToken } from "@/lib/battlemap";
import type {
  CharacterPresentation,
  CharacterReveal,
  DiceRollEvent,
  RecordingState,
  VoiceParticipant,
} from "@/lib/protocol";
import { useHub } from "@/app/hooks/use-hub";
import { useVoice } from "@/app/hooks/use-voice";
import type { DiceOverlay } from "./dice-overlay";
import { drawFrame } from "./studio-draw";
import {
  applyMapPayload,
  TIMELINE_VERSION,
  type TimelineEntry,
  type TimelinePerson,
  type UntimedEntry,
} from "@/lib/recording-timeline";

declare global {
  interface Window {
    huddleRecorderControl?: (
      action: string,
      state?: RecordingState,
    ) => Promise<void>;
    huddleRecorderReady?: boolean;
  }
}

interface RecorderConfig {
  state: RecordingState;
  serviceUrl: string;
}

/** Dedicated capture surface. It deliberately contains none of Huddle's UI. */
export function ProductionStudio() {
  const [config, setConfig] = useState<RecorderConfig | null>(null);
  const configRef = useRef<RecorderConfig | null>(null);
  configRef.current = config;
  const [fatal, setFatal] = useState("");
  const [presentations, setPresentations] = useState<CharacterPresentation[]>([]);
  const [battlemap, setBattlemap] = useState<Battlemap | null>(null);
  const [reveal, setReveal] = useState<CharacterReveal | null>(null);
  const [activeSpeakerId, setActiveSpeakerId] = useState<string | null>(null);
  const [captureStatus, setCaptureStatus] = useState<
    "inactive" | "recording" | "paused"
  >("inactive");
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const signalRef = useRef<(from: string, data: unknown) => void>(() => {});
  const recorderRef = useRef<MediaRecorder | null>(null);
  const stemRecordersRef = useRef(new Map<string, MediaRecorder>());
  const stemSequencesRef = useRef(new Map<string, number>());
  const stemUploadsRef = useRef(new Set<Promise<unknown>>());
  const joiningRef = useRef(false);
  const audioRef = useRef<{
    context: AudioContext;
    destination: MediaStreamAudioDestinationNode;
    sources: Map<string, MediaStreamAudioSourceNode>;
    /** Muted players that keep each remote stream flowing (see the mix below). */
    players: Map<string, HTMLAudioElement>;
  } | null>(null);
  const pendingUploads = useRef(new Set<Promise<unknown>>());
  const sequence = useRef(0);
  const diceOverlayRef = useRef<DiceOverlay | null>(null);
  const imageCacheRef = useRef(new Map<string, HTMLImageElement>());
  const revealTimerRef = useRef<number | null>(null);
  const lastAutomaticDecisionRef = useRef("");
  const transitionRef = useRef({ key: "", startedAt: 0 });
  // The session as data (lib/recording-timeline.ts), so its video can be made
  // again afterwards with other shots. Times are recording time: the video's clock.
  const timelineRef = useRef({
    pending: [] as TimelineEntry[],
    activeMs: 0,
    since: null as number | null,
    live: false,
    people: "",
    speaking: new Set<string>(),
  });
  const presentationsRef = useRef<CharacterPresentation[]>([]);
  const battlemapRef = useRef<Battlemap | null>(null);
  const recordingClock = () => {
    const tl = timelineRef.current;
    return Math.round(tl.activeMs + (tl.since == null ? 0 : performance.now() - tl.since));
  };
  const record = (entry: UntimedEntry) => {
    const tl = timelineRef.current;
    if (!tl.live) return;
    tl.pending.push({ ...entry, t: recordingClock() } as TimelineEntry);
  };
  const flushTimeline = async () => {
    const tl = timelineRef.current;
    const service = configRef.current?.serviceUrl;
    const id = configRef.current?.state.id;
    if (!tl.pending.length || !service || !id) return;
    const batch = tl.pending.splice(0, tl.pending.length);
    try {
      const response = await fetch(
        `${service.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(id)}/timeline`,
        { method: "POST", headers: { "Content-Type": "text/plain" }, body: batch.map((entry) => JSON.stringify(entry)).join("\n") },
      );
      if (!response.ok) throw new Error(String(response.status));
    } catch {
      tl.pending.unshift(...batch);
    }
  };

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const serviceUrl = params.get("service") || "";
    const match = window.location.pathname.match(/\/recorder\/([^/]+)/);
    const sessionId = match?.[1] || "";
    if (!serviceUrl || !sessionId) {
      setFatal("Recorder configuration is missing.");
      return;
    }
    fetch(
      `${serviceUrl.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(sessionId)}`,
    )
      .then(async (response) => {
        if (!response.ok) {
          throw new Error(`Recorder configuration failed (${response.status}).`);
        }
        return (await response.json()) as { state: RecordingState };
      })
      .then((data) => setConfig({ state: data.state, serviceUrl }))
      .catch((error) =>
        setFatal(
          error instanceof Error ? error.message : "Recorder unavailable.",
        ),
      );
  }, []);

  useEffect(() => {
    if (!config) return;
    const base = window.location.origin;
    const query = `sessionId=${encodeURIComponent(config.state.id)}`;
    void Promise.all([
      fetch(`${base}/hangout/api/recordings/presentation?${query}`).then(
        async (response) =>
          response.ok
            ? ((await response.json()) as {
                presentations: CharacterPresentation[];
              })
            : { presentations: [] },
      ),
      fetch(`${base}/hangout/api/recordings/production?${query}`).then(
        async (response) =>
          response.ok
            ? ((await response.json()) as { battlemap: Battlemap | null })
            : { battlemap: null },
      ),
    ]).then(([characters, production]) => {
      setPresentations(characters.presentations || []);
      setBattlemap(production.battlemap || null);
    });
  }, [config?.state.id]);

  const hub = useHub(Boolean(config), {
    onSignal: (from, data) => signalRef.current(from, data),
    onBattlemap: (channelId, payload) => {
      if (channelId !== config?.state.channelId) return;
      record({ k: "map", payload: payload as Record<string, unknown> });
      setBattlemap((current) => applyMapPayload(current, payload as Record<string, unknown>));
    },
    onDiceRoll: (channelId, roll: DiceRollEvent) => {
      if (channelId !== config?.state.channelId) return;
      record({ k: "dice", roll });
      void import("./dice-overlay").then(({ createDiceOverlay }) => {
        const canvas = canvasRef.current;
        if (!canvas) return;
        if (!diceOverlayRef.current) {
          diceOverlayRef.current = createDiceOverlay(canvas.width, canvas.height);
        }
        diceOverlayRef.current.play(roll);
      });
    },
    onRecordingMarker: (channelId, payload) => {
      if (channelId !== config?.state.channelId || payload.sessionId !== config.state.id) return;
      record({ k: "marker", name: payload.marker.name, kind: payload.marker.kind });
    },
    onCharacterPresentation: (channelId, payload) => {
      if (
        channelId !== config?.state.channelId ||
        payload.sessionId !== config.state.id
      ) {
        return;
      }
      if (payload.action === "updated" && payload.presentation) record({ k: "card", presentation: payload.presentation });
      else if (payload.action === "reveal" && payload.reveal) record({ k: "reveal", reveal: payload.reveal });
      else if (payload.action === "clear") record({ k: "reveal", reveal: null });
      if (payload.action === "updated" && payload.presentation) {
        setPresentations((current) => [
          ...current.filter(
            (entry) => entry.userId !== payload.presentation!.userId,
          ),
          payload.presentation!,
        ]);
      } else if (payload.action === "reveal" && payload.reveal) {
        setReveal(payload.reveal);
        if (revealTimerRef.current) window.clearTimeout(revealTimerRef.current);
        revealTimerRef.current = window.setTimeout(
          () => setReveal(null),
          payload.reveal.durationMs,
        );
      } else if (payload.action === "clear") {
        setReveal(null);
      }
    },
  });
  const hubSendRef = useRef<((event: { t: "lounge-sync" }) => boolean) | null>(null);
  hubSendRef.current = hub.send as unknown as (event: { t: "lounge-sync" }) => boolean;
  const voice = useVoice({
    connectionId: hub.connectionId,
    rooms: hub.voice,
    send: hub.send,
  });
  const voiceSpeaking = useSpeaking(voice.speakingStore);
  signalRef.current = voice.handleSignal;

  useEffect(() => {
    if (!config || !hub.connectionId || voice.channelId || joiningRef.current) return;
    joiningRef.current = true;
    void voice
      .join(config.state.channelId)
      .then(() => voice.toggleMute())
      .finally(() => {
        joiningRef.current = false;
      });
  }, [config, hub.connectionId, voice]);

  const participants = useMemo(
    () =>
      config
        ? (hub.voice[config.state.channelId] || []).filter(
            // A GM started this, so everyone in the room is in it (late joiners
            // too) except those who opted out from the banner.
            (person) =>
              !person.recorder &&
              !person.bot &&
              !config.state.consents.some(
                (consent) =>
                  consent.userId === person.id &&
                  (consent.decision === "declined" ||
                    consent.decision === "withdrawn"),
              ),
          )
        : [],
    [config, hub.voice],
  );
  presentationsRef.current = presentations;
  battlemapRef.current = battlemap;
  const timelinePeople = (): TimelinePerson[] =>
    participants.map((person) => ({
      id: person.id,
      connectionId: person.connectionId,
      displayName: person.displayName,
      avatarUrl: person.avatarUrl || null,
      avatar: person.avatar,
      color: person.color,
    }));
  useEffect(() => {
    const tl = timelineRef.current;
    if (!tl.live) return;
    const people = timelinePeople();
    const key = JSON.stringify(people.map((p) => [p.id, p.displayName, p.avatarUrl]));
    if (key !== tl.people) {
      tl.people = key;
      record({ k: "people", people });
    }
    const now = new Set(participants.filter((person) => voiceSpeaking.has(person.connectionId)).map((person) => person.id));
    for (const id of now) if (!tl.speaking.has(id)) record({ k: "speak", userId: id, on: true });
    for (const id of tl.speaking) if (!now.has(id)) record({ k: "speak", userId: id, on: false });
    tl.speaking = now;
  });
  useEffect(() => {
    const timer = window.setInterval(() => void flushTimeline(), 3_000);
    return () => window.clearInterval(timer);
  }, []);
  // The room's living room (the 3D table, its map and miniatures, who sits
  // where), logged as the hub sends it so a render can show the real room.
  useEffect(() => {
    const channelId = config?.state.channelId;
    if (!channelId) return;
    const onLounge = (event: Event) => {
      const detail = (event as CustomEvent).detail as Record<string, unknown> | null;
      if (detail && detail.channelId === channelId) record({ k: "lounge", msg: detail });
    };
    window.addEventListener("huddle-lounge", onLounge);
    return () => window.removeEventListener("huddle-lounge", onLounge);
  }, [config?.state.channelId]);
  // Cameras, each recorded on its own file while it is on, so a render can
  // show anyone's camera at any moment (the timeline says when each began).
  const cameraRecordersRef = useRef(
    new Map<string, { recorder: MediaRecorder; userId: string; clip: string; sequence: number; uploads: Set<Promise<unknown>>; trackId: string }>(),
  );
  const camerasStopping = useRef(false);
  const cameraSinks = useRef(new Map<string, HTMLVideoElement>());
  const startCamera = (connectionId: string, stream: MediaStream) => {
    if (camerasStopping.current) return;
    const current = configRef.current;
    const person = participantsRef.current.find((entry) => entry.connectionId === connectionId);
    const track = stream.getVideoTracks()[0];
    if (!current || !person || !track || track.readyState !== "live") return;
    const existing = cameraRecordersRef.current.get(connectionId);
    if (existing?.trackId === track.id) return;
    if (existing) void stopCamera(connectionId);
    const clip = `${person.id.replace(/[^A-Za-z0-9]/g, "").slice(0, 12)}-${Date.now().toString(36)}`;
    const mimeType = MediaRecorder.isTypeSupported("video/webm;codecs=vp8") ? "video/webm;codecs=vp8" : "video/webm";
    // Kept decoding by a muted player, as the voices are: a remote track
    // nothing plays can stop delivering frames.
    if (!cameraSinks.current.has(connectionId)) {
      const sink = document.createElement("video");
      sink.muted = true;
      sink.playsInline = true;
      sink.srcObject = stream;
      void sink.play().catch(() => undefined);
      cameraSinks.current.set(connectionId, sink);
    }
    const recorder = new MediaRecorder(new MediaStream([track]), { mimeType, videoBitsPerSecond: 2_500_000 });
    const entry = { recorder, userId: person.id, clip, sequence: 0, uploads: new Set<Promise<unknown>>(), trackId: track.id };
    recorder.ondataavailable = (event) => {
      if (!event.data.size) return;
      const sequence = entry.sequence++;
      const upload = fetch(
        `${current.serviceUrl.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(current.state.id)}/cameras/${encodeURIComponent(clip)}/chunks?sequence=${sequence}`,
        { method: "POST", headers: { "Content-Type": event.data.type }, body: event.data },
      ).finally(() => entry.uploads.delete(upload));
      entry.uploads.add(upload);
    };
    recorder.start(2_000);
    if (recorderRef.current?.state === "paused") recorder.pause();
    cameraRecordersRef.current.set(connectionId, entry);
    record({ k: "camera", userId: person.id, clip, on: true });
    track.addEventListener("ended", () => void stopCamera(connectionId), { once: true });
  };
  /** Stops one camera clip; with `drain` off its last uploads are left in drainingRef for the stop to wait on later. */
  const stopCamera = async (connectionId: string, drain = true) => {
    const entry = cameraRecordersRef.current.get(connectionId);
    if (!entry) return;
    cameraRecordersRef.current.delete(connectionId);
    const sink = cameraSinks.current.get(connectionId);
    if (sink) {
      sink.srcObject = null;
      cameraSinks.current.delete(connectionId);
    }
    record({ k: "camera", userId: entry.userId, clip: entry.clip, on: false });
    if (entry.recorder.state !== "inactive") {
      await new Promise<void>((resolve) => {
        entry.recorder.addEventListener("stop", () => resolve(), { once: true });
        entry.recorder.stop();
      });
    }
    if (drain) await Promise.allSettled([...entry.uploads]);
    else for (const upload of entry.uploads) drainingRef.current.add(upload);
  };
  useEffect(() => {
    const state = recorderRef.current?.state;
    if (state !== "recording" && state !== "paused") return;
    const live = new Set<string>();
    for (const { connectionId, stream, kind } of voice.remoteStreams) {
      if (kind !== "camera" || !participants.some((person) => person.connectionId === connectionId)) continue;
      live.add(connectionId);
      startCamera(connectionId, stream);
    }
    for (const key of [...cameraRecordersRef.current.keys()]) if (!live.has(key)) void stopCamera(key);
  });
  const participantsRef = useRef(participants);
  const drainingRef = useRef(new Set<Promise<unknown>>());
  const bots = useMemo(
    () => (config ? (hub.voice[config.state.channelId] || []).filter((person) => person.bot && !person.recorder) : []),
    [config, hub.voice],
  );
  const botsRef = useRef(bots);
  botsRef.current = bots;
  const remoteStreamsRef = useRef(voice.remoteStreams);
  participantsRef.current = participants;
  remoteStreamsRef.current = voice.remoteStreams;

  // Each voice (and each bot: the music, the bard) on its own track, always:
  // a render mixes them with the volumes chosen in the editor, and can leave
  // the music out or put other music in.
  const startStem = (connectionId: string, stream: MediaStream) => {
    if (!config || !stream.getAudioTracks().length) return;
    const person =
      participantsRef.current.find((entry) => entry.connectionId === connectionId) ||
      botsRef.current.find((entry) => entry.connectionId === connectionId);
    if (!person || stemRecordersRef.current.has(person.id)) return;
    const stemId = `${person.id.replace(/[^A-Za-z0-9_-]/g, "-")}-track`.slice(0, 80);
    const audio = new MediaStream(stream.getAudioTracks());
    const mimeType = MediaRecorder.isTypeSupported("audio/webm;codecs=opus")
      ? "audio/webm;codecs=opus"
      : "audio/webm";
    const recorder = new MediaRecorder(audio, {
      mimeType,
      audioBitsPerSecond: 160_000,
    });
    recorder.ondataavailable = (event) => {
      if (!event.data.size || !config) return;
      const sequence = stemSequencesRef.current.get(person.id) || 0;
      stemSequencesRef.current.set(person.id, sequence + 1);
      const upload = fetch(
        `${config.serviceUrl.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(config.state.id)}/stems/${encodeURIComponent(stemId)}/chunks?sequence=${sequence}`,
        {
          method: "POST",
          headers: {
            "Content-Type": event.data.type,
            "X-Participant-Name": encodeURIComponent(person.displayName),
          },
          body: event.data,
        },
      ).finally(() => stemUploadsRef.current.delete(upload));
      stemUploadsRef.current.add(upload);
    };
    recorder.start(2_000);
    if (recorderRef.current?.state === "paused") recorder.pause();
    stemRecordersRef.current.set(person.id, recorder);
    record({ k: "audio", userId: person.id, stem: stemId, label: person.displayName, bot: Boolean(person.bot), on: true });
  };

  // Speaker direction waits for a stable speaker and keeps focus briefly after
  // silence so normal cross-talk does not cause rapid cuts.
  useEffect(() => {
    const speakingNow = participants.find((person) =>
      voiceSpeaking.has(person.connectionId),
    );
    if (!speakingNow) return;
    const timer = window.setTimeout(
      () => setActiveSpeakerId(speakingNow.id),
      activeSpeakerId ? 550 : 180,
    );
    return () => window.clearTimeout(timer);
  }, [activeSpeakerId, participants, voiceSpeaking]);

  useEffect(() => {
    if (!config?.state.automaticDirection || captureStatus !== "recording") {
      return;
    }
    const scene = battlemap ? "split" : activeSpeakerId ? "speaker" : "party";
    const decision = `${scene}:${activeSpeakerId || ""}`;
    if (decision === lastAutomaticDecisionRef.current) return;
    lastAutomaticDecisionRef.current = decision;
    const timer = window.setTimeout(() => {
      void fetch(
        `${config.serviceUrl.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(config.state.id)}/events`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            kind: "automatic.scene",
            payload: { scene, speakerId: activeSpeakerId },
          }),
        },
      );
    }, 700);
    return () => window.clearTimeout(timer);
  }, [activeSpeakerId, battlemap, captureStatus, config]);

  useEffect(() => {
    if (!config) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    let frame = 0;
    const render = () => {
      const context = canvas.getContext("2d");
      if (!context) return;
      drawFrame(
        context,
        config.state,
        participants,
        presentations,
        voiceSpeaking,
        config.state.lockedSpeakerId || activeSpeakerId,
        battlemap,
        reveal,
        imageCacheRef.current,
        canvas.width,
        canvas.height,
      );
      const effectiveScene = config.state.automaticDirection
        ? battlemap
          ? "split"
          : activeSpeakerId
            ? "speaker"
            : "party"
        : config.state.scene;
      if (transitionRef.current.key !== effectiveScene) {
        transitionRef.current = {
          key: effectiveScene,
          startedAt: performance.now(),
        };
      }
      const transitionAge = performance.now() - transitionRef.current.startedAt;
      if (transitionAge < 650) {
        context.fillStyle = `rgba(4,4,7,${0.58 * (1 - transitionAge / 650)})`;
        context.fillRect(0, 0, canvas.width, canvas.height);
      }
      if (diceOverlayRef.current?.render(performance.now())) {
        context.drawImage(diceOverlayRef.current.canvas, 0, 0);
      }
      frame = requestAnimationFrame(render);
    };
    frame = requestAnimationFrame(render);
    return () => cancelAnimationFrame(frame);
  }, [
    activeSpeakerId,
    battlemap,
    config,
    participants,
    presentations,
    reveal,
    voiceSpeaking,
  ]);

  // Live preview: while recording, periodically upload a JPEG frame so the
  // portal can show what's being captured in real time.
  useEffect(() => {
    if (!config || captureStatus !== "recording") return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const uploadFrame = () => {
      canvas.toBlob(
        (blob) => {
          if (!blob) return;
          fetch(
            `${config.serviceUrl.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(config.state.id)}/preview`,
            {
              method: "POST",
              headers: { "Content-Type": "image/jpeg" },
              body: blob,
            },
          ).catch(() => undefined);
        },
        "image/jpeg",
        0.6,
      );
    };
    uploadFrame();
    const timer = window.setInterval(uploadFrame, 3000);
    return () => window.clearInterval(timer);
  }, [config, captureStatus]);

  useEffect(
    () => () => {
      if (revealTimerRef.current) window.clearTimeout(revealTimerRef.current);
      diceOverlayRef.current?.dispose();
    },
    [],
  );

  // Fold every remote audio track into one capture destination. A participant
  // joining after start is added without restarting MediaRecorder.
  useEffect(() => {
    if (!config) return;
    let mix = audioRef.current;
    if (!mix) {
      const context = new AudioContext();
      mix = {
        context,
        destination: context.createMediaStreamDestination(),
        sources: new Map(),
        players: new Map(),
      };
      audioRef.current = mix;
    }
    for (const { connectionId, stream, kind } of voice.remoteStreams) {
      if (!participants.some((person) => person.connectionId === connectionId) && !bots.some((bot) => bot.connectionId === connectionId)) {
        continue;
      }
      // Through LiveKit a person's voice and screen audio are separate
      // streams, so key by stream: by person, whichever came first would win.
      const key = kind ? `${connectionId}:${kind}` : connectionId;
      if (mix.sources.has(key) || !stream.getAudioTracks().length) {
        continue;
      }
      try {
        // Chromium hands a remote WebRTC stream to Web Audio (and MediaRecorder)
        // as silence unless the stream is also playing somewhere. The capture
        // page plays nothing, so every recording came out silent: give each
        // stream a muted player.
        const player = new Audio();
        player.muted = true;
        player.srcObject = stream;
        void player.play().catch(() => undefined);
        mix.players.set(key, player);
        const source = mix.context.createMediaStreamSource(stream);
        source.connect(mix.destination);
        mix.sources.set(key, source);
      } catch {
        // The host health monitor reports silent or missing tracks.
      }
      // A stem is someone's voice, not the game they are sharing, /say speech or a karaoke song.
      if (kind === "screen" || kind === "tts" || kind === "karaoke") continue;
      if (recorderRef.current?.state === "recording") {
        startStem(connectionId, stream);
      }
    }
  }, [bots, config, participants, voice.remoteStreams]);

  useEffect(() => {
    if (!config) return;
    const upload = (blob: Blob) => {
      if (!blob.size) return;
      const current = sequence.current++;
      const request = fetch(
        `${config.serviceUrl.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(config.state.id)}/chunks?sequence=${current}`,
        {
          method: "POST",
          headers: { "Content-Type": blob.type },
          body: blob,
        },
      ).finally(() => pendingUploads.current.delete(request));
      pendingUploads.current.add(request);
    };

    window.huddleRecorderControl = async (action, nextState) => {
      if (nextState) {
        setConfig((current) =>
          current ? { ...current, state: nextState } : current,
        );
      }
      if (action === "start") {
        if (recorderRef.current) return;
        const canvas = canvasRef.current;
        const audio = audioRef.current;
        if (!canvas || !audio) throw new Error("Capture surface is not ready.");
        const stream = canvas.captureStream(config.state.frameRate);
        for (const track of audio.destination.stream.getAudioTracks()) {
          stream.addTrack(track);
        }
        const mimeType = MediaRecorder.isTypeSupported(
          "video/webm;codecs=vp9,opus",
        )
          ? "video/webm;codecs=vp9,opus"
          : "video/webm;codecs=vp8,opus";
        const recorder = new MediaRecorder(stream, {
          mimeType,
          videoBitsPerSecond:
            config.state.resolution === "1920x1080" ? 10_000_000 : 6_000_000,
          audioBitsPerSecond: 192_000,
        });
        recorder.ondataavailable = (event) => upload(event.data);
        recorder.start(2_000);
        const tl = timelineRef.current;
        Object.assign(tl, { pending: [], activeMs: 0, since: performance.now(), live: true, people: "", speaking: new Set<string>() });
        const state = nextState || config.state;
        record({
          k: "snapshot",
          v: TIMELINE_VERSION,
          state: {
            id: state.id,
            title: state.title,
            campaign: state.campaign,
            episodeNumber: state.episodeNumber,
            theme: state.theme,
            resolution: state.resolution,
            frameRate: state.frameRate,
          },
          people: timelinePeople(),
          presentations: presentationsRef.current,
          map: battlemapRef.current,
          gmId: state.controllerId,
        });
        if (!state.automaticDirection) record({ k: "scene", scene: state.scene, automatic: false });
        hubSendRef.current?.({ t: "lounge-sync" });
        recorderRef.current = recorder;
        setCaptureStatus("recording");
        for (const { connectionId, stream: remote, kind } of remoteStreamsRef.current) {
          if (kind === "camera") startCamera(connectionId, remote);
          else if (kind !== "screen" && kind !== "tts" && kind !== "karaoke") startStem(connectionId, remote);
        }
        return;
      }
      const recorder = recorderRef.current;
      if ((action === "scene" || action === "direction") && nextState) {
        record({ k: "scene", scene: nextState.scene, automatic: nextState.automaticDirection });
      }
      if (action === "pause" && recorder?.state === "recording") {
        const tl = timelineRef.current;
        if (tl.since != null) {
          tl.activeMs += performance.now() - tl.since;
          tl.since = null;
        }
        void flushTimeline();
        for (const camera of cameraRecordersRef.current.values()) {
          if (camera.recorder.state === "recording") camera.recorder.pause();
        }
        recorder.requestData();
        recorder.pause();
        setCaptureStatus("paused");
        for (const stem of stemRecordersRef.current.values()) {
          if (stem.state === "recording") {
            stem.requestData();
            stem.pause();
          }
        }
        return;
      }
      if (action === "resume" && recorder?.state === "paused") {
        recorder.resume();
        timelineRef.current.since = performance.now();
        for (const camera of cameraRecordersRef.current.values()) {
          if (camera.recorder.state === "paused") camera.recorder.resume();
        }
        setCaptureStatus("recording");
        for (const stem of stemRecordersRef.current.values()) {
          if (stem.state === "paused") stem.resume();
        }
        return;
      }
      if (action === "drain") {
        // Everything already stopped; wait for the last pieces to reach the service.
        await Promise.allSettled([...pendingUploads.current, ...stemUploadsRef.current, ...drainingRef.current]);
        return;
      }
      if (action === "stop" && recorder && recorder.state !== "inactive") {
        // Stop means stop: the live cut, every camera and every voice track stop
        // together, right now. Their last pieces upload afterwards ("drain").
        camerasStopping.current = true;
        record({ k: "end" });
        timelineRef.current.live = false;
        const halt = (media: MediaRecorder) =>
          media.state === "inactive"
            ? Promise.resolve()
            : new Promise<void>((resolve) => {
                media.addEventListener("stop", () => resolve(), { once: true });
                media.stop();
              });
        await Promise.all([
          halt(recorder),
          ...[...stemRecordersRef.current.values()].map(halt),
          ...[...cameraRecordersRef.current.keys()].map((key) => stopCamera(key, false)),
        ]);
        stemRecordersRef.current.clear();
        recorderRef.current = null;
        setCaptureStatus("inactive");
        await flushTimeline();
      }
    };
    window.huddleRecorderReady = true;
    return () => {
      delete window.huddleRecorderControl;
      window.huddleRecorderReady = false;
    };
  }, [config]);

  if (fatal) return <main className="production-fatal">{fatal}</main>;
  return (
    <main className="production-studio" aria-label="Hoffle production recorder">
      <canvas
        ref={canvasRef}
        width={config?.state.resolution === "1280x720" ? 1280 : 1920}
        height={config?.state.resolution === "1280x720" ? 720 : 1080}
      />
    </main>
  );
}
