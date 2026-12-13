"use client";

/**
 * The editor for a finished recording: pick, moment by moment, what the video
 * shows (lib/recording-timeline.ts EditDecisions), watch it in the render page
 * with the session's own sound, and have videos made from it on the recorder
 * (recorder-service/src/render.js).
 */
import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import {
  Clapperboard,
  Download,
  Film,
  Loader2,
  Pause,
  Play,
  RotateCcw,
  Save,
  Scissors,
  Smartphone,
  Sparkles,
  X,
} from "lucide-react";
import { apiFetch, basePath } from "../lib/client";
import { tNow } from "../lib/i18n-context";
import type { MessageKey } from "@/lib/i18n";
import {
  audioTracks,
  autoEdit,
  cameraClips,
  highlightRanges,
  parseTimeline,
  segmentAt,
  speakingSpans,
  timelineDuration,
  type EditDecisions,
  type EditScene,
  type EditSegment,
  type TimelineEntry,
  type TimelinePerson,
} from "@/lib/recording-timeline";
import { AudioLayers, CameraLayers, OverlayHandles, RawFiles, useLayeredSound, type Output } from "./editor-layers";
import "./recording-editor.css";

const SCENES: Array<{ id: EditScene; key: MessageKey; color: string }> = [
  { id: "speaker", key: "rec.edit.scene.speaker", color: "#c9853f" },
  { id: "party", key: "rec.edit.scene.party", color: "#7b6bd6" },
  { id: "split", key: "rec.edit.scene.split", color: "#3f9c8a" },
  { id: "battlemap", key: "rec.edit.scene.battlemap", color: "#4f86c6" },
  { id: "table", key: "rec.edit.scene.table", color: "#b45a74" },
  { id: "camera", key: "rec.edit.scene.camera", color: "#3aa6c9" },
  { id: "intermission", key: "rec.edit.scene.intermission", color: "#6d6a73" },
];
const sceneInfo = (id: EditScene) => SCENES.find((s) => s.id === id) || SCENES[0];
/** Voice lanes are coloured by place, not by profile colour: a dark one vanished on the timeline. */
const LANE_COLORS = ["#ffd67c", "#7fd18b", "#7fb6ff", "#ff9bb3", "#c4a1ff", "#ffb072", "#6fe3d6", "#e6e6a1"];

interface RenderJob {
  name: string;
  status: "queued" | "starting" | "rendering" | "done" | "failed";
  progress?: number;
  etaSeconds?: number;
  error?: string | null;
  layout?: string;
  what?: string;
  finishedAt?: string;
}

function fileUrl(sessionId: string, name: string, bust = ""): string {
  return `${basePath}/api/recordings/file/${encodeURIComponent(sessionId)}/${encodeURIComponent(name)}${bust ? `?v=${encodeURIComponent(bust)}` : ""}`;
}

function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h ? `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}` : `${m}:${String(r).padStart(2, "0")}`;
}

function eta(seconds?: number): string {
  if (!seconds || seconds <= 0) return "";
  if (seconds < 90) return tNow("rec.edit.etaSeconds", { n: Math.round(seconds) });
  if (seconds < 5400) return tNow("rec.edit.etaMinutes", { n: Math.round(seconds / 60) });
  return tNow("rec.edit.etaHours", { n: Math.round((seconds / 3600) * 10) / 10 });
}

export function RecordingEditor({
  sessionId,
  title,
  onClose,
  onNotice,
}: {
  sessionId: string;
  title: string;
  onClose: () => void;
  onNotice: (message: string) => void;
}) {
  const [entries, setEntries] = useState<TimelineEntry[] | null>(null);
  const [missing, setMissing] = useState(false);
  const [edit, setEdit] = useState<EditDecisions | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [selected, setSelected] = useState(0);
  const [t, setT] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [range, setRange] = useState<{ start: number; end: number } | null>(null);
  const [captions, setCaptions] = useState(true);
  const [quality, setQuality] = useState<720 | 1080>(720);
  const [jobs, setJobs] = useState<RenderJob[]>([]);
  const [outputs, setOutputs] = useState<Output[]>([]);
  const [shares, setShares] = useState<Array<{ token: string; filename: string }>>([]);
  const [tab, setTab] = useState<"shot" | "layers" | "make" | "files">("shot");
  const frameRef = useRef<HTMLIFrameElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const frameReady = useRef(false);

  // ── Load the timeline and the saved edit ────────────────────────────────
  useEffect(() => {
    let cancelled = false;
    (async () => {
      const response = await fetch(fileUrl(sessionId, "timeline.jsonl"), { credentials: "include" });
      const parsed = response.ok ? parseTimeline(await response.text()) : [];
      if (cancelled) return;
      if (!parsed.length) {
        setMissing(true);
        return;
      }
      const saved = (await fetch(fileUrl(sessionId, "edit.json"), { credentials: "include", cache: "no-store" })
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null)) as EditDecisions | null;
      if (cancelled) return;
      setEntries(parsed);
      setEdit(saved?.segments?.length ? saved : autoEdit(parsed));
    })();
    return () => {
      cancelled = true;
    };
  }, [sessionId]);

  const duration = useMemo(() => (entries ? timelineDuration(entries) : 0), [entries]);
  const people = useMemo<TimelinePerson[]>(() => {
    const byId = new Map<string, TimelinePerson>();
    for (const entry of entries || []) {
      if (entry.k === "snapshot" || entry.k === "people") for (const p of entry.people) byId.set(p.id, p);
    }
    return [...byId.values()];
  }, [entries]);
  const names = useMemo(() => {
    const map = new Map<string, string>();
    for (const p of people) map.set(p.id, p.displayName);
    for (const entry of entries || []) {
      if (entry.k === "snapshot") for (const c of entry.presentations) if (c.characterName) map.set(c.userId, c.characterName);
      if (entry.k === "card" && entry.presentation.characterName) map.set(entry.presentation.userId, entry.presentation.characterName);
    }
    return map;
  }, [entries, people]);
  const spans = useMemo(() => (entries ? speakingSpans(entries) : []), [entries]);
  const marks = useMemo(() => {
    const out: Array<{ t: number; kind: string; label: string }> = [];
    for (const entry of entries || []) {
      if (entry.k === "dice") out.push({ t: entry.t, kind: "dice", label: `${entry.roll.roller.displayName}: ${entry.roll.expression} = ${entry.roll.total}${entry.roll.label ? ` (${entry.roll.label})` : ""}` });
      if (entry.k === "marker") out.push({ t: entry.t, kind: entry.kind === "highlight" ? "highlight" : "chapter", label: entry.name });
      if (entry.k === "reveal" && entry.reveal) out.push({ t: entry.t, kind: "reveal", label: entry.reveal.title });
      if (entry.k === "map" && (entry.payload.action === "open" || entry.payload.action === "close")) {
        out.push({ t: entry.t, kind: "map", label: entry.payload.action === "open" ? tNow("rec.edit.mapOpened") : tNow("rec.edit.mapClosed") });
      }
    }
    return out;
  }, [entries]);
  const highlights = useMemo(() => (entries ? highlightRanges(entries) : []), [entries]);

  // ── Preview: the render page in an iframe, the session's sound alongside ──
  const post = useCallback((message: Record<string, unknown>) => {
    frameRef.current?.contentWindow?.postMessage(message, window.location.origin);
  }, []);
  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.origin !== window.location.origin) return;
      if ((event.data as { type?: string })?.type === "hoffle-render-ready") {
        frameReady.current = true;
        if (edit) post({ type: "edit", edit, t });
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [edit, post, t]);
  useEffect(() => {
    if (frameReady.current && edit) post({ type: "edit", edit });
  }, [edit, post]);

  const tracks = useMemo(() => (entries ? audioTracks(entries) : []), [entries]);
  const clips = useMemo(() => (entries ? cameraClips(entries) : []), [entries]);
  // The preview's sound, mixed like a render: each track at its level.
  const sound = useLayeredSound({ sessionId, tracks, edit });
  const soundRef = useRef(sound);
  soundRef.current = sound;
  useEffect(() => () => soundRef.current.dispose(), []);

  const seek = useCallback(
    (next: number) => {
      const clamped = Math.max(0, Math.min(duration, next));
      setT(clamped);
      soundRef.current.seek(clamped);
      post({ type: "seek", t: clamped });
    },
    [duration, post],
  );

  useEffect(() => {
    if (!playing) return;
    let frame = 0;
    let lastPost = 0;
    let lastPaint = 0;
    const tick = (now: number) => {
      const at = soundRef.current.now();
      if (at >= duration) {
        soundRef.current.pause();
        setPlaying(false);
        return;
      }
      // The editor redraws ~15 times a second: every frame was a lot of React for a playhead.
      if (now - lastPaint > 66) {
        lastPaint = now;
        setT(at);
      }
      soundRef.current.tick(at);
      // ~12 pictures a second is plenty for a preview and keeps the 3D table smooth enough.
      if (now - lastPost > 80) {
        lastPost = now;
        post({ type: "seek", t: at });
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [duration, playing, post]);

  const togglePlay = () => {
    if (playing) {
      soundRef.current.pause();
      setPlaying(false);
    } else {
      void soundRef.current.play(t).then(() => setPlaying(true)).catch(() => setPlaying(false));
    }
  };

  // ── Editing ─────────────────────────────────────────────────────────────
  const change = (segments: EditSegment[]) => {
    setEdit((prev) => ({ ...(prev || { version: 1 }), version: 1, segments, edited: true }));
    setDirty(true);
  };
  const segments = edit?.segments || [];
  const current = segments[selected];

  const splitAtPlayhead = () => {
    const index = segments.findIndex((s) => s.start < t && t < s.end);
    if (index < 0) return;
    const seg = segments[index];
    const at = Math.round(t);
    if (at - seg.start < 300 || seg.end - at < 300) return;
    const next = [...segments.slice(0, index), { ...seg, end: at }, { ...seg, start: at }, ...segments.slice(index + 1)];
    change(next);
    setSelected(index + 1);
  };
  const changeLayers = (patch: Partial<EditDecisions>) => {
    setEdit((prev) => (prev ? { ...prev, ...patch, edited: true } : prev));
    setDirty(true);
  };
  const updateSelected = (patch: Partial<EditSegment>) => {
    if (!current) return;
    change(segments.map((s, i) => (i === selected ? { ...s, ...patch } : s)));
  };
  const mergeWithNext = () => {
    if (selected >= segments.length - 1) return;
    const a = segments[selected];
    const b = segments[selected + 1];
    change([...segments.slice(0, selected), { ...a, end: b.end }, ...segments.slice(selected + 2)]);
  };
  /** Move the selected shot's start by `delta` ms (its neighbour gives or takes the time). */
  const nudgeStart = (delta: number) => {
    if (selected <= 0 || !current) return;
    const prev = segments[selected - 1];
    const at = Math.max(prev.start + 300, Math.min(current.end - 300, current.start + delta));
    change(segments.map((s, i) => (i === selected - 1 ? { ...s, end: at } : i === selected ? { ...s, start: at } : s)));
  };
  const nudgeEnd = (delta: number) => {
    if (selected >= segments.length - 1 || !current) return;
    const next = segments[selected + 1];
    const at = Math.max(current.start + 300, Math.min(next.end - 300, current.end + delta));
    change(segments.map((s, i) => (i === selected ? { ...s, end: at } : i === selected + 1 ? { ...s, start: at } : s)));
  };
  const resetToAuto = () => {
    if (!entries) return;
    if (!window.confirm(tNow("rec.edit.resetConfirm"))) return;
    // Back to the automatic shots; the layers (levels, music, cameras) stay.
    setEdit((prev) => ({ ...autoEdit(entries), audio: prev?.audio, music: prev?.music, overlays: prev?.overlays }));
    setDirty(true);
    setSelected(0);
  };

  const save = async (): Promise<boolean> => {
    if (!edit) return false;
    setSaving(true);
    try {
      await apiFetch("/api/recordings", { method: "POST", body: JSON.stringify({ action: "edit-save", sessionId, edit }) });
      setDirty(false);
      return true;
    } catch (error) {
      onNotice(error instanceof Error ? error.message : tNow("rec.edit.saveFailed"));
      return false;
    } finally {
      setSaving(false);
    }
  };

  // ── Renders ─────────────────────────────────────────────────────────────
  const refreshJobs = useCallback(async () => {
    const [renders, details] = await Promise.all([
      fetch(fileUrl(sessionId, "renders.json", String(Date.now())), { credentials: "include", cache: "no-store" })
        .then((r) => (r.ok ? r.json() : { jobs: [] }))
        .catch(() => ({ jobs: [] })),
      apiFetch<{ outputs: Array<{ kind: string; filename: string; bytes: number }> }>(`/api/recordings?sessionId=${encodeURIComponent(sessionId)}`).catch(() => ({ outputs: [] })),
    ]);
    setJobs((renders as { jobs: RenderJob[] }).jobs || []);
    setOutputs(details.outputs || []);
    const shared = await apiFetch<{ shares: Array<{ token: string; filename: string }> }>("/api/recordings", {
      method: "POST",
      body: JSON.stringify({ action: "shares", sessionId }),
    }).catch(() => ({ shares: [] }));
    setShares(shared.shares || []);
  }, [sessionId]);
  useEffect(() => {
    void refreshJobs();
    const timer = window.setInterval(() => void refreshJobs(), 4_000);
    return () => window.clearInterval(timer);
  }, [refreshJobs]);

  const render = async (output: Record<string, unknown>) => {
    if (dirty && !(await save())) return;
    try {
      await apiFetch("/api/recordings", { method: "POST", body: JSON.stringify({ action: "render", sessionId, outputs: [output] }) });
      onNotice(tNow("rec.edit.renderQueued"));
      void refreshJobs();
    } catch (error) {
      onNotice(error instanceof Error ? error.message : tNow("rec.edit.renderFailed"));
    }
  };
  /** A link anyone can watch the video at; copied to the clipboard. */
  const share = async (filename: string) => {
    try {
      const result = await apiFetch<{ path: string }>("/api/recordings", { method: "POST", body: JSON.stringify({ action: "share", sessionId, filename }) });
      const link = `${window.location.origin}${result.path}`;
      await navigator.clipboard?.writeText(link).catch(() => undefined);
      onNotice(tNow("rec.share.copied", { link }));
      void refreshJobs();
    } catch (error) {
      onNotice(error instanceof Error ? error.message : tNow("rec.share.failed"));
    }
  };
  const unshare = async (token: string) => {
    if (!window.confirm(tNow("rec.share.revokeConfirm"))) return;
    await apiFetch("/api/recordings", { method: "POST", body: JSON.stringify({ action: "unshare", sessionId, token }) }).catch(() => undefined);
    void refreshJobs();
  };
  const stamp = () => new Date().toISOString().slice(5, 16).replace(/[-:T]/g, "");

  // ── Timeline geometry ───────────────────────────────────────────────────
  const pxPerSecond = 6 * zoom;
  const width = Math.max(600, (duration / 1000) * pxPerSecond);
  const x = (ms: number) => (ms / 1000) * pxPerSecond;
  const onTrackClick = (event: MouseEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const ms = ((event.clientX - rect.left) / pxPerSecond) * 1000;
    seek(ms);
    const index = segments.findIndex((s) => s.start <= ms && ms < s.end);
    if (index >= 0) setSelected(index);
  };
  // Keep the playhead in view while playing.
  useEffect(() => {
    const track = trackRef.current;
    if (!track || !playing) return;
    const head = x(t);
    if (head < track.scrollLeft + 40 || head > track.scrollLeft + track.clientWidth - 40) track.scrollLeft = head - track.clientWidth / 3;
  });

  const active = segmentAt(edit || { version: 1, segments: [] }, t);

  if (missing) {
    return (
      <div className="rec-editor-backdrop" role="dialog" aria-modal="true">
        <div className="rec-editor rec-editor-empty">
          <p>{tNow("rec.render.noTimeline")}</p>
          <button type="button" className="portal-btn" onClick={onClose}>{tNow("common.close")}</button>
        </div>
      </div>
    );
  }

  return (
    <div className="rec-editor-backdrop" role="dialog" aria-modal="true" aria-label={tNow("rec.edit.title")}>
      <div className="rec-editor">
        <header className="rec-editor-head">
          <Clapperboard size={20} />
          <div>
            <strong>{tNow("rec.edit.title")}</strong>
            <span>{title}</span>
          </div>
          <div className="rec-editor-head-actions">
            <button type="button" className="portal-btn" onClick={resetToAuto} title={tNow("rec.edit.resetHint")}>
              <RotateCcw size={15} /> {tNow("rec.edit.reset")}
            </button>
            <button type="button" className="portal-btn primary" onClick={() => void save()} disabled={!dirty || saving}>
              {saving ? <Loader2 size={15} className="animate-spin" /> : <Save size={15} />} {dirty ? tNow("rec.edit.save") : tNow("rec.edit.saved")}
            </button>
            <button type="button" className="portal-btn" onClick={() => { if (!dirty || window.confirm(tNow("rec.edit.leaveConfirm"))) onClose(); }} aria-label={tNow("common.close")}>
              <X size={16} />
            </button>
          </div>
        </header>

        <div className="rec-editor-main">
          <section className="rec-editor-preview">
            <div className="rec-editor-screen">
              <iframe
                ref={frameRef}
                title={tNow("rec.edit.preview")}
                src={`${basePath}/recorder/${encodeURIComponent(sessionId)}/render?mode=preview&h=720${captions ? "&captions=1" : ""}`}
              />
              {edit && <OverlayHandles edit={edit} t={t} names={names} onChange={changeLayers} />}
            </div>
            <div className="rec-editor-transport">
              <button type="button" className="portal-btn" onClick={togglePlay} disabled={!entries}>
                {playing ? <Pause size={16} /> : <Play size={16} />}
              </button>
              <button type="button" className="portal-btn" onClick={() => seek(t - 5_000)}>−5s</button>
              <button type="button" className="portal-btn" onClick={() => seek(t + 5_000)}>+5s</button>
              <time>{clock(t)} / {clock(duration)}</time>
              {active && <span className="rec-scene-chip" style={{ background: sceneInfo(active.scene).color }}>{tNow(sceneInfo(active.scene).key)}</span>}
            </div>
          </section>

          <aside className="rec-editor-side">
            <nav className="rec-editor-tabs" role="tablist">
              {(["shot", "layers", "make", "files"] as const).map((id) => (
                <button type="button" role="tab" key={id} aria-selected={tab === id} className={tab === id ? "on" : ""} onClick={() => setTab(id)}>
                  {tNow(`rec.edit.tab.${id}`)}
                </button>
              ))}
            </nav>
            {tab === "shot" && (<>
            <h3>{tNow("rec.edit.shot")}</h3>
            {current ? (
              <>
                <p className="rec-editor-muted">{clock(current.start)} – {clock(current.end)}</p>
                <div className="rec-scene-buttons">
                  {SCENES.map((scene) => (
                    <button
                      type="button"
                      key={scene.id}
                      className={current.scene === scene.id ? "on" : ""}
                      style={{ borderColor: scene.color }}
                      onClick={() => updateSelected({ scene: scene.id })}
                    >
                      {tNow(scene.key)}
                    </button>
                  ))}
                </div>
                {(current.scene === "speaker" || current.scene === "camera") && (
                  <label className="rec-editor-field">
                    {tNow("rec.edit.focus")}
                    <select value={current.focus || ""} onChange={(e) => updateSelected({ focus: e.target.value || null })}>
                      <option value="">{tNow("rec.edit.focusAuto")}</option>
                      {people.map((p) => (
                        <option key={p.id} value={p.id}>{names.get(p.id) || p.displayName}</option>
                      ))}
                    </select>
                  </label>
                )}
                <label className="rec-editor-check">
                  <input type="checkbox" checked={Boolean(current.cut)} onChange={(e) => updateSelected({ cut: e.target.checked })} />
                  {tNow("rec.edit.cut")}
                </label>
                <div className="rec-editor-row">
                  <button type="button" className="portal-btn" onClick={splitAtPlayhead}><Scissors size={14} /> {tNow("rec.edit.split")}</button>
                  <button type="button" className="portal-btn" onClick={mergeWithNext} disabled={selected >= segments.length - 1}>{tNow("rec.edit.merge")}</button>
                </div>
                <div className="rec-editor-row rec-editor-nudge">
                  <span>{tNow("rec.edit.start")}</span>
                  <button type="button" onClick={() => nudgeStart(-500)} disabled={selected <= 0}>−0,5s</button>
                  <button type="button" onClick={() => nudgeStart(500)} disabled={selected <= 0}>+0,5s</button>
                  <span>{tNow("rec.edit.end")}</span>
                  <button type="button" onClick={() => nudgeEnd(-500)} disabled={selected >= segments.length - 1}>−0,5s</button>
                  <button type="button" onClick={() => nudgeEnd(500)} disabled={selected >= segments.length - 1}>+0,5s</button>
                </div>
              </>
            ) : (
              <p className="rec-editor-muted">{tNow("rec.edit.pickShot")}</p>
            )}

            </>)}
            {tab === "layers" && edit && (<>
              <h3>{tNow("rec.layers.sound")}</h3>
              <AudioLayers sessionId={sessionId} tracks={tracks} edit={edit} names={names} onChange={changeLayers} onNotice={onNotice} />
              <h3>{tNow("rec.layers.cameras")}</h3>
              <CameraLayers clips={clips} edit={edit} t={t} duration={duration} names={names} onChange={changeLayers} />
            </>)}
            {tab === "files" && entries && (
              <RawFiles sessionId={sessionId} title={title} duration={duration} outputs={outputs} tracks={tracks} clips={clips} entries={entries} names={names} />
            )}
            {tab === "make" && (<>
            <h3>{tNow("rec.edit.make")}</h3>
            <div className="rec-editor-row">
              <label className="rec-editor-field">
                {tNow("rec.edit.quality")}
                <select value={quality} onChange={(e) => setQuality(Number(e.target.value) === 1080 ? 1080 : 720)}>
                  <option value={720}>720p</option>
                  <option value={1080}>1080p</option>
                </select>
              </label>
              <label className="rec-editor-check">
                <input type="checkbox" checked={captions} onChange={(e) => setCaptions(e.target.checked)} />
                {tNow("rec.edit.captions")}
              </label>
            </div>
            <button type="button" className="portal-btn primary" onClick={() => void render({ name: `bolum-${stamp()}`, layout: "landscape", height: quality, fps: 24, what: "all", captions })}>
              <Film size={15} /> {tNow("rec.edit.makeEpisode")}
            </button>
            <div className="rec-editor-row">
              <button type="button" className="portal-btn" onClick={() => setRange((r) => ({ start: Math.round(t), end: Math.max(Math.round(t) + 5_000, r?.end ?? Math.round(t) + 30_000) }))}>{tNow("rec.edit.rangeStart")}</button>
              <button type="button" className="portal-btn" onClick={() => setRange((r) => ({ start: Math.min(r?.start ?? 0, Math.round(t) - 1_000), end: Math.round(t) }))}>{tNow("rec.edit.rangeEnd")}</button>
            </div>
            {range && <p className="rec-editor-muted">{tNow("rec.edit.range", { from: clock(range.start), to: clock(range.end) })}</p>}
            <button type="button" className="portal-btn" disabled={!range} onClick={() => range && void render({ name: `kisa-${stamp()}`, layout: "vertical", height: 1920, fps: 30, what: "range", range, captions: true })}>
              <Smartphone size={15} /> {tNow("rec.edit.makeShort")}
            </button>
            <button type="button" className="portal-btn" disabled={!highlights.length} onClick={() => void render({ name: `oneciler-${stamp()}`, layout: "landscape", height: quality, fps: 24, what: "highlights", captions })}>
              <Sparkles size={15} /> {tNow("rec.edit.makeHighlights", { n: highlights.length })}
            </button>

            {jobs.length > 0 && (
              <ul className="rec-editor-jobs">
                {jobs.slice().reverse().map((job) => {
                  const done = outputs.find((o) => o.filename === `render-${job.name}.mp4`);
                  return (
                    <li key={job.name} className={`job-${job.status}`}>
                      <strong>{job.name}</strong>
                      {job.status === "done" && done ? (
                        <span className="rec-editor-row">
                          <a href={fileUrl(sessionId, done.filename)} target="_blank" rel="noreferrer">{tNow("rec.edit.watch")}</a>
                          <a href={fileUrl(sessionId, done.filename)} download><Download size={13} /> {Math.round(done.bytes / 1_048_576)} MB</a>
                          {shares.find((entry) => entry.filename === done.filename) ? (
                            <>
                              <a href={`${basePath}/video/${shares.find((entry) => entry.filename === done.filename)!.token}`} target="_blank" rel="noreferrer">{tNow("rec.share.open")}</a>
                              <button type="button" className="rec-link-button" onClick={() => void unshare(shares.find((entry) => entry.filename === done.filename)!.token)}>{tNow("rec.share.revoke")}</button>
                            </>
                          ) : (
                            <button type="button" className="rec-link-button" onClick={() => void share(done.filename)}>{tNow("rec.share.make")}</button>
                          )}
                        </span>
                      ) : job.status === "failed" ? (
                        <span className="bad" title={job.error || ""}>{tNow("rec.edit.jobFailed")}</span>
                      ) : (
                        <span>
                          {job.status === "queued" ? tNow("rec.edit.jobQueued") : `${tNow("rec.edit.jobRendering")} %${Math.round(job.progress || 0)}`}
                          {job.etaSeconds ? ` · ${eta(job.etaSeconds)}` : ""}
                          <progress max={100} value={job.progress || 0} />
                        </span>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
            </>)}
          </aside>
        </div>

        <section className="rec-editor-timeline">
          <div className="rec-editor-zoom">
            <span>{tNow("rec.edit.zoom")}</span>
            <input type="range" min={0.25} max={8} step={0.25} value={zoom} onChange={(e) => setZoom(Number(e.target.value))} />
          </div>
          {!entries ? (
            <p className="rec-editor-muted"><Loader2 size={14} className="animate-spin" /> {tNow("rec.edit.loading")}</p>
          ) : (
            <div className="rec-track-scroll" ref={trackRef}>
              <div className="rec-track" style={{ width }} onClick={onTrackClick}>
                <div className="rec-lane rec-lane-shots" title={tNow("rec.edit.shotsLane")}>
                  {segments.map((seg, index) => {
                    const info = sceneInfo(seg.scene);
                    return (
                      <div
                        key={`${seg.start}-${index}`}
                        className={`rec-shot ${index === selected ? "selected" : ""} ${seg.cut ? "cut" : ""}`}
                        style={{ left: x(seg.start), width: Math.max(2, x(seg.end) - x(seg.start)), background: info.color }}
                        title={`${tNow(info.key)}${seg.focus ? ` · ${names.get(seg.focus) || ""}` : ""} (${clock(seg.start)}–${clock(seg.end)})`}
                      >
                        <span>{tNow(info.key)}{seg.focus ? ` · ${names.get(seg.focus) || ""}` : ""}</span>
                      </div>
                    );
                  })}
                </div>
                <div className="rec-lane rec-lane-marks">
                  {marks.map((mark, index) => (
                    <span key={index} className={`rec-mark mark-${mark.kind}`} style={{ left: x(mark.t) }} title={`${clock(mark.t)} · ${mark.label}`} />
                  ))}
                  {range && <div className="rec-range" style={{ left: x(range.start), width: x(range.end) - x(range.start) }} />}
                </div>
                {(clips.length > 0 || (edit?.overlays || []).length > 0) && (
                  <div className="rec-lane rec-lane-cams">
                    <span className="rec-lane-name">{tNow("rec.layers.cameras")}</span>
                    {clips.map((clip) => (
                      <span key={clip.clip} className="rec-cam-span" style={{ left: x(clip.start), width: Math.max(1, x(clip.end) - x(clip.start)) }} title={`${names.get(clip.userId) || ""} ${clock(clip.start)}–${clock(clip.end)}`} />
                    ))}
                    {(edit?.overlays || []).map((overlay) => (
                      <span key={overlay.id} className="rec-overlay-span" style={{ left: x(overlay.start), width: Math.max(2, x(overlay.end) - x(overlay.start)) }} title={`${tNow("rec.layers.layer")} · ${names.get(overlay.userId) || ""}`}>
                        {names.get(overlay.userId) || ""}
                      </span>
                    ))}
                  </div>
                )}
                {people.map((person, lane) => (
                  <div className="rec-lane rec-lane-voice" key={person.id}>
                    <span className="rec-lane-name">{names.get(person.id) || person.displayName}</span>
                    {spans.filter((span) => span.userId === person.id).map((span, index) => (
                      <span key={index} className="rec-voice" style={{ left: x(span.start), width: Math.max(1, x(span.end) - x(span.start)), background: LANE_COLORS[lane % LANE_COLORS.length] }} />
                    ))}
                  </div>
                ))}
                <div className="rec-playhead" style={{ left: x(t) }} />
              </div>
            </div>
          )}
          <p className="rec-editor-legend">
            <span className="mark-dice" /> {tNow("rec.edit.legendDice")}
            <span className="mark-map" /> {tNow("rec.edit.legendMap")}
            <span className="mark-reveal" /> {tNow("rec.edit.legendReveal")}
            <span className="mark-highlight" /> {tNow("rec.edit.legendHighlight")}
            <span className="mark-chapter" /> {tNow("rec.edit.legendChapter")}
          </p>
        </section>
      </div>
    </div>
  );
}
