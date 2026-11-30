import { describe, expect, it } from "vitest";
import type { Battlemap } from "./battlemap";
import type { DiceRollEvent } from "./protocol";
import {
  Replayer,
  applyMapPayload,
  audioTracks,
  autoEdit,
  cameraClips,
  gameMasterOf,
  highlightRanges,
  keptRanges,
  normalizeEdit,
  parseTimeline,
  parseVtt,
  segmentAt,
  type TimelineEntry,
} from "./recording-timeline";

const person = (id: string) => ({ id, connectionId: `c-${id}`, displayName: id.toUpperCase(), avatarUrl: null, color: "#fff" });
const map = { id: "m", name: "Bridge", imageUrl: null, grid: 20, rows: 14, tokens: [{ id: "t1", label: "Lira", x: 1, y: 1 }], strokes: [] } as unknown as Battlemap;
const roll = (value: number): DiceRollEvent => ({
  expression: "1d20+5",
  dice: [{ sides: 20, rolls: [{ value, kept: true }], sign: 1 }],
  modifier: 5,
  total: value + 5,
  roller: { id: "gm", displayName: "GM" },
  rollType: "normal",
  animationSeed: "s",
});

const log: TimelineEntry[] = [
  { t: 0, k: "snapshot", v: 1, state: { id: "r", title: "Pusu", campaign: null, episodeNumber: 1, theme: "tavern", resolution: "1920x1080", frameRate: 30 }, people: [person("gm"), person("lira")], presentations: [], map: null },
  { t: 1_000, k: "speak", userId: "gm", on: true },
  { t: 9_000, k: "speak", userId: "gm", on: false },
  { t: 12_000, k: "speak", userId: "lira", on: true },
  { t: 16_000, k: "speak", userId: "lira", on: false },
  { t: 20_000, k: "map", payload: { action: "open", map } },
  { t: 22_000, k: "dice", roll: roll(20) },
  { t: 25_000, k: "map", payload: { action: "token", token: { id: "t1", label: "Lira", x: 5, y: 3 } } },
  { t: 40_000, k: "map", payload: { action: "close" } },
  { t: 41_000, k: "scene", scene: "intermission", automatic: false },
  { t: 50_000, k: "end" },
];

describe("recording timeline", () => {
  it("parses jsonl in time order and skips a torn last line", () => {
    const text = [log[2], log[1], log[0]].map((e) => JSON.stringify(e)).join("\n") + '\n{"t":5,"k":"spe';
    expect(parseTimeline(text).map((e) => e.t)).toEqual([0, 1_000, 9_000]);
  });

  it("replays state at any moment, forward and back", () => {
    const replay = new Replayer(log);
    expect(replay.advance(5_000).speaking.has("gm")).toBe(true);
    const s = replay.advance(26_000);
    expect(s.map?.tokens[0]).toMatchObject({ x: 5, y: 3 });
    expect(s.dice).toHaveLength(1);
    expect(replay.advance(30_000).dice).toHaveLength(0);
    expect(replay.advance(45_000).manualScene).toBe("intermission");
    expect(replay.advance(2_000).map).toBeNull();
  });

  it("applies token, stroke and clear payloads", () => {
    const opened = applyMapPayload(null, { action: "open", map })!;
    const stroked = applyMapPayload(opened, { action: "stroke", stroke: { id: "s1", points: [] } })!;
    expect(applyMapPayload(stroked, { action: "stroke", stroke: { id: "s1", points: [] } })!.strokes).toHaveLength(1);
    expect(applyMapPayload(stroked, { action: "cleared", tokens: [], strokes: [] })!.tokens).toHaveLength(0);
    expect(applyMapPayload(opened, { action: "close" })).toBeNull();
  });

  it("cuts like the live director: speaker, map + talkers, then the GM's choice", () => {
    const edit = autoEdit(log);
    expect(segmentAt(edit, 4_000)).toMatchObject({ scene: "speaker", focus: "gm" });
    expect(segmentAt(edit, 14_000)).toMatchObject({ scene: "speaker", focus: "lira" });
    expect(segmentAt(edit, 30_000)?.scene).toBe("split");
    expect(segmentAt(edit, 45_000)?.scene).toBe("intermission");
    // Covers the whole recording without gaps.
    expect(edit.segments[0].start).toBe(0);
    for (let i = 1; i < edit.segments.length; i += 1) expect(edit.segments[i].start).toBe(edit.segments[i - 1].end);
    expect(edit.segments.every((s) => s.end - s.start >= 2_500)).toBe(true);
  });

  it("keeps what is not cut and clips it to a range", () => {
    const edit = { version: 1 as const, segments: [
      { start: 0, end: 10, scene: "party" as const },
      { start: 10, end: 20, scene: "party" as const, cut: true },
      { start: 20, end: 30, scene: "speaker" as const },
      { start: 30, end: 40, scene: "party" as const },
    ] };
    expect(keptRanges(edit)).toEqual([{ start: 0, end: 10 }, { start: 20, end: 40 }]);
    expect(keptRanges(edit, { start: 5, end: 25 })).toEqual([{ start: 5, end: 10 }, { start: 20, end: 25 }]);
  });

  it("cleans an edit from the portal", () => {
    const edit = normalizeEdit({ segments: [{ start: 5, end: 30, scene: "nope" }, { start: 0, end: 10, scene: "table", cut: 1 }, { start: 20, end: 99, scene: "split" }] }, 40)!;
    expect(edit.segments).toEqual([
      { start: 0, end: 10, scene: "table", focus: null, cut: true },
      { start: 10, end: 30, scene: "party", focus: null },
      { start: 30, end: 40, scene: "split", focus: null },
    ]);
    expect(normalizeEdit({}, 10)).toBeNull();
  });

  it("picks natural 20s and marked moments for highlights", () => {
    const picks = highlightRanges([...log.slice(0, -1), { t: 44_000, k: "marker", name: "Ambush", kind: "highlight" }, log[log.length - 1]]);
    expect(picks.map((p) => p.why).join(" | ")).toContain("NAT 20");
    expect(picks.some((p) => p.why.includes("Ambush"))).toBe(true);
  });

  it("reads WebVTT cues", () => {
    const cues = parseVtt("WEBVTT\n\n00:00:01.500 --> 00:00:04.000\nHoş geldiniz\n\n00:01:02.000 --> 00:01:05.250 align:start\nİnisiyatif atın\n");
    expect(cues).toEqual([
      { start: 1_500, end: 4_000, text: "Hoş geldiniz" },
      { start: 62_000, end: 65_250, text: "İnisiyatif atın" },
    ]);
  });

  it("finds the game master: recorded, else by their card, else the first in the room", () => {
    const snap = log[0] as Extract<TimelineEntry, { k: "snapshot" }>;
    expect(gameMasterOf([{ ...snap, gmId: "lira" }])).toBe("lira");
    const card = { userId: "lira", playerName: null, characterName: "Anlatıcı", portraitUrl: null, artworkUrl: null, className: "Zindan Efendisi", level: null, accentColor: "#fff", publicCard: [] };
    expect(gameMasterOf([{ ...snap, presentations: [card] }])).toBe("lira");
    expect(gameMasterOf([snap])).toBe("gm");
  });

  it("follows cameras and puts a speaker with their camera on, on camera", () => {
    const withCam: TimelineEntry[] = [
      ...log.slice(0, 1),
      { t: 500, k: "camera", userId: "gm", clip: "gm-1", on: true },
      ...log.slice(1, 3),
      { t: 9_500, k: "camera", userId: "gm", clip: "gm-1", on: false },
      ...log.slice(3),
    ];
    const replay = new Replayer(withCam);
    expect(replay.advance(4_000).cameras.get("gm")).toEqual({ clip: "gm-1", since: 500 });
    expect(replay.advance(10_000).cameras.has("gm")).toBe(false);
    expect(segmentAt(autoEdit(withCam), 4_000)).toMatchObject({ scene: "camera", focus: "gm" });
    expect(segmentAt(autoEdit(withCam), 14_000)).toMatchObject({ scene: "speaker", focus: "lira" });
  });

  it("keeps layer settings from the portal, cleaned", () => {
    const edit = normalizeEdit({
      segments: [{ start: 0, end: 40, scene: "party" }],
      audio: { "gm-track-xx": { gainDb: 30, muted: 1 }, "bad id!": { gainDb: 3 } },
      music: { replace: "music-0123456789ab.mp3", gainDb: -8 },
      overlays: [{ id: "o1", userId: "lira", start: 5, end: 99, x: 2, y: -1, w: 0.3 }, { userId: "x", start: 9, end: 3 }],
    }, 40)!;
    expect(edit.audio).toEqual({ "gm-track-xx": { gainDb: 18, muted: true } });
    expect(edit.music).toEqual({ replace: "music-0123456789ab.mp3", gainDb: -8 });
    expect(edit.overlays).toEqual([{ id: "o1", userId: "lira", start: 5, end: 40, x: 0.98, y: 0, w: 0.3 }]);
    expect(normalizeEdit({ segments: [], music: { replace: "../etc/passwd" } }, 10)!.music).toEqual({ replace: null, gainDb: 0 });
  });

  it("lists sound tracks and camera clips", () => {
    const entries: TimelineEntry[] = [
      ...log.slice(0, 1),
      { t: 100, k: "audio", userId: "gm", stem: "gm-track-aa", label: "GM", bot: false, on: true },
      { t: 200, k: "audio", userId: "bot:music", stem: "bot-music-track", label: "Music", bot: true, on: true },
      { t: 300, k: "camera", userId: "lira", clip: "lira-1", on: true },
      { t: 9_000, k: "camera", userId: "lira", clip: "lira-1", on: false },
      { t: 50_000, k: "end" },
    ];
    expect(audioTracks(entries).map((t) => [t.stem, t.bot, t.start])).toEqual([["gm-track-aa", false, 100], ["bot-music-track", true, 200]]);
    expect(cameraClips(entries)).toEqual([{ userId: "lira", clip: "lira-1", start: 300, end: 9_000 }]);
  });
});
