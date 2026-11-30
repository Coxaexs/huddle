"use client";

/**
 * Draws a recorded session again, frame by frame, from its timeline
 * (lib/recording-timeline.ts): the same drawing as the live capture, but with
 * the shots chosen afterwards in the portal's editor.
 *
 * mode=render (the recorder's browser, recorder-service/src/render.js): exposes
 *   window.hoffleRender.frame(t) -> JPEG data URL of the frame at recording time t.
 * mode=preview (an iframe in the portal): draws the frame at the time the
 *   portal posts ({ type: "seek", t }) with the edit it posts ({ type: "edit" }).
 */
import { useEffect, useRef, useState } from "react";
import type { RecordingScene, RecordingState, VoiceParticipant } from "@/lib/protocol";
import {
  autoEdit,
  highlightRanges,
  keptRanges,
  parseTimeline,
  parseVtt,
  Replayer,
  segmentAt,
  timelineDuration,
  type EditDecisions,
  type ReplayState,
  type TimelineEntry,
} from "@/lib/recording-timeline";
import { drawFrame } from "../studio-draw";
import type { DiceOverlay } from "../dice-overlay";
import { createTableScene, drawTableScene, type TableScene } from "./table-scene";

declare global {
  interface Window {
    hoffleRender?: {
      ready: boolean;
      error?: string;
      info: () => { durationMs: number; width: number; height: number };
      /** The frame at recording time t as a JPEG data URL; "" when `dedupe` and nothing changed. */
      frame: (t: number, dedupe?: boolean) => Promise<string>;
      /** Recording-time ranges an output covers, after the cuts. */
      plan: (spec: { what: "all" | "highlights" | "range"; range?: { start: number; end: number } | null }) => Array<{ start: number; end: number }>;
    };
  }
}

type Layout = "landscape" | "vertical";

interface Cue { start: number; end: number; text: string }

function fileUrl(sessionId: string, name: string): string {
  return `/hangout/api/recordings/file/${encodeURIComponent(sessionId)}/${encodeURIComponent(name)}`;
}

/** Every picture the session shows, so frames never draw before an image has loaded. */
function imageUrls(entries: TimelineEntry[]): string[] {
  const urls = new Set<string>();
  const add = (url: unknown) => {
    if (typeof url === "string" && url) urls.add(url);
  };
  for (const entry of entries) {
    if (entry.k === "snapshot" || entry.k === "people") for (const p of entry.people) add(p.avatarUrl);
    if (entry.k === "snapshot") {
      for (const c of entry.presentations) { add(c.portraitUrl); add(c.artworkUrl); }
      add(entry.map?.imageUrl);
      for (const token of entry.map?.tokens || []) add(token.avatarUrl);
    }
    if (entry.k === "card") { add(entry.presentation.portraitUrl); add(entry.presentation.artworkUrl); }
    if (entry.k === "reveal") add(entry.reveal?.imageUrl);
    if (entry.k === "map") {
      const map = entry.payload.map as { imageUrl?: string; tokens?: Array<{ avatarUrl?: string }> } | undefined;
      add(map?.imageUrl);
      for (const token of map?.tokens || []) add(token.avatarUrl);
      add((entry.payload.token as { avatarUrl?: string } | undefined)?.avatarUrl);
      for (const token of (entry.payload.tokens as Array<{ avatarUrl?: string }> | undefined) || []) add(token.avatarUrl);
    }
  }
  return [...urls];
}

function loadImages(urls: string[], images: Map<string, HTMLImageElement>): Promise<void> {
  return Promise.all(
    urls.map(
      (url) =>
        new Promise<void>((resolve) => {
          const image = new Image();
          image.crossOrigin = "anonymous";
          image.onload = () => resolve();
          image.onerror = () => resolve();
          image.src = url;
          images.set(url, image);
        }),
    ),
  ).then(() => undefined);
}

function participantsOf(state: ReplayState): VoiceParticipant[] {
  return state.people.map(
    (p) =>
      ({
        id: p.id,
        connectionId: p.connectionId,
        displayName: p.displayName,
        avatar: p.avatar || p.displayName.slice(0, 1).toUpperCase(),
        avatarUrl: p.avatarUrl,
        color: p.color,
      }) as unknown as VoiceParticipant,
  );
}

function wrap(context: CanvasRenderingContext2D, text: string, maxWidth: number): string[] {
  const words = text.split(/\s+/);
  const lines: string[] = [];
  let line = "";
  for (const word of words) {
    const next = line ? `${line} ${word}` : word;
    if (context.measureText(next).width > maxWidth && line) {
      lines.push(line);
      line = word;
    } else line = next;
  }
  if (line) lines.push(line);
  return lines.slice(-3);
}

function drawCaption(context: CanvasRenderingContext2D, text: string, width: number, bottom: number, size: number) {
  context.save();
  context.font = `700 ${size}px system-ui`;
  const lines = wrap(context, text, width * 0.82);
  const lineHeight = size * 1.25;
  const boxHeight = lines.length * lineHeight + size * 0.8;
  const boxWidth = Math.max(...lines.map((line) => context.measureText(line).width)) + size * 1.4;
  const x = (width - boxWidth) / 2;
  const y = bottom - boxHeight;
  context.fillStyle = "rgba(8,6,12,.78)";
  context.beginPath();
  context.roundRect(x, y, boxWidth, boxHeight, size * 0.45);
  context.fill();
  context.fillStyle = "#fff6e4";
  context.textAlign = "center";
  context.textBaseline = "top";
  lines.forEach((line, index) => context.fillText(line, width / 2, y + size * 0.4 + index * lineHeight));
  context.restore();
}

export function RenderStudio() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [status, setStatus] = useState("Loading…");
  const engine = useRef<{
    entries: TimelineEntry[];
    replay: Replayer;
    edit: EditDecisions;
    cues: Cue[];
    images: Map<string, HTMLImageElement>;
    dice: DiceOverlay | null;
    diceKey: string;
    table: TableScene | null;
    landscape: HTMLCanvasElement;
    state: RecordingState;
    layout: Layout;
    captions: boolean;
    width: number;
    height: number;
    lastT: number;
    /** What the last frame showed (see draw); equal keys mean an identical frame. */
    lastKey: string | null;
  } | null>(null);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const sessionId = window.location.pathname.match(/\/recorder\/([^/]+)\/render/)?.[1] || "";
    const mode = params.get("mode") === "preview" ? "preview" : "render";
    const layout: Layout = params.get("layout") === "vertical" ? "vertical" : "landscape";
    const captions = params.get("captions") === "1";
    const height = Math.max(360, Math.min(2160, Number(params.get("h")) || 1080));
    const width = layout === "vertical" ? Math.round((height * 9) / 16) : Math.round((height * 16) / 9);
    let disposed = false;

    const fail = (message: string) => {
      setStatus(message);
      window.hoffleRender = { ready: false, error: message, info: () => ({ durationMs: 0, width, height }), frame: async () => "", plan: () => [] };
    };

    (async () => {
      const text = await fetch(fileUrl(sessionId, "timeline.jsonl"), { credentials: "include" }).then((r) => (r.ok ? r.text() : ""));
      const entries = parseTimeline(text);
      if (!entries.length) return fail("This recording has no timeline (recorded before timelines existed).");
      const saved = (await fetch(fileUrl(sessionId, "edit.json"), { credentials: "include", cache: "no-store" })
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null)) as EditDecisions | null;
      // The edit saved in the portal, else what the live director would have cut.
      const edit = saved?.segments?.length ? saved : autoEdit(entries);
      const cues: Cue[] = captions
        ? parseVtt(await fetch(fileUrl(sessionId, "subtitles.vtt"), { credentials: "include" }).then((r) => (r.ok ? r.text() : "")).catch(() => ""))
        : [];
      const images = new Map<string, HTMLImageElement>();
      await loadImages(imageUrls(entries), images);
      const snapshot = entries.find((entry) => entry.k === "snapshot");
      const state = {
        ...(snapshot?.k === "snapshot" ? snapshot.state : {}),
        automaticDirection: false,
        scene: "party",
        lockedSpeakerId: null,
      } as unknown as RecordingState;
      const landscape = document.createElement("canvas");
      landscape.width = layout === "vertical" ? 1920 : width;
      landscape.height = layout === "vertical" ? 1080 : height;
      const { createDiceOverlay } = await import("../dice-overlay");
      if (disposed) return;
      engine.current = {
        entries,
        replay: new Replayer(entries),
        edit,
        cues,
        images,
        dice: createDiceOverlay(landscape.width, landscape.height),
        diceKey: "",
        table: null,
        landscape,
        state,
        layout,
        captions,
        width,
        height,
        lastT: 0,
        lastKey: null,
      };
      const canvas = canvasRef.current!;
      canvas.width = width;
      canvas.height = height;
      window.hoffleRender = {
        ready: true,
        info: () => ({ durationMs: timelineDuration(entries), width, height }),
        frame: async (t: number, dedupe = false) => {
          const key = await draw(t);
          const e = engine.current!;
          if (dedupe && key && key === e.lastKey) return "";
          e.lastKey = key;
          return canvas.toDataURL("image/jpeg", 0.9);
        },
        plan: (spec) => {
          const e = engine.current!;
          if (spec.what === "range" && spec.range) return keptRanges(e.edit, spec.range);
          if (spec.what === "highlights") return highlightRanges(entries).flatMap((h) => keptRanges(e.edit, h));
          return keptRanges(e.edit);
        },
      };
      setStatus("");
      if (mode === "preview") {
        await draw(0);
        window.parent?.postMessage({ type: "hoffle-render-ready", durationMs: timelineDuration(entries) }, window.location.origin);
      }
    })().catch((error) => fail(error instanceof Error ? error.message : String(error)));

    const onMessage = (event: MessageEvent) => {
      if (event.origin !== window.location.origin || !engine.current) return;
      const data = event.data as { type?: string; t?: number; edit?: EditDecisions };
      if (data.type === "edit" && data.edit) engine.current.edit = data.edit;
      if (data.type === "seek" || data.type === "edit") void draw(typeof data.t === "number" ? data.t : engine.current.lastT);
    };
    window.addEventListener("message", onMessage);
    return () => {
      disposed = true;
      window.removeEventListener("message", onMessage);
      engine.current?.dice?.dispose();
      engine.current?.table?.dispose();
    };
  }, []);

  /** Draws the frame at t; returns a key of what it shows, or null while something moves. */
  async function draw(t: number): Promise<string | null> {
    const e = engine.current;
    const canvas = canvasRef.current;
    if (!e || !canvas) return null;
    e.lastT = t;
    const state = e.replay.advance(t);
    const segment = segmentAt(e.edit, t);
    const scene = segment?.scene ?? "party";
    const speakingIds = [...state.speaking];
    const people = participantsOf(state);
    const speaking = new Set(people.filter((p) => state.speaking.has(p.id)).map((p) => p.connectionId));
    const focus =
      (segment?.focus && state.people.some((p) => p.id === segment.focus) ? segment.focus : null) ||
      speakingIds[0] ||
      null;
    const target = e.landscape;
    const context = target.getContext("2d")!;
    const show = { ...e.state, title: state.title, campaign: state.campaign, episodeNumber: state.episodeNumber, theme: state.theme };
    if (scene === "table") {
      if (!e.table) e.table = createTableScene(target.width, target.height, e.images);
      drawTableScene(e.table, context, show, people, state, speaking, focus, e.images, t);
    } else {
      // A map scene without an open map falls back to the party.
      const shot: RecordingScene =
        (scene === "battlemap" || scene === "split") && !state.map ? "party" : (scene as RecordingScene);
      drawFrame(context, show, people, state.presentations, speaking, focus, state.map, state.reveal, e.images, target.width, target.height, shot);
    }
    // Dice land on top of any shot, as live.
    const roll = state.dice[state.dice.length - 1];
    if (roll && e.dice) {
      const key = `${roll.roll.animationSeed}@${roll.at}`;
      if (key !== e.diceKey) {
        e.dice.play(roll.roll, roll.at);
        e.diceKey = key;
      }
      if (e.dice.render(t)) context.drawImage(e.dice.canvas, 0, 0);
    }
    const cue = e.captions ? e.cues.find((c) => c.start <= t && t < c.end) : undefined;
    // Dice spin and the table's camera drifts: those frames always differ.
    const animated = Boolean(roll && t - roll.at < 5_500) || scene === "table";
    const key = animated
      ? null
      : JSON.stringify([
          segment?.start, scene, focus, [...speaking].sort(), state.map?.id, state.map?.imageUrl,
          state.map?.tokens.map((tk) => [tk.id, tk.x, tk.y, tk.hp, tk.hidden]), state.map?.strokes.length,
          state.reveal?.id, cue?.text, state.presentations.length, state.people.map((p) => p.id),
        ]);
    const out = canvas.getContext("2d")!;
    if (e.layout === "landscape") {
      if (cue) drawCaption(context, cue.text, target.width, target.height - target.height * 0.06, Math.round(target.height * 0.034));
      if (target !== canvas) out.drawImage(target, 0, 0, canvas.width, canvas.height);
      return key;
    }
    // Vertical (9:16): the shot big in the middle over a blurred copy of itself,
    // the title above, the words below.
    const W = canvas.width;
    const H = canvas.height;
    out.save();
    out.filter = "blur(28px) brightness(0.45) saturate(1.2)";
    const coverScale = H / target.height;
    out.drawImage(target, (W - target.width * coverScale) / 2, 0, target.width * coverScale, H);
    out.restore();
    const shotHeight = Math.round((W * target.height) / target.width);
    const shotTop = Math.round(H * 0.3);
    out.drawImage(target, 0, shotTop, W, shotHeight);
    out.fillStyle = "#fff6e4";
    out.textAlign = "center";
    out.font = `800 ${Math.round(W * 0.062)}px system-ui`;
    out.fillText(state.title, W / 2, H * 0.17, W * 0.9);
    if (state.campaign) {
      out.font = `500 ${Math.round(W * 0.036)}px system-ui`;
      out.fillStyle = "#d7c9b4";
      out.fillText(state.campaign, W / 2, H * 0.215, W * 0.9);
    }
    out.textAlign = "start";
    if (cue) drawCaption(out, cue.text, W, H * 0.86, Math.round(W * 0.05));
    return key;
  }

  return (
    <main className="production-studio render-studio" aria-label="Hoffle session render">
      <canvas ref={canvasRef} />
      {status && <p className="render-status">{status}</p>}
    </main>
  );
}
