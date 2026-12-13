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
  audioTracks,
  autoEdit,
  highlightRanges,
  gameMasterOf,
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
import { GM_SEAT_ID, TABLETOP } from "@/app/lib/living-room";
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
      /** The sound: each track that plays (file, start, level) and any music put in instead. */
      audio: () => { tracks: Array<{ file: string; start: number; gainDb: number }>; music: { file: string; gainDb: number } | null };
    };
    /** Installed by the render job before the page loads (render.js). */
    __virtualTime?: { step: (t: number) => Promise<void> };
  }
}

interface Cue { start: number; end: number; text: string }

/** Who threw the dice on screen, as the video names them. */
interface RollInfo {
  name: string;
  color: string;
  portrait: string | null;
  label: string;
  expression: string;
  total: number;
  natural: "20" | "1" | null;
}

/** A camera on screen: its clip, where in it to be, and whose it is. */
interface CameraView { clip: string; at: number; name: string; color: string }

/** A camera layer on screen: where, how big, and which moment of the clip. */
interface OverlayView extends CameraView { id: string; x: number; y: number; w: number }

interface Shown {
  t: number;
  rollInfo: RollInfo | null;
  cameras: CameraView[];
  overlays: OverlayView[];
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

/** Account display name -> character name, for everyone with a card. */
function characterNames(state: ReplayState): Map<string, string> {
  const names = new Map<string, string>();
  for (const person of state.people) {
    const card = state.presentations.find((c) => c.userId === person.id);
    if (card?.characterName && person.displayName && card.characterName !== person.displayName) names.set(person.displayName, card.characterName);
  }
  return names;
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

/**
 * The living room's own state names people by account (a pawn's owner, the
 * plate before a seat): in the video they go by their characters. Swaps any
 * string that is exactly someone's account name for their character's name.
 */
function renamed<T>(value: T, names: Map<string, string>): T {
  if (!names.size) return value;
  if (typeof value === "string") return (names.get(value) ?? value) as T;
  if (Array.isArray(value)) return value.map((item) => renamed(item, names)) as T;
  if (value && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const [key, item] of Object.entries(value as Record<string, unknown>)) out[key] = renamed(item, names);
    return out as T;
  }
  return value;
}

/** Puts a camera clip at a moment and waits until that frame is there. */
async function seekVideo(video: HTMLVideoElement, at: number): Promise<void> {
  if (video.readyState < 1) {
    await new Promise<void>((resolve) => {
      const done = () => resolve();
      video.addEventListener("loadedmetadata", done, { once: true });
      video.addEventListener("error", done, { once: true });
      setTimeout(done, 8_000);
    });
  }
  const target = Math.max(0, Math.min(at, (video.duration || at + 1) - 0.05));
  if (Math.abs(video.currentTime - target) < 0.02 && video.readyState >= 2) return;
  await new Promise<void>((resolve) => {
    const done = () => resolve();
    video.addEventListener("seeked", done, { once: true });
    video.addEventListener("error", done, { once: true });
    setTimeout(done, 5_000);
    video.currentTime = target;
  });
}

/**
 * The editor's preview while it plays: the clip plays on its own and is only
 * pulled back when it drifts. Seeking it on every tick (15 times a second)
 * never lets a frame show, so the camera looked black.
 */
function followVideo(video: HTMLVideoElement, at: number): void {
  const target = Math.max(0, Math.min(at, (video.duration || at + 1) - 0.05));
  if (video.readyState < 1 || Math.abs(video.currentTime - target) > 0.4) video.currentTime = target;
  if (video.paused) void video.play().catch(() => undefined);
}

/** Cameras: one, big, or every camera that is on, in a grid, named by character. */
function CameraShot({ sessionId, cameras }: { sessionId: string; cameras: CameraView[] }) {
  const columns = cameras.length <= 1 ? 1 : cameras.length <= 4 ? 2 : 3;
  return (
    <div className={`render-cameras cams-${Math.min(cameras.length, 9)}`} style={{ gridTemplateColumns: `repeat(${columns}, 1fr)` }}>
      {cameras.map((camera) => (
        <figure key={camera.clip} style={{ ["--accent" as string]: camera.color }}>
          <video
            muted
            playsInline
            preload="auto"
            data-at={camera.at}
            src={`/hangout/api/recordings/file/${encodeURIComponent(sessionId)}/camera-${encodeURIComponent(camera.clip)}.webm`}
          />
          <figcaption>{camera.name}</figcaption>
        </figure>
      ))}
    </div>
  );
}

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
  const [sessionId, setSessionId] = useState("");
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
    gmId: string | null;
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
    setSessionId(sessionId);
    let disposed = false;

    const fail = (message: string) => {
      setStatus(message);
      window.hoffleRender = { ready: false, error: message, info: () => ({ durationMs: 0, width, height }), prepare: async () => null, plan: () => [], audio: () => ({ tracks: [], music: null }) };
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
      engine.current = { entries, room, replay: new Replayer(entries), edit, cues, images, state, loungeT: -1, lastT: 0, tableSince: null, gmId: gameMasterOf(entries) };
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
        audio: () => {
          const e = engine.current!;
          const music = e.edit.music;
          return {
            tracks: audioTracks(entries)
              .filter((track) => !e.edit.audio?.[track.stem]?.muted && !(track.bot && music?.replace))
              .map((track) => ({ file: `stem-${track.stem}.m4a`, start: track.start, gainDb: e.edit.audio?.[track.stem]?.gainDb ?? 0 })),
            music: music?.replace ? { file: music.replace, gainDb: music.gainDb ?? 0 } : null,
          };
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
    // The editor plays by sending small steps forward; anything else is a jump.
    const playing = new URLSearchParams(window.location.search).get("mode") === "preview" && t > e.lastT && t - e.lastT < 500;
    e.lastT = t;
    const state = e.replay.advance(t);
    const segment = segmentAt(e.edit, t);
    let scene: EditScene = segment?.scene ?? "party";
    if ((scene === "battlemap" || scene === "split") && !state.map) scene = "party";
    if (scene === "table" && !e.room) scene = state.map ? "battlemap" : "party";
    // The camera shot: the focus's camera if it is on, else every camera on.
    let cameras: CameraView[] = [];
    if (scene === "camera") {
      const wanted = segment?.focus && state.cameras.has(segment.focus) ? [segment.focus] : [...state.cameras.keys()];
      cameras = wanted.map((userId) => {
        const on = state.cameras.get(userId)!;
        const card = state.presentations.find((c) => c.userId === userId);
        const person = state.people.find((p) => p.id === userId);
        return {
          clip: on.clip,
          at: Math.max(0, (t - on.since) / 1000),
          name: card?.characterName || person?.displayName || "",
          color: card?.accentColor || person?.color || "#ffd67c",
        };
      });
      if (!cameras.length) scene = "speaker";
    }
    // Camera layers laid over the shot (the editor's layers), while their camera is on.
    const overlays: OverlayView[] = (e.edit.overlays || [])
      .filter((overlay) => overlay.start <= t && t < overlay.end && state.cameras.has(overlay.userId))
      .map((overlay) => {
        const on = state.cameras.get(overlay.userId)!;
        const card = state.presentations.find((c) => c.userId === overlay.userId);
        const person = state.people.find((p) => p.id === overlay.userId);
        return {
          id: overlay.id,
          x: overlay.x,
          y: overlay.y,
          w: overlay.w,
          clip: on.clip,
          at: Math.max(0, (t - on.since) / 1000),
          name: card?.characterName || person?.displayName || "",
          color: card?.accentColor || person?.color || "#ffd67c",
        };
      });
    const people = participantsOf(state);
    const speaking = new Set(people.filter((p) => state.speaking.has(p.id)).map((p) => p.connectionId));
    const focus =
      (segment?.focus && state.people.some((p) => p.id === segment.focus) ? segment.focus : null) ||
      [...state.speaking][0] ||
      null;
    const latest = state.dice[state.dice.length - 1];
    const rawRoll = latest && t - latest.at < DICE_SHOW_MS ? latest.roll : null;
    const rollerCard = rawRoll ? state.presentations.find((c) => c.userId === rawRoll.roller.id) : undefined;
    // The dice carry the character's name, as everything else in the video.
    const roll = rawRoll && rollerCard?.characterName
      ? { ...rawRoll, roller: { ...rawRoll.roller, displayName: rollerCard.characterName } }
      : rawRoll;
    const kept20 = rawRoll?.dice.find((d) => d.sides === 20)?.rolls.find((r) => r.kept)?.value;
    const rollInfo: RollInfo | null = rawRoll
      ? {
          name: rollerCard?.characterName || rawRoll.roller.displayName,
          color: rollerCard?.accentColor || state.people.find((p) => p.id === rawRoll.roller.id)?.color || "#ffd67c",
          portrait: rollerCard?.portraitUrl || rollerCard?.artworkUrl || state.people.find((p) => p.id === rawRoll.roller.id)?.avatarUrl || null,
          label: rawRoll.label || "",
          expression: rawRoll.expression,
          total: rawRoll.total,
          natural: kept20 === 20 ? "20" : kept20 === 1 ? "1" : null,
        }
      : null;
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
        flushSync(() => window.dispatchEvent(new CustomEvent("huddle-lounge", { detail: renamed(msg, characterNames(state)) })));
      }
      e.loungeT = t;
    }

    const entering = scene === "table" && e.tableSince === null;
    if (entering) {
      // The table shot is the tabletop, whatever room the call had open.
      flushSync(() => window.dispatchEvent(new CustomEvent("huddle-lounge", { detail: { t: "lounge-venue", channelId: e.room, venue: "tabletop" } })));
      // A seat for everyone: the game master in the GM's chair at the head of
      // the table, the players spread round the rest (a recorded pose at the
      // table, played after, still wins).
      const seats = TABLETOP.seats;
      const gm = state.people.find((p) => p.id === e.gmId);
      const players = state.people.filter((p) => p.id !== e.gmId);
      const playerSeats = seats.filter((seat) => seat.id !== GM_SEAT_ID);
      const place = (connectionId: string, seat: (typeof seats)[number]) =>
        flushSync(() =>
          window.dispatchEvent(new CustomEvent("huddle-lounge", {
            detail: { t: "lounge", channelId: e.room, connectionId, pose: { x: seat.x, z: seat.z, facing: seat.facing, seat: seat.id, venue: "tabletop" } },
          })),
        );
      const gmSeat = seats.find((seat) => seat.id === GM_SEAT_ID);
      if (gm && gmSeat) place(gm.connectionId, gmSeat);
      players.forEach((player, index) => {
        const seat = playerSeats[Math.min(playerSeats.length - 1, Math.floor(((index + 0.5) * playerSeats.length) / Math.max(1, players.length)))];
        if (seat) place(player.connectionId, seat);
      });
      // Everyone's recorded pose belonged to the old room: play the poses again.
      for (const msg of loungeMessages(e.entries, -1, t)) {
        if (msg.t === "lounge" || msg.t === "lounge-state" || msg.t === "lounge-shared") {
          flushSync(() => window.dispatchEvent(new CustomEvent("huddle-lounge", { detail: renamed(msg, characterNames(state)) })));
        }
      }
      // The GM's screen stands before the session's game master, whoever the
      // room had as GM before (the recorded state would put it elsewhere).
      if (gm) {
        const card = state.presentations.find((c) => c.userId === gm.id);
        flushSync(() =>
          window.dispatchEvent(new CustomEvent("huddle-lounge", {
            detail: { t: "lounge-shared", channelId: e.room, key: "gm", value: { connectionId: gm.connectionId, name: card?.characterName || gm.displayName } },
          })),
        );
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
      setShown({ t, rollInfo, cameras, overlays, scene, focus, people, tablePeople, speaking, roll, caption: cue?.text || "", title: state.title, subtitle }),
    );

    // Rendering waits for each camera frame; the playing preview lets clips run.
    const syncVideos = (selector: string) => {
      const videos = [...document.querySelectorAll<HTMLVideoElement>(selector)];
      if (playing) {
        for (const video of videos) followVideo(video, Number(video.dataset.at) || 0);
        return Promise.resolve();
      }
      return Promise.all(
        videos.map((video) => {
          video.pause();
          return seekVideo(video, Number(video.dataset.at) || 0);
        }),
      );
    };
    if (scene === "camera") {
      e.tableSince = null;
      await syncVideos(".render-cameras video");
    } else if (scene !== "table") {
      e.tableSince = null;
      const context = canvas.getContext("2d")!;
      drawFrame(context, { ...e.state, title: state.title, campaign: state.campaign, episodeNumber: state.episodeNumber, theme: state.theme }, people, state.presentations, speaking, focus, state.map, state.reveal, e.images, canvas.width, canvas.height, scene as RecordingScene);
    } else if (entering) {
      e.tableSince = t;
      // The 3D room builds itself (and loads its textures) on its first frames.
      await new Promise((resolve) => setTimeout(resolve, 2_500));
    }
    if (overlays.length) await syncVideos(".render-overlays video");
    // Let the dice and the room move to t (render.js's virtual clock), then settle.
    await window.__virtualTime?.step(t);
    await nextTask();

    const animated = Boolean(roll) || scene === "table" || scene === "camera" || overlays.length > 0;
    return animated
      ? null
      : JSON.stringify([
          segment?.start, scene, focus, [...speaking].sort(), state.map?.id, state.map?.imageUrl,
          state.map?.tokens.map((tk) => [tk.id, tk.x, tk.y, tk.hp, tk.hidden]), state.map?.strokes.length,
          state.reveal?.id, cue?.text, state.presentations.length, state.people.map((p) => p.id),
        ]);
  }

  const shotStyle = useMemo(
    () => ({ visibility: shown?.scene === "table" || shown?.scene === "camera" ? ("hidden" as const) : ("visible" as const) }),
    [shown?.scene],
  );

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
        {shown?.scene === "camera" && shown.cameras.length > 0 && <CameraShot sessionId={sessionId} cameras={shown.cameras} />}
        {shown?.scene === "camera" && (
          <header className="render-table-title">
            <strong>{shown.title}</strong>
            {shown.subtitle && <span>{shown.subtitle}</span>}
          </header>
        )}
        {channelId && shown && <TableShot channelId={channelId} shown={shown} visible={shown.scene === "table"} />}
        {shown?.scene === "table" && (
          <header className="render-table-title">
            <strong>{shown.title}</strong>
            {shown.subtitle && <span>{shown.subtitle}</span>}
          </header>
        )}
        {shown && shown.overlays.length > 0 && (
          <div className="render-overlays">
            {shown.overlays.map((overlay) => (
              <figure
                key={overlay.id}
                style={{ left: `${overlay.x * 100}%`, top: `${overlay.y * 100}%`, width: `${overlay.w * 100}%`, ["--accent" as string]: overlay.color }}
              >
                <video
                  muted
                  playsInline
                  preload="auto"
                  data-at={overlay.at}
                  src={`/hangout/api/recordings/file/${encodeURIComponent(sessionId)}/camera-${encodeURIComponent(overlay.clip)}.webm`}
                />
                <figcaption>{overlay.name}</figcaption>
              </figure>
            ))}
          </div>
        )}
        {/* Hoffle's own dice, as everyone in the call saw them; at the table they land on it instead. */}
        {shown?.roll && shown.scene !== "table" && (
          <DiceOverlay roll={shown.roll} onDone={() => undefined} className="dice-overlay render-dice" />
        )}
        {shown?.rollInfo && (
          <div className={`render-roll ${shown.rollInfo.natural ? `nat-${shown.rollInfo.natural}` : ""}`} style={{ ["--accent" as string]: shown.rollInfo.color }}>
            {shown.rollInfo.portrait && <img src={shown.rollInfo.portrait} alt="" />}
            <div>
              <strong>{shown.rollInfo.name}</strong>
              <span>{[shown.rollInfo.label, shown.rollInfo.expression].filter(Boolean).join(" · ")}</span>
            </div>
            <b>{shown.rollInfo.natural ? `NAT ${shown.rollInfo.natural}` : shown.rollInfo.total}</b>
            {shown.rollInfo.natural && <em>{shown.rollInfo.total}</em>}
          </div>
        )}
        {shown?.caption && layout === "landscape" && <p className="render-caption">{shown.caption}</p>}
      </section>
      {shown?.caption && layout === "vertical" && <p className="render-caption">{shown.caption}</p>}
      {status && <p className="render-status">{status}</p>}
    </main>
  );
}
