"use client";

/**
 * Layers for the recording editor (recording-editor.tsx), as in a video
 * editor: each person's sound and the music with their own levels, cameras
 * laid over the picture where you put them, and the raw files to take the
 * session into Premiere or any other editor instead.
 */
import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { Download, FileCode2, Music, Plus, Trash2, Upload, Video, VolumeX } from "lucide-react";
import { basePath } from "../lib/client";
import { tNow } from "../lib/i18n-context";
import type { CameraOverlay, EditDecisions, TimelineEntry } from "@/lib/recording-timeline";

export interface Track { stem: string; userId: string; label: string; bot: boolean; start: number }
export interface Clip { userId: string; clip: string; start: number; end: number }
export interface Output { kind: string; filename: string; bytes: number }

export function fileUrl(sessionId: string, name: string, bust = ""): string {
  return `${basePath}/api/recordings/file/${encodeURIComponent(sessionId)}/${encodeURIComponent(name)}${bust ? `?v=${encodeURIComponent(bust)}` : ""}`;
}

const dbToGain = (db: number) => Math.pow(10, db / 20);

function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(s / 60);
  return `${m}:${String(s % 60).padStart(2, "0")}`;
}

// ── Sound ─────────────────────────────────────────────────────────────────

export function AudioLayers({
  sessionId,
  tracks,
  edit,
  names,
  onChange,
  onNotice,
}: {
  sessionId: string;
  tracks: Track[];
  edit: EditDecisions;
  names: Map<string, string>;
  onChange: (patch: Partial<EditDecisions>) => void;
  onNotice: (message: string) => void;
}) {
  const [uploading, setUploading] = useState(false);
  const level = (stem: string) => edit.audio?.[stem] || { gainDb: 0 };
  const setLevel = (stem: string, patch: { gainDb?: number; muted?: boolean }) =>
    onChange({ audio: { ...(edit.audio || {}), [stem]: { ...level(stem), ...patch } } });
  const music = edit.music || {};
  const replaced = Boolean(music.replace);

  const upload = async (file: File | null) => {
    if (!file) return;
    const ext = file.name.split(".").pop()?.toLowerCase() || "";
    setUploading(true);
    try {
      const response = await fetch(`${basePath}/api/recordings/music?sessionId=${encodeURIComponent(sessionId)}&ext=${encodeURIComponent(ext)}`, {
        method: "POST",
        credentials: "include",
        body: file,
      });
      const data = (await response.json().catch(() => ({}))) as { name?: string; error?: string };
      if (!response.ok || !data.name) throw new Error(data.error || tNow("rec.layers.uploadFailed"));
      onChange({ music: { ...music, replace: data.name } });
    } catch (error) {
      onNotice(error instanceof Error ? error.message : tNow("rec.layers.uploadFailed"));
    } finally {
      setUploading(false);
    }
  };

  if (!tracks.length) return <p className="rec-editor-muted">{tNow("rec.layers.noTracks")}</p>;
  return (
    <div className="rec-layers">
      {tracks.map((track) => {
        const current = level(track.stem);
        const off = Boolean(current.muted) || (track.bot && replaced);
        return (
          <div className={`rec-layer ${off ? "off" : ""}`} key={track.stem}>
            <span className="rec-layer-name">
              {track.bot ? <Music size={13} /> : null}
              {track.bot ? `${tNow("rec.layers.music")} · ${track.label}` : names.get(track.userId) || track.label}
            </span>
            <button
              type="button"
              className={current.muted ? "on" : ""}
              title={tNow("rec.layers.mute")}
              onClick={() => setLevel(track.stem, { muted: !current.muted })}
            >
              <VolumeX size={13} />
            </button>
            <input
              type="range"
              min={-30}
              max={12}
              step={0.5}
              value={current.gainDb}
              disabled={off}
              onChange={(e) => setLevel(track.stem, { gainDb: Number(e.target.value) })}
              aria-label={tNow("rec.layers.level")}
            />
            <span className="rec-layer-db">{current.gainDb > 0 ? "+" : ""}{current.gainDb} dB</span>
          </div>
        );
      })}
      <div className="rec-layer rec-layer-music">
        <span className="rec-layer-name"><Music size={13} /> {tNow("rec.layers.newMusic")}</span>
        {replaced ? (
          <>
            <input
              type="range"
              min={-30}
              max={6}
              step={0.5}
              value={music.gainDb ?? 0}
              onChange={(e) => onChange({ music: { ...music, gainDb: Number(e.target.value) } })}
              aria-label={tNow("rec.layers.level")}
            />
            <span className="rec-layer-db">{(music.gainDb ?? 0) > 0 ? "+" : ""}{music.gainDb ?? 0} dB</span>
            <button type="button" title={tNow("rec.layers.removeMusic")} onClick={() => onChange({ music: { ...music, replace: null } })}>
              <Trash2 size={13} />
            </button>
          </>
        ) : (
          <label className="rec-upload">
            <Upload size={13} /> {uploading ? tNow("rec.layers.uploading") : tNow("rec.layers.replaceMusic")}
            <input type="file" accept="audio/*,.mp3,.m4a,.ogg,.opus,.wav,.flac" disabled={uploading} onChange={(e) => void upload(e.target.files?.[0] || null)} />
          </label>
        )}
      </div>
      <p className="rec-editor-muted">{tNow("rec.layers.musicHint")}</p>
    </div>
  );
}

/**
 * Plays the session for the preview the way a render will mix it: each track
 * through its own gain (heard as the sliders move), the music muted or
 * replaced. Falls back to the session's single mix when it has no tracks.
 */
export function useLayeredSound({
  sessionId,
  tracks,
  edit,
}: {
  sessionId: string;
  tracks: Track[];
  edit: EditDecisions | null;
}) {
  const graph = useRef<{
    context: AudioContext;
    players: Array<{ track: Track; audio: HTMLAudioElement; gain: GainNode }>;
    music: { audio: HTMLAudioElement; gain: GainNode; file: string } | null;
    single: HTMLAudioElement | null;
  } | null>(null);
  const clock = useRef<{ playing: boolean; t0: number; at: number }>({ playing: false, t0: 0, at: 0 });

  const ensure = () => {
    if (graph.current) return graph.current;
    const context = new AudioContext();
    const players = tracks.map((track) => {
      const audio = new Audio(fileUrl(sessionId, `stem-${track.stem}.m4a`));
      audio.preload = "auto";
      audio.crossOrigin = "use-credentials";
      const gain = context.createGain();
      context.createMediaElementSource(audio).connect(gain).connect(context.destination);
      return { track, audio, gain };
    });
    const single = tracks.length ? null : new Audio(fileUrl(sessionId, "session.webm"));
    graph.current = { context, players, music: null, single };
    return graph.current;
  };

  // Levels follow the editor live.
  useEffect(() => {
    const g = graph.current;
    if (!g || !edit) return;
    const replaced = Boolean(edit.music?.replace);
    for (const player of g.players) {
      const level = edit.audio?.[player.track.stem];
      const off = Boolean(level?.muted) || (player.track.bot && replaced);
      player.gain.gain.value = off ? 0 : dbToGain(level?.gainDb ?? 0);
    }
    if (replaced && edit.music?.replace && g.music?.file !== edit.music.replace) {
      g.music?.audio.pause();
      const audio = new Audio(fileUrl(sessionId, edit.music.replace));
      audio.loop = true;
      audio.crossOrigin = "use-credentials";
      const gain = g.context.createGain();
      g.context.createMediaElementSource(audio).connect(gain).connect(g.context.destination);
      g.music = { audio, gain, file: edit.music.replace };
      if (clock.current.playing) void audio.play().catch(() => undefined);
    }
    if (!replaced && g.music) {
      g.music.audio.pause();
      g.music = null;
    }
    if (g.music) g.music.gain.gain.value = dbToGain(edit.music?.gainDb ?? 0);
  });

  // One track is the clock (the earliest one that has begun): the picture
  // follows the sound, never the other way round. The others are put back in
  // step only when they drift, and checked once a second: seeking an audio
  // element every frame (it starts a little late, so it always looked off)
  // made the preview stutter and lag.
  const lastSync = useRef(0);
  const master = (t: number) => {
    const g = graph.current;
    if (!g) return null;
    if (g.single) return { audio: g.single, start: 0 };
    let best: { audio: HTMLAudioElement; start: number } | null = null;
    for (const player of g.players) {
      if (player.track.start <= t && (!best || player.track.start < best.start)) best = { audio: player.audio, start: player.track.start };
    }
    return best;
  };
  const place = (t: number, force: boolean) => {
    const g = ensure();
    for (const player of g.players) {
      const at = (t - player.track.start) / 1000;
      if (at < 0) {
        if (!player.audio.paused) player.audio.pause();
        continue;
      }
      if (force || Math.abs(player.audio.currentTime - at) > 0.35) player.audio.currentTime = at;
      if (clock.current.playing && player.audio.paused) void player.audio.play().catch(() => undefined);
    }
    if (g.single && (force || Math.abs(g.single.currentTime - t / 1000) > 0.35)) g.single.currentTime = t / 1000;
  };

  return {
    now: () => {
      if (!clock.current.playing) return clock.current.at;
      const guess = clock.current.at + (performance.now() - clock.current.t0);
      const lead = master(guess);
      return lead && !lead.audio.paused ? lead.start + lead.audio.currentTime * 1000 : guess;
    },
    seek: (t: number) => {
      clock.current = { ...clock.current, at: t, t0: performance.now() };
      place(t, true);
    },
    play: async (t: number) => {
      const g = ensure();
      await g.context.resume();
      clock.current = { playing: true, at: t, t0: performance.now() };
      place(t, true);
      if (g.single) await g.single.play().catch(() => undefined);
      if (g.music) await g.music.audio.play().catch(() => undefined);
    },
    pause: () => {
      const g = graph.current;
      const lead = master(clock.current.at);
      const at = lead && !lead.audio.paused ? lead.start + lead.audio.currentTime * 1000 : clock.current.at + (clock.current.playing ? performance.now() - clock.current.t0 : 0);
      clock.current = { playing: false, at, t0: 0 };
      if (!g) return;
      for (const player of g.players) player.audio.pause();
      g.single?.pause();
      g.music?.audio.pause();
    },
    /** While playing: start tracks that begin later, and pull drifting ones back (once a second). */
    tick: (t: number) => {
      if (!clock.current.playing) return;
      const now = performance.now();
      if (now - lastSync.current < 1_000) return;
      lastSync.current = now;
      clock.current = { playing: true, at: t, t0: now };
      place(t, false);
    },
    dispose: () => {
      const g = graph.current;
      if (!g) return;
      for (const player of g.players) player.audio.pause();
      g.single?.pause();
      g.music?.audio.pause();
      void g.context.close();
      graph.current = null;
    },
  };
}

// ── Cameras ───────────────────────────────────────────────────────────────

const CORNERS = [
  { key: "↖", x: 0.02, y: 0.04 },
  { key: "↗", x: 0.7, y: 0.04 },
  { key: "↙", x: 0.02, y: 0.6 },
  { key: "↘", x: 0.7, y: 0.6 },
];

export function CameraLayers({
  clips,
  edit,
  t,
  duration,
  names,
  onChange,
}: {
  clips: Clip[];
  edit: EditDecisions;
  t: number;
  duration: number;
  names: Map<string, string>;
  onChange: (patch: Partial<EditDecisions>) => void;
}) {
  const overlays = edit.overlays || [];
  const people = useMemo(() => [...new Set(clips.map((clip) => clip.userId))], [clips]);
  const set = (id: string, patch: Partial<CameraOverlay>) =>
    onChange({ overlays: overlays.map((overlay) => (overlay.id === id ? { ...overlay, ...patch } : overlay)) });
  const add = () => {
    const onNow = clips.find((clip) => clip.start <= t && t < clip.end) || clips[0];
    if (!onNow) return;
    const start = Math.max(onNow.start, Math.round(t));
    onChange({
      overlays: [
        ...overlays,
        { id: `cam-${Date.now().toString(36)}`, userId: onNow.userId, start, end: Math.min(duration, onNow.end, start + 30_000), x: 0.7, y: 0.6, w: 0.26 },
      ],
    });
  };
  if (!clips.length) return <p className="rec-editor-muted">{tNow("rec.layers.noCameras")}</p>;
  return (
    <div className="rec-layers">
      {overlays.map((overlay) => (
        <div className="rec-cam-layer" key={overlay.id}>
          <div className="rec-editor-row">
            <Video size={13} />
            <select value={overlay.userId} onChange={(e) => set(overlay.id, { userId: e.target.value })}>
              {people.map((id) => (
                <option key={id} value={id}>{names.get(id) || id.slice(0, 8)}</option>
              ))}
            </select>
            <span className="rec-editor-muted">{clock(overlay.start)}–{clock(overlay.end)}</span>
            <button type="button" title={tNow("rec.layers.remove")} onClick={() => onChange({ overlays: overlays.filter((o) => o.id !== overlay.id) })}>
              <Trash2 size={13} />
            </button>
          </div>
          <div className="rec-editor-row rec-editor-nudge">
            <button type="button" onClick={() => set(overlay.id, { start: Math.min(Math.round(t), overlay.end - 500) })}>{tNow("rec.layers.startHere")}</button>
            <button type="button" onClick={() => set(overlay.id, { end: Math.max(Math.round(t), overlay.start + 500) })}>{tNow("rec.layers.endHere")}</button>
            {CORNERS.map((corner) => (
              <button type="button" key={corner.key} onClick={() => set(overlay.id, { x: corner.x, y: corner.y })}>{corner.key}</button>
            ))}
          </div>
          <label className="rec-editor-row rec-editor-nudge">
            {tNow("rec.layers.size")}
            <input type="range" min={0.1} max={0.6} step={0.01} value={overlay.w} onChange={(e) => set(overlay.id, { w: Number(e.target.value) })} />
          </label>
        </div>
      ))}
      <button type="button" className="portal-btn" onClick={add}>
        <Plus size={14} /> {tNow("rec.layers.addCamera")}
      </button>
      <p className="rec-editor-muted">{tNow("rec.layers.cameraHint")}</p>
    </div>
  );
}

/** The camera layers showing at t, drawn over the preview: drag one to move it. */
export function OverlayHandles({
  edit,
  t,
  names,
  onChange,
}: {
  edit: EditDecisions;
  t: number;
  names: Map<string, string>;
  onChange: (patch: Partial<EditDecisions>) => void;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const drag = useRef<{ id: string; dx: number; dy: number } | null>(null);
  const overlays = (edit.overlays || []).filter((overlay) => overlay.start <= t && t < overlay.end);
  const move = (event: ReactPointerEvent) => {
    const box = boxRef.current?.getBoundingClientRect();
    const current = drag.current;
    if (!box || !current) return;
    const x = Math.max(0, Math.min(0.98, (event.clientX - box.left) / box.width - current.dx));
    const y = Math.max(0, Math.min(0.98, (event.clientY - box.top) / box.height - current.dy));
    onChange({ overlays: (edit.overlays || []).map((o) => (o.id === current.id ? { ...o, x, y } : o)) });
  };
  return (
    <div className="rec-overlay-handles" ref={boxRef} onPointerMove={move} onPointerUp={() => (drag.current = null)} onPointerLeave={() => (drag.current = null)}>
      {overlays.map((overlay) => (
        <div
          key={overlay.id}
          className="rec-overlay-handle"
          style={{ left: `${overlay.x * 100}%`, top: `${overlay.y * 100}%`, width: `${overlay.w * 100}%` }}
          onPointerDown={(event) => {
            const box = boxRef.current?.getBoundingClientRect();
            if (!box) return;
            (event.target as HTMLElement).setPointerCapture?.(event.pointerId);
            drag.current = { id: overlay.id, dx: (event.clientX - box.left) / box.width - overlay.x, dy: (event.clientY - box.top) / box.height - overlay.y };
          }}
          title={tNow("rec.layers.dragHint")}
        >
          <span>{names.get(overlay.userId) || ""}</span>
        </div>
      ))}
    </div>
  );
}

// ── Raw files and a Premiere project ───────────────────────────────────────

function srtFromVtt(vtt: string): string {
  const blocks = vtt.replace(/\r/g, "").split("\n\n").filter((block) => block.includes("-->"));
  return blocks
    .map((block, index) => {
      const lines = block.split("\n").filter(Boolean);
      const timing = lines.findIndex((line) => line.includes("-->"));
      const [from, to] = lines[timing].split("-->").map((part) => part.trim().split(/\s+/)[0]);
      const fix = (value: string) => (value.split(":").length === 2 ? `00:${value}` : value).replace(".", ",");
      return `${index + 1}\n${fix(from)} --> ${fix(to)}\n${lines.slice(timing + 1).join("\n")}\n`;
    })
    .join("\n");
}

function save(name: string, text: string, type: string) {
  const url = URL.createObjectURL(new Blob([text], { type }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 2_000);
}

const xml = (value: string) => value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/**
 * A Final Cut Pro 7 XML sequence (Premiere: File > Import): the live cut on
 * V1, each camera on its own track at the moment it came on, each voice and
 * the music on their own audio tracks, chapters and highlights as markers.
 * The files are referenced by name: download them into the same folder and
 * Premiere links them up (or asks once where they are).
 */
function premiereXml(title: string, duration: number, outputs: Output[], tracks: Track[], clips: Clip[], entries: TimelineEntry[], names: Map<string, string>): string {
  const fps = 30;
  const frames = (ms: number) => Math.max(0, Math.round((ms / 1000) * fps));
  const total = frames(duration);
  const rate = `<rate><timebase>${fps}</timebase><ntsc>FALSE</ntsc></rate>`;
  let fileId = 0;
  const clip = (name: string, label: string, start: number, length: number, kind: "video" | "audio") => {
    fileId += 1;
    const end = Math.min(total, start + length);
    return `<clipitem id="clip-${fileId}"><name>${xml(label)}</name><duration>${length}</duration>${rate}<start>${start}</start><end>${end}</end><in>0</in><out>${end - start}</out>` +
      `<file id="file-${fileId}"><name>${xml(name)}</name><pathurl>${xml(name)}</pathurl>${rate}<duration>${length}</duration><media>${kind === "video" ? "<video/><audio/>" : "<audio/>"}</media></file>` +
      `<sourcetrack><mediatype>${kind}</mediatype><trackindex>1</trackindex></sourcetrack></clipitem>`;
  };
  const live = outputs.find((o) => o.filename === "session.mp4") || outputs.find((o) => o.filename === "session.webm");
  const videoTracks: string[] = [];
  if (live) videoTracks.push(`<track>${clip(live.filename, title, 0, total, "video")}</track>`);
  for (const cam of clips) {
    const name = `camera-${cam.clip}.webm`;
    if (!outputs.some((o) => o.filename === name)) continue;
    videoTracks.push(`<track>${clip(name, `${tNow("rec.edit.scene.camera")} · ${names.get(cam.userId) || ""}`, frames(cam.start), frames(cam.end - cam.start), "video")}</track>`);
  }
  const audioTrackXml = tracks
    .filter((track) => outputs.some((o) => o.filename === `stem-${track.stem}.m4a`))
    .map((track) => `<track>${clip(`stem-${track.stem}.m4a`, track.bot ? `${tNow("rec.layers.music")} · ${track.label}` : names.get(track.userId) || track.label, frames(track.start), total - frames(track.start), "audio")}</track>`);
  const markers = entries
    .filter((entry): entry is Extract<TimelineEntry, { k: "marker" }> => entry.k === "marker")
    .map((entry) => `<marker><name>${xml(entry.name)}</name><comment>${entry.kind}</comment><in>${frames(entry.t)}</in><out>-1</out></marker>`)
    .join("");
  return `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE xmeml>\n<xmeml version="4"><sequence id="hoffle-session"><name>${xml(title)}</name><duration>${total}</duration>${rate}` +
    `<media><video><format><samplecharacteristics>${rate}<width>1920</width><height>1080</height></samplecharacteristics></format>${videoTracks.join("")}</video>` +
    `<audio>${audioTrackXml.join("")}</audio></media>${markers}</sequence></xmeml>\n`;
}

export function RawFiles({
  sessionId,
  title,
  duration,
  outputs,
  tracks,
  clips,
  entries,
  names,
}: {
  sessionId: string;
  title: string;
  duration: number;
  outputs: Output[];
  tracks: Track[];
  clips: Clip[];
  entries: TimelineEntry[];
  names: Map<string, string>;
}) {
  const label = (output: Output) => {
    if (output.filename === "session.webm") return tNow("rec.files.liveCut");
    if (output.filename === "session.mp4") return tNow("rec.files.liveCutMp4");
    if (output.filename === "subtitles.vtt") return tNow("rec.files.subtitles");
    if (output.filename === "transcript.txt") return tNow("rec.files.transcript");
    if (output.filename === "timeline.jsonl") return tNow("rec.files.timeline");
    const stem = tracks.find((track) => output.filename === `stem-${track.stem}.m4a`);
    if (stem) return `${tNow("rec.files.voice")} · ${stem.bot ? stem.label : names.get(stem.userId) || stem.label}`;
    const cam = clips.find((clip) => output.filename === `camera-${clip.clip}.webm`);
    if (cam) return `${tNow("rec.edit.scene.camera")} · ${names.get(cam.userId) || ""} (${clock(cam.start)})`;
    if (output.filename.startsWith("render-")) return `${tNow("rec.files.render")} · ${output.filename.replace(/^render-|\.mp4$/g, "")}`;
    return output.filename;
  };
  const wanted = outputs.filter((output) =>
    /^(session\.(webm|mp4)|subtitles\.vtt|transcript\.txt|timeline\.jsonl|stem-.+\.m4a|camera-.+\.webm|render-.+\.mp4)$/.test(output.filename),
  );
  const exportSrt = async () => {
    const vtt = await fetch(fileUrl(sessionId, "subtitles.vtt"), { credentials: "include" }).then((r) => (r.ok ? r.text() : ""));
    if (vtt) save(`${title || "session"}.srt`, srtFromVtt(vtt), "application/x-subrip");
  };
  return (
    <div className="rec-files">
      <p className="rec-editor-muted">{tNow("rec.files.hint")}</p>
      <ul>
        {wanted.map((output) => (
          <li key={output.filename}>
            <a href={fileUrl(sessionId, output.filename)} download={output.filename}>
              <Download size={13} /> {label(output)}
            </a>
            <span>{Math.max(1, Math.round(output.bytes / 1_048_576))} MB</span>
          </li>
        ))}
      </ul>
      <div className="rec-editor-row">
        {outputs.some((o) => o.filename === "subtitles.vtt") && (
          <button type="button" className="portal-btn" onClick={() => void exportSrt()}>
            <Download size={14} /> SRT
          </button>
        )}
        <button
          type="button"
          className="portal-btn"
          onClick={() => save(`${title || "session"}.xml`, premiereXml(title, duration, outputs, tracks, clips, entries, names), "application/xml")}
        >
          <FileCode2 size={14} /> {tNow("rec.files.premiere")}
        </button>
      </div>
    </div>
  );
}
