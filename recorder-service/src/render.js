/**
 * Makes videos of a finished session afterwards, from its timeline.
 *
 * Hoffle's render page (app/recorder/[sessionId]/render) draws any moment of
 * the session from timeline.jsonl with the shots chosen in the portal; this
 * opens it in a headless browser, takes the frames one by one and hands them
 * to ffmpeg with the session's own audio cut to the same ranges. Not live, so
 * a slow host only makes it take longer, never drop frames.
 *
 * Outputs: render-<name>.mp4 (+ render-<name>.jpg, its first frame), progress
 * in renders.json, and a callback to Hoffle when each is done.
 */
import { spawn } from "node:child_process";
import { readFile, rename, stat, unlink, writeFile } from "node:fs/promises";
import path from "node:path";

const NAME = /^[a-z0-9-]{1,48}$/;

/**
 * Installed in the render page before anything else runs: the page's clock
 * (performance.now) and its animation frames belong to the job, which moves
 * time to each frame's moment and runs one animation frame there. Dice
 * physics and the 3D room then look the same however long a frame takes to
 * draw. Math.random is seeded for the same reason.
 */
const VIRTUAL_TIME = `(() => {
  let now = 0;
  let nextId = 1;
  const queue = new Map();
  performance.now = () => now;
  window.requestAnimationFrame = (cb) => { const id = nextId++; queue.set(id, cb); return id; };
  window.cancelAnimationFrame = (id) => { queue.delete(id); };
  let seed = 0x2f6b1d3;
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let x = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x;
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
  };
  window.__virtualTime = {
    async step(t) {
      now = Math.max(now, t);
      const due = [...queue.values()];
      queue.clear();
      for (const cb of due) {
        try { cb(now); } catch (error) { console.error(error); }
      }
    },
  };
})();`;

export function createRenderer({ storageRoot, openPage, ffmpegExecutable, callback, describeOutput, preset }) {
  const jobsFile = (id) => path.join(storageRoot, id, "renders.json");

  async function readJobs(id) {
    try {
      const value = JSON.parse(await readFile(jobsFile(id), "utf8"));
      return Array.isArray(value?.jobs) ? value : { jobs: [] };
    } catch {
      return { jobs: [] };
    }
  }

  async function writeJobs(id, value) {
    const part = `${jobsFile(id)}.part`;
    await writeFile(part, `${JSON.stringify(value, null, 2)}\n`, { mode: 0o600 });
    await rename(part, jobsFile(id));
  }

  async function updateJob(id, name, patch) {
    const value = await readJobs(id);
    const job = value.jobs.find((entry) => entry.name === name);
    if (job) Object.assign(job, patch);
    else value.jobs.push({ name, ...patch });
    await writeJobs(id, value);
  }

  /** Validate a request from Hoffle; returns the cleaned spec or throws. */
  function cleanSpec(raw) {
    const name = String(raw?.name || "");
    if (!NAME.test(name)) throw new Error("Invalid output name.");
    const layout = raw?.layout === "vertical" ? "vertical" : "landscape";
    const height = [720, 1080, 1920].includes(Number(raw?.height)) ? Number(raw.height) : layout === "vertical" ? 1920 : 720;
    const fps = [24, 25, 30].includes(Number(raw?.fps)) ? Number(raw.fps) : 24;
    const what = ["all", "highlights", "range"].includes(raw?.what) ? raw.what : "all";
    const range =
      what === "range" && Number.isFinite(Number(raw?.range?.start)) && Number.isFinite(Number(raw?.range?.end))
        ? { start: Math.max(0, Number(raw.range.start)), end: Math.max(0, Number(raw.range.end)) }
        : null;
    if (what === "range" && (!range || range.end - range.start < 1000)) throw new Error("Choose a range of at least a second.");
    return { name, layout, height, fps, what, range, captions: Boolean(raw?.captions), title: String(raw?.title || "").slice(0, 120) };
  }

  async function run(id, spec) {
    const directory = path.join(storageRoot, id);
    const audio = path.join(directory, "session.webm");
    const out = path.join(directory, `render-${spec.name}.mp4`);
    const part = path.join(directory, `render-${spec.name}.part.mp4`);
    const still = path.join(directory, `render-${spec.name}.jpg`);
    await updateJob(id, spec.name, { ...spec, status: "starting", progress: 0, startedAt: new Date().toISOString(), error: null });
    const query = new URLSearchParams({ mode: "render", layout: spec.layout, h: String(spec.height), captions: spec.captions ? "1" : "0" });
    const { page, close } = await openPage(
      `/recorder/${encodeURIComponent(id)}/render?${query}`,
      spec.layout === "vertical"
        ? { width: Math.round((spec.height * 9) / 16), height: spec.height }
        : { width: Math.round((spec.height * 16) / 9), height: spec.height },
      VIRTUAL_TIME,
    );
    let ffmpeg = null;
    try {
      // Poll on a timer: the default polls on requestAnimationFrame, which the
      // virtual clock holds until the first frame, so it never checked again.
      await page.waitForFunction(() => window.hoffleRender && (window.hoffleRender.ready || window.hoffleRender.error), null, { timeout: 180_000, polling: 500 });
      const error = await page.evaluate(() => window.hoffleRender.error || "");
      if (error) throw new Error(error);
      const ranges = await page.evaluate((s) => window.hoffleRender.plan(s), { what: spec.what, range: spec.range });
      if (!ranges.length) throw new Error("Nothing to render: every part of this selection is cut.");
      const step = 1000 / spec.fps;
      const totalFrames = ranges.reduce((sum, r) => sum + Math.ceil((r.end - r.start) / step), 0);

      // The sound: every track at its level from the editor, each placed at the
      // moment it began, mixed; old sessions without tracks use the session's
      // own mix. Then the kept ranges, joined; then any music put in instead,
      // under the whole video.
      const plan = await page.evaluate(() => (window.hoffleRender.audio ? window.hoffleRender.audio() : { tracks: [], music: null }));
      const tracks = [];
      for (const track of plan.tracks || []) {
        const file = path.join(directory, track.file);
        if (/^stem-[A-Za-z0-9_-]{8,80}\.m4a$/.test(track.file) && (await stat(file).catch(() => null))) tracks.push({ ...track, file });
      }
      const music = plan.music && /^music-[a-z0-9]{8,40}\.[a-z0-9]{2,5}$/.test(plan.music.file) && (await stat(path.join(directory, plan.music.file)).catch(() => null))
        ? { ...plan.music, file: path.join(directory, plan.music.file) }
        : null;
      const inputs = [];
      const graph = [];
      let source;
      if (tracks.length) {
        tracks.forEach((track, i) => {
          inputs.push("-i", track.file);
          const delay = Math.max(0, Math.round(track.start));
          graph.push(`[${i + 1}:a]adelay=${delay}|${delay},volume=${Number(track.gainDb || 0).toFixed(1)}dB[t${i}]`);
        });
        graph.push(tracks.length === 1 ? "[t0]anull[mix]" : `${tracks.map((_, i) => `[t${i}]`).join("")}amix=inputs=${tracks.length}:normalize=0:dropout_transition=0[mix]`);
        source = "[mix]";
      } else {
        inputs.push("-i", audio);
        source = "[1:a]";
      }
      graph.push(`${source}asplit=${ranges.length}${ranges.map((_, i) => `[s${i}]`).join("")}`);
      ranges.forEach((r, i) => graph.push(`[s${i}]atrim=start=${(r.start / 1000).toFixed(3)}:end=${(r.end / 1000).toFixed(3)},asetpts=PTS-STARTPTS[a${i}]`));
      // apad: the cut audio can end a few ms before the last frame; padded with
      // silence, the video decides the length. (With -shortest alone ffmpeg quit
      // when the audio ran out, and the frame writer waited forever.)
      graph.push(`${ranges.map((_, i) => `[a${i}]`).join("")}concat=n=${ranges.length}:v=0:a=1[cut]`);
      if (music) {
        const index = 1 + (tracks.length || 1);
        inputs.push("-stream_loop", "-1", "-i", music.file);
        graph.push(`[${index}:a]volume=${Number(music.gainDb || 0).toFixed(1)}dB[mus]`);
        graph.push("[cut][mus]amix=inputs=2:normalize=0:duration=first,apad[aout]");
      } else {
        graph.push("[cut]apad[aout]");
      }
      const args = [
        "-hide_banner", "-loglevel", "error", "-y",
        "-f", "image2pipe", "-framerate", String(spec.fps), "-c:v", "mjpeg", "-i", "pipe:0",
        ...inputs,
        "-filter_complex", graph.join(";"),
        "-map", "0:v", "-map", "[aout]",
        "-c:v", "libx264", "-preset", preset, "-tune", "animation", "-crf", "21", "-pix_fmt", "yuv420p", "-threads", "2",
        "-c:a", "aac", "-b:a", "160k",
        "-movflags", "+faststart", "-shortest",
        part,
      ];
      ffmpeg = spawn(ffmpegExecutable, args, { stdio: ["pipe", "ignore", "pipe"] });
      let diagnostics = "";
      let exited = null;
      ffmpeg.stderr.on("data", (chunk) => { diagnostics = `${diagnostics}${chunk}`.slice(-8_000); });
      // A closed pipe must fail the job, not hang it or crash the service.
      ffmpeg.stdin.on("error", () => undefined);
      const finished = new Promise((resolve, reject) => {
        ffmpeg.once("error", reject);
        ffmpeg.once("exit", (code) => {
          exited = code;
          return code === 0 ? resolve() : reject(new Error(`ffmpeg exited ${code}: ${diagnostics}`));
        });
      });
      finished.catch(() => undefined);
      const write = (buffer) =>
        new Promise((resolve, reject) => {
          if (exited !== null) return reject(new Error(`ffmpeg stopped early (${exited}): ${diagnostics}`));
          const onExit = () => reject(new Error(`ffmpeg stopped early: ${diagnostics}`));
          ffmpeg.once("exit", onExit);
          const done = () => {
            ffmpeg?.off("exit", onExit);
            resolve();
          };
          if (ffmpeg.stdin.write(buffer)) done();
          else ffmpeg.stdin.once("drain", done);
        });
      // A frame that takes this long means the page is stuck, not slow.
      const within = (promise, at) =>
        Promise.race([
          promise,
          new Promise((_, reject) => setTimeout(() => reject(new Error(`The frame at ${at} ms did not come within two minutes.`)), 120_000)),
        ]);
      let lastKey = null;
      // The page puts itself at t and says what it shows; an unchanged still
      // frame is the one before it again, anything else is photographed.
      const frameAt = async (at) => {
        const key = await within(page.evaluate((t) => window.hoffleRender.prepare(t), at), at);
        if (key && key === lastKey) return "";
        lastKey = key;
        return within(page.screenshot({ type: "jpeg", quality: 88 }), at);
      };

      let done = 0;
      let last = null;
      let firstFrame = null;
      let lastReport = Date.now();
      const started = Date.now();
      for (const r of ranges) {
        for (let t = r.start; t < r.end; t += step) {
          // The page answers "" when the frame is the same as the one before.
          const data = await frameAt(Math.round(t));
          if (data) last = data;
          if (!last) continue;
          if (!firstFrame) firstFrame = last;
          await write(last);
          done += 1;
          if (Date.now() - lastReport > 3_000) {
            lastReport = Date.now();
            const elapsed = (Date.now() - started) / 1000;
            await updateJob(id, spec.name, {
              status: "rendering",
              progress: Math.round((done / totalFrames) * 1000) / 10,
              etaSeconds: Math.round((elapsed / done) * (totalFrames - done)),
            });
          }
        }
      }
      ffmpeg.stdin.end();
      await finished;
      ffmpeg = null;
      await rename(part, out);
      if (firstFrame) await writeFile(still, firstFrame, { mode: 0o600 });
      const length = ranges.reduce((sum, r) => sum + (r.end - r.start), 0);
      await updateJob(id, spec.name, { status: "done", progress: 100, finishedAt: new Date().toISOString(), durationMs: Math.round(length), bytes: (await stat(out)).size, etaSeconds: 0 });
      await callback({
        sessionId: id,
        status: "completed",
        outputs: [
          await describeOutput(directory, `render-${spec.name}`.slice(0, 32), out, "video/mp4"),
          ...(firstFrame ? [await describeOutput(directory, `still-${spec.name}`.slice(0, 32), still, "image/jpeg")] : []),
        ],
      });
    } catch (error) {
      ffmpeg?.kill("SIGKILL");
      await unlink(part).catch(() => undefined);
      await updateJob(id, spec.name, { status: "failed", error: (error instanceof Error ? error.message : String(error)).slice(0, 500), finishedAt: new Date().toISOString() });
      await callback({
        sessionId: id,
        diagnostic: { level: "warning", code: "render-failed", message: (error instanceof Error ? error.message : String(error)).slice(0, 1000) },
      });
    } finally {
      await close();
    }
  }

  /** Jobs a restart interrupted, to queue again: { id, spec } pairs. */
  async function interrupted(ids) {
    const found = [];
    for (const id of ids) {
      const { jobs } = await readJobs(id);
      for (const job of jobs) {
        if (!["queued", "starting", "rendering"].includes(job.status)) continue;
        try {
          found.push({ id, spec: cleanSpec(job) });
        } catch {
          // A job written by an older version; leave it.
        }
      }
    }
    return found;
  }

  return { cleanSpec, run, readJobs, updateJob, interrupted };
}
