import { createServer } from "node:http";
import {
  appendFile,
  mkdir,
  rm,
  readdir,
  readFile,
  rename,
  stat,
  statfs,
  writeFile,
} from "node:fs/promises";
import { createReadStream } from "node:fs";
import { createHash, timingSafeEqual } from "node:crypto";
import { spawn } from "node:child_process";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";
import { createRenderer } from "./render.js";

const token = process.env.RECORDER_SERVICE_TOKEN || "";
const huddleBase = (process.env.HUDDLE_BASE_URL || "http://127.0.0.1:8730/hangout").replace(/\/+$/, "");
const publicUrl = (process.env.RECORDER_PUBLIC_URL || "http://127.0.0.1:8742").replace(/\/+$/, "");
const captureOrigin = process.env.RECORDER_CAPTURE_ORIGIN || new URL(huddleBase).origin;
const storageRoot = path.resolve(process.env.RECORDER_STORAGE || "./recordings");
const chromiumExecutable = process.env.CHROMIUM_EXECUTABLE;
const ffmpegExecutable = process.env.FFMPEG_EXECUTABLE || "ffmpeg";
const transcriptionExecutable = process.env.TRANSCRIPTION_EXECUTABLE || "";
const port = Math.max(1, Math.min(65535, Number(process.env.RECORDER_PORT) || 8742));
const videoPreset = process.env.RECORDER_VIDEO_PRESET || "veryfast";
const videoCrf = String(process.env.RECORDER_VIDEO_CRF || "22");
const videoThreads = Math.max(1, Number(process.env.RECORDER_VIDEO_THREADS) || 2);
const noSandbox = ["1", "true", "yes"].includes((process.env.RECORDER_NO_SANDBOX || "").trim().toLowerCase());
const stemThreads = Math.max(1, Number(process.env.RECORDER_STEM_THREADS) || 1);
const stemPriority = Number.isInteger(Number(process.env.RECORDER_STEM_PRIORITY))
  ? Number(process.env.RECORDER_STEM_PRIORITY)
  : (os.constants?.priority?.PRIORITY_LOW ?? 19);
const sessions = new Map();
/** The language Hoffle draws the video's own words in (Accept-Language of the capture browser). */
const recorderLocale = process.env.RECORDER_LOCALE || "tr-TR";
/** RECORDER_DEBUG=1: log the capture page's whole console and failed requests. */
const debugCapture = ["1", "true", "yes"].includes((process.env.RECORDER_DEBUG || "").trim().toLowerCase());

if (token.length < 24) {
  throw new Error("RECORDER_SERVICE_TOKEN must be at least 24 characters.");
}
await mkdir(storageRoot, { recursive: true });

function safeId(value) {
  return /^[a-zA-Z0-9_-]{8,80}$/.test(value) ? value : null;
}

function authorized(request) {
  const supplied = request.headers.authorization?.replace(/^Bearer\s+/i, "") || "";
  const left = Buffer.from(supplied);
  const right = Buffer.from(token);
  return left.length === right.length && left.length > 0 && timingSafeEqual(left, right);
}

function corsHeaders() {
  return {
    "Access-Control-Allow-Origin": captureOrigin,
    "Access-Control-Allow-Headers": "Authorization, Content-Type",
    "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
    Vary: "Origin",
  };
}

function json(response, status, body) {
  response.writeHead(status, { ...corsHeaders(), "Content-Type": "application/json" });
  response.end(JSON.stringify(body));
}

async function bodyBuffer(request, limit = 32 * 1024 * 1024) {
  const chunks = [];
  let size = 0;
  for await (const chunk of request) {
    size += chunk.length;
    if (size > limit) throw new Error("Request body is too large.");
    chunks.push(chunk);
  }
  return Buffer.concat(chunks);
}

async function bodyJson(request) {
  const data = await bodyBuffer(request, 2 * 1024 * 1024);
  return data.length ? JSON.parse(data.toString("utf8")) : {};
}

async function atomicJson(filename, value) {
  const part = `${filename}.part`;
  await writeFile(part, `${JSON.stringify(value, null, 2)}\n`, { mode: 0o600 });
  await rename(part, filename);
}

async function callback(payload) {
  try {
    const response = await fetch(`${huddleBase}/api/recordings/recorder`, {
      method: "POST",
      headers: {
        Authorization: `Bearer ${token}`,
        "Content-Type": "application/json",
      },
      body: JSON.stringify(payload),
    });
    if (!response.ok) {
      console.error("Huddle recorder callback failed", response.status);
    }
  } catch (error) {
    console.error("Huddle recorder callback unavailable", error instanceof Error ? error.message : error);
  }
}

async function diskFreeBytes() {
  try {
    const info = await statfs(storageRoot);
    return Number(info.bavail) * Number(info.bsize);
  } catch {
    return null;
  }
}

async function runFfmpeg(input, outputPart, signal) {
  await new Promise((resolve, reject) => {
    const child = spawn(
      ffmpegExecutable,
      [
        "-hide_banner",
        "-loglevel",
        "warning",
        "-y",
        "-i",
        input,
        "-c:v",
        "libx264",
        "-preset",
        videoPreset,
        "-crf",
        videoCrf,
        "-threads",
        String(videoThreads),
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
        outputPart,
      ],
      { stdio: ["ignore", "ignore", "pipe"], ...(signal ? { signal } : {}) },
    );
    let diagnostics = "";
    child.stderr.on("data", (chunk) => {
      diagnostics = `${diagnostics}${chunk}`.slice(-12_000);
    });
    child.once("error", reject);
    child.once("exit", (code) => {
      if (code === 0) resolve();
      else reject(new Error(`FFmpeg exited ${code}: ${diagnostics}`));
    });
  });
}

async function runAudioFfmpeg(input, outputPart) {
  await new Promise((resolve, reject) => {
    const child = spawn(
      ffmpegExecutable,
      [
        "-hide_banner",
        "-loglevel",
        "warning",
        "-threads",
        String(stemThreads),
        "-y",
        "-i",
        input,
        "-vn",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-f",
        "ipod",
        outputPart,
      ],
      { stdio: ["ignore", "ignore", "pipe"] },
    );
    if (child.pid) {
      try {
        os.setPriority(child.pid, stemPriority);
      } catch {
        // Priority adjustment is platform-dependent and best-effort.
      }
    }
    let diagnostics = "";
    child.stderr.on("data", (chunk) => {
      diagnostics = `${diagnostics}${chunk}`.slice(-12_000);
    });
    child.once("error", reject);
    child.once("exit", (code) =>
      code === 0
        ? resolve()
        : reject(new Error(`FFmpeg audio exited ${code}: ${diagnostics}`)),
    );
  });
}

async function runThumbnail(input, outputPart) {
  await new Promise((resolve, reject) => {
    const child = spawn(
      ffmpegExecutable,
      [
        "-hide_banner",
        "-loglevel",
        "warning",
        "-y",
        "-ss",
        "1",
        "-i",
        input,
        "-frames:v",
        "1",
        "-vf",
        "scale=1280:-2",
        "-c:v",
        "mjpeg",
        "-f",
        "image2",
        outputPart,
      ],
      { stdio: ["ignore", "ignore", "pipe"] },
    );
    let diagnostics = "";
    child.stderr.on("data", (chunk) => {
      diagnostics = `${diagnostics}${chunk}`.slice(-12_000);
    });
    child.once("error", reject);
    child.once("exit", (code) =>
      code === 0
        ? resolve()
        : reject(new Error(`Thumbnail generation exited ${code}: ${diagnostics}`)),
    );
  });
}

/** Copies a WebM through ffmpeg unchanged, which writes its index and duration. */
async function runRemux(input, outputPart) {
  await new Promise((resolve, reject) => {
    const child = spawn(ffmpegExecutable, ["-hide_banner", "-loglevel", "error", "-y", "-i", input, "-c", "copy", "-f", "webm", outputPart], {
      stdio: ["ignore", "ignore", "pipe"],
    });
    let diagnostics = "";
    child.stderr.on("data", (chunk) => { diagnostics = `${diagnostics}${chunk}`.slice(-4_000); });
    child.once("error", reject);
    child.once("exit", (code) => (code === 0 ? resolve() : reject(new Error(`ffmpeg remux exited ${code}: ${diagnostics}`))));
  });
}

async function runTranscription(input, outputPart, signal) {
  if (!transcriptionExecutable) return false;
  await new Promise((resolve, reject) => {
    // The configured executable receives exactly two arguments and is never
    // invoked through a shell: media input and WebVTT output.
    const child = spawn(transcriptionExecutable, [input, outputPart], {
      stdio: ["ignore", "ignore", "pipe"],
      ...(signal ? { signal } : {}),
    });
    let diagnostics = "";
    child.stderr.on("data", (chunk) => {
      diagnostics = `${diagnostics}${chunk}`.slice(-12_000);
    });
    child.once("error", reject);
    child.once("exit", (code) =>
      code === 0
        ? resolve()
        : reject(new Error(`Transcription exited ${code}: ${diagnostics}`)),
    );
  });
  return true;
}

async function sessionManifest(sessionId) {
  const response = await fetch(
    `${huddleBase}/api/recordings/recorder?sessionId=${encodeURIComponent(sessionId)}`,
    { headers: { Authorization: `Bearer ${token}` } },
  );
  if (!response.ok) {
    throw new Error(`Could not read final session manifest (${response.status}).`);
  }
  return response.json();
}

function chapterTime(milliseconds) {
  const total = Math.max(0, Math.floor(Number(milliseconds) / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  return hours
    ? `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`
    : `${minutes}:${String(seconds).padStart(2, "0")}`;
}

async function checksum(filename) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(filename)) hash.update(chunk);
  return hash.digest("hex");
}

class CaptureSession {
  constructor(state) {
    this.id = state.id;
    this.state = state;
    this.directory = path.join(storageRoot, state.id);
    this.chunkDirectory = path.join(this.directory, "chunks");
    this.stemDirectory = path.join(this.directory, "stems");
    this.browser = null;
    this.page = null;
    this.heartbeat = null;
    this.finalizing = false;
    this.prepared = false;
    this.stemNames = new Map();
  }

  async prepare() {
    if (this.prepared) return;
    await mkdir(this.chunkDirectory, { recursive: true });
    await mkdir(this.stemDirectory, { recursive: true });
    await atomicJson(path.join(this.directory, "session.json"), {
      id: this.id,
      createdAt: new Date().toISOString(),
      state: this.state,
    });
    this.prepared = true;
  }

  async launch() {
    await this.prepare();
    this.browser = await chromium.launch({
      headless: true,
      executablePath: chromiumExecutable || undefined,
      args: [
        "--autoplay-policy=no-user-gesture-required",
        "--use-fake-device-for-media-stream",
        "--use-fake-ui-for-media-stream",
        "--disable-dev-shm-usage",
        // The capture page (https://chat.hoffle.online) talks to this service on
        // 127.0.0.1. Chromium 142+ blocks that as "local network access" unless
        // a person grants it, which a headless capture cannot: every start then
        // timed out waiting for huddleRecorderReady (seen with Chromium 156).
        "--disable-features=LocalNetworkAccessChecks,BlockInsecurePrivateNetworkRequests,PrivateNetworkAccessSendPreflights",
        ...(noSandbox ? ["--no-sandbox", "--disable-setuid-sandbox"] : []),
      ],
    });
    const context = await this.browser.newContext({
      viewport: {
        width: this.state.resolution === "1280x720" ? 1280 : 1920,
        height: this.state.resolution === "1280x720" ? 720 : 1080,
      },
      locale: recorderLocale,
    });
    // The token rides only on requests to Hoffle itself and this service.
    // As an extra header on the whole context it would also go to every
    // avatar host, GIF CDN or embed the capture page loads, and to LiveKit's
    // WebSocket, which then refuses its own access token.
    const trusted = new Set([new URL(huddleBase).origin, new URL(publicUrl).origin]);
    await context.route("**/*", (route) => {
      const request = route.request();
      let origin = "";
      try {
        origin = new URL(request.url()).origin;
      } catch {
        // data: and blob: URLs carry no origin and need no token.
      }
      if (!trusted.has(origin)) return route.continue();
      return route.continue({
        headers: { ...request.headers(), authorization: `Bearer ${token}` },
      });
    });
    // route() cannot touch a WebSocket handshake, so Hoffle's realtime socket
    // gets the token as a cookie, which the browser keeps to Hoffle's host.
    const hoffle = new URL(huddleBase);
    await context.addCookies([{
      name: "hoffle_recorder",
      value: token,
      domain: hoffle.hostname,
      path: "/",
      httpOnly: true,
      secure: hoffle.protocol === "https:",
      sameSite: "Strict",
    }]);
    if (debugCapture) {
      // Report what MediaRecorder and the audio graph do, without touching the page's code.
      await context.addInitScript(() => {
        const Real = window.MediaRecorder;
        window.MediaRecorder = class extends Real {
          constructor(stream, options) {
            super(stream, options);
            const tracks = stream.getTracks().map((t) => `${t.kind}:${t.readyState}${t.muted ? ":muted" : ""}`).join(",");
            console.log(`[probe] MediaRecorder ${options?.mimeType || ""} tracks=${tracks}`);
            let n = 0;
            this.addEventListener("dataavailable", (e) => { if (n++ < 5 || n % 30 === 0) console.log(`[probe] data #${n} ${e.data.size} bytes`); });
            this.addEventListener("error", (e) => console.log(`[probe] recorder error ${e.error?.name}: ${e.error?.message}`));
            this.addEventListener("start", () => console.log("[probe] recorder started"));
          }
        };
        const RealPC = window.RTCPeerConnection;
        const pcs = [];
        setInterval(async () => {
          for (const pc of pcs) {
            try {
              (await pc.getStats()).forEach((r) => {
                if (r.type === "inbound-rtp" && r.kind === "video") {
                  console.log(`[probe] video in: ${r.frameWidth || 0}x${r.frameHeight || 0} packets=${r.packetsReceived} decoded=${r.framesDecoded} keyframes=${r.keyFramesDecoded} fir=${r.firCount} pli=${r.pliCount} codec=${r.codecId || ""}`);
                }
              });
            } catch {}
          }
        }, 10000);
        window.RTCPeerConnection = function (...args) {
          const pc = new RealPC(...args);
          pcs.push(pc);
          pc.addEventListener("track", (e) => console.log(`[probe] incoming ${e.track.kind} track (${e.streams.length} streams)`));
          pc.addEventListener("connectionstatechange", () => console.log(`[probe] peer ${pc.connectionState}`));
          return pc;
        };
        window.RTCPeerConnection.prototype = RealPC.prototype;
        const RealContext = window.AudioContext;
        let contexts = 0;
        const where = () => (new Error().stack || "").split("\n").slice(2, 5).map((l) => l.trim().slice(0, 90)).join(" < ");
        window.AudioContext = class extends RealContext {
          constructor(...args) {
            super(...args);
            this.probeId = ++contexts;
            console.log(`[probe] AudioContext#${this.probeId} ${this.state} created at ${where()}`);
            this.addEventListener("statechange", () => console.log(`[probe] AudioContext#${this.probeId} -> ${this.state}`));
          }
          createMediaStreamSource(stream) {
            console.log(`[probe] AudioContext#${this.probeId} source from stream with ${stream.getAudioTracks().length} audio tracks`);
            return super.createMediaStreamSource(stream);
          }
          suspend() { console.log(`[probe] AudioContext#${this.probeId} suspend() at ${where()}`); return super.suspend(); }
          close() { console.log(`[probe] AudioContext#${this.probeId} close() at ${where()}`); return super.close(); }
        };
      });
    }
    this.page = await context.newPage();
    this.page.on("console", (message) => {
      if (message.type() === "error" || debugCapture) console.error(`[capture ${this.id}] ${message.type()}:`, message.text());
    });
    this.page.on("pageerror", (error) => console.error(`[capture ${this.id}] pageerror:`, error.message));
    if (debugCapture) {
      this.page.on("requestfailed", (request) =>
        console.error(`[capture ${this.id}] requestfailed:`, request.url().slice(0, 160), request.failure()?.errorText));
    }
    const url = `${huddleBase}/recorder/${encodeURIComponent(this.id)}?service=${encodeURIComponent(publicUrl)}`;
    await this.page.goto(url, { waitUntil: "domcontentloaded", timeout: 30_000 });
    await this.page.waitForFunction(() => window.huddleRecorderReady === true, null, {
      timeout: 30_000,
    });
  }

  async control(action, state = this.state) {
    this.state = state;
    if (!this.page) throw new Error("Capture page is not running.");
    await this.page.evaluate(
      async ({ action: nextAction, state: nextState }) => {
        if (!window.huddleRecorderControl) throw new Error("Recorder control is unavailable.");
        await window.huddleRecorderControl(nextAction, nextState);
      },
      { action, state },
    );
  }

  async start() {
    try {
      await this.launch();
      await new Promise((resolve) => setTimeout(resolve, 3_000));
      await this.control("start");
      await callback({ sessionId: this.id, status: "recording", diskFreeBytes: await diskFreeBytes() });
      this.heartbeat = setInterval(() => void this.sendHeartbeat(), 5_000);
    } catch (error) {
      await this.fail("capture-start", error);
    }
  }

  async pause(state) {
    this.state = state;
    await this.control("pause", state);
    await this.sendHeartbeat();
  }

  async resume(state) {
    this.state = state;
    await new Promise((resolve) => setTimeout(resolve, 3_000));
    await this.control("resume", state);
    await callback({ sessionId: this.id, status: "recording", diskFreeBytes: await diskFreeBytes() });
  }

  async update(state, action) {
    this.state = state;
    await this.control(action, state);
    await atomicJson(path.join(this.directory, "session.json"), {
      id: this.id,
      updatedAt: new Date().toISOString(),
      state,
    });
  }

  async saveChunk(sequence, data) {
    await this.prepare();
    const name = `${String(sequence).padStart(9, "0")}.webm.part`;
    const target = path.join(this.chunkDirectory, name);
    const temporary = `${target}.tmp`;
    await writeFile(temporary, data, { flag: "wx", mode: 0o600 });
    await rename(temporary, target);
  }

  async saveStemChunk(userId, displayName, sequence, data) {
    await this.prepare();
    const directory = path.join(this.stemDirectory, userId);
    await mkdir(directory, { recursive: true });
    this.stemNames.set(userId, displayName);
    const name = `${String(sequence).padStart(9, "0")}.webm.part`;
    const target = path.join(directory, name);
    const temporary = `${target}.tmp`;
    await writeFile(temporary, data, { flag: "wx", mode: 0o600 });
    await rename(temporary, target);
  }

  /** Someone's camera, recorded apart (production-studio.tsx): cameras/<clip>/. */
  async saveCameraChunk(clip, sequence, data) {
    await this.prepare();
    const directory = path.join(this.directory, "cameras", clip);
    await mkdir(directory, { recursive: true });
    const target = path.join(directory, `${String(sequence).padStart(9, "0")}.webm.part`);
    const temporary = `${target}.tmp`;
    await writeFile(temporary, data, { flag: "wx", mode: 0o600 });
    await rename(temporary, target);
  }

  async byteCount() {
    try {
      const names = await readdir(this.chunkDirectory);
      let total = 0;
      for (const name of names) {
        if (!name.endsWith(".webm.part")) continue;
        total += (await stat(path.join(this.chunkDirectory, name))).size;
      }
      return total;
    } catch {
      return 0;
    }
  }

  async sendHeartbeat() {
    await callback({
      sessionId: this.id,
      estimatedBytes: await this.byteCount(),
      diskFreeBytes: await diskFreeBytes(),
    });
  }

  async stop(state) {
    if (this.finalizing) return;
    this.finalizing = true;
    this.state = state;
    clearInterval(this.heartbeat);
    try {
      await this.control("stop", state);
      // Recording has already stopped; give the page time to hand over the last pieces.
      await Promise.race([
        this.control("drain", state).catch((error) => console.warn(`[${this.id}] drain`, error)),
        new Promise((resolve) => setTimeout(resolve, 10 * 60_000)),
      ]);
      await this.browser?.close();
      this.browser = null;
      const names = (await readdir(this.chunkDirectory))
        .filter((name) => name.endsWith(".webm.part"))
        .sort();
      if (!names.length) throw new Error("No media chunks were written.");
      const webmPart = path.join(this.directory, "session.webm.part");
      await writeFile(webmPart, Buffer.alloc(0), { mode: 0o600 });
      for (const name of names) {
        await appendFile(webmPart, await readFile(path.join(this.chunkDirectory, name)));
      }
      const webm = path.join(this.directory, "session.webm");
      await rename(webmPart, webm);
      let chunkBytes = 0;
      for (const name of names) chunkBytes += await fileSize(path.join(this.chunkDirectory, name));
      if (chunkBytes > 0 && (await fileSize(webm)) === chunkBytes) {
        await rm(this.chunkDirectory, { recursive: true, force: true });
      }
      const manifest = await sessionManifest(this.id);
      const metadata = path.join(this.directory, "metadata.json");
      await atomicJson(metadata, {
        ...manifest,
        finalizedAt: new Date().toISOString(),
        source: "session.webm",
        composed: "session.mp4",
      });
      const markers = (manifest.events || []).filter(
        (event) => event.kind === "marker",
      );
      const chapters = [
        `0:00 ${manifest.recording?.title || state.title}`,
        ...markers
          .filter((event) => event.payload?.kind !== "highlight")
          .map(
            (event) =>
              `${chapterTime(event.atMs)} ${event.payload?.name || "Chapter"}`,
          ),
      ];
      const chapterFile = path.join(this.directory, "chapters.txt");
      await writeFile(chapterFile, `${chapters.join("\n")}\n`, { mode: 0o600 });
      const highlightFile = path.join(this.directory, "highlights.json");
      await atomicJson(
        highlightFile,
        markers
          .filter((event) => event.payload?.kind === "highlight")
          .map((event) => ({
            atMs: event.atMs,
            name: event.payload?.name || "Highlight",
          })),
      );
      const files = [
        ["original", webm, "video/webm"],
        ["metadata", metadata, "application/json"],
        ["chapters", chapterFile, "text/plain"],
        ["highlights", highlightFile, "application/json"],
      ];
      const timeline = path.join(this.directory, "timeline.jsonl");
      if (await fileSize(timeline)) files.push(["timeline", timeline, "application/x-ndjson"]);
      const outputs = await Promise.all(files.map(([kind, filename, contentType]) => describeOutput(this.directory, kind, filename, contentType)));
      for (const userId of await readdir(this.stemDirectory)) {
        if (!safeId(userId)) continue;
        const directory = path.join(this.stemDirectory, userId);
        const chunks = (await readdir(directory))
          .filter((name) => name.endsWith(".webm.part"))
          .sort();
        if (!chunks.length) continue;
        const sourcePart = path.join(directory, "stem.webm.part");
        await writeFile(sourcePart, Buffer.alloc(0), { mode: 0o600 });
        for (const chunk of chunks) {
          await appendFile(sourcePart, await readFile(path.join(directory, chunk)));
        }
        const source = path.join(directory, "stem.webm");
        await rename(sourcePart, source);
        // stem-<id>.m4a beside the session: the timeline names it (k: "audio"),
        // a render mixes it, and the portal offers it for download.
        const audioPart = path.join(this.directory, `stem-${userId}.m4a.part`);
        const audio = path.join(this.directory, `stem-${userId}.m4a`);
        await runAudioFfmpeg(source, audioPart);
        await rename(audioPart, audio);
        outputs.push(await describeOutput(this.directory, "audio-stem", audio, "audio/mp4"));
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
      const cameraRoot = path.join(this.directory, "cameras");
      for (const clip of await readdir(cameraRoot).catch(() => [])) {
        if (!/^[A-Za-z0-9-]{1,64}$/.test(clip)) continue;
        const directory = path.join(cameraRoot, clip);
        const chunks = (await readdir(directory)).filter((name) => name.endsWith(".webm.part")).sort();
        if (!chunks.length) continue;
        const joined = path.join(directory, "joined.webm");
        await writeFile(joined, Buffer.alloc(0), { mode: 0o600 });
        for (const chunk of chunks) await appendFile(joined, await readFile(path.join(directory, chunk)));
        // MediaRecorder's WebM has no index or duration: copied through ffmpeg
        // it gets both, so the render page can seek to any moment of it.
        const target = path.join(this.directory, `camera-${clip}.webm`);
        try {
          await runRemux(joined, `${target}.part`);
          await rename(`${target}.part`, target);
          outputs.push(await describeOutput(this.directory, "camera", target, "video/webm"));
          await rm(directory, { recursive: true, force: true });
        } catch (error) {
          console.error(`[recorder ${this.id}] camera ${clip}:`, error instanceof Error ? error.message : error);
        }
      }
      // The recording is usable now (the portal plays the WebM). The slow
      // parts (H.264, thumbnail, Turkish subtitles) follow one at a time and
      // each shows up when it is done: on two ARM cores an hour of 1080p takes
      // hours to encode, and the session used to read "finalizing" all along.
      await callback({ sessionId: this.id, status: "completed", outputs, estimatedBytes: await this.byteCount(), diskFreeBytes: await diskFreeBytes() });
      enqueuePostProcess(this.id);
    } catch (error) {
      await this.fail("finalization", error);
    } finally {
      sessions.delete(this.id);
    }
  }

  async fail(code, error) {
    const message = error instanceof Error ? error.message : String(error);
    console.error(`[recorder ${this.id}] ${code}: ${message}`);
    clearInterval(this.heartbeat);
    await this.browser?.close().catch(() => undefined);
    await callback({
      sessionId: this.id,
      status: "failed",
      error: message.slice(0, 500),
      diagnostic: { level: "error", code, message: message.slice(0, 1000) },
    });
  }
}

async function fileSize(filename) {
  try {
    const info = await stat(filename);
    return info.isFile() ? info.size : 0;
  } catch {
    return 0;
  }
}

async function describeOutput(directory, kind, filename, contentType) {
  return {
    kind,
    filename: path.relative(directory, filename),
    contentType,
    bytes: (await stat(filename)).size,
    checksum: await checksum(filename),
  };
}

/**
 * Heavy work runs one job at a time across all sessions (two cores: two
 * encodes side by side would only make both late), most urgent first: a
 * render someone asked for, then subtitles, then the background H.264 copy.
 * Each finished file is reported on its own, so the portal fills in as they land.
 */
const PRIORITY = { render: 3, thumbnail: 2, subtitles: 1, mp4: 0 };
const workQueue = [];
let working = false;
let currentJob = null;
const postQueued = new Set();

/**
 * `task(signal)`; background jobs (subtitles, H.264) pass the signal to their
 * ffmpeg/whisper and are stopped when something more urgent arrives, then run
 * again from the start: an hour-long encode must not hold a render back.
 */
function enqueueWork(label, task, priority = PRIORITY.render) {
  workQueue.push({ label, task, priority, at: Date.now() });
  if (currentJob && currentJob.priority < PRIORITY.thumbnail && priority > currentJob.priority) {
    console.log(`[recorder] pausing ${currentJob.label} for ${label}`);
    currentJob.controller.abort();
  }
  void drainWork();
}

async function drainWork() {
  if (working) return;
  working = true;
  try {
    while (workQueue.length) {
      workQueue.sort((a, b) => b.priority - a.priority || a.at - b.at);
      const job = workQueue.shift();
      job.controller = new AbortController();
      currentJob = job;
      try {
        await job.task(job.controller.signal);
      } catch (error) {
        if (job.controller.signal.aborted) {
          workQueue.push({ label: job.label, task: job.task, priority: job.priority, at: job.at });
        } else {
          console.error(`[recorder] ${job.label}:`, error instanceof Error ? error.message : error);
        }
      } finally {
        currentJob = null;
      }
    }
  } finally {
    working = false;
  }
}

function enqueuePostProcess(id) {
  if (postQueued.has(id)) return;
  postQueued.add(id);
  const step = (name, priority, last = false) =>
    enqueueWork(
      `${id} ${name}`,
      (signal) =>
        postProcess(id, name, signal).then(
          () => { if (last) postQueued.delete(id); },
          (error) => {
            if (last && !signal.aborted) postQueued.delete(id);
            throw error;
          },
        ),
      priority,
    );
  step("thumbnail", PRIORITY.thumbnail);
  step("subtitles", PRIORITY.subtitles);
  step("mp4", PRIORITY.mp4, true);
}

/**
 * A headless page on Hoffle with the recorder's identity, for the render job:
 * the token on Hoffle's own HTTP requests and as a host-only cookie for its
 * WebSocket, never on anything else. WebGL (the 3D table) runs in SwiftShader.
 */
async function openHoffleRenderPage(pathAndQuery, viewport, initScript = "") {
  const browser = await chromium.launch({
    headless: true,
    executablePath: chromiumExecutable || undefined,
    args: [
      "--disable-dev-shm-usage",
      "--disable-features=LocalNetworkAccessChecks,BlockInsecurePrivateNetworkRequests,PrivateNetworkAccessSendPreflights",
      "--enable-unsafe-swiftshader",
      "--use-angle=swiftshader",
      ...(noSandbox ? ["--no-sandbox", "--disable-setuid-sandbox"] : []),
    ],
  });
  try {
    const context = await browser.newContext({ viewport, locale: recorderLocale });
    const trusted = new Set([new URL(huddleBase).origin, new URL(publicUrl).origin]);
    await context.route("**/*", (route) => {
      const request = route.request();
      let origin = "";
      try {
        origin = new URL(request.url()).origin;
      } catch {
        // data: and blob: URLs.
      }
      if (!trusted.has(origin)) return route.continue();
      return route.continue({ headers: { ...request.headers(), authorization: `Bearer ${token}` } });
    });
    if (initScript) await context.addInitScript(initScript);
    const page = await context.newPage();
    page.on("pageerror", (error) => console.error("[render] pageerror:", error.message));
    if (debugCapture) page.on("console", (message) => console.error(`[render] ${message.type()}:`, message.text()));
    await page.goto(`${huddleBase}${pathAndQuery}`, { waitUntil: "domcontentloaded", timeout: 60_000 });
    return { page, close: () => browser.close().catch(() => undefined) };
  } catch (error) {
    await browser.close().catch(() => undefined);
    throw error;
  }
}

const renderer = createRenderer({
  storageRoot,
  openPage: openHoffleRenderPage,
  ffmpegExecutable,
  callback,
  describeOutput,
  preset: process.env.RENDER_PRESET || "veryfast",
});

async function postProcess(id, only, signal) {
  const directory = path.join(storageRoot, id);
  const webm = path.join(directory, "session.webm");
  if (!(await fileSize(webm))) return;
  const report = async (kind, filename, contentType) =>
    callback({ sessionId: id, status: "completed", outputs: [await describeOutput(directory, kind, filename, contentType)] });

  const thumbnail = path.join(directory, "thumbnail.jpg");
  if (only === "thumbnail" && !(await fileSize(thumbnail))) {
    const part = `${thumbnail}.part`;
    await runThumbnail(webm, part);
    await rename(part, thumbnail);
    await report("thumbnail", thumbnail, "image/jpeg");
  }

  const subtitle = path.join(directory, "subtitles.vtt");
  if (only === "subtitles" && transcriptionExecutable && !(await fileSize(subtitle))) {
    try {
      const part = path.join(directory, "subtitles.vtt.part");
      if (await runTranscription(webm, part, signal)) {
        await rename(part, subtitle);
        await report("subtitles", subtitle, "text/vtt");
        const transcript = path.join(directory, "transcript.txt");
        if (await fileSize(transcript)) await report("transcript", transcript, "text/plain; charset=utf-8");
      }
    } catch (error) {
      if (signal?.aborted) throw error;
      await callback({
        sessionId: id,
        diagnostic: {
          level: "warning",
          code: "transcription-failed",
          message: error instanceof Error ? error.message.slice(0, 1000) : String(error),
        },
      });
    }
  }

  const mp4 = path.join(directory, "session.mp4");
  if (only === "mp4" && !(await fileSize(mp4))) {
    const part = path.join(directory, "session.mp4.part");
    await runFfmpeg(webm, part, signal);
    await rename(part, mp4);
    await report("youtube", mp4, "video/mp4");
  }
}

/** After a restart: finish what a finalized session still lacks, and renders that were cut off. */
async function resumePostProcessing() {
  const ids = (await readdir(storageRoot)).filter((id) => safeId(id));
  for (const { id, spec } of await renderer.interrupted(ids)) {
    await renderer.updateJob(id, spec.name, { status: "queued", progress: 0, error: null });
    enqueueWork(`${id} render ${spec.name}`, () => renderer.run(id, spec));
  }
  for (const id of ids) {
    if (!safeId(id)) continue;
    const directory = path.join(storageRoot, id);
    if (!(await fileSize(path.join(directory, "metadata.json")))) continue;
    if (!(await fileSize(path.join(directory, "session.webm")))) continue;
    const missing =
      !(await fileSize(path.join(directory, "session.mp4"))) ||
      !(await fileSize(path.join(directory, "thumbnail.jpg"))) ||
      (transcriptionExecutable && !(await fileSize(path.join(directory, "subtitles.vtt"))));
    if (missing) enqueuePostProcess(id);
  }
}

async function recoverIncompleteSessions() {
  for (const id of await readdir(storageRoot)) {
    if (!safeId(id)) continue;
    const directory = path.join(storageRoot, id);
    const chunkDirectory = path.join(directory, "chunks");
    try {
      // No chunk folder: nothing was left behind (finalizing removes it once the WebM holds every piece).
      const chunks = (await readdir(chunkDirectory).catch((error) => (error?.code === "ENOENT" ? [] : Promise.reject(error))))
        .filter((name) => name.endsWith(".webm.part"))
        .sort();
      // A finalized session has its WebM and metadata; its H.264 copy may still
      // be on the way (post-processing), which is not an interrupted recording.
      const names = await readdir(directory);
      if (!chunks.length || names.includes("session.mp4") || names.includes("session.webm") || names.includes("metadata.json")) continue;
      const recoveredPart = path.join(directory, "recovered.webm.part");
      await writeFile(recoveredPart, Buffer.alloc(0), { mode: 0o600 });
      for (const name of chunks) {
        await appendFile(recoveredPart, await readFile(path.join(chunkDirectory, name)));
      }
      const recoveredWebm = path.join(directory, "recovered.webm");
      await rename(recoveredPart, recoveredWebm);
      const recoveredMp4Part = path.join(directory, "recovered.mp4.part");
      await runFfmpeg(recoveredWebm, recoveredMp4Part);
      await rename(recoveredMp4Part, path.join(directory, "recovered.mp4"));
      await callback({
        sessionId: id,
        status: "completed",
        diagnostic: {
          level: "warning",
          code: "crash-recovery",
          message: "Recovered playable media from chunks left by an interrupted recorder.",
        },
      });
    } catch (error) {
      await callback({
        sessionId: id,
        status: "failed",
        error: "Incomplete recording could not be recovered automatically.",
        diagnostic: {
          level: "error",
          code: "recovery-failed",
          message: error instanceof Error ? error.message.slice(0, 1000) : String(error),
        },
      });
    }
  }
}

async function archiveSession(id, reason) {
  const source = path.join(storageRoot, id);
  const trash = path.join(storageRoot, ".trash");
  await mkdir(trash, { recursive: true });
  const target = path.join(
    trash,
    `${id}-${new Date().toISOString().replace(/[:.]/g, "-")}`,
  );
  // A session that never wrote anything (it failed before its first chunk)
  // has no folder: there is nothing to move, and it is deleted all the same.
  await rename(source, target).catch((error) => {
    if (error?.code !== "ENOENT") throw error;
  });
  await callback({
    sessionId: id,
    event: {
      kind: "retention.deleted",
      payload: { reason },
    },
  });
}

async function enforceRetention() {
  for (const id of await readdir(storageRoot)) {
    if (!safeId(id) || sessions.has(id)) continue;
    try {
      const metadata = JSON.parse(
        await readFile(path.join(storageRoot, id, "metadata.json"), "utf8"),
      );
      const finalizedAt = new Date(metadata.finalizedAt || 0).getTime();
      const retentionDays = Math.max(
        1,
        Number(metadata.recording?.retentionDays) || 90,
      );
      if (
        finalizedAt > 0 &&
        Date.now() - finalizedAt >= retentionDays * 86_400_000
      ) {
        await archiveSession(id, "retention");
      }
    } catch {
      // Incomplete sessions are handled by recovery, not retention.
    }
  }
}

const server = createServer(async (request, response) => {
  try {
    if (request.method === "OPTIONS") {
      response.writeHead(204, corsHeaders());
      response.end();
      return;
    }
    const url = new URL(request.url || "/", publicUrl);
    if (url.pathname === "/health") {
      json(response, 200, { ok: true, activeSessions: sessions.size });
      return;
    }
    if (!authorized(request)) {
      json(response, 401, { error: "Unauthorized." });
      return;
    }
    const cameraMatch = url.pathname.match(/^\/v1\/sessions\/([^/]+)\/cameras\/([A-Za-z0-9-]{1,64})\/chunks$/);
    if (request.method === "POST" && cameraMatch) {
      const cameraSessionId = safeId(decodeURIComponent(cameraMatch[1]));
      const session = cameraSessionId ? sessions.get(cameraSessionId) : null;
      const sequence = Number(url.searchParams.get("sequence"));
      if (!session || !Number.isSafeInteger(sequence) || sequence < 0) {
        json(response, 400, { error: "Invalid camera chunk." });
        return;
      }
      await session.saveCameraChunk(cameraMatch[2], sequence, await bodyBuffer(request));
      json(response, 202, { ok: true });
      return;
    }
    const stemMatch = url.pathname.match(
      /^\/v1\/sessions\/([^/]+)\/stems\/([^/]+)\/chunks$/,
    );
    if (request.method === "POST" && stemMatch) {
      const stemSessionId = safeId(decodeURIComponent(stemMatch[1]));
      const userId = safeId(decodeURIComponent(stemMatch[2]));
      const session = stemSessionId ? sessions.get(stemSessionId) : null;
      const sequence = Number(url.searchParams.get("sequence"));
      if (
        !session ||
        !userId ||
        !Number.isSafeInteger(sequence) ||
        sequence < 0
      ) {
        json(response, 400, { error: "Invalid stem chunk." });
        return;
      }
      const displayName = decodeURIComponent(
        String(request.headers["x-participant-name"] || userId),
      ).slice(0, 80);
      await session.saveStemChunk(
        userId,
        displayName,
        sequence,
        await bodyBuffer(request),
      );
      json(response, 202, { ok: true });
      return;
    }
    // Serve stored session files (used by the portal preview). Handled before
    // the main session match because the URL has an extra path segment.
    if (request.method === "GET") {
      const fileMatch = url.pathname.match(
        /^\/v1\/sessions\/([^/]+)\/file\/([^/]+)$/,
      );
      if (fileMatch) {
        const fileSessionId = safeId(decodeURIComponent(fileMatch[1]));
        // The filename is validated against the allowlist below, so it does
        // not need safeId (which would reject the dots in ".mp4"/".jpg").
        const fileId = decodeURIComponent(fileMatch[2]);
        const types = {
          "thumbnail.jpg": "image/jpeg",
          "preview.jpg": "image/jpeg",
          "session.webm": "video/webm",
          "session.mp4": "video/mp4",
          "metadata.json": "application/json",
          "chapters.txt": "text/plain; charset=utf-8",
          "highlights.json": "application/json",
          "subtitles.vtt": "text/vtt; charset=utf-8",
          "transcript.txt": "text/plain; charset=utf-8",
          "timeline.jsonl": "application/x-ndjson; charset=utf-8",
          "edit.json": "application/json",
          "renders.json": "application/json",
        };
        // Videos made afterwards from the timeline (see render.js).
        const rendered =
          /^render-[a-z0-9-]{1,48}\.(mp4|jpg)$/.test(fileId) ||
          /^camera-[A-Za-z0-9-]{1,64}\.webm$/.test(fileId) ||
          /^stem-[A-Za-z0-9_-]{8,80}\.m4a$/.test(fileId) ||
          /^music-[a-z0-9]{8,40}\.(mp3|m4a|ogg|opus|wav|flac|webm)$/.test(fileId);
        const allowed = { has: (name) => Object.hasOwn(types, name) || rendered };
        if (!fileSessionId || !allowed.has(fileId)) {
          json(response, 404, { error: "Not found." });
          return;
        }
        const file = path.join(storageRoot, fileSessionId, fileId);
        const resolvedRoot = path.resolve(storageRoot, fileSessionId);
        const resolvedFile = path.resolve(file);
        if (!resolvedFile.startsWith(resolvedRoot + path.sep)) {
          json(response, 403, { error: "Forbidden." });
          return;
        }
        try {
          const info = await stat(resolvedFile);
          if (!info.isFile()) throw new Error("Not a file.");
          const type =
            types[fileId] ||
            (fileId.endsWith(".jpg") ? "image/jpeg" : fileId.endsWith(".webm") ? "video/webm" : fileId.endsWith(".m4a") ? "audio/mp4" : /\.(mp3|ogg|opus|wav|flac)$/.test(fileId) ? "audio/mpeg" : "video/mp4");
          // Range requests let the portal seek in a video without downloading it all.
          const range = /^bytes=(\d*)-(\d*)$/.exec(request.headers.range || "");
          if (range && info.size > 0) {
            let start = range[1] === "" ? Math.max(0, info.size - Number(range[2] || 0)) : Number(range[1]);
            let end = range[1] === "" || range[2] === "" ? info.size - 1 : Number(range[2]);
            end = Math.min(end, info.size - 1);
            if (start > end || start >= info.size) {
              response.writeHead(416, { ...corsHeaders(), "Content-Range": `bytes */${info.size}` });
              response.end();
              return;
            }
            response.writeHead(206, {
              ...corsHeaders(),
              "Content-Type": type,
              "Content-Length": end - start + 1,
              "Content-Range": `bytes ${start}-${end}/${info.size}`,
              "Accept-Ranges": "bytes",
              "Cache-Control": "private, max-age=60",
            });
            createReadStream(resolvedFile, { start, end }).pipe(response);
            return;
          }
          response.writeHead(200, {
            ...corsHeaders(),
            "Content-Type": type,
            "Content-Length": info.size,
            "Accept-Ranges": "bytes",
            "Cache-Control": "private, max-age=60",
          });
          createReadStream(resolvedFile).pipe(response);
          return;
        } catch {
          json(response, 404, { error: "File not found." });
          return;
        }
      }
    }
    const match = url.pathname.match(/^\/v1\/sessions\/([^/]+)(?:\/([^/]+))?$/);
    const id = match ? safeId(decodeURIComponent(match[1])) : null;
    const action = match?.[2] || "";
    if (!id) {
      json(response, 404, { error: "Not found." });
      return;
    }
    const session = sessions.get(id);
    if (request.method === "GET" && !action) {
      if (!session) {
        json(response, 404, { error: "Session is not active." });
        return;
      }
      json(response, 200, { state: session.state });
      return;
    }
    // The capture page's log of what happened (lib/recording-timeline.ts), as
    // JSON lines in recording time; appended in batches every few seconds.
    // Music to put in under a render instead of the session's own (copyright):
    // stored beside the session as music-<hash>.<ext>, named in the edit.
    if (request.method === "POST" && action === "music") {
      const directory = path.join(storageRoot, id);
      if (!(await fileSize(path.join(directory, "timeline.jsonl")))) {
        json(response, 404, { error: "This recording has no timeline." });
        return;
      }
      const ext = String(url.searchParams.get("ext") || "").toLowerCase();
      if (!["mp3", "m4a", "ogg", "opus", "wav", "flac", "webm"].includes(ext)) {
        json(response, 400, { error: "Use an mp3, m4a, ogg, opus, wav, flac or webm file." });
        return;
      }
      const data = await bodyBuffer(request, 80 * 1024 * 1024);
      if (data.length < 1024) {
        json(response, 400, { error: "That file is empty." });
        return;
      }
      const name = `music-${createHash("sha256").update(data).digest("hex").slice(0, 16)}.${ext}`;
      await writeFile(path.join(directory, name), data, { mode: 0o600 });
      json(response, 201, { ok: true, name });
      return;
    }
    // The shots chosen in the portal's editor (lib/recording-timeline.ts EditDecisions).
    if (request.method === "POST" && action === "edit") {
      const directory = path.join(storageRoot, id);
      if (!(await fileSize(path.join(directory, "timeline.jsonl")))) {
        json(response, 404, { error: "This recording has no timeline." });
        return;
      }
      const edit = await bodyJson(request);
      if (!edit || !Array.isArray(edit.segments)) {
        json(response, 400, { error: "Invalid edit." });
        return;
      }
      await atomicJson(path.join(directory, "edit.json"), edit);
      json(response, 200, { ok: true });
      return;
    }
    // Make videos from the timeline, one after the other (render.js).
    if (request.method === "POST" && action === "render") {
      const directory = path.join(storageRoot, id);
      if (!(await fileSize(path.join(directory, "timeline.jsonl"))) || !(await fileSize(path.join(directory, "session.webm")))) {
        json(response, 404, { error: "This recording cannot be rendered (no timeline or audio)." });
        return;
      }
      const body = await bodyJson(request);
      let specs;
      try {
        specs = (Array.isArray(body?.outputs) ? body.outputs : []).slice(0, 4).map((raw) => renderer.cleanSpec(raw));
      } catch (error) {
        json(response, 400, { error: error instanceof Error ? error.message : "Invalid render." });
        return;
      }
      if (!specs.length) {
        json(response, 400, { error: "Nothing to render." });
        return;
      }
      for (const spec of specs) {
        await renderer.updateJob(id, spec.name, { ...spec, status: "queued", progress: 0, queuedAt: new Date().toISOString(), error: null });
        enqueueWork(`${id} render ${spec.name}`, () => renderer.run(id, spec));
      }
      json(response, 202, { ok: true, queued: specs.map((spec) => spec.name) });
      return;
    }
    if (request.method === "POST" && action === "timeline") {
      if (!session) {
        json(response, 404, { error: "Session is not active." });
        return;
      }
      const body = (await bodyBuffer(request, 4 * 1024 * 1024)).toString("utf8");
      const lines = body
        .split("\n")
        .filter((line) => line.trim().startsWith("{") && line.length < 512 * 1024);
      if (lines.length) {
        await session.prepare();
        await appendFile(path.join(session.directory, "timeline.jsonl"), `${lines.join("\n")}\n`, { mode: 0o600 });
      }
      json(response, 202, { ok: true, lines: lines.length });
      return;
    }
    if (request.method === "POST" && action === "chunks") {
      if (!session) {
        json(response, 404, { error: "Session is not active." });
        return;
      }
      const sequence = Number(url.searchParams.get("sequence"));
      if (!Number.isSafeInteger(sequence) || sequence < 0) {
        json(response, 400, { error: "Invalid chunk sequence." });
        return;
      }
      await session.saveChunk(sequence, await bodyBuffer(request));
      json(response, 202, { ok: true });
      return;
    }
    // Live preview frame: the capture page uploads a JPEG every few seconds
    // while recording; the portal polls it to show what's being captured.
    if (request.method === "POST" && action === "preview") {
      if (!session) {
        json(response, 404, { error: "Session is not active." });
        return;
      }
      const data = await bodyBuffer(request, 8 * 1024 * 1024);
      const previewPath = path.join(session.directory, "preview.jpg");
      await writeFile(previewPath, data, { mode: 0o600 });
      json(response, 202, { ok: true });
      return;
    }
    if (request.method === "POST" && action === "events") {
      if (!session) {
        json(response, 404, { error: "Session is not active." });
        return;
      }
      const event = await bodyJson(request);
      if (event.kind !== "automatic.scene") {
        json(response, 400, { error: "Unsupported automatic event." });
        return;
      }
      await callback({
        sessionId: id,
        event: {
          kind: event.kind,
          payload: event.payload && typeof event.payload === "object" ? event.payload : {},
        },
      });
      json(response, 202, { ok: true });
      return;
    }
    if (request.method === "POST" && action === "delete") {
      if (session) {
        json(response, 409, { error: "Stop the active recorder before deletion." });
        return;
      }
      await archiveSession(id, "user-request");
      json(response, 200, { ok: true });
      return;
    }
    if (request.method === "POST" && ["start", "pause", "resume", "stop", "scene", "direction"].includes(action)) {
      const payload = await bodyJson(request);
      const state = payload.state;
      if (!state || state.id !== id || state.channelId == null) {
        json(response, 400, { error: "Invalid public recording state." });
        return;
      }
      if (action === "start") {
        if (session) {
          json(response, 409, { error: "Session is already active." });
          return;
        }
        const next = new CaptureSession(state);
        sessions.set(id, next);
        json(response, 202, { ok: true });
        void next.start();
        return;
      }
      if (!session) {
        json(response, 409, { error: "Recorder session is not running." });
        return;
      }
      if (action === "pause") {
        await session.pause(state);
        json(response, 200, { ok: true });
      } else if (action === "stop") {
        // Stop browser media writes before acknowledging Huddle. Finalization
        // continues asynchronously after the privacy-critical stop succeeds.
        await session.control("stop", state);
        json(response, 202, { ok: true });
        void session.stop(state);
      } else {
        json(response, 202, { ok: true });
        if (action === "resume") {
          void session.resume(state).catch((error) => session.fail("resume", error));
        } else {
          void session.update(state, action).catch((error) => session.fail(action, error));
        }
      }
      return;
    }
    json(response, 404, { error: "Not found." });
  } catch (error) {
    console.error("Recorder request failed", error);
    json(response, 500, { error: error instanceof Error ? error.message : "Recorder request failed." });
  }
});

server.listen(port, "127.0.0.1", () => {
  console.log(`Huddle recorder service listening on ${publicUrl}`);
  void recoverIncompleteSessions().then(() => resumePostProcessing());
  void enforceRetention();
  setInterval(() => void enforceRetention(), 60 * 60 * 1000).unref();
});
