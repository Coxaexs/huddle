#!/bin/zsh
# Builds resources/web/watch.html: the web's own watch-party playback on the voice stage
# (voice-stage/tiles.tsx TileVideo + WatchSurface, lib/watch-source.ts + watch-sync.ts + subtitles.ts,
# watch-subtitles.tsx SubtitlePicker, and the focused tile's bar from voice-stage/stage-body.tsx), bundled with
# esbuild on the home server; its styles are read at run time from the page the server serves. The app shows
# it in a web view that covers the window, drawing only the stage's box (src/shell/watch.rs):
#   window.__init({ roomId, theme, locale })
#   window.__set({ watch, clockOffset, deafened })   (watch = the room's shared WatchState or null)
#   window.__setRect(x, y, w, h)
# and hears back through webkit.messageHandlers.hoffle: ready, state (tuned), pause, stop, unfocus, ended.
set -e
here=${0:A:h}
out=$here/../resources/web/watch.html
mkdir -p ${out:h}
ssh -o ClearAllForwardings=yes home 'mkdir -p ~/.cache/fx-bundle && cat > ~/.cache/fx-bundle/watch-entry.tsx <<"JS"
import { createElement as h, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import { Activity, Eye, Maximize2, Minimize2, Monitor, Users, Pause, Play, Square, Volume1, Volume2, VolumeX } from "lucide-react";
import { TileVideo, type WatchPlayback } from "/home/coxaexs/huddle/app/components/voice-stage/tiles";
import { SubtitlePicker } from "/home/coxaexs/huddle/app/components/watch-subtitles";
import { VoiceConnectionModal } from "/home/coxaexs/huddle/app/components/chat/voice-connection-modal";
import { I18nProvider } from "/home/coxaexs/huddle/app/lib/i18n-context";
import { subscribeTuneIn, tuneInChanged, tuneInVersion, tunedWatch, watchingParty } from "/home/coxaexs/huddle/app/lib/tune-in";
import { watchPosition, type WatchState } from "/home/coxaexs/huddle/lib/lounge-shared";

type Init = { roomId: string; theme: string; locale: string };
type Shared = { watch: WatchState | null; clockOffset: number; deafened: boolean; mode?: "tile" | "focus"; viewers?: string[]; latency?: { rttMs: number; jitterMs: number; packetLoss: number; quality: "excellent" | "good" | "poor" }; theater?: boolean; full?: boolean; delayMs?: number };
const post = (message: Record<string, unknown>) => {
  try {
    (window as any).webkit?.messageHandlers?.hoffle?.postMessage(JSON.stringify(message));
  } catch {
    /* not in the app */
  }
};
const api: Record<string, (...args: any[]) => void> = {};

function Bridge() {
  const [init, setInit] = useState<Init | null>(null);
  const [shared, setShared] = useState<Shared>({ watch: null, clockOffset: 0, deafened: false });
  const [volume, setVolume] = useState(100);
  const [muted, setMuted] = useState(false);
  const [latencyOpen, setLatencyOpen] = useState(false);
  const version = useSyncExternalStore(subscribeTuneIn, tuneInVersion, () => 0);
  api.init = (value: Init) => {
    try { localStorage.setItem("hoffle_locale", value.locale); } catch { /* session only */ }
    document.documentElement.dataset.theme = value.theme || "cozy";
    setInit(value);
  };
  api.set = (value: Shared) => setShared(value);
  api.tune = () => { tunedWatch.add(`watch:${init?.roomId ?? ""}`); tuneInChanged(); };
  const w = shared.watch;
  const key = `watch:${init?.roomId ?? ""}`;
  const advanced = useRef("");
  useEffect(() => post({ t: "ready" }), []);
  useEffect(() => post({ t: "state", tuned: tunedWatch.has(key), party: watchingParty() }), [version, key, w?.url]);
  if (!init || !w?.url) return null;
  const tile: any = {
    key, watchUrl: w.url, watchTitle: w.title || "Video Stream", label: `${w.title || "Video Stream"} · watch party`,
    self: false, mirrored: false, connecting: false, videoKind: "watch", hidden: false,
  };
  const playback: WatchPlayback = {
    state: w,
    hubNow: () => Date.now() + shared.clockOffset,
    volume: shared.deafened || muted ? 0 : volume / 100,
    audible: true,
    onEnded: () => {
      if (advanced.current === w.url) return;
      advanced.current = w.url;
      post({ t: "ended", url: w.url });
    },
  };
  const tuned = tunedWatch.has(key);
  const tuneIn = () => { tunedWatch.add(key); tuneInChanged(); };
  if (shared.mode === "tile") {
    const count = shared.viewers?.length ?? 0;
    return h(I18nProvider, null,
      h("figure", {
        className: "stage-tile video-tile", style: { width: "100%", height: "100%", margin: 0, aspectRatio: "auto" },
        onClick: () => { if (!tuned) tuneIn(); else post({ t: "focus" }); },
        title: tuned ? "Click to focus" : "Click to watch",
      },
        h(TileVideo, { tile, needsTuneIn: !tuned, onTuneIn: tuneIn, preview: null, watch: playback }),
        h("span", { className: "film-viewers-pill", title: `${count} watching` }, h(Eye, { size: 10 }), h("span", null, String(count))),
        h("figcaption", null, h("span", { className: "tile-live" }, h("span", { className: "live-dot" }), " ", tile.label))));
  }
  return h(I18nProvider, null,
    h("div", { className: "voice-focus", style: { height: "100%" } },
      h("div", { className: "voice-focus-main", onClick: () => post({ t: "unfocus" }), title: "Click to return to the grid" },
        h(TileVideo, { tile, needsTuneIn: !tuned, onTuneIn: tuneIn, preview: null, watch: playback }),
        h("div", { className: "voice-video-streamer-pill", onClick: (e: any) => e.stopPropagation() },
          h(Monitor, { size: 14, className: "text-white/90" }), h("span", null, w.title || "Video Stream")),
        h("div", { className: "voice-focus-bar", onClick: (e: any) => e.stopPropagation() },
          h("span", { className: "voice-live-badge-red text-[10px] font-black uppercase tracking-wider px-1.5 py-0.5 rounded bg-[#ed4245] text-white" }, "LIVE"),
          h("span", { className: "voice-focus-stream-title truncate max-w-[200px]" }, w.title || "Video Stream"),
          h("button", {
            type: "button", className: "voice-focus-full",
            onClick: (e: any) => { e.stopPropagation(); post({ t: "pause", paused: !w.paused, position: watchPosition(w, Date.now() + shared.clockOffset) }); },
            "aria-label": w.paused ? "Play for everyone" : "Pause for everyone", title: w.paused ? "Play for everyone" : "Pause for everyone",
          }, w.paused ? h(Play, { size: 15 }) : h(Pause, { size: 15 })),
          h("button", {
            type: "button", className: "voice-focus-full",
            onClick: (e: any) => { e.stopPropagation(); post({ t: "stop" }); },
            "aria-label": "End the watch party", title: "End the watch party",
          }, h(Square, { size: 13 })),
          h(SubtitlePicker, { url: w.url, className: "voice-focus-subtitles" }),
          h("div", { className: "voice-focus-volume flex items-center gap-1.5 px-2 py-0.5 rounded-full bg-black/50 backdrop-blur-md border border-white/10 text-white", onClick: (e: any) => e.stopPropagation() },
            h("button", {
              type: "button", className: "hover:text-[var(--lavender)] transition-colors p-0.5 cursor-pointer",
              onClick: (e: any) => { e.stopPropagation(); setMuted(!muted); },
              title: muted ? "Unmute stream audio" : `Stream audio: ${volume}% (Click to mute)`,
            }, muted || volume === 0 ? h(VolumeX, { size: 14, className: "text-rose-400" }) : volume < 50 ? h(Volume1, { size: 14 }) : h(Volume2, { size: 14 })),
            h("input", {
              type: "range", min: 0, max: 100, step: 1, value: muted ? 0 : volume,
              onChange: (e: any) => { e.stopPropagation(); setMuted(false); setVolume(Number(e.target.value)); },
              className: "w-16 accent-[var(--lavender)] h-1 cursor-pointer", title: `Stream volume: ${muted ? "Muted" : `${volume}%`}`,
            }),
            h("span", { className: "text-[10px] font-mono w-7 text-right select-none text-white/90" }, muted ? "0%" : `${volume}%`)),
          h("div", { className: "relative", onClick: (e: any) => e.stopPropagation() },
            h("button", {
              type: "button",
              className: `voice-focus-full flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-black/50 hover:bg-black/75 border border-white/10 text-white transition-all text-xs font-mono font-medium cursor-pointer ${latencyOpen ? "bg-white/20" : ""}`,
              onClick: (e: any) => { e.stopPropagation(); setLatencyOpen(!latencyOpen); },
              title: "Stream Connection & Latency",
            },
              h(Activity, { size: 13, className: shared.latency?.quality === "poor" ? "text-rose-400" : shared.latency?.quality === "good" ? "text-amber-400" : "text-emerald-400" }),
              h("span", null, shared.latency?.rttMs ? `${Math.round(shared.latency.rttMs)}ms` : "—")),
            latencyOpen && h(VoiceConnectionModal, {
              onClose: () => setLatencyOpen(false), latency: shared.latency, micSettings: { delayMs: shared.delayMs ?? 0 },
              serverNodeName: "c-ams08-f0224067", isSfu: true, defaultTab: "voice", className: "absolute top-full mt-2 right-0 z-50 shadow-2xl",
            })),
          !shared.full && h("button", {
            type: "button", className: `voice-focus-full ${shared.theater ? "active" : ""}`,
            onClick: (e: any) => { e.stopPropagation(); post({ t: "theater" }); },
            "aria-label": shared.theater ? "Show people" : "Hide people", title: shared.theater ? "Show people" : "Hide people",
          }, h(Users, { size: 15 })),
          h("button", {
            type: "button", className: "voice-focus-full",
            onClick: (e: any) => { e.stopPropagation(); post({ t: "full" }); },
            "aria-label": shared.full ? "Exit fullscreen" : "Fullscreen",
          }, shared.full ? h(Minimize2, { size: 15 }) : h(Maximize2, { size: 15 }))))));
}

const styles = fetch("/hangout/", { credentials: "include" })
  .then((response) => response.text())
  .then((html) =>
    Promise.all(
      [...html.matchAll(/<link[^>]+rel="stylesheet"[^>]+href="([^"]+)"/g)].map(
        (match) =>
          new Promise<void>((resolve) => {
            const link = document.createElement("link");
            link.rel = "stylesheet";
            link.href = match[1];
            link.onload = () => resolve();
            link.onerror = () => resolve();
            document.head.appendChild(link);
          }),
      ),
    ),
  )
  .catch(() => undefined);
(window as any).__init = (value: Init) => api.init?.(value);
(window as any).__set = (value: Shared) => api.set?.(value);
(window as any).__tune = () => api.tune?.();
(window as any).__setRect = (x: number, y: number, w: number, hh: number) => {
  const root = document.getElementById("root")!;
  Object.assign(root.style, { position: "absolute", left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${hh}px` });
};
window.addEventListener("error", (event) => post({ t: "error", message: String(event.message) }));
// Drawn once the styles are in, so nothing transitions from the default look.
void Promise.race([styles, new Promise((resolve) => setTimeout(resolve, 4000))]).then(() => createRoot(document.getElementById("root")!).render(h(Bridge)));
JS
cd ~/huddle && NODE_PATH=$HOME/huddle/node_modules node_modules/.bin/esbuild ~/.cache/fx-bundle/watch-entry.tsx --bundle --format=iife --target=es2020 --jsx=automatic --minify --define:process.env.NODE_ENV=\"production\" --tsconfig=tsconfig.json --loader:.png=dataurl --loader:.svg=dataurl --log-level=error --outfile=$HOME/.cache/fx-bundle/watch.js'
js=$(ssh -o ClearAllForwardings=yes home 'cat ~/.cache/fx-bundle/watch.js')
{
  print -r -- '<!doctype html><html data-theme="cozy"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">'
  print -r -- '<style>html,body{margin:0;padding:0;width:100%;height:100%;background:transparent!important;overflow:hidden}#root{display:block}</style>'
  print -r -- "</head><body><div id=\"root\"></div><script>$js</script></body></html>"
} > $out
echo "wrote $out ($(wc -c < $out) bytes)"
