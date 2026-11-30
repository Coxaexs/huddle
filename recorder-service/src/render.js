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
    const { page, close } = await openPage(`/recorder/${encodeURIComponent(id)}/render?${query}`, spec.layout === "vertical"
      ? { width: Math.round((spec.height * 9) / 16), height: spec.height }
      : { width: Math.round((spec.height * 16) / 9), height: spec.height });
    let ffmpeg = null;
    try {
      await page.waitForFunction(() => window.hoffleRender && (window.hoffleRender.ready || window.hoffleRender.error), null, { timeout: 120_000 });
      const error = await page.evaluate(() => window.hoffleRender.error || "");
      if (error) throw new Error(error);
      const ranges = await page.evaluate((s) => window.hoffleRender.plan(s), { what: spec.what, range: spec.range });
      if (!ranges.length) throw new Error("Nothing to render: every part of this selection is cut.");
      const step = 1000 / spec.fps;
      const totalFrames = ranges.reduce((sum, r) => sum + Math.ceil((r.end - r.start) / step), 0);

      const filters = ranges
        .map((r, i) => `[1:a]atrim=start=${(r.start / 1000).toFixed(3)}:end=${(r.end / 1000).toFixed(3)},asetpts=PTS-STARTPTS[a${i}]`)
        .join(";");
      const concat = `${ranges.map((_, i) => `[a${i}]`).join("")}concat=n=${ranges.length}:v=0:a=1[aout]`;
      const args = [
        "-hide_banner", "-loglevel", "error", "-y",
        "-f", "image2pipe", "-framerate", String(spec.fps), "-c:v", "mjpeg", "-i", "pipe:0",
        "-i", audio,
        "-filter_complex", `${filters};${concat}`,
        "-map", "0:v", "-map", "[aout]",
        "-c:v", "libx264", "-preset", preset, "-tune", "animation", "-crf", "21", "-pix_fmt", "yuv420p", "-threads", "2",
        "-c:a", "aac", "-b:a", "160k",
        "-movflags", "+faststart", "-shortest",
        part,
      ];
      ffmpeg = spawn(ffmpegExecutable, args, { stdio: ["pipe", "ignore", "pipe"] });
      let diagnostics = "";
      ffmpeg.stderr.on("data", (chunk) => { diagnostics = `${diagnostics}${chunk}`.slice(-8_000); });
      const finished = new Promise((resolve, reject) => {
        ffmpeg.once("error", reject);
        ffmpeg.once("exit", (code) => (code === 0 ? resolve() : reject(new Error(`ffmpeg exited ${code}: ${diagnostics}`))));
      });
      const write = (buffer) =>
        new Promise((resolve, reject) => {
          if (ffmpeg.stdin.write(buffer)) resolve();
          else ffmpeg.stdin.once("drain", resolve);
          ffmpeg.stdin.once("error", reject);
        });

      let done = 0;
      let last = null;
      let firstFrame = null;
      let lastReport = Date.now();
      const started = Date.now();
      for (const r of ranges) {
        for (let t = r.start; t < r.end; t += step) {
          // The page answers "" when the frame is the same as the one before.
          const data = await page.evaluate((at) => window.hoffleRender.frame(at, true), Math.round(t));
          if (data) last = Buffer.from(data.slice(data.indexOf(",") + 1), "base64");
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

  return { cleanSpec, run, readJobs, updateJob };
}
