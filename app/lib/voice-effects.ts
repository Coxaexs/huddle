"use client";

/**
 * Voice effects: a small Web Audio graph spliced between the mic worklet and
 * the destination whose track goes on the wire (see `mic-chain.ts`).
 *
 * Built from native nodes only, so they cost next to nothing and need no extra
 * download. Swapping effects rewires these nodes but keeps the destination, so
 * the outgoing track never changes and peers do not renegotiate mid-call.
 *
 * The noise gate runs before this, in the worklet, so a reverb tail is the
 * only thing an effect can add while you are silent.
 */

export type VoiceEffect = "none" | "singer" | "vampire" | "gramophone" | "character";

export const VOICE_EFFECTS: Array<{ id: VoiceEffect; label: string; hint: string }> = [
  { id: "none", label: "None", hint: "Your normal voice" },
  { id: "singer", label: "Singing voice", hint: "Autotune: snapped onto the note, with a little studio polish. For karaoke, or any time" },
  { id: "vampire", label: "Vampire", hint: "Deep, doubled and echoing, as if from a crypt" },
  { id: "gramophone", label: "Gramophone", hint: "An old recording in a wood-panelled lecture hall" },
  { id: "character", label: "Character voice", hint: "Your own voice turned toward your character's: measured once, set by their race" },
];

export type CharacterRace =
  | "human" | "dwarf" | "elf" | "halfling" | "gnome" | "half-orc" | "tiefling" | "dragonborn" | "goliath" | "elder" | "ghost";

export const CHARACTER_RACES: CharacterRace[] = ["human", "dwarf", "elf", "halfling", "gnome", "half-orc", "tiefling", "dragonborn", "goliath", "elder", "ghost"];

/** A character's voice: how far to move the pitch and how to shape the tone and the room. */
export interface CharacterVoice {
  race: CharacterRace;
  /** Semitones, + higher. */
  pitch: number;
  /** dB: chest (low shelf at 220 Hz), presence (2.8 kHz), air (high shelf at 6 kHz). */
  low: number;
  presence: number;
  high: number;
  /** Hz: everything below is cut. */
  lowCut: number;
  /** Saturation (1 = none). */
  drive: number;
  /** A tremble in the voice, 0..0.15. */
  wobble: number;
  room: { seconds: number; decay: number; darkness: number; wet: number } | null;
  /** A second voice a few ms behind (a tiefling's, a ghost's). */
  double: { ms: number; level: number } | null;
  /** What the measuring found: the voice's middle pitch and its brightness. */
  measured?: { pitchHz: number; brightnessHz: number } | null;
}

type Preset = Omit<CharacterVoice, "race" | "measured"> & { bright: number };

/**
 * Where each race's voice sits, before your own voice is taken into account.
 * `bright` is how bright (spectral centroid, Hz) the result should sound.
 */
const PRESETS: Record<CharacterRace, Preset> = {
  human: { pitch: 0, low: 0, presence: 1.5, high: 0, lowCut: 80, drive: 1, wobble: 0, room: null, double: null, bright: 1700 },
  dwarf: { pitch: -2.5, low: 5, presence: 1, high: -3, lowCut: 60, drive: 1.4, wobble: 0, room: { seconds: 0.9, decay: 3, darkness: 0.55, wet: 0.12 }, double: null, bright: 1300 },
  elf: { pitch: 1, low: -2, presence: 1, high: 3.5, lowCut: 140, drive: 1, wobble: 0, room: { seconds: 1.6, decay: 2.6, darkness: 0.3, wet: 0.1 }, double: null, bright: 2300 },
  halfling: { pitch: 2.5, low: -3, presence: 3, high: 1.5, lowCut: 170, drive: 1, wobble: 0, room: null, double: null, bright: 2400 },
  gnome: { pitch: 3.5, low: -4, presence: 4, high: 2, lowCut: 190, drive: 1, wobble: 0, room: null, double: null, bright: 2600 },
  "half-orc": { pitch: -3, low: 6, presence: 2.5, high: -2, lowCut: 55, drive: 2, wobble: 0, room: null, double: null, bright: 1400 },
  tiefling: { pitch: -1, low: 2, presence: 1, high: -2, lowCut: 80, drive: 1.2, wobble: 0, room: { seconds: 1.4, decay: 2.8, darkness: 0.6, wet: 0.14 }, double: { ms: 18, level: 0.35 }, bright: 1500 },
  dragonborn: { pitch: -3.5, low: 6, presence: 2, high: -2.5, lowCut: 50, drive: 2.4, wobble: 0, room: { seconds: 1.2, decay: 3, darkness: 0.6, wet: 0.1 }, double: null, bright: 1250 },
  goliath: { pitch: -2, low: 6, presence: 1, high: -1, lowCut: 50, drive: 1.3, wobble: 0, room: { seconds: 2, decay: 2.4, darkness: 0.5, wet: 0.12 }, double: null, bright: 1400 },
  elder: { pitch: -0.5, low: -2, presence: 2, high: -1.5, lowCut: 150, drive: 1.2, wobble: 0.07, room: { seconds: 0.8, decay: 3, darkness: 0.45, wet: 0.08 }, double: null, bright: 1600 },
  ghost: { pitch: -1, low: -3, presence: 0, high: 2, lowCut: 200, drive: 1, wobble: 0.04, room: { seconds: 3, decay: 2, darkness: 0.35, wet: 0.35 }, double: { ms: 26, level: 0.5 }, bright: 2000 },
};

const clampTo = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value));

/**
 * A character's voice for this person: the race's shape, fitted to how they
 * sound. A deep voice is moved down less to be a dwarf (and more to be a
 * gnome); the result stays within what a throat can do (80-320 Hz). A bright
 * voice gets more of its top taken off to sound dark, a dull one less.
 */
export function designCharacterVoice(race: CharacterRace, measured?: { pitchHz: number; brightnessHz: number } | null): CharacterVoice {
  const preset = PRESETS[race] ?? PRESETS.human;
  const { bright, ...shape } = preset;
  let pitch = shape.pitch;
  let high = shape.high;
  if (measured && measured.pitchHz > 0) {
    const target = clampTo(measured.pitchHz * Math.pow(2, pitch / 12), 80, 320);
    pitch = 12 * Math.log2(target / measured.pitchHz);
  }
  if (measured && measured.brightnessHz > 0) {
    high = clampTo(shape.high + ((bright - measured.brightnessHz) / bright) * 8, -9, 7);
  }
  return { race, ...shape, pitch: Math.round(pitch * 10) / 10, high: Math.round(high * 10) / 10, measured: measured ?? null };
}

/**
 * Listens to you for a few seconds and finds the middle of your voice's pitch
 * (autocorrelation, 70-400 Hz) and how bright it is (spectral centroid). It all
 * happens here in the browser; nothing is recorded or sent anywhere.
 */
export async function measureVoice(deviceId: string | undefined, seconds: number, onProgress?: (share: number) => void): Promise<{ pitchHz: number; brightnessHz: number; voiced: number }> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { deviceId: deviceId ? { exact: deviceId } : undefined, echoCancellation: false, noiseSuppression: true, autoGainControl: false },
  });
  const context = new AudioContext();
  try {
    const source = context.createMediaStreamSource(stream);
    const analyser = context.createAnalyser();
    analyser.fftSize = 2048;
    source.connect(analyser);
    const time = new Float32Array(analyser.fftSize);
    const freq = new Float32Array(analyser.frequencyBinCount);
    const pitches: number[] = [];
    const centroids: number[] = [];
    const rate = context.sampleRate;
    const started = performance.now();
    let frames = 0;
    while (performance.now() - started < seconds * 1000) {
      await new Promise((resolve) => setTimeout(resolve, 40));
      frames++;
      onProgress?.(Math.min(1, (performance.now() - started) / (seconds * 1000)));
      analyser.getFloatTimeDomainData(time);
      let energy = 0;
      for (const v of time) energy += v * v;
      if (Math.sqrt(energy / time.length) < 0.012) continue;
      // Pitch: the lag with the strongest normalised autocorrelation in 70-400 Hz.
      const minLag = Math.floor(rate / 400);
      const maxLag = Math.floor(rate / 70);
      let bestLag = 0;
      let best = 0;
      for (let lag = minLag; lag <= maxLag; lag++) {
        let sum = 0;
        let a = 0;
        let b = 0;
        for (let i = 0; i + lag < time.length; i++) {
          sum += time[i] * time[i + lag];
          a += time[i] * time[i];
          b += time[i + lag] * time[i + lag];
        }
        const r = sum / Math.sqrt(a * b || 1);
        if (r > best) {
          best = r;
          bestLag = lag;
        }
      }
      if (best > 0.6 && bestLag) pitches.push(rate / bestLag);
      // Brightness: where the energy sits, 100 Hz - 8 kHz.
      analyser.getFloatFrequencyData(freq);
      let weighted = 0;
      let total = 0;
      for (let k = 0; k < freq.length; k++) {
        const hz = (k * rate) / analyser.fftSize;
        if (hz < 100 || hz > 8000) continue;
        const magnitude = Math.pow(10, freq[k] / 20);
        weighted += magnitude * hz;
        total += magnitude;
      }
      if (total > 0) centroids.push(weighted / total);
    }
    const median = (values: number[]) => {
      if (!values.length) return 0;
      const sorted = [...values].sort((x, y) => x - y);
      return sorted[Math.floor(sorted.length / 2)];
    };
    return { pitchHz: Math.round(median(pitches)), brightnessHz: Math.round(median(centroids)), voiced: frames ? pitches.length / frames : 0 };
  } finally {
    stream.getTracks().forEach((track) => track.stop());
    void context.close();
  }
}

export interface VoiceEffectGraph {
  input: AudioNode;
  output: AudioNode;
  /** The singing voice's key: the notes it pulls you onto (see camelotScale), null for any note. */
  setKey?(scale: number[] | null, offset: number): void;
  /** Anything else for the tuner: its style, the song, its melody and clock (see public/tune-worklet.js). */
  tune?(message: Record<string, unknown>): void;
  dispose(): void;
}

/**
 * A key in Camelot notation ("8A", "11B") as the notes in it: pitch classes,
 * C = 0. A minor key and its relative major (8A, 8B) share their notes, so the
 * number is all that matters. Null for anything else.
 */
export function camelotScale(key?: string | null): number[] | null {
  const match = /^(\d{1,2})\s*([AB])$/i.exec((key || "").trim());
  const number = match ? Number(match[1]) : 0;
  if (number < 1 || number > 12) return null;
  // 8B is C major and each step round the wheel is a fifth (seven semitones).
  const tonic = ((((number - 8) * 7) % 12) + 12) % 12;
  return [0, 2, 4, 5, 7, 9, 11].map((step) => (tonic + step) % 12);
}

/** A decaying noise burst: a cheap, convincing room for a ConvolverNode. */
function impulse(context: BaseAudioContext, seconds: number, decay: number, darkness: number): AudioBuffer {
  const length = Math.floor(context.sampleRate * seconds);
  const buffer = context.createBuffer(2, length, context.sampleRate);
  for (let channel = 0; channel < 2; channel++) {
    const data = buffer.getChannelData(channel);
    let last = 0;
    for (let i = 0; i < length; i++) {
      const white = Math.random() * 2 - 1;
      // One-pole low-pass: higher darkness rolls the room's top end off.
      last = last * darkness + white * (1 - darkness);
      data[i] = last * Math.pow(1 - i / length, decay);
    }
  }
  return buffer;
}

/** Gentle tape/valve-style saturation. */
function saturationCurve(amount: number): Float32Array<ArrayBuffer> {
  const samples = 1024;
  const curve = new Float32Array(new ArrayBuffer(samples * 4));
  for (let i = 0; i < samples; i++) {
    const x = (i / (samples - 1)) * 2 - 1;
    curve[i] = Math.tanh(x * amount) / Math.tanh(amount);
  }
  return curve;
}

export function buildVoiceEffect(context: AudioContext, effect: VoiceEffect, character?: CharacterVoice | null): VoiceEffectGraph {
  const input = context.createGain();
  const output = context.createGain();
  const nodes: AudioNode[] = [input, output];
  const sources: AudioScheduledSourceNode[] = [];
  let setKey: VoiceEffectGraph["setKey"];
  let tune: VoiceEffectGraph["tune"];
  const track = <T extends AudioNode>(node: T): T => {
    nodes.push(node);
    return node;
  };

  if (effect === "singer") {
    // The autotune first (public/tune-worklet.js, loaded with the
    // mic worklet). Where it could not load, the polish alone still helps.
    let head: AudioNode = input;
    try {
      const tuner = track(new AudioWorkletNode(context, "pitch-tune", {
        numberOfInputs: 1,
        numberOfOutputs: 1,
        outputChannelCount: [1],
        channelCount: 1,
        channelCountMode: "explicit",
      }));
      input.connect(tuner);
      head = tuner;
      setKey = (scale, offset) => tuner.port.postMessage({ scale, offset });
      tune = (message) => tuner.port.postMessage(message);
    } catch {
      // No tuner, then.
    }

    // The polish a vocal gets before it sits on a track: the rumble out, a
    // little less boxiness, steady dynamics, presence and air.
    const rumble = track(context.createBiquadFilter());
    rumble.type = "highpass";
    rumble.frequency.value = 90;
    rumble.Q.value = 0.7;
    const box = track(context.createBiquadFilter());
    box.type = "peaking";
    box.frequency.value = 300;
    box.Q.value = 1;
    box.gain.value = -2;
    const squeeze = track(context.createDynamicsCompressor());
    squeeze.threshold.value = -26;
    squeeze.knee.value = 12;
    squeeze.ratio.value = 3;
    squeeze.attack.value = 0.006;
    squeeze.release.value = 0.2;
    const presence = track(context.createBiquadFilter());
    presence.type = "peaking";
    presence.frequency.value = 3200;
    presence.Q.value = 0.9;
    presence.gain.value = 3;
    const air = track(context.createBiquadFilter());
    air.type = "highshelf";
    air.frequency.value = 10000;
    air.gain.value = 2.5;
    head.connect(rumble).connect(box).connect(squeeze).connect(presence).connect(air);

    // A small, quiet room: enough to sound finished, too short to hear as an
    // echo (a long plate here came across as one).
    const room = track(context.createConvolver());
    room.buffer = impulse(context, 0.45, 4, 0.4);
    const wet = track(context.createGain());
    wet.gain.value = 0.07;
    air.connect(room).connect(wet).connect(output);
    air.connect(output);
    // The compressor's squeeze, made back up.
    output.gain.value = 1.25;
  } else if (effect === "vampire") {
    // Weight in the chest, the sibilance pulled back.
    const low = track(context.createBiquadFilter());
    low.type = "lowshelf";
    low.frequency.value = 220;
    low.gain.value = 7;
    const air = track(context.createBiquadFilter());
    air.type = "highshelf";
    air.frequency.value = 4500;
    air.gain.value = -7;
    input.connect(low).connect(air);

    // A second, slowly drifting copy a few ms behind: the voice no longer
    // sounds like one throat.
    const ghost = track(context.createDelay(0.1));
    ghost.delayTime.value = 0.024;
    const lfo = track(context.createOscillator());
    lfo.frequency.value = 0.35;
    const depth = track(context.createGain());
    depth.gain.value = 0.006;
    lfo.connect(depth).connect(ghost.delayTime);
    lfo.start();
    sources.push(lfo);
    const ghostLevel = track(context.createGain());
    ghostLevel.gain.value = 0.55;
    air.connect(ghost).connect(ghostLevel);

    // A long, dark stone room.
    const crypt = track(context.createConvolver());
    crypt.buffer = impulse(context, 2.8, 2.4, 0.6);
    const wet = track(context.createGain());
    wet.gain.value = 0.32;
    air.connect(crypt).connect(wet);

    const dry = track(context.createGain());
    dry.gain.value = 0.85;
    air.connect(dry);
    dry.connect(output);
    ghostLevel.connect(output);
    wet.connect(output);
    // The doubled voice and the room add up; bring it back to normal loudness.
    output.gain.value = 0.6;
  } else if (effect === "gramophone") {
    // The narrow band of an old recording.
    const highpass = track(context.createBiquadFilter());
    highpass.type = "highpass";
    highpass.frequency.value = 320;
    highpass.Q.value = 0.8;
    const lowpass = track(context.createBiquadFilter());
    lowpass.type = "lowpass";
    lowpass.frequency.value = 3600;
    lowpass.Q.value = 0.9;
    // The horn's honk.
    const horn = track(context.createBiquadFilter());
    horn.type = "peaking";
    horn.frequency.value = 1400;
    horn.Q.value = 1.2;
    horn.gain.value = 5;
    const warmth = track(context.createWaveShaper());
    warmth.curve = saturationCurve(2.2);
    warmth.oversample = "2x";
    input.connect(highpass).connect(horn).connect(warmth).connect(lowpass);

    // A small wood-panelled hall: short and warm.
    const hall = track(context.createConvolver());
    hall.buffer = impulse(context, 1.1, 3, 0.45);
    const wet = track(context.createGain());
    wet.gain.value = 0.2;
    lowpass.connect(hall).connect(wet).connect(output);

    const dry = track(context.createGain());
    dry.gain.value = 0.9;
    lowpass.connect(dry).connect(output);
    // Saturation and the horn peak lift the level; match a plain voice.
    output.gain.value = 0.7;
  } else if (effect === "character") {
    const voice = character ?? designCharacterVoice("human");
    // The pitch, moved by a fixed step with the voice's own formants kept
    // (the singing voice's worklet, told to hold one shift).
    let head: AudioNode = input;
    if (Math.abs(voice.pitch) >= 0.2) {
      try {
        const shifter = track(new AudioWorkletNode(context, "pitch-tune", {
          numberOfInputs: 1,
          numberOfOutputs: 1,
          outputChannelCount: [1],
          channelCount: 1,
          channelCountMode: "explicit",
        }));
        shifter.port.postMessage({ fixed: voice.pitch, strength: 1 });
        input.connect(shifter);
        head = shifter;
      } catch {
        // No worklet: the tone alone still carries a lot of it.
      }
    }
    const cut = track(context.createBiquadFilter());
    cut.type = "highpass";
    cut.frequency.value = voice.lowCut;
    cut.Q.value = 0.7;
    const chest = track(context.createBiquadFilter());
    chest.type = "lowshelf";
    chest.frequency.value = 220;
    chest.gain.value = voice.low;
    const presence = track(context.createBiquadFilter());
    presence.type = "peaking";
    presence.frequency.value = 2800;
    presence.Q.value = 0.9;
    presence.gain.value = voice.presence;
    const air = track(context.createBiquadFilter());
    air.type = "highshelf";
    air.frequency.value = 6000;
    air.gain.value = voice.high;
    head.connect(cut).connect(chest).connect(presence).connect(air);
    let last: AudioNode = air;
    if (voice.drive > 1.05) {
      const grit = track(context.createWaveShaper());
      grit.curve = saturationCurve(voice.drive);
      grit.oversample = "2x";
      last.connect(grit);
      last = grit;
    }
    if (voice.wobble > 0) {
      // An old voice's tremble: a slow swell in loudness.
      const tremble = track(context.createGain());
      tremble.gain.value = 1 - voice.wobble;
      const lfo = track(context.createOscillator());
      lfo.frequency.value = 5.5;
      const depth = track(context.createGain());
      depth.gain.value = voice.wobble;
      lfo.connect(depth).connect(tremble.gain);
      lfo.start();
      sources.push(lfo);
      last.connect(tremble);
      last = tremble;
    }
    const dry = track(context.createGain());
    dry.gain.value = 0.9;
    last.connect(dry).connect(output);
    if (voice.double) {
      const ghost = track(context.createDelay(0.1));
      ghost.delayTime.value = voice.double.ms / 1000;
      const lfo = track(context.createOscillator());
      lfo.frequency.value = 0.3;
      const depth = track(context.createGain());
      depth.gain.value = 0.004;
      lfo.connect(depth).connect(ghost.delayTime);
      lfo.start();
      sources.push(lfo);
      const level = track(context.createGain());
      level.gain.value = voice.double.level;
      last.connect(ghost).connect(level).connect(output);
    }
    if (voice.room) {
      const room = track(context.createConvolver());
      room.buffer = impulse(context, voice.room.seconds, voice.room.decay, voice.room.darkness);
      const wet = track(context.createGain());
      wet.gain.value = voice.room.wet;
      last.connect(room).connect(wet).connect(output);
    }
    // The chest boost, the grit and a second voice add up; back to a plain voice's level.
    output.gain.value = voice.drive > 1.5 || voice.double ? 0.68 : voice.low > 3 ? 0.78 : 0.9;
  } else {
    input.connect(output);
  }

  return {
    input,
    output,
    setKey,
    tune,
    dispose() {
      for (const source of sources) {
        try {
          source.stop();
        } catch {
          // Already stopped.
        }
      }
      for (const node of nodes) {
        try {
          node.disconnect();
        } catch {
          // Already disconnected.
        }
      }
    },
  };
}
