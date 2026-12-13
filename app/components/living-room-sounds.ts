/**
 * The little sounds the Living Room's things make when touched: a lamp's
 * switch, the cat purring, a guitar strum, popcorn, the clock's chime. All
 * synthesised on one shared AudioContext, so nothing is fetched and nothing
 * goes over the call (everyone else's tab plays its own when told).
 */

let shared: AudioContext | null = null;
let quiet = false;
let level = 0.6;

/** Deafened means deafened; the volume follows the room's ambience slider. */
export function setThingSound(options: { muted?: boolean; volume?: number }) {
  if (options.muted !== undefined) quiet = options.muted;
  if (options.volume !== undefined) level = Math.max(0, Math.min(1, options.volume));
}

function audio(): { context: AudioContext; out: GainNode } | null {
  if (quiet || level <= 0) return null;
  try {
    shared ??= new AudioContext();
  } catch {
    return null;
  }
  const context = shared;
  if (context.state === "suspended") void context.resume().catch(() => undefined);
  const out = context.createGain();
  out.gain.value = 0.25 + level * 0.75;
  out.connect(context.destination);
  // Each sound has its own output; let it go once it is done.
  setTimeout(() => out.disconnect(), 6000);
  return { context, out };
}

let noiseBuffer: AudioBuffer | null = null;
function noise(context: AudioContext) {
  if (noiseBuffer && noiseBuffer.sampleRate === context.sampleRate) return noiseBuffer;
  const buffer = context.createBuffer(1, context.sampleRate * 2, context.sampleRate);
  const data = buffer.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
  noiseBuffer = buffer;
  return buffer;
}

function envelope(context: AudioContext, out: AudioNode, at: number, attack: number, peak: number, release: number) {
  const gain = context.createGain();
  gain.gain.setValueAtTime(0.0001, at);
  gain.gain.exponentialRampToValueAtTime(peak, at + attack);
  gain.gain.exponentialRampToValueAtTime(0.0001, at + attack + release);
  gain.connect(out);
  return gain;
}

function tone(context: AudioContext, out: AudioNode, type: OscillatorType, frequency: number, at: number, attack: number, peak: number, release: number) {
  const osc = context.createOscillator();
  osc.type = type;
  osc.frequency.setValueAtTime(frequency, at);
  osc.connect(envelope(context, out, at, attack, peak, release));
  osc.start(at);
  osc.stop(at + attack + release + 0.05);
  return osc;
}

function burst(context: AudioContext, out: AudioNode, at: number, filter: BiquadFilterType, frequency: number, q: number, peak: number, length: number) {
  const source = context.createBufferSource();
  source.buffer = noise(context);
  source.loop = true;
  const band = context.createBiquadFilter();
  band.type = filter;
  band.frequency.setValueAtTime(frequency, at);
  band.Q.value = q;
  source.connect(band).connect(envelope(context, out, at, 0.004, peak, length));
  source.start(at, Math.random() * 1.5);
  source.stop(at + length + 0.05);
  return { source, band };
}

/** A wall switch's click. */
export function playSwitch(on: boolean) {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  burst(a.context, a.out, now, "bandpass", on ? 3200 : 2400, 4, 0.5, 0.03);
  tone(a.context, a.out, "square", on ? 1800 : 1300, now, 0.002, 0.04, 0.02);
}

/** A lit match, a whoosh and the fire catching. */
export function playIgnite() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  burst(a.context, a.out, now, "highpass", 3500, 0.7, 0.25, 0.12);
  const { band } = burst(a.context, a.out, now + 0.08, "lowpass", 300, 0.8, 0.5, 0.9);
  band.frequency.exponentialRampToValueAtTime(1800, now + 0.5);
}

/** Embers hissing out. */
export function playDouse() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  const { band } = burst(a.context, a.out, now, "highpass", 2000, 0.5, 0.3, 1.1);
  band.frequency.exponentialRampToValueAtTime(6000, now + 1);
}

/** Curtain rings sliding along the rod. */
export function playCurtains() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  for (let i = 0; i < 7; i++) {
    const at = now + i * 0.06 + Math.random() * 0.02;
    tone(a.context, a.out, "triangle", 2600 + Math.random() * 900, at, 0.002, 0.05, 0.05);
  }
  burst(a.context, a.out, now, "bandpass", 900, 0.6, 0.12, 0.5);
}

/** A cat's purr: low noise, pulsing about 25 times a second. */
export function playPurr() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  const source = context.createBufferSource();
  source.buffer = noise(context);
  source.loop = true;
  const low = context.createBiquadFilter();
  low.type = "lowpass";
  low.frequency.value = 260;
  const pulse = context.createGain();
  pulse.gain.value = 0.5;
  const lfo = context.createOscillator();
  lfo.frequency.value = 24;
  const depth = context.createGain();
  depth.gain.value = 0.5;
  lfo.connect(depth).connect(pulse.gain);
  const body = context.createGain();
  body.gain.setValueAtTime(0.0001, now);
  body.gain.exponentialRampToValueAtTime(0.9, now + 0.25);
  body.gain.setValueAtTime(0.9, now + 1.6);
  body.gain.exponentialRampToValueAtTime(0.0001, now + 2.4);
  source.connect(low).connect(pulse).connect(body).connect(out);
  source.start(now);
  lfo.start(now);
  source.stop(now + 2.5);
  lfo.stop(now + 2.5);
  // A small "mrrp" on top.
  const chirp = context.createOscillator();
  chirp.type = "sawtooth";
  chirp.frequency.setValueAtTime(420, now);
  chirp.frequency.exponentialRampToValueAtTime(640, now + 0.12);
  chirp.frequency.exponentialRampToValueAtTime(380, now + 0.22);
  const vowel = context.createBiquadFilter();
  vowel.type = "bandpass";
  vowel.frequency.value = 900;
  vowel.Q.value = 3;
  chirp.connect(vowel).connect(envelope(context, out, now, 0.03, 0.12, 0.2));
  chirp.start(now);
  chirp.stop(now + 0.3);
}

/** Blåhaj's squeak. */
export function playSqueak() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  const osc = context.createOscillator();
  osc.type = "triangle";
  osc.frequency.setValueAtTime(900, now);
  osc.frequency.exponentialRampToValueAtTime(1500, now + 0.08);
  osc.frequency.exponentialRampToValueAtTime(700, now + 0.22);
  osc.connect(envelope(context, out, now, 0.02, 0.3, 0.23));
  osc.start(now);
  osc.stop(now + 0.3);
}

/** A plucked string (Karplus-Strong, run ahead of time into a buffer). */
function pluck(context: AudioContext, frequency: number, seconds: number, brightness = 0.5) {
  const rate = context.sampleRate;
  const buffer = context.createBuffer(1, Math.floor(rate * seconds), rate);
  const data = buffer.getChannelData(0);
  const period = Math.max(2, Math.round(rate / frequency));
  const line = new Float32Array(period);
  for (let i = 0; i < period; i++) line[i] = Math.random() * 2 - 1;
  let last = 0;
  const damping = 0.996 - (1 - brightness) * 0.004;
  for (let i = 0; i < data.length; i++) {
    const k = i % period;
    const value = line[k];
    data[i] = value;
    line[k] = damping * (value + last) * 0.5;
    last = value;
  }
  return buffer;
}

const strumCache = new Map<string, AudioBuffer[]>();
/** A strum across six strings: one of a few friendly open chords. */
export function playStrum() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const chords = [
    [82.41, 123.47, 164.81, 207.65, 246.94, 329.63], // E
    [110, 164.81, 220, 277.18, 329.63, 440], // A
    [98, 123.47, 146.83, 196, 246.94, 392], // G
    [130.81, 164.81, 196, 261.63, 329.63, 392], // C
  ];
  const which = Math.floor(Math.random() * chords.length);
  const key = `${context.sampleRate}:${which}`;
  let strings = strumCache.get(key);
  if (!strings) {
    strings = chords[which].map((f) => pluck(context, f, 2.6, 0.6));
    strumCache.set(key, strings);
  }
  const now = context.currentTime;
  const body = context.createBiquadFilter();
  body.type = "peaking";
  body.frequency.value = 220;
  body.gain.value = 6;
  body.connect(out);
  strings.forEach((buffer, i) => {
    const source = context.createBufferSource();
    source.buffer = buffer;
    const gain = context.createGain();
    gain.gain.value = 0.32;
    source.connect(gain).connect(body);
    source.start(now + i * 0.028);
  });
}

/** Popcorn: a handful of pops. */
export function playPops(count = 7) {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  for (let i = 0; i < count; i++) {
    const at = now + Math.random() * 0.7;
    burst(a.context, a.out, at, "bandpass", 1200 + Math.random() * 1600, 2, 0.35, 0.03 + Math.random() * 0.03);
  }
}

/** The globe whirring round on its axis. */
export function playWhirr() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  const { band } = burst(a.context, a.out, now, "bandpass", 700, 1.2, 0.18, 1.4);
  band.frequency.exponentialRampToValueAtTime(240, now + 1.4);
}

/** The grandfather clock: the first phrase of the Westminster chime, on bells. */
export function playChime() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  [659.25, 587.33, 523.25, 392].forEach((f, i) => {
    const at = now + i * 0.62;
    // A bell: a fundamental and some unharmonic partials, the high ones dying first.
    for (const [ratio, peak, release] of [[1, 0.22, 2.2], [2.76, 0.07, 1.0], [5.4, 0.04, 0.5], [0.5, 0.08, 2.6]] as const) {
      tone(context, out, "sine", f * ratio, at, 0.005, peak, release);
    }
  });
}

/** A ghostly "oooh" for the vampire's skull. */
export function playBoo() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  const osc = context.createOscillator();
  osc.type = "sine";
  osc.frequency.setValueAtTime(220, now);
  osc.frequency.linearRampToValueAtTime(330, now + 0.5);
  osc.frequency.linearRampToValueAtTime(180, now + 1.4);
  const vibrato = context.createOscillator();
  vibrato.frequency.value = 6;
  const depth = context.createGain();
  depth.gain.value = 9;
  vibrato.connect(depth).connect(osc.frequency);
  const gain = context.createGain();
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(0.25, now + 0.3);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + 1.5);
  osc.connect(gain).connect(out);
  osc.start(now);
  vibrato.start(now);
  osc.stop(now + 1.6);
  vibrato.stop(now + 1.6);
}

/** The arcade cabinet's coin-up jingle. */
export function playArcade() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  [523.25, 659.25, 783.99, 1046.5, 783.99, 1046.5, 1318.5].forEach((f, i) => {
    tone(a.context, a.out, "square", f, now + i * 0.075, 0.003, 0.06, 0.07);
  });
}

/** A terminal chattering out data. */
export function playData() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  for (let i = 0; i < 14; i++) {
    tone(a.context, a.out, "square", 600 + Math.floor(Math.random() * 8) * 220, now + i * 0.045, 0.002, 0.035, 0.03);
  }
}

/** A sip of something hot. */
export function playSip() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  const { band } = burst(a.context, a.out, now, "bandpass", 1800, 3, 0.2, 0.35);
  band.frequency.linearRampToValueAtTime(3200, now + 0.3);
  tone(a.context, a.out, "sine", 180, now + 0.42, 0.01, 0.12, 0.08);
}

/** Thunder: a crack, then a long low roll. `distance` 0 (overhead) .. 1 (far off). */
export function playThunder(distance = Math.random()) {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  if (distance < 0.5) burst(a.context, a.out, now, "highpass", 900, 0.5, 0.5 * (1 - distance), 0.25);
  const roll = burst(a.context, a.out, now + 0.05, "lowpass", 220 - distance * 120, 0.7, 0.9 - distance * 0.4, 3.2 + distance * 1.5);
  roll.band.frequency.exponentialRampToValueAtTime(60, now + 3.5);
  const rumble = burst(a.context, a.out, now + 0.4, "lowpass", 90, 1, 0.6, 2.4);
  rumble.band.frequency.exponentialRampToValueAtTime(40, now + 2.6);
}

/** Rain on the windows, until the returned function stops it. */
export function startRain(): () => void {
  const a = audio();
  if (!a) return () => undefined;
  const { context } = a;
  // Its own output, kept: audio() lets a sound's output go after a few seconds.
  const out = context.createGain();
  out.gain.value = 0;
  out.connect(context.destination);
  const source = context.createBufferSource();
  source.buffer = noise(context);
  source.loop = true;
  const hiss = context.createBiquadFilter();
  hiss.type = "bandpass";
  hiss.frequency.value = 2400;
  hiss.Q.value = 0.4;
  const patter = context.createBiquadFilter();
  patter.type = "highshelf";
  patter.frequency.value = 5000;
  patter.gain.value = -8;
  source.connect(hiss).connect(patter).connect(out);
  source.start();
  out.gain.setTargetAtTime(0.12 * (0.25 + level * 0.75), context.currentTime, 1.2);
  return () => {
    out.gain.setTargetAtTime(0, context.currentTime, 0.8);
    setTimeout(() => { try { source.stop(); } catch { /* Already stopped. */ } out.disconnect(); }, 3000);
  };
}

/** A marshmallow toasting: a soft sizzle and a few pops. */
export function playSizzle() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  burst(a.context, a.out, now, "highpass", 4500, 0.6, 0.08, 3.5);
  for (let i = 0; i < 5; i++) burst(a.context, a.out, now + 0.4 + Math.random() * 3, "bandpass", 1800 + Math.random() * 1500, 3, 0.18, 0.025);
}

/** A stone skipping: a plip for each touch of the water, `hops` of them, closer together each time. */
export function playSkips(hops: number, first = 0.35) {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  let at = context.currentTime + first;
  let gap = 0.42;
  for (let i = 0; i < hops; i++) {
    const osc = context.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(900 - i * 60, at);
    osc.frequency.exponentialRampToValueAtTime(380, at + 0.08);
    osc.connect(envelope(context, out, at, 0.004, 0.22 - i * 0.03, 0.1));
    osc.start(at);
    osc.stop(at + 0.2);
    burst(context, out, at, "bandpass", 1400, 1.5, 0.12, 0.08);
    at += gap;
    gap *= 0.72;
  }
  // The last one sinks.
  burst(context, out, at, "lowpass", 700, 1, 0.25, 0.3);
}

/** The cinema's intermission bell: a brass bell rung three times. */
export function playIntermission() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  for (let i = 0; i < 3; i++) {
    const at = now + i * 0.55;
    for (const [ratio, peak, release] of [[1, 0.2, 1.8], [2.4, 0.08, 0.9], [3.9, 0.05, 0.5], [6.2, 0.03, 0.3]] as const) {
      tone(context, out, "sine", 1046.5 * ratio, at, 0.003, peak, release);
    }
  }
}

/** A little fanfare for a winner. */
export function playFanfare() {
  const a = audio();
  if (!a) return;
  const now = a.context.currentTime;
  const notes: Array<[number, number, number]> = [[523.25, 0, 0.14], [659.25, 0.15, 0.14], [783.99, 0.3, 0.14], [1046.5, 0.45, 0.6]];
  for (const [f, at, length] of notes) {
    for (const [ratio, gain] of [[1, 0.14], [2, 0.05], [3, 0.03]] as const) tone(a.context, a.out, "sawtooth", f * ratio, now + at, 0.01, gain, length);
  }
  burst(a.context, a.out, now + 0.45, "highpass", 6000, 0.5, 0.1, 0.6);
}

/** The Minecraft room's creeper: a rising hiss that thinks better of it. */
export function playHiss() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  const source = context.createBufferSource();
  source.buffer = noise(context);
  source.loop = true;
  const band = context.createBiquadFilter();
  band.type = "bandpass";
  band.Q.value = 1.4;
  band.frequency.setValueAtTime(4200, now);
  band.frequency.linearRampToValueAtTime(6000, now + 1.3);
  const gain = context.createGain();
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(0.25, now + 0.15);
  gain.gain.linearRampToValueAtTime(0.35, now + 1.2);
  gain.gain.linearRampToValueAtTime(0.0001, now + 1.5);
  source.connect(band).connect(gain).connect(out);
  source.start(now);
  source.stop(now + 1.55);
}

/** MSN's nudge: a buzzy wobble and the "new message" two-note chime. */
export function playNudge() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  for (let i = 0; i < 6; i++) tone(context, out, "square", i % 2 ? 140 : 120, now + i * 0.07, 0.005, 0.05, 0.06);
  tone(context, out, "sine", 880, now + 0.5, 0.005, 0.2, 0.35);
  tone(context, out, "sine", 1318.5, now + 0.62, 0.005, 0.2, 0.6);
}

/** The lava lamp: a slow, liquid bloop. */
export function playBloop() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  [0, 0.35, 0.6].forEach((at, i) => {
    const osc = context.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(260 + i * 60, now + at);
    osc.frequency.exponentialRampToValueAtTime(520 + i * 90, now + at + 0.14);
    osc.connect(envelope(context, out, now + at, 0.01, 0.18, 0.2));
    osc.start(now + at);
    osc.stop(now + at + 0.3);
  });
}

/** The astromech: a run of chirps and whistles, then a happy warble. */
export function playBeeps() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  let at = context.currentTime;
  for (let i = 0; i < 9; i++) {
    const osc = context.createOscillator();
    osc.type = i % 3 === 2 ? "triangle" : "sine";
    const from = 900 + Math.random() * 2200;
    const length = 0.05 + Math.random() * 0.09;
    osc.frequency.setValueAtTime(from, at);
    osc.frequency.exponentialRampToValueAtTime(from * (0.6 + Math.random() * 1.2), at + length);
    osc.connect(envelope(context, out, at, 0.005, 0.12, length));
    osc.start(at);
    osc.stop(at + length + 0.05);
    at += length + 0.015 + Math.random() * 0.05;
  }
  const warble = context.createOscillator();
  warble.type = "sine";
  warble.frequency.setValueAtTime(1800, at);
  const wobble = context.createOscillator();
  const depth = context.createGain();
  wobble.frequency.value = 18;
  depth.gain.value = 420;
  wobble.connect(depth).connect(warble.frequency);
  warble.connect(envelope(context, out, at, 0.01, 0.1, 0.35));
  warble.start(at);
  wobble.start(at);
  warble.stop(at + 0.4);
  wobble.stop(at + 0.4);
}

/** The sabers on the wall: the snap-hiss of lighting, three seconds of hum with a swing in it, and the power-down. */
export function playSaber() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  burst(context, out, now, "bandpass", 2400, 0.8, 0.35, 0.25);
  const hum = context.createGain();
  hum.gain.setValueAtTime(0.0001, now);
  hum.gain.exponentialRampToValueAtTime(0.22, now + 0.12);
  hum.gain.setValueAtTime(0.22, now + 2.5);
  hum.gain.exponentialRampToValueAtTime(0.0001, now + 3.0);
  const filter = context.createBiquadFilter();
  filter.type = "lowpass";
  filter.Q.value = 3;
  filter.frequency.setValueAtTime(380, now);
  filter.frequency.linearRampToValueAtTime(900, now + 1.0);
  filter.frequency.linearRampToValueAtTime(420, now + 1.6);
  filter.connect(hum).connect(out);
  for (const f of [90, 91.5, 180]) {
    const osc = context.createOscillator();
    osc.type = "sawtooth";
    osc.frequency.setValueAtTime(f * 0.8, now);
    osc.frequency.exponentialRampToValueAtTime(f, now + 0.15);
    osc.connect(filter);
    osc.start(now);
    osc.stop(now + 3.05);
  }
  const down = context.createOscillator();
  down.type = "sawtooth";
  down.frequency.setValueAtTime(180, now + 2.5);
  down.frequency.exponentialRampToValueAtTime(40, now + 2.95);
  down.connect(envelope(context, out, now + 2.5, 0.02, 0.08, 0.45));
  down.start(now + 2.5);
  down.stop(now + 3.0);
}

/** Holochess: the pieces flicker up with a shimmer, and one growls at another. */
export function playHoloChess() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  for (let i = 0; i < 6; i++) tone(context, out, "sine", 3200 - i * 220, now + i * 0.04, 0.004, 0.06, 0.18);
  const growl = context.createOscillator();
  growl.type = "sawtooth";
  growl.frequency.setValueAtTime(150, now + 0.5);
  growl.frequency.linearRampToValueAtTime(85, now + 1.1);
  const wobble = context.createOscillator();
  const depth = context.createGain();
  wobble.frequency.value = 11;
  depth.gain.value = 14;
  wobble.connect(depth).connect(growl.frequency);
  const filter = context.createBiquadFilter();
  filter.type = "lowpass";
  filter.frequency.value = 700;
  filter.Q.value = 4;
  growl.connect(filter).connect(envelope(context, out, now + 0.5, 0.05, 0.22, 0.6));
  growl.start(now + 0.5);
  wobble.start(now + 0.5);
  growl.stop(now + 1.2);
  wobble.stop(now + 1.2);
}

/** The zombie at the boarded window: three thumps on the planks and a long groan. */
export function playGroan() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  [0, 0.32, 0.6].forEach((at) => {
    burst(context, out, now + at, "lowpass", 220, 0.8, 0.5, 0.18);
    tone(context, out, "sine", 70, now + at, 0.004, 0.35, 0.16);
  });
  const osc = context.createOscillator();
  osc.type = "sawtooth";
  osc.frequency.setValueAtTime(110, now + 0.5);
  osc.frequency.linearRampToValueAtTime(78, now + 2.0);
  const wobble = context.createOscillator();
  const depth = context.createGain();
  wobble.frequency.value = 4.5;
  depth.gain.value = 7;
  wobble.connect(depth).connect(osc.frequency);
  const filter = context.createBiquadFilter();
  filter.type = "lowpass";
  filter.frequency.value = 520;
  filter.Q.value = 5;
  osc.connect(filter).connect(envelope(context, out, now + 0.5, 0.2, 0.3, 1.4));
  osc.start(now + 0.5);
  wobble.start(now + 0.5);
  osc.stop(now + 2.2);
  wobble.stop(now + 2.2);
}

/** The Winamp club's llama: a wobbly, nasal bleat. */
export function playLlama() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  const voice = context.createOscillator();
  voice.type = "sawtooth";
  voice.frequency.setValueAtTime(520, now);
  voice.frequency.linearRampToValueAtTime(610, now + 0.12);
  voice.frequency.linearRampToValueAtTime(470, now + 0.62);
  const wobble = context.createOscillator();
  const depth = context.createGain();
  wobble.frequency.value = 9;
  depth.gain.value = 38;
  wobble.connect(depth).connect(voice.frequency);
  // Two formants make it a throat rather than a buzzer.
  const level = envelope(context, out, now, 0.04, 0.16, 0.62);
  for (const [frequency, q] of [[1100, 5], [2400, 7]] as const) {
    const formant = context.createBiquadFilter();
    formant.type = "bandpass";
    formant.frequency.value = frequency;
    formant.Q.value = q;
    voice.connect(formant).connect(level);
  }
  voice.start(now);
  wobble.start(now);
  voice.stop(now + 0.72);
  wobble.stop(now + 0.72);
}

/** The construct's payphone: two rings of an old bell phone. */
export function playPayphone() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  for (const ring of [0, 1.5]) {
    for (let k = 0; k < 16; k++) {
      // The bell's clapper, twenty strikes a second.
      const at = now + ring + k * 0.05;
      tone(context, out, "triangle", 1180, at, 0.002, 0.08, 0.05);
      tone(context, out, "sine", 2360, at, 0.002, 0.04, 0.035);
    }
  }
}

/** The red pill: the system glitching, digital crackle falling away. */
export function playRedPill() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  for (let k = 0; k < 14; k++) {
    const at = now + k * 0.07 + Math.random() * 0.03;
    tone(context, out, "square", 120 + Math.random() * 1800, at, 0.002, 0.07, 0.04 + Math.random() * 0.05);
    if (k % 3 === 0) burst(context, out, at, "highpass", 3000, 0.7, 0.08, 0.05);
  }
  const fall = context.createOscillator();
  fall.type = "sawtooth";
  fall.frequency.setValueAtTime(900, now + 1.0);
  fall.frequency.exponentialRampToValueAtTime(40, now + 2.2);
  fall.connect(envelope(context, out, now + 1.0, 0.02, 0.1, 1.2));
  fall.start(now + 1.0);
  fall.stop(now + 2.3);
}

/** A note block's pling (the harp), at pitch class `pc` above F♯3, as the block's lower octave goes. */
export function playNoteBlock(pc = 0) {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  const steps = (((pc - 6) % 12) + 12) % 12;
  const frequency = 185 * 2 ** (steps / 12) * 2;
  tone(context, out, "triangle", frequency, now, 0.003, 0.22, 0.55);
  tone(context, out, "sine", frequency * 2, now, 0.003, 0.08, 0.3);
  tone(context, out, "sine", frequency * 3, now, 0.002, 0.03, 0.12);
}

/* ---------- the apartments' things (app/components/apartment-scene.ts) ---------- */

/** A toilet flushing: a rush of water swirling down, then the cistern refilling. */
export function playFlush() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  tone(context, out, "square", 90, now, 0.002, 0.05, 0.05); // the handle
  const rush = burst(context, out, now + 0.08, "bandpass", 900, 0.8, 0.32, 1.7);
  rush.band.frequency.setValueAtTime(1400, now + 0.08);
  rush.band.frequency.exponentialRampToValueAtTime(260, now + 1.7);
  const swirl = burst(context, out, now + 0.3, "bandpass", 500, 4, 0.12, 1.3);
  for (let i = 0; i < 6; i++) swirl.band.frequency.setValueAtTime(380 + (i % 2) * 260, now + 0.3 + i * 0.2);
  const refill = burst(context, out, now + 1.7, "highpass", 2600, 0.6, 0.05, 2.2);
  refill.band.frequency.linearRampToValueAtTime(3600, now + 3.8);
}

/** The fridge: the seal letting go, the motor's hum, the door thudding shut. */
export function playFridge() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  burst(context, out, now, "lowpass", 600, 0.7, 0.16, 0.12);
  tone(context, out, "sawtooth", 58, now + 0.1, 0.2, 0.025, 1.4);
  tone(context, out, "sine", 116, now + 0.1, 0.2, 0.03, 1.4);
  burst(context, out, now + 1.8, "lowpass", 320, 0.9, 0.3, 0.16);
  tone(context, out, "sine", 70, now + 1.8, 0.004, 0.22, 0.18);
}

/** The coffee machine: a gurgle, a hiss of steam, the last drips. */
export function playCoffee() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  for (let i = 0; i < 10; i++) {
    const at = now + i * 0.11 + Math.random() * 0.05;
    const osc = tone(context, out, "sine", 220 + Math.random() * 180, at, 0.004, 0.07, 0.07);
    osc.frequency.exponentialRampToValueAtTime(520, at + 0.06);
  }
  const steam = burst(context, out, now + 1.0, "highpass", 3200, 0.7, 0.09, 0.9);
  steam.band.frequency.linearRampToValueAtTime(5200, now + 1.9);
  for (const at of [2.1, 2.45, 2.7]) tone(context, out, "sine", 1300, now + at, 0.002, 0.05, 0.06);
}

/** A brass horn's three notes: warm, a little wobbly, the way a horn off the wall would sound. */
export function playHorn() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  [[261.63, 0, 0.45], [329.63, 0.45, 0.45], [392, 0.9, 1.1]].forEach(([f, at, length]) => {
    const start = now + at;
    const osc = context.createOscillator();
    osc.type = "sawtooth";
    osc.frequency.setValueAtTime(f * 0.97, start);
    osc.frequency.exponentialRampToValueAtTime(f, start + 0.08);
    const vibrato = context.createOscillator();
    vibrato.frequency.value = 5.2;
    const depth = context.createGain();
    depth.gain.value = f * 0.006;
    vibrato.connect(depth).connect(osc.frequency);
    const filter = context.createBiquadFilter();
    filter.type = "lowpass";
    filter.frequency.setValueAtTime(500, start);
    filter.frequency.linearRampToValueAtTime(1500, start + 0.12);
    filter.Q.value = 1.4;
    osc.connect(filter).connect(envelope(context, out, start, 0.06, 0.16, length));
    osc.start(start);
    vibrato.start(start);
    osc.stop(start + length + 0.1);
    vibrato.stop(start + length + 0.1);
  });
}

/** An umbrella snapping open: a whoosh and the click of the runner. */
export function playUmbrella() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  const whoosh = burst(context, out, now, "bandpass", 500, 1.1, 0.22, 0.4);
  whoosh.band.frequency.exponentialRampToValueAtTime(2400, now + 0.32);
  tone(context, out, "square", 1900, now + 0.34, 0.001, 0.08, 0.03);
  burst(context, out, now + 0.34, "highpass", 4000, 0.6, 0.12, 0.08);
}

/** Foosball: rods spinning, the ball clacking off the little players and the walls. */
export function playFoosball() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  let at = now;
  for (let i = 0; i < 9; i++) {
    at += 0.07 + Math.random() * 0.12;
    burst(context, out, at, "bandpass", 1800 + Math.random() * 1600, 6, 0.22, 0.03);
    tone(context, out, "square", 300 + Math.random() * 300, at, 0.001, 0.03, 0.02);
  }
  const roll = burst(context, out, now, "bandpass", 900, 2, 0.05, 1.3);
  roll.band.frequency.linearRampToValueAtTime(1300, now + 1.3);
}

/** The needle going down on a record: a soft thump, crackle, and a few bars of a mellow tune. */
export function playRecord() {
  const a = audio();
  if (!a) return;
  const { context, out } = a;
  const now = context.currentTime;
  burst(context, out, now, "lowpass", 180, 1, 0.5, 0.12);
  for (let i = 0; i < 26; i++) burst(context, out, now + 0.1 + Math.random() * 4.6, "highpass", 2500 + Math.random() * 3000, 1, 0.06 + Math.random() * 0.08, 0.01);
  // Warm and a little muffled, like an old record.
  const warm = context.createBiquadFilter();
  warm.type = "lowpass";
  warm.frequency.value = 1600;
  warm.connect(out);
  const chords = [[220, 277.18, 329.63, 415.3], [196, 246.94, 293.66, 369.99], [174.61, 220, 261.63, 329.63], [196, 246.94, 293.66, 392]];
  chords.forEach((chord, bar) => {
    const at = now + 0.45 + bar * 1.05;
    chord.forEach((f, i) => tone(context, warm, "triangle", f, at + i * 0.035, 0.02, 0.07, 1.0));
    tone(context, warm, "sine", chord[0] / 2, at, 0.02, 0.16, 0.9);
    tone(context, warm, "sine", chord[2] * 2, at + 0.52, 0.01, 0.05, 0.45);
  });
}
