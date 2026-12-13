/**
 * A recorded session as data, so its video can be made (and remade) afterwards.
 *
 * While a session records, the capture page writes everything it reacts to into
 * timeline.jsonl next to the video: who is in the room, who speaks when, the
 * battle map and its tokens, dice, character cards and reveals, scene changes
 * and markers. Times are recording time (`t`, ms, paused time left out), the
 * same clock as the video and the audio.
 *
 * Afterwards a Replayer folds that log into the state at any moment, autoEdit()
 * proposes which scene to show when, and the render page draws frames from it.
 * Pure: no DOM, used by the capture page, the render page and the portal.
 */
import type { Battlemap, MapStroke, MapToken } from "./battlemap";
import type {
  CharacterPresentation,
  CharacterReveal,
  DiceRollEvent,
  RecordingScene,
  RecordingState,
} from "./protocol";

export const TIMELINE_VERSION = 1;

/** Someone in the recorded room, as the video shows them. */
export interface TimelinePerson {
  id: string;
  connectionId: string;
  displayName: string;
  avatarUrl: string | null;
  avatar?: string;
  color: string;
}

export type TimelineEntry =
  | {
      t: number;
      k: "snapshot";
      v: number;
      state: Pick<RecordingState, "id" | "title" | "campaign" | "episodeNumber" | "theme" | "resolution" | "frameRate">;
      people: TimelinePerson[];
      presentations: CharacterPresentation[];
      map: Battlemap | null;
      /** Who runs the game: the director who set the recording up. */
      gmId?: string | null;
    }
  | { t: number; k: "people"; people: TimelinePerson[] }
  | { t: number; k: "speak"; userId: string; on: boolean }
  | { t: number; k: "map"; payload: Record<string, unknown> }
  | { t: number; k: "dice"; roll: DiceRollEvent }
  | { t: number; k: "card"; presentation: CharacterPresentation }
  | { t: number; k: "reveal"; reveal: CharacterReveal | null }
  | { t: number; k: "scene"; scene: RecordingScene; automatic: boolean }
  | { t: number; k: "marker"; name: string; kind: "chapter" | "highlight" }
  /**
   * A living room hub message for the recorded room, as the hub sent it
   * (lounge, lounge-state, lounge-venue, lounge-shared): the render page plays
   * these into the real living room (use-living-room) to show the 3D table.
   */
  | { t: number; k: "lounge"; msg: Record<string, unknown> }
  /**
   * Someone's camera, recorded on its own: `clip` names the file
   * (camera-<clip>.webm), which starts at this entry's `t`; `on: false` ends it.
   */
  | { t: number; k: "camera"; userId: string; clip: string; on: boolean }
  /**
   * Someone's own sound track (a person's voice, or a bot's: the music, the
   * bard) starts here: stem-<stem>.m4a begins at this `t`. `bot` marks music.
   */
  | { t: number; k: "audio"; userId: string; stem: string; label: string; bot: boolean; on: boolean }
  | { t: number; k: "end" };

/** An entry before the logger stamps its time. */
export type UntimedEntry = TimelineEntry extends infer E ? (E extends { t: number } ? Omit<E, "t"> : never) : never;

/** How long the dice stay on screen (dice-overlay: 5.5 s). */
export const DICE_SHOW_MS = 5_500;

/** Fold one battle map hub payload into the map (the capture page and replays share this). */
export function applyMapPayload(
  current: Battlemap | null,
  payload: Record<string, unknown>,
): Battlemap | null {
  if (payload.action === "open") return (payload.map as Battlemap) || null;
  if (payload.action === "close") return null;
  if (!current) return current;
  if (payload.action === "token") {
    const moved = payload.token as MapToken;
    return { ...current, tokens: current.tokens.map((token) => (token.id === moved.id ? moved : token)) };
  }
  if (payload.action === "tokens") return { ...current, tokens: (payload.tokens as MapToken[]) || [] };
  if (payload.action === "stroke") {
    const stroke = payload.stroke as MapStroke;
    return current.strokes.some((entry) => entry.id === stroke.id)
      ? current
      : { ...current, strokes: [...current.strokes, stroke] };
  }
  if (payload.action === "cleared") {
    return {
      ...current,
      tokens: (payload.tokens as MapToken[]) || [],
      strokes: (payload.strokes as MapStroke[]) || [],
    };
  }
  return current;
}

/** Parse timeline.jsonl; bad lines are skipped, the result is in time order. */
export function parseTimeline(text: string): TimelineEntry[] {
  const entries: TimelineEntry[] = [];
  for (const line of text.split("\n")) {
    if (!line.trim()) continue;
    try {
      const entry = JSON.parse(line) as TimelineEntry;
      if (entry && typeof entry.t === "number" && typeof entry.k === "string") entries.push(entry);
    } catch {
      // A half-written last line after a crash.
    }
  }
  // Stable: entries logged at the same ms keep their order.
  return entries
    .map((entry, index) => ({ entry, index }))
    .sort((a, b) => a.entry.t - b.entry.t || a.index - b.index)
    .map(({ entry }) => entry);
}

/** The living room messages logged up to and including time t, in order. */
export function loungeMessages(entries: TimelineEntry[], from: number, to: number): Array<Record<string, unknown>> {
  const out: Array<Record<string, unknown>> = [];
  for (const entry of entries) {
    if (entry.t > to) break;
    if (entry.k === "lounge" && entry.t > from) out.push(entry.msg);
  }
  return out;
}

/**
 * The game master: as recorded, else whoever's card says so (Zindan Efendisi,
 * Dungeon Master, GM...), else the first person in the room.
 */
export function gameMasterOf(entries: TimelineEntry[]): string | null {
  const snapshot = entries.find((entry) => entry.k === "snapshot");
  if (snapshot?.k === "snapshot" && snapshot.gmId) return snapshot.gmId;
  const looksLikeGm = /zindan|efendi|anlat|game ?master|dungeon|\bgm\b|\bdm\b/i;
  for (const entry of entries) {
    if (entry.k === "snapshot") {
      const card = entry.presentations.find((c) => looksLikeGm.test(`${c.className || ""} ${c.characterName}`));
      if (card) return card.userId;
    }
    if (entry.k === "card" && looksLikeGm.test(`${entry.presentation.className || ""} ${entry.presentation.characterName}`)) {
      return entry.presentation.userId;
    }
  }
  for (const entry of entries) {
    if ((entry.k === "snapshot" || entry.k === "people") && entry.people.length) return entry.people[0].id;
  }
  return null;
}

/** Length of the recording the log covers. */
export function timelineDuration(entries: TimelineEntry[]): number {
  return entries.length ? entries[entries.length - 1].t : 0;
}

export interface ReplayState {
  t: number;
  title: string;
  campaign: string | null;
  episodeNumber: number | null;
  theme: RecordingState["theme"];
  people: TimelinePerson[];
  presentations: CharacterPresentation[];
  map: Battlemap | null;
  /** User ids speaking now. */
  speaking: Set<string>;
  /** Rolls still on screen, with the time each began. */
  dice: Array<{ roll: DiceRollEvent; at: number }>;
  reveal: CharacterReveal | null;
  /** Until when the reveal shows. */
  revealUntil: number;
  /** The scene the director chose by hand, or null while direction is automatic. */
  manualScene: RecordingScene | null;
  /** Cameras on now: user id -> the clip and when it began. */
  cameras: Map<string, { clip: string; since: number }>;
}

/**
 * Replays a log forward. advance(t) is cheap when frames come in order (the
 * render job); going back starts over from the beginning.
 */
export class Replayer {
  private index = 0;
  private state: ReplayState;

  constructor(private readonly entries: TimelineEntry[]) {
    this.state = Replayer.empty();
  }

  private static empty(): ReplayState {
    return {
      t: 0,
      title: "",
      campaign: null,
      episodeNumber: null,
      theme: "tavern",
      people: [],
      presentations: [],
      map: null,
      speaking: new Set(),
      dice: [],
      reveal: null,
      revealUntil: 0,
      manualScene: null,
      cameras: new Map(),
    };
  }

  advance(t: number): ReplayState {
    if (t < this.state.t) {
      this.index = 0;
      this.state = Replayer.empty();
    }
    const s = this.state;
    while (this.index < this.entries.length && this.entries[this.index].t <= t) {
      apply(s, this.entries[this.index]);
      this.index += 1;
    }
    s.t = t;
    s.dice = s.dice.filter((entry) => t - entry.at < DICE_SHOW_MS);
    if (s.reveal && t >= s.revealUntil) s.reveal = null;
    return s;
  }
}

function apply(s: ReplayState, entry: TimelineEntry): void {
  switch (entry.k) {
    case "snapshot":
      s.title = entry.state.title;
      s.campaign = entry.state.campaign;
      s.episodeNumber = entry.state.episodeNumber;
      s.theme = entry.state.theme;
      s.people = entry.people;
      s.presentations = entry.presentations;
      s.map = entry.map;
      break;
    case "people":
      s.people = entry.people;
      for (const id of [...s.speaking]) if (!entry.people.some((p) => p.id === id)) s.speaking.delete(id);
      break;
    case "speak":
      if (entry.on) s.speaking.add(entry.userId);
      else s.speaking.delete(entry.userId);
      break;
    case "map":
      s.map = applyMapPayload(s.map, entry.payload);
      break;
    case "dice":
      s.dice.push({ roll: entry.roll, at: entry.t });
      break;
    case "card":
      s.presentations = [
        ...s.presentations.filter((p) => p.userId !== entry.presentation.userId),
        entry.presentation,
      ];
      break;
    case "reveal":
      s.reveal = entry.reveal;
      s.revealUntil = entry.reveal ? entry.t + (entry.reveal.durationMs || 8_000) : 0;
      break;
    case "scene":
      s.manualScene = entry.automatic ? null : entry.scene;
      break;
    case "camera":
      if (entry.on) s.cameras.set(entry.userId, { clip: entry.clip, since: entry.t });
      else if (s.cameras.get(entry.userId)?.clip === entry.clip) s.cameras.delete(entry.userId);
      break;
    default:
      break;
  }
}

// ── Editing ───────────────────────────────────────────────────────────────

/**
 * Scenes a segment can show. "table" is the 3D tabletop with the map on it;
 * "camera" is someone's camera (the focus, else every camera that is on).
 */
export type EditScene = RecordingScene | "table" | "camera";

export interface EditSegment {
  start: number;
  end: number;
  scene: EditScene;
  /** For "speaker": who is in focus (else whoever speaks). */
  focus?: string | null;
  /** Left out of the video. */
  cut?: boolean;
}

/** A camera laid over the picture for a while, like a layer in a video editor. */
export interface CameraOverlay {
  id: string;
  userId: string;
  start: number;
  end: number;
  /** Top-left corner and width, as fractions of the frame; the height follows the camera's shape. */
  x: number;
  y: number;
  w: number;
}

export interface EditDecisions {
  version: 1;
  segments: EditSegment[];
  /** Each sound track's level by its stem id (timeline k: "audio"): dB, and muted. */
  audio?: Record<string, { gainDb: number; muted?: boolean }>;
  /**
   * The music (the bots' tracks): `replace` names a file uploaded for this
   * session (music-<hash>.<ext>) played instead of it, at `gainDb`.
   */
  music?: { replace?: string | null; gainDb?: number };
  overlays?: CameraOverlay[];
  /** True once someone changed it by hand in the portal. */
  edited?: boolean;
}

/** The session's sound tracks: whose, where they start, and whether they are music. */
export function audioTracks(entries: TimelineEntry[]): Array<{ stem: string; userId: string; label: string; bot: boolean; start: number }> {
  const out: Array<{ stem: string; userId: string; label: string; bot: boolean; start: number }> = [];
  for (const entry of entries) {
    if (entry.k === "audio" && entry.on && !out.some((track) => track.stem === entry.stem)) {
      out.push({ stem: entry.stem, userId: entry.userId, label: entry.label, bot: entry.bot, start: entry.t });
    }
  }
  return out;
}

/** The camera clips over time, per person: what a camera layer can show. */
export function cameraClips(entries: TimelineEntry[]): Array<{ userId: string; clip: string; start: number; end: number }> {
  const out: Array<{ userId: string; clip: string; start: number; end: number }> = [];
  const duration = timelineDuration(entries);
  for (const entry of entries) {
    if (entry.k !== "camera") continue;
    if (entry.on) out.push({ userId: entry.userId, clip: entry.clip, start: entry.t, end: duration });
    else {
      const open = out.find((clip) => clip.clip === entry.clip);
      if (open) open.end = entry.t;
    }
  }
  return out;
}

/** Shortest shot the automatic edit makes: anything shorter flickers. */
const MIN_SHOT_MS = 2_500;
/** A speaker keeps the shot this long after they stop. */
const SPEAKER_HOLD_MS = 1_200;

interface SpeakSpan { userId: string; start: number; end: number }

export function speakingSpans(entries: TimelineEntry[]): SpeakSpan[] {
  const open = new Map<string, number>();
  const spans: SpeakSpan[] = [];
  const end = timelineDuration(entries);
  for (const entry of entries) {
    if (entry.k !== "speak") continue;
    if (entry.on && !open.has(entry.userId)) open.set(entry.userId, entry.t);
    if (!entry.on && open.has(entry.userId)) {
      spans.push({ userId: entry.userId, start: open.get(entry.userId)!, end: entry.t });
      open.delete(entry.userId);
    }
  }
  for (const [userId, start] of open) spans.push({ userId, start, end });
  return spans.sort((a, b) => a.start - b.start);
}

/**
 * The automatic edit, as the live director would have cut it: the map and the
 * talkers side by side while a map is open, the speaker while someone talks,
 * the party otherwise, and what the GM chose by hand wherever they did.
 */
export function autoEdit(entries: TimelineEntry[]): EditDecisions {
  const duration = timelineDuration(entries);
  if (duration <= 0) return { version: 1, segments: [] };
  const spans = speakingSpans(entries);
  // Sample every 250 ms: a two-hour session is ~29k samples, trivial.
  const step = 250;
  const replay = new Replayer(entries);
  const raw: EditSegment[] = [];
  let speaker: string | null = null;
  for (let t = 0; t < duration; t += step) {
    const state = replay.advance(t);
    // Keep the shot on whoever has it while they still talk; else the one who started first.
    const talking = spans.filter((span) => span.start <= t && t < span.end + SPEAKER_HOLD_MS);
    if (!talking.some((span) => span.userId === speaker)) {
      speaker = talking.sort((a, b) => a.start - b.start)[0]?.userId ?? null;
    }
    let scene: EditScene;
    let focus: string | null = null;
    if (state.manualScene) {
      scene = state.manualScene;
    } else if (state.map) {
      scene = "split";
    } else if (speaker) {
      // A speaker with their camera on is shown on camera.
      scene = state.cameras.has(speaker) ? "camera" : "speaker";
      focus = speaker;
    } else {
      scene = "party";
    }
    const last = raw[raw.length - 1];
    if (last && last.scene === scene && (last.focus ?? null) === focus) last.end = Math.min(duration, t + step);
    else raw.push({ start: t, end: Math.min(duration, t + step), scene, focus });
  }
  // Fold shots shorter than MIN_SHOT_MS into the one before (or after, at the start).
  const segments: EditSegment[] = [];
  for (const seg of raw) {
    const last = segments[segments.length - 1];
    if (last && (seg.end - seg.start < MIN_SHOT_MS || (last.scene === seg.scene && last.focus === seg.focus))) {
      last.end = seg.end;
    } else {
      segments.push({ ...seg });
    }
  }
  if (segments.length > 1 && segments[0].end - segments[0].start < MIN_SHOT_MS) {
    segments[1].start = segments[0].start;
    segments.shift();
  }
  return { version: 1, segments };
}

/** Keep only well-formed segments covering [0, duration) in order (from the portal). */
export function normalizeEdit(input: unknown, duration: number): EditDecisions | null {
  const value = input as Partial<EditDecisions> | null;
  if (!value || !Array.isArray(value.segments)) return null;
  const scenes: EditScene[] = ["party", "speaker", "battlemap", "split", "intermission", "table", "camera"];
  const segments: EditSegment[] = [];
  for (const raw of value.segments.slice(0, 5_000)) {
    const start = Math.max(0, Math.round(Number(raw?.start)));
    const end = Math.min(duration, Math.round(Number(raw?.end)));
    if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start) continue;
    const scene = scenes.includes(raw.scene as EditScene) ? (raw.scene as EditScene) : "party";
    segments.push({
      start,
      end,
      scene,
      focus: typeof raw.focus === "string" ? raw.focus.slice(0, 64) : null,
      ...(raw.cut ? { cut: true } : {}),
    });
  }
  segments.sort((a, b) => a.start - b.start);
  for (let i = 1; i < segments.length; i += 1) {
    if (segments[i].start < segments[i - 1].end) segments[i].start = segments[i - 1].end;
  }
  const clampDb = (n: unknown) => Math.max(-60, Math.min(18, Math.round((Number(n) || 0) * 10) / 10));
  const audio: Record<string, { gainDb: number; muted?: boolean }> = {};
  for (const [stem, level] of Object.entries((value.audio as Record<string, { gainDb?: number; muted?: boolean }>) || {}).slice(0, 64)) {
    if (!/^[A-Za-z0-9_-]{8,80}$/.test(stem)) continue;
    audio[stem] = { gainDb: clampDb(level?.gainDb), ...(level?.muted ? { muted: true } : {}) };
  }
  const music = value.music && typeof value.music === "object"
    ? {
        replace: typeof value.music.replace === "string" && /^music-[a-z0-9]{8,40}\.(mp3|m4a|ogg|opus|wav|flac|webm)$/.test(value.music.replace) ? value.music.replace : null,
        gainDb: clampDb(value.music.gainDb),
      }
    : undefined;
  const fraction = (n: unknown, min = 0, max = 1) => Math.max(min, Math.min(max, Number(n) || 0));
  const overlays: CameraOverlay[] = [];
  for (const raw of (Array.isArray(value.overlays) ? value.overlays : []).slice(0, 200)) {
    const start = Math.max(0, Math.round(Number(raw?.start)));
    const end = Math.min(duration, Math.round(Number(raw?.end)));
    if (!(end > start) || typeof raw?.userId !== "string") continue;
    overlays.push({
      id: String(raw.id || `${raw.userId}-${start}`).slice(0, 64),
      userId: raw.userId.slice(0, 64),
      start,
      end,
      w: fraction(raw.w, 0.08, 1),
      x: fraction(raw.x, 0, 0.98),
      y: fraction(raw.y, 0, 0.98),
    });
  }
  return {
    version: 1,
    segments: segments.filter((s) => s.end > s.start),
    ...(Object.keys(audio).length ? { audio } : {}),
    ...(music ? { music } : {}),
    ...(overlays.length ? { overlays } : {}),
    edited: true,
  };
}

/** The segment showing at recording time t. */
export function segmentAt(edit: EditDecisions, t: number): EditSegment | null {
  let lo = 0;
  let hi = edit.segments.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const seg = edit.segments[mid];
    if (t < seg.start) hi = mid - 1;
    else if (t >= seg.end) lo = mid + 1;
    else return seg;
  }
  return null;
}

/** Recording-time ranges that make it into the video, in order. */
export function keptRanges(edit: EditDecisions, range?: { start: number; end: number }): Array<{ start: number; end: number }> {
  const out: Array<{ start: number; end: number }> = [];
  for (const seg of edit.segments) {
    if (seg.cut) continue;
    const start = range ? Math.max(seg.start, range.start) : seg.start;
    const end = range ? Math.min(seg.end, range.end) : seg.end;
    if (end <= start) continue;
    const last = out[out.length - 1];
    if (last && last.end === start) last.end = end;
    else out.push({ start, end });
  }
  return out;
}

/** Moments worth a highlight reel: marked highlights, natural 20s and 1s, reveals. */
export function highlightRanges(
  entries: TimelineEntry[],
  maxTotalMs = 90_000,
): Array<{ start: number; end: number; why: string }> {
  const duration = timelineDuration(entries);
  const picks: Array<{ start: number; end: number; why: string; weight: number }> = [];
  const around = (t: number, before: number, after: number, why: string, weight: number) =>
    picks.push({ start: Math.max(0, t - before), end: Math.min(duration, t + after), why, weight });
  for (const entry of entries) {
    if (entry.k === "marker" && entry.kind === "highlight") around(entry.t, 12_000, 6_000, entry.name, 3);
    if (entry.k === "dice") {
      const d20 = entry.roll.dice.find((die) => die.sides === 20);
      const kept = d20?.rolls.find((roll) => roll.kept)?.value;
      if (kept === 20) around(entry.t, 6_000, 7_000, "NAT 20", 3);
      else if (kept === 1) around(entry.t, 6_000, 7_000, "NAT 1", 2);
    }
    if (entry.k === "reveal" && entry.reveal) around(entry.t, 2_000, 9_000, entry.reveal.title || "Reveal", 1);
  }
  picks.sort((a, b) => b.weight - a.weight || a.start - b.start);
  const chosen: Array<{ start: number; end: number; why: string }> = [];
  let total = 0;
  for (const pick of picks) {
    if (total + (pick.end - pick.start) > maxTotalMs) continue;
    chosen.push(pick);
    total += pick.end - pick.start;
  }
  chosen.sort((a, b) => a.start - b.start);
  const merged: typeof chosen = [];
  for (const pick of chosen) {
    const last = merged[merged.length - 1];
    if (last && pick.start <= last.end) {
      last.end = Math.max(last.end, pick.end);
      last.why = `${last.why} · ${pick.why}`;
    } else merged.push({ ...pick });
  }
  return merged;
}

/** Parse WebVTT cues (the transcriber's subtitles) for burned-in captions. */
export function parseVtt(text: string): Array<{ start: number; end: number; text: string }> {
  const cues: Array<{ start: number; end: number; text: string }> = [];
  const time = (value: string) => {
    const parts = value.trim().split(":").map(Number);
    const [h, m, s] = parts.length === 3 ? parts : [0, parts[0], parts[1]];
    return Math.round(((h || 0) * 3600 + (m || 0) * 60 + (s || 0)) * 1000);
  };
  for (const block of text.replace(/\r/g, "").split("\n\n")) {
    const lines = block.split("\n").filter(Boolean);
    const timing = lines.findIndex((line) => line.includes("-->"));
    if (timing < 0) continue;
    const [from, to] = lines[timing].split("-->");
    const body = lines.slice(timing + 1).join(" ").trim();
    if (body) cues.push({ start: time(from), end: time(to.trim().split(/\s+/)[0]), text: body });
  }
  return cues;
}
