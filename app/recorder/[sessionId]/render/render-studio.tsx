"use client";

/**
 * Draws a recorded session again, any moment of it, from its timeline
 * (lib/recording-timeline.ts), with the shots chosen afterwards in the portal.
 *
 * It shows the real things: Hoffle's own dice (DiceOverlay) and, for the
 * "table" shot, the real living room (LivingRoomView fed by the room's
 * recorded living-room messages). The 2D shots (party, speaker, map, split,
 * intermission) are the capture page's own drawing (studio-draw.ts).
 *
 * mode=render, in the recorder's browser (recorder-service/src/render.js):
 *   window.hoffleRender.prepare(t) puts the page at recording time t and
 *   returns a key of what it shows (null while something moves); the service
 *   then screenshots it. Time itself is the service's: it installs a virtual
 *   clock (performance.now, requestAnimationFrame) so dice and 3D land on the
 *   same frame however slowly they are drawn.
 * mode=preview, an iframe in the portal: shows the moment the portal posts
 *   ({ type: "seek", t }) with the edit it posts ({ type: "edit", edit }).
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { DiceRollEvent, RecordingScene, RecordingState, VoiceParticipant } from "@/lib/protocol";
import {
  autoEdit,
  highlightRanges,
  keptRanges,
  loungeMessages,
  parseTimeline,
  parseVtt,
  Replayer,
  segmentAt,
  timelineDuration,
  DICE_SHOW_MS,
  type EditDecisions,
  type EditScene,
  type ReplayState,
  type TimelineEntry,
} from "@/lib/recording-timeline";
import { useLivingRoom } from "@/app/hooks/use-living-room";
import { DiceOverlay } from "@/app/components/dice-overlay";
import { LivingRoomView } from "@/app/components/living-room";
import { tNow } from "@/app/lib/i18n-context";
import { drawFrame } from "../studio-draw";

type Layout = "landscape" | "vertical";
type Spec = { what: "all" | "highlights" | "range"; range?: { start: number; end: number } | null };

declare global {
  interface Window {
    hoffleRender?: {
      ready: boolean;
      error?: string;
      info: () => { durationMs: number; width: number; height: number };
      /** Put the page at recording time t; returns what it shows, or null while something moves. */
      prepare: (t: number) => Promise<string | null>;
      /** Recording-time ranges an output covers, after the cuts. */
      plan: (spec: Spec) => Array<{ start: number; end: number }>;
    };
    /** Installed by the render job before the page loads (render.js). */
    __virtualTime?: { step: (t: number) => Promise<void> };
  }
}

interface Cue { start: number; end: number; text: string }

interface Shown {
  t: number;
  scene: EditScene;
  focus: string | null;
  people: VoiceParticipant[];
  /** The same people under their characters' names, for the table's name tags. */
  tablePeople: VoiceParticipant[];
  speaking: Set<string>;
  roll: DiceRollEvent | null;
  caption: string;
  title: string;
  subtitle: string;
}

function fileUrl(sessionId: string, name: string): string {
  return `/hangout/api/recordings/file/${encodeURIComponent(sessionId)}/${encodeURIComponent(name)}`;
}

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
        muted: false,
        deafened: false,
        joinedAt: 0,
      }) as unknown as VoiceParticipant,
  );
}

/** The room the session was recorded in, from its first living-room message. */
function roomOf(entries: TimelineEntry[]): string {
  for (const entry of entries) {
    if (entry.k === "lounge" && typeof entry.msg.channelId === "string") return entry.msg.channelId;
  }
  return "";
}

const nextTask = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

/** The real living room, fed the room's recorded living-room messages. */
function TableShot({ channelId, shown, visible }: { channelId: string; shown: Shown; visible: boolean }) {
  const room = useLivingRoom({
    roomId: channelId,
    connectionId: null,
    participants: shown.tablePeople,
    // A replay sends nothing: the recorded messages are the room.
    send: () => true,
  });
  useEffect(() => {
    if (!visible) return;
    const timer = window.setTimeout(() => {
      // A clean picture: the room's own buttons hidden ("h"), the camera a step closer to the table.
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "h" }));
      document.querySelector(".render-table canvas")?.dispatchEvent(new WheelEvent("wheel", { deltaY: -260, bubbles: true, cancelable: true }));
    }, 50);
    return () => window.clearTimeout(timer);
  }, [visible]);
  if (!visible) return null;
  return (
    <div className="render-table">
      <LivingRoomView
        room={{ ...room, open: true }}
        participants={shown.tablePeople}
        connectionId={null}
        speaking={shown.speaking}
        screens={[]}
        cameras={[]}
        deafened
        diceRoll={shown.roll}
        onDiceRollDone={() => undefined}
        onCommand={() => undefined}
      />
    </div>
  );
}

export function RenderStudio() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [status, setStatus] = useState("…");
  const [layout, setLayout] = useState<Layout>("landscape");
  const [channelId, setChannelId] = useState("");
  const [shown, setShown] = useState<Shown | null>(null);
  const engine = useRef<{
    entries: TimelineEntry[];
    room: string;
    replay: Replayer;
    edit: EditDecisions;
    cues: Cue[];
    images: Map<string, HTMLImageElement>;
    state: RecordingState;
    loungeT: number;
    lastT: number;
    tableSince: number | null;
  } | null>(null);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const sessionId = window.location.pathname.match(/\/recorder\/([^/]+)\/render/)?.[1] || "";
    const mode = params.get("mode") === "preview" ? "preview" : "render";
    const nextLayout: Layout = params.get("layout") === "vertical" ? "vertical" : "landscape";
    const captions = params.get("captions") === "1";
    const height = Math.max(360, Math.min(2160, Number(params.get("h")) || 720));
    const width = nextLayout === "vertical" ? Math.round((height * 9) / 16) : Math.round((height * 16) / 9);
    setLayout(nextLayout);
    let disposed = false;

    const fail = (message: string) => {
      setStatus(message);
      window.hoffleRender = { ready: false, error: message, info: () => ({ durationMs: 0, width, height }), prepare: async () => null, plan: () => [] };
    };

    (async () => {
      const text = await fetch(fileUrl(sessionId, "timeline.jsonl"), { credentials: "include" }).then((r) => (r.ok ? r.text() : ""));
      const entries = parseTimeline(text);
      if (!entries.length) return fail(tNow("rec.render.noTimeline"));
      const saved = (await fetch(fileUrl(sessionId, "edit.json"), { credentials: "include", cache: "no-store" })
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null)) as EditDecisions | null;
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
      if (disposed) return;
      const room = roomOf(entries);
      engine.current = { entries, room, replay: new Replayer(entries), edit, cues, images, state, loungeT: -1, lastT: 0, tableSince: null };
      const canvas = canvasRef.current!;
      canvas.width = nextLayout === "landscape" ? width : 1920;
      canvas.height = nextLayout === "landscape" ? height : 1080;
      if (room) flushSync(() => setChannelId(room));
      await nextTask();
      window.hoffleRender = {
        ready: true,
        info: () => ({ durationMs: timelineDuration(entries), width, height }),
        prepare,
        plan: (spec) => {
          const e = engine.current!;
          if (spec.what === "range" && spec.range) return keptRanges(e.edit, spec.range);
          if (spec.what === "highlights") return highlightRanges(entries).flatMap((h) => keptRanges(e.edit, h));
          return keptRanges(e.edit);
        },
      };
      setStatus("");
      if (mode === "preview") {
        await prepare(0);
        window.parent?.postMessage({ type: "hoffle-render-ready", durationMs: timelineDuration(entries) }, window.location.origin);
      }
    })().catch((error) => fail(error instanceof Error ? error.message : String(error)));

    const onMessage = (event: MessageEvent) => {
      if (event.origin !== window.location.origin || !engine.current) return;
      const data = event.data as { type?: string; t?: number; edit?: EditDecisions };
      if (data.type === "edit" && data.edit) engine.current.edit = data.edit;
      if (data.type === "seek" || data.type === "edit") void prepare(typeof data.t === "number" ? data.t : engine.current.lastT);
    };
    window.addEventListener("message", onMessage);
    return () => {
      disposed = true;
      window.removeEventListener("message", onMessage);
    };
    // prepare reads only refs and setters.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function prepare(t: number): Promise<string | null> {
    const e = engine.current;
    const canvas = canvasRef.current;
    if (!e || !canvas) return null;
    e.lastT = t;
    const state = e.replay.advance(t);
    const segment = segmentAt(e.edit, t);
    let scene: EditScene = segment?.scene ?? "party";
    if ((scene === "battlemap" || scene === "split") && !state.map) scene = "party";
    if (scene === "table" && !e.room) scene = state.map ? "battlemap" : "party";
    const people = participantsOf(state);
    const speaking = new Set(people.filter((p) => state.speaking.has(p.id)).map((p) => p.connectionId));
    const focus =
      (segment?.focus && state.people.some((p) => p.id === segment.focus) ? segment.focus : null) ||
      [...state.speaking][0] ||
      null;
    const latest = state.dice[state.dice.length - 1];
    const roll = latest && t - latest.at < DICE_SHOW_MS ? latest.roll : null;
    const cue = e.cues.find((c) => c.start <= t && t < c.end);
    const subtitle = [state.campaign, state.episodeNumber != null ? tNow("rec.video.episode", { n: state.episodeNumber }) : null]
      .filter(Boolean)
      .join(" · ");

    if (e.room) {
      // The living room hears its messages in order; going back starts it over.
      if (t < e.loungeT) {
        e.loungeT = -1;
        e.tableSince = null;
        flushSync(() => setChannelId(""));
        await nextTask();
        flushSync(() => setChannelId(e.room));
        await nextTask();
      }
      for (const msg of loungeMessages(e.entries, e.loungeT, t)) {
        flushSync(() => window.dispatchEvent(new CustomEvent("huddle-lounge", { detail: msg })));
      }
      e.loungeT = t;
    }

    const entering = scene === "table" && e.tableSince === null;
    if (entering) {
      // The table shot is the tabletop, whatever room the call had open.
      flushSync(() => window.dispatchEvent(new CustomEvent("huddle-lounge", { detail: { t: "lounge-venue", channelId: e.room, venue: "tabletop" } })));
      // Everyone's recorded pose belonged to the old room: play the poses again.
      for (const msg of loungeMessages(e.entries, -1, t)) {
        if (msg.t === "lounge" || msg.t === "lounge-state" || msg.t === "lounge-shared") {
          flushSync(() => window.dispatchEvent(new CustomEvent("huddle-lounge", { detail: msg })));
        }
      }
    }

    const tablePeople = people.map((person) => {
      const card = state.presentations.find((entry) => entry.userId === person.id);
      // The table shows the character: their name and, as the seat's picture, their portrait.
      return card?.characterName
        ? ({ ...person, displayName: card.characterName, avatarUrl: card.portraitUrl || card.artworkUrl || person.avatarUrl } as VoiceParticipant)
        : person;
    });
    flushSync(() =>
      setShown({ t, scene, focus, people, tablePeople, speaking, roll, caption: cue?.text || "", title: state.title, subtitle }),
    );

    if (scene !== "table") {
      e.tableSince = null;
      const context = canvas.getContext("2d")!;
      drawFrame(context, { ...e.state, title: state.title, campaign: state.campaign, episodeNumber: state.episodeNumber, theme: state.theme }, people, state.presentations, speaking, focus, state.map, state.reveal, e.images, canvas.width, canvas.height, scene as RecordingScene);
    } else if (entering) {
      e.tableSince = t;
      // The 3D room builds itself (and loads its textures) on its first frames.
      await new Promise((resolve) => setTimeout(resolve, 2_500));
    }
    // Let the dice and the room move to t (render.js's virtual clock), then settle.
    await window.__virtualTime?.step(t);
    await nextTask();

    const animated = Boolean(roll) || scene === "table";
    return animated
      ? null
      : JSON.stringify([
          segment?.start, scene, focus, [...speaking].sort(), state.map?.id, state.map?.imageUrl,
          state.map?.tokens.map((tk) => [tk.id, tk.x, tk.y, tk.hp, tk.hidden]), state.map?.strokes.length,
          state.reveal?.id, cue?.text, state.presentations.length, state.people.map((p) => p.id),
        ]);
  }

  const shotStyle = useMemo(() => ({ visibility: shown?.scene === "table" ? ("hidden" as const) : ("visible" as const) }), [shown?.scene]);

  return (
    <main className={`render-studio render-${layout}`} aria-label="Hoffle session render">
      {layout === "vertical" && shown && (
        <header className="render-vertical-title">
          <strong>{shown.title}</strong>
          {shown.subtitle && <span>{shown.subtitle}</span>}
        </header>
      )}
      <section className="render-shot">
        <canvas ref={canvasRef} style={shotStyle} />
        {channelId && shown && <TableShot channelId={channelId} shown={shown} visible={shown.scene === "table"} />}
        {shown?.scene === "table" && (
          <header className="render-table-title">
            <strong>{shown.title}</strong>
            {shown.subtitle && <span>{shown.subtitle}</span>}
          </header>
        )}
        {/* Hoffle's own dice, as everyone in the call saw them; at the table they land on it instead. */}
        {shown?.roll && shown.scene !== "table" && (
          <DiceOverlay roll={shown.roll} onDone={() => undefined} className="dice-overlay render-dice" />
        )}
        {shown?.caption && layout === "landscape" && <p className="render-caption">{shown.caption}</p>}
      </section>
      {shown?.caption && layout === "vertical" && <p className="render-caption">{shown.caption}</p>}
      {status && <p className="render-status">{status}</p>}
    </main>
  );
}
