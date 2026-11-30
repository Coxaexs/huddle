"use client";

/**
 * The microphone, with everything that happens to it before anyone hears you.
 *
 * A Huddle room is a full mesh with no server in the audio path, so the mic is
 * processed once here and every peer — plus the session recorder, which
 * reads the same track — gets the result for free.
 *
 * The chain is an AudioWorklet (see `public/mic-worklet.js`) between the raw
 * capture and a destination node whose stream is what actually goes on the
 * wire. Every part of it is optional and every failure falls back to the raw
 * microphone: losing the denoiser should cost you the denoiser, not the call.
 */

import { basePath } from "./client";
import { microphoneConstraints, savedDevice } from "./devices";
import { buildVoiceEffect, camelotScale, CHARACTER_RACES, designCharacterVoice, type CharacterVoice, type VoiceEffect } from "./voice-effects";

export type SuppressionMode = "off" | "browser" | "rnnoise" | "voice";

export interface MicSettings {
  mode: SuppressionMode;
  /** Manual input gain in dB, used when autoGain is off. */
  gainDb: number;
  autoGain: boolean;
  /** Gate threshold in dBFS, or "auto" to let voice detection decide. */
  sensitivity: number | "auto";
  gate: boolean;
  /**
   * The browser's echo cancellation. Only worth turning off on headphones,
   * where there is no echo to cancel but it still dulls you slightly while
   * someone else is talking at the same time.
   */
  echoCancellation: boolean;
  /** Trim the rumble and low-end boom a close-up mic adds (see the worklet). */
  clarity: boolean;
  /** A character effect on your voice, applied after all cleanup (see voice-effects.ts). */
  voiceEffect: VoiceEffect;
  /** The "character" effect's settings: your character's race fitted to your measured voice. */
  characterVoice?: CharacterVoice | null;
  /** Audio delay in milliseconds to sync microphone with stream or video (0 to 2000 ms). */
  delayMs?: number;
  /** The singing voice: snapped hard onto the note, or "natural" (vibrato and slides kept). */
  tuneStyle: TuneStyle;
  /**
   * Karaoke: while you sing with the singing voice on, send the room the song
   * as you hear it with your voice on top, so everyone hears you in time with
   * it (see setKaraokeMusic).
   */
  karaokeLead: boolean;
  /** Fine timing of that mix (ms, + delays the song), for what the browser cannot measure (Bluetooth). */
  karaokeOffsetMs: number;
}

export type TuneStyle = "hard" | "natural";

export const KARAOKE_OFFSET_RANGE = { min: -150, max: 400 };

export interface MicTelemetry {
  /** Level arriving at the gate, which is what a threshold is compared against. */
  inputDb: number;
  /** Level leaving the chain — what other people actually receive. */
  outputDb: number;
  floorDb: number;
  vad: number;
  gateOpen: boolean;
  gainDb: number;
}

export interface MicChain {
  /** The processed track. This is what goes to peers and recordings. */
  stream: MediaStream;
  /** The untouched capture, kept only so stop() can genuinely release the mic. */
  raw: MediaStream;
  /** False when we fell back and the raw mic is being used as-is. */
  processing: boolean;
  /** True once RNNoise is loaded and running. */
  rnnoise: boolean;
  /** True for the no-microphone stand-in: listening only. */
  silent?: boolean;
  /** False while the processing graph is stopped, so `stream` carries silence. */
  readonly live: boolean;
  update(next: Partial<MicSettings>): void;
  /**
   * The song playing in the room (Track.key, Track.keyShift), for the singing
   * voice: it pulls you onto that key's notes rather than any note.
   */
  setTuneKey(key: string | null, shift?: number): void;
  /**
   * The song playing in the room (its id, so a new one starts the tuner's ear
   * afresh) and its melody, flat [startMs, endMs, midi, ...], when the bot has it.
   */
  setTuneSong(songId: string | null, melody: readonly number[] | null): void;
  /** Where the song is now (ms), so the tuner reads the melody at the right place. */
  setTuneClock(positionMs: number, playing: boolean): void;
  /**
   * Karaoke lead: the music bot's song as this browser hears it, sent out on
   * `karaoke` in time with your voice (null stops). `outputLatency` (s) is how
   * long the song takes from here to your ears, which your voice then trails it by.
   */
  setKaraokeMusic(stream: MediaStream | null, outputLatency?: number): void;
  /** The song track a karaoke lead publishes beside `stream`; absent without Web Audio. */
  karaoke?: MediaStream;
  onTelemetry(listener: (telemetry: MicTelemetry) => void): () => void;
  /**
   * Wakes the processing graph. A phone suspends (iOS: "interrupts") every
   * AudioContext while the page is in the background and does not always
   * restart it on return, which leaves the processed track silent.
   */
  resume(): void;
  stop(): void;
}

const KEYS = {
  mode: "huddle-noise",
  gain: "huddle-mic-gain",
  autoGain: "huddle-mic-auto-gain",
  sensitivity: "huddle-mic-sensitivity",
  gate: "huddle-mic-gate",
  echoCancellation: "huddle-mic-echo-cancellation",
  clarity: "huddle-mic-clarity",
  voiceEffect: "huddle-voice-effect",
  characterVoice: "huddle-character-voice",
  delayMs: "huddle-audio-delay",
  tuneStyle: "huddle-tune-style",
  karaokeLead: "huddle-karaoke-lead",
  karaokeOffsetMs: "huddle-karaoke-offset",
};

export const DEFAULT_SETTINGS: MicSettings = {
  mode: "browser",
  gainDb: 0,
  autoGain: true,
  sensitivity: "auto",
  gate: true,
  echoCancellation: true,
  clarity: true,
  voiceEffect: "none",
  delayMs: 0,
  tuneStyle: "hard",
  karaokeLead: true,
  karaokeOffsetMs: 0,
};

export const GAIN_RANGE = { min: -12, max: 30 };
export const SENSITIVITY_RANGE = { min: -80, max: -10 };

/**
 * Reads the saved input settings. These live per-machine rather than per
 * account, on the same reasoning as the device pickers: which microphone is
 * plugged in, and how loud the room is, are properties of where you are
 * sitting. (`voice_prefs` in D1 is the other direction — how you hear others.)
 */
export function readMicSettings(): MicSettings {
  if (typeof window === "undefined") return { ...DEFAULT_SETTINGS };
  const store = window.localStorage;

  // "on"/"off" predate the third option, so an existing choice still reads.
  const saved = store.getItem(KEYS.mode);
  const mode: SuppressionMode =
    saved === "off"
      ? "off"
      : saved === "ai"
        ? "rnnoise"
        : saved === "voice"
          ? "voice"
          : "browser";

  const gainDb = Number(store.getItem(KEYS.gain));
  const sensitivityRaw = store.getItem(KEYS.sensitivity);
  const sensitivity = Number(sensitivityRaw);
  const delayRaw = store.getItem(KEYS.delayMs);
  const delayMs = delayRaw ? Math.max(0, Math.min(2000, Number(delayRaw) || 0)) : 0;

  return {
    mode,
    gainDb: Number.isFinite(gainDb) ? clamp(gainDb, GAIN_RANGE.min, GAIN_RANGE.max) : 0,
    autoGain: store.getItem(KEYS.autoGain) !== "off",
    sensitivity:
      sensitivityRaw && sensitivityRaw !== "auto" && Number.isFinite(sensitivity)
        ? clamp(sensitivity, SENSITIVITY_RANGE.min, SENSITIVITY_RANGE.max)
        : "auto",
    gate: store.getItem(KEYS.gate) !== "off",
    echoCancellation: store.getItem(KEYS.echoCancellation) !== "off",
    clarity: store.getItem(KEYS.clarity) !== "off",
    voiceEffect: (["singer", "vampire", "gramophone", "character"] as const).find((id) => id === store.getItem(KEYS.voiceEffect)) || "none",
    characterVoice: readCharacterVoice(store.getItem(KEYS.characterVoice)),
    delayMs,
    tuneStyle: store.getItem(KEYS.tuneStyle) === "natural" ? "natural" : "hard",
    karaokeLead: store.getItem(KEYS.karaokeLead) !== "off",
    karaokeOffsetMs: clamp(Number(store.getItem(KEYS.karaokeOffsetMs)) || 0, KARAOKE_OFFSET_RANGE.min, KARAOKE_OFFSET_RANGE.max),
  };
}

/** A saved character voice, rebuilt from its race and measurement so old or edited values stay sane. */
function readCharacterVoice(raw: string | null): CharacterVoice | null {
  if (!raw) return null;
  try {
    const saved = JSON.parse(raw) as Partial<CharacterVoice>;
    if (!saved.race || !CHARACTER_RACES.includes(saved.race)) return null;
    const measured = saved.measured && Number(saved.measured.pitchHz) > 0 ? { pitchHz: Number(saved.measured.pitchHz), brightnessHz: Number(saved.measured.brightnessHz) || 0 } : null;
    return designCharacterVoice(saved.race, measured);
  } catch {
    return null;
  }
}

export function writeMicSettings(next: Partial<MicSettings>): MicSettings {
  const merged = { ...readMicSettings(), ...next };
  if (typeof window === "undefined") return merged;
  const store = window.localStorage;

  store.setItem(
    KEYS.mode,
    merged.mode === "off"
      ? "off"
      : merged.mode === "browser"
        ? "on"
        : merged.mode === "voice"
          ? "voice"
          : "ai",
  );
  store.setItem(KEYS.gain, String(merged.gainDb));
  store.setItem(KEYS.autoGain, merged.autoGain ? "on" : "off");
  store.setItem(KEYS.sensitivity, String(merged.sensitivity));
  store.setItem(KEYS.gate, merged.gate ? "on" : "off");
  store.setItem(KEYS.echoCancellation, merged.echoCancellation ? "on" : "off");
  store.setItem(KEYS.clarity, merged.clarity ? "on" : "off");
  store.setItem(KEYS.voiceEffect, merged.voiceEffect);
  if (merged.characterVoice) store.setItem(KEYS.characterVoice, JSON.stringify(merged.characterVoice));
  else store.removeItem(KEYS.characterVoice);
  if (typeof merged.delayMs === "number") {
    store.setItem(KEYS.delayMs, String(merged.delayMs));
  }
  store.setItem(KEYS.tuneStyle, merged.tuneStyle);
  store.setItem(KEYS.karaokeLead, merged.karaokeLead ? "on" : "off");
  store.setItem(KEYS.karaokeOffsetMs, String(merged.karaokeOffsetMs));
  return merged;
}

function clamp(value: number, low: number, high: number): number {
  return value < low ? low : value > high ? high : value;
}

/**
 * The RNNoise binary, fetched at most once per page.
 *
 * The published build is closure-compiled down to two imports and exports its
 * own memory, so only the 112 KB binary is needed — the 1.9 MB of emscripten
 * glue that usually accompanies it is replaced by twenty lines in the worklet.
 *
 * Bytes rather than a compiled module on purpose: a worklet is its own agent
 * cluster, and a `WebAssembly.Module` sent across that boundary is dropped
 * silently, with no error raised on either side. The worklet compiles it.
 */
let rnnoisePromise: Promise<ArrayBuffer> | null = null;

function loadRnnoise(): Promise<ArrayBuffer> {
  rnnoisePromise ||= fetch(`${basePath}/rnnoise.wasm`).then((response) => {
    if (!response.ok) throw new Error(`rnnoise.wasm: ${response.status}`);
    return response.arrayBuffer();
  });
  return rnnoisePromise;
}

/**
 * Fired on `window` whenever a chain's processing graph starts or stops, so
 * whoever put its track on the wire can react (see `MicChain.live`).
 */
export const MIC_STATE_EVENT = "huddle-mic-state";

/**
 * Fired on `window` to change an input setting from outside the voice
 * settings (the music card's "Singing voice" switch, say). The voice hook
 * applies it to the running chain; the setting itself is saved here, so it
 * holds for the next call even when nobody is in one.
 */
export const MIC_SETTINGS_EVENT = "huddle-mic-settings";

export function requestMicSettings(next: Partial<MicSettings>): MicSettings {
  const merged = writeMicSettings(next);
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent<Partial<MicSettings>>(MIC_SETTINGS_EVENT, { detail: next }));
  }
  return merged;
}

/**
 * Where auto-gain settled on a given microphone last time. Handing it to the
 * next chain means the first words of a call already come out at the right
 * level, instead of the room hearing the gain find its feet.
 */
function gainKey(): string {
  return `huddle-mic-agc-gain:${savedDevice("microphone") || "default"}`;
}

function readSettledGain(): number {
  if (typeof window === "undefined") return 0;
  try {
    const value = Number(window.localStorage.getItem(gainKey()));
    return Number.isFinite(value) ? clamp(value, GAIN_RANGE.min, GAIN_RANGE.max) : 0;
  } catch {
    return 0;
  }
}

function saveSettledGain(gainDb: number): void {
  try {
    window.localStorage.setItem(gainKey(), gainDb.toFixed(1));
  } catch {
    // Private mode; the next call just starts from 0 dB.
  }
}

/**
 * Re-applies the capture-level constraints to a live track.
 *
 * Switching suppression modes changes what the browser's own processing should
 * be doing, and `applyConstraints` changes it on the running device — reopening
 * the microphone instead would mean a new track, and a new track in a mesh call
 * means every peer renegotiates and everyone hears the gap.
 */
function applyCapture(raw: MediaStream, settings: MicSettings, worklet: boolean): void {
  const intent = {
    mode: settings.mode,
    browserGain: !worklet && settings.autoGain,
    echoCancellation: settings.echoCancellation,
  };
  for (const track of raw.getAudioTracks()) {
    void track.applyConstraints(microphoneConstraints(intent)).catch(() => {
      // A browser that will not retune mid-flight keeps the old settings; the
      // worklet half of the chain still responds.
    });
  }
}

/**
 * A chain that passes the microphone through untouched, for when the worklet or
 * Web Audio is unavailable.
 *
 * It still meters the input if it possibly can: the settings dialog draws its
 * sensitivity slider over a live meter, and a dead meter there is worse than a
 * missing feature — it looks like a broken microphone.
 */
function browserFallback(settings: MicSettings): MicSettings {
  return settings.mode === "off" ? settings : { ...settings, mode: "browser" };
}

function rawChain(raw: MediaStream, context: AudioContext | null): MicChain {
  // Auto-gain included: with no worklet the browser's is the only one left,
  // and a raw microphone with none at all is quieter than anyone expects.
  applyCapture(raw, browserFallback(readMicSettings()), false);
  const listeners = new Set<(telemetry: MicTelemetry) => void>();
  let meter: { context: AudioContext; timer: number } | null = null;

  try {
    const own = context && context.state === "running" ? context : new AudioContext();
    const analyser = own.createAnalyser();
    analyser.fftSize = 512;
    own.createMediaStreamSource(raw).connect(analyser);
    const samples = new Float32Array(analyser.fftSize);

    const timer = window.setInterval(() => {
      if (!listeners.size) return;
      analyser.getFloatTimeDomainData(samples);
      let energy = 0;
      for (const sample of samples) energy += sample * sample;
      const db = 20 * Math.log10(Math.sqrt(energy / samples.length) + 1e-10);
      const telemetry: MicTelemetry = {
        inputDb: db,
        outputDb: db,
        floorDb: -100,
        vad: 0,
        gateOpen: true,
        gainDb: 0,
      };
      for (const listener of listeners) listener(telemetry);
    }, 50);
    meter = { context: own, timer };
  } catch {
    // No meter, then. The microphone itself still works, which is the point.
  }

  return {
    stream: raw,
    raw,
    processing: false,
    rnnoise: false,
    live: true,
    update(next) {
      // The browser's own processing is the only thing left to steer here, so
      // it stands in for the neural modes rather than leaving you unfiltered.
      applyCapture(raw, browserFallback({ ...readMicSettings(), ...next }), false);
    },
    setTuneKey() {
      // No effects without Web Audio.
    },
    setTuneSong() {},
    setTuneClock() {},
    setKaraokeMusic() {
      // Nothing to mix with, either.
    },
    onTelemetry(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    resume() {
      // Only the meter runs through Web Audio here; the call itself does not.
      if (meter && meter.context.state !== "running") {
        void meter.context.resume().catch(() => undefined);
      }
    },
    stop() {
      listeners.clear();
      if (meter) window.clearInterval(meter.timer);
      raw.getTracks().forEach((track) => track.stop());
      void meter?.context.close().catch(() => undefined);
      if (context && context !== meter?.context) {
        void context.close().catch(() => undefined);
      }
    },
  };
}

/**
 * Opens the microphone and builds the processing chain around it.
 *
 * Callers get back a stream they can hand straight to `addTrack` or a
 * `MediaRecorder`, and must call `stop()` when finished — the raw capture is
 * not reachable from the returned stream, so nothing else can release it.
 */
export async function openMicrophone(
  overrides: Partial<MicSettings> = {},
): Promise<MicChain> {
  const settings = { ...readMicSettings(), ...overrides };

  // Opened as if the worklet will run; the fallback re-tunes it if not.
  const constraints = microphoneConstraints({
    mode: settings.mode,
    browserGain: false,
    echoCancellation: settings.echoCancellation,
  });
  let raw: MediaStream;
  try {
    raw = await navigator.mediaDevices.getUserMedia({ audio: constraints });
  } catch (error) {
    // The chosen microphone is unplugged. Join on the system default rather
    // than not at all; plugging it back in offers to switch back.
    const name = (error as DOMException)?.name;
    if (!constraints.deviceId || (name !== "NotFoundError" && name !== "OverconstrainedError")) {
      throw error;
    }
    const anyDevice = { ...constraints };
    delete anyDevice.deviceId;
    raw = await navigator.mediaDevices.getUserMedia({ audio: anyDevice });
  }

  let context: AudioContext | null = null;
  try {
    // RNNoise is 48 kHz only. Asking for it explicitly also stops the browser
    // resampling the mic twice on hardware that runs at 44.1.
    context = new AudioContext({ sampleRate: 48000, latencyHint: "interactive" });
    if (context.state === "suspended") await context.resume();
    if (context.state !== "running" || context.sampleRate !== 48000) {
      throw new Error(`unusable context: ${context.state} @ ${context.sampleRate}`);
    }

    // Versioned so a browser holding an older copy in its cache picks up a
    // retuned worklet; bump it whenever `public/mic-worklet.js` changes.
    // The singing voice's tuner rides along; without it that effect is just
    // the polish, which is no reason to lose the rest of the chain.
    await Promise.all([
      context.audioWorklet.addModule(`${basePath}/mic-worklet.js?v=4`),
      context.audioWorklet.addModule(`${basePath}/tune-worklet.js?v=4`).catch((error) => {
        console.warn("[huddle] voice tuner unavailable", error);
      }),
    ]);

    const source = context.createMediaStreamSource(raw);
    const node = new AudioWorkletNode(context, "mic-processor", {
      numberOfInputs: 1,
      numberOfOutputs: 1,
      outputChannelCount: [1],
      channelCount: 1,
      channelCountMode: "explicit",
      processorOptions: { ...settings, initialGainDb: readSettledGain() },
    });
    const destination = new MediaStreamAudioDestinationNode(context, {
      channelCount: 1,
    });
    source.connect(node);
    // The effect sits between the cleaned-up voice and the wire. Swapping it
    // rewires these nodes only; `destination` (and so the track) stays put.
    let effect = buildVoiceEffect(context, settings.voiceEffect, settings.characterVoice);
    let tuneKey: { scale: number[] | null; offset: number } = { scale: null, offset: 0 };
    // What the tuner is told besides the key, kept to tell a rebuilt one.
    let tuneSong: { id: string | null; melody: readonly number[] | null } = { id: null, melody: null };
    let tuneClock: { positionMs: number; at: number; playing: boolean } | null = null;
    const tellTuner = (target: typeof effect) => {
      target.tune?.({ style: current.tuneStyle });
      target.setKey?.(tuneKey.scale, tuneKey.offset);
      target.tune?.({ song: tuneSong.id, melody: tuneSong.melody ? [...tuneSong.melody] : null });
      if (tuneClock) target.tune?.({ clock: tuneClock });
    };
    const delayNode = context.createDelay(5.0);
    delayNode.delayTime.value = Math.max(0, Math.min(2, (settings.delayMs || 0) / 1000));
    node.connect(effect.input);
    effect.output.connect(delayNode);
    delayNode.connect(destination);

    let current = settings;
    tellTuner(effect);

    // Karaoke lead: the song, on its own track (`karaoke`), lined up with the
    // voice: held back by as long as the voice takes to get here after you
    // heard it, then through the same sync delay as the voice. Kept apart so
    // listeners set the song's level with the bot's slider and yours with yours.
    const karaokeOut = new MediaStreamAudioDestinationNode(context, { channelCount: 2 });
    const karaokeDelay = context.createDelay(5.0);
    karaokeDelay.delayTime.value = delayNode.delayTime.value;
    karaokeDelay.connect(karaokeOut);
    let music: { stream: MediaStream; source: MediaStreamAudioSourceNode; align: DelayNode; level: GainNode; outputLatency: number } | null = null;
    // The voice reaches the wire this long after you heard the song: the
    // capture, the cleanup worklet (21 ms), and the tuner (1664 + 128 samples).
    const voiceLag = () => {
      const capture = Number((raw.getAudioTracks()[0]?.getSettings?.() as { latency?: number } | undefined)?.latency);
      return (Number.isFinite(capture) && capture > 0 ? capture : 0.01) + (context?.baseLatency || 0) + 0.021 + 1792 / 48000;
    };
    const alignMusic = () => {
      if (!music || !context) return;
      const seconds = music.outputLatency + voiceLag() + current.karaokeOffsetMs / 1000;
      music.align.delayTime.setTargetAtTime(Math.max(0, Math.min(1.4, seconds)), context.currentTime, 0.05);
    };
    const stopMusic = () => {
      if (!music || !context) return;
      const old = music;
      music = null;
      old.level.gain.setTargetAtTime(0, context.currentTime, 0.08);
      setTimeout(() => {
        try {
          old.source.disconnect();
          old.align.disconnect();
          old.level.disconnect();
        } catch {
          // Already torn down.
        }
      }, 500);
    };

    const listeners = new Set<(telemetry: MicTelemetry) => void>();
    let rnnoiseReady = false;
    let settledGain: number | null = null;
    let savedAt = 0;
    node.port.onmessage = (event) => {
      const message = event.data;
      if (message?.type === "telemetry") {
        const telemetry = message as MicTelemetry;
        // Only while you talk: that is when auto-gain is actually learning.
        if (current.autoGain && telemetry.vad > 0) {
          settledGain = telemetry.gainDb;
          if (Date.now() - savedAt > 5000) {
            savedAt = Date.now();
            saveSettledGain(settledGain);
          }
        }
        for (const listener of listeners) listener(telemetry);
      } else if (message?.type === "rnnoise") {
        rnnoiseReady = Boolean(message.ready);
      }
    };

    // Fetched for everyone: besides denoising in its own modes, RNNoise is the
    // speech detector the gate relies on in all of them, so a swallow or a sip
    // of tea does not open your mic. The mode argument is kept so a failed
    // fetch is retried on the next change.
    let requested = false;
    const ensureRnnoise = (_mode: SuppressionMode) => {
      if (requested) return;
      requested = true;
      loadRnnoise().then(
        // A copy, not a transfer: the buffer is cached for the next chain.
        (bytes) => node.port.postMessage({ type: "wasm", bytes: bytes.slice(0) }),
        () => {
          requested = false;
        },
      );
    };
    ensureRnnoise(settings.mode);

    context.onstatechange = () => window.dispatchEvent(new Event(MIC_STATE_EVENT));

    const chain: MicChain = {
      stream: destination.stream,
      karaoke: karaokeOut.stream,
      raw,
      processing: true,
      get rnnoise() {
        return rnnoiseReady;
      },
      get live() {
        return context?.state === "running";
      },
      update(next) {
        // Live settings: a slider moving must not rebuild the track, or every
        // peer renegotiates and the room hears a dropout.
        node.port.postMessage({ type: "settings", ...next });
        if (next.mode) ensureRnnoise(next.mode);
        if (typeof next.delayMs === "number" && context) {
          const clamped = Math.max(0, Math.min(2000, next.delayMs));
          delayNode.delayTime.setTargetAtTime(clamped / 1000, context.currentTime, 0.05);
          karaokeDelay.delayTime.setTargetAtTime(clamped / 1000, context.currentTime, 0.05);
        }

        const previous = current;
        current = { ...current, ...next };
        if (current.mode !== previous.mode) applyCapture(raw, current, true);
        const voiceChanged = current.voiceEffect === "character" && JSON.stringify(current.characterVoice ?? null) !== JSON.stringify(previous.characterVoice ?? null);
        if (context && (current.voiceEffect !== previous.voiceEffect || voiceChanged)) {
          try {
            node.disconnect();
          } catch {
            // Not connected.
          }
          effect.dispose();
          effect = buildVoiceEffect(context, current.voiceEffect, current.characterVoice);
          tellTuner(effect);
          node.connect(effect.input);
          effect.output.connect(delayNode);
        }
        if (current.tuneStyle !== previous.tuneStyle) effect.tune?.({ style: current.tuneStyle });
        if (current.karaokeOffsetMs !== previous.karaokeOffsetMs) alignMusic();
      },
      setTuneKey(key, shift = 0) {
        const scale = camelotScale(key);
        const offset = scale && Number.isFinite(shift) ? shift : 0;
        if (String(scale) === String(tuneKey.scale) && offset === tuneKey.offset) return;
        tuneKey = { scale, offset };
        effect.setKey?.(scale, offset);
      },
      setTuneSong(id, melody) {
        if (id === tuneSong.id && melody === tuneSong.melody) return;
        const newSong = id !== tuneSong.id;
        tuneSong = { id, melody };
        effect.tune?.(newSong ? { song: id, melody: melody ? [...melody] : null } : { melody: melody ? [...melody] : null });
      },
      setTuneClock(positionMs, playing) {
        if (!context) return;
        tuneClock = { positionMs, at: context.currentTime, playing };
        effect.tune?.({ clock: tuneClock });
      },
      setKaraokeMusic(stream, outputLatency = 0.03) {
        if (!context) return;
        if (!stream || !stream.getAudioTracks().some((track) => track.readyState === "live")) {
          stopMusic();
          return;
        }
        if (music?.stream === stream) {
          music.outputLatency = outputLatency;
          alignMusic();
          return;
        }
        stopMusic();
        try {
          const source = context.createMediaStreamSource(stream);
          const align = context.createDelay(1.5);
          const level = context.createGain();
          // As loud as the bot sends it (listeners have its slider); faded in, not switched.
          level.gain.value = 0;
          level.gain.setTargetAtTime(1, context.currentTime, 0.15);
          source.connect(align).connect(level).connect(karaokeDelay);
          music = { stream, source, align, level, outputLatency };
          align.delayTime.value = Math.max(0, Math.min(1.4, outputLatency + voiceLag() + current.karaokeOffsetMs / 1000));
        } catch (error) {
          console.warn("[huddle] karaoke mix unavailable", error);
        }
      },
      onTelemetry(listener) {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      resume() {
        if (context && context.state !== "running") {
          void context.resume().catch(() => undefined);
        }
      },
      stop() {
        listeners.clear();
        stopMusic();
        node.port.onmessage = null;
        if (settledGain !== null) saveSettledGain(settledGain);
        if (context) context.onstatechange = null;
        try {
          source.disconnect();
          node.disconnect();
          effect.dispose();
        } catch {
          // Already torn down.
        }
        destination.stream.getTracks().forEach((track) => track.stop());
        karaokeOut.stream.getTracks().forEach((track) => track.stop());
        raw.getTracks().forEach((track) => track.stop());
        void context?.close().catch(() => undefined);
      },
    };
    return chain;
  } catch (error) {
    // Anything at all going wrong here costs the processing, never the call.
    console.warn("[huddle] microphone processing unavailable", error);
    return rawChain(raw, context);
  }
}

/**
 * A stand-in for a microphone that could not be opened (permission refused or
 * withdrawn, no device). It sends silence, so you can still sit in voice and
 * listen instead of being turned away or dropped.
 */
export function silentMicChain(): MicChain {
  const context = new AudioContext();
  const destination = context.createMediaStreamDestination();
  const stream = destination.stream;
  return {
    stream,
    raw: stream,
    processing: false,
    rnnoise: false,
    silent: true,
    live: true,
    update() {},
    setTuneKey() {},
    setTuneSong() {},
    setTuneClock() {},
    setKaraokeMusic() {},
    onTelemetry() {
      return () => undefined;
    },
    resume() {
      void context.resume().catch(() => undefined);
    },
    stop() {
      stream.getTracks().forEach((track) => track.stop());
      void context.close().catch(() => undefined);
    },
  };
}
