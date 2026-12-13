#!/usr/bin/env node
/**
 * Hoffle's setup agent: a tiny helper inside the Docker container that does
 * the one thing the web app can't do by itself, which is run a program. It
 * starts and stops cloudflared so an owner can put their Hoffle online from
 * the "Finish setting up" page (app/finish-setup) with a button instead of a
 * terminal.
 *
 * - Listens on 127.0.0.1 only, and every request needs SETUP_AGENT_TOKEN
 *   (generated into state/secrets.env by scripts/entrypoint.sh), so nothing
 *   outside the container and nothing but Hoffle itself can talk to it.
 * - The choice is kept in state/tunnel.json, so a tunnel comes back after a
 *   restart. A Cloudflare Tunnel token is stored there with mode 600 and
 *   handed to cloudflared through its environment, never on a command line.
 * - Node built-ins only.
 */
import { spawn } from "node:child_process";
import { existsSync, readFileSync, writeFileSync, chmodSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";

const TOKEN = process.env.SETUP_AGENT_TOKEN || "";
const PORT = Number(process.env.SETUP_AGENT_PORT || 8739);
const STATE_DIR = process.env.PERSIST_DIR || "/app/state";
const CONFIG = join(STATE_DIR, "tunnel.json");
const CLOUDFLARED = process.env.CLOUDFLARED_BIN || "/usr/local/bin/cloudflared";
const METRICS = "127.0.0.1:8740";
const ORIGIN = `http://127.0.0.1:${process.env.HOFFLE_INTERNAL_PORT || 8730}`;

if (!TOKEN) {
  console.error("setup agent: no SETUP_AGENT_TOKEN, not starting");
  process.exit(0);
}

/** @type {{ mode: "off" | "quick" | "token", token?: string }} */
let config = { mode: "off" };
try {
  if (existsSync(CONFIG)) config = { mode: "off", ...JSON.parse(readFileSync(CONFIG, "utf8")) };
} catch {
  config = { mode: "off" };
}

/** @type {import("node:child_process").ChildProcess | null} */
let child = null;
let quickHost = "";
let lastLines = [];
let restartTimer = null;
let failures = 0;
let stopping = false;

function save() {
  writeFileSync(CONFIG, JSON.stringify(config));
  chmodSync(CONFIG, 0o600);
}

function banner(host) {
  console.log(
    [
      "",
      "  ================================================================",
      "   Your Hoffle is online for friends at:",
      "",
      `     https://${host}`,
      "",
      "   (a free Cloudflare quick tunnel, started from Finish setting up;",
      "   the address changes whenever the tunnel restarts)",
      "  ================================================================",
      "",
    ].join("\n"),
  );
}

async function readQuickHost() {
  for (let i = 0; i < 30 && child && config.mode === "quick"; i++) {
    await new Promise((r) => setTimeout(r, 1000));
    try {
      const res = await fetch(`http://${METRICS}/quicktunnel`, { signal: AbortSignal.timeout(2000) });
      const data = await res.json();
      if (data && typeof data.hostname === "string" && data.hostname) {
        if (data.hostname !== quickHost) banner(data.hostname);
        quickHost = data.hostname;
        return;
      }
    } catch {
      /* not up yet */
    }
  }
}

function stop() {
  if (restartTimer) clearTimeout(restartTimer);
  restartTimer = null;
  if (child) {
    stopping = true;
    child.kill("SIGTERM");
  }
  child = null;
  quickHost = "";
}

function start() {
  stop();
  stopping = false;
  lastLines = [];
  if (config.mode === "off") return;
  if (!existsSync(CLOUDFLARED)) {
    lastLines = ["cloudflared is not in this image"];
    return;
  }
  const args =
    config.mode === "quick"
      ? ["tunnel", "--no-autoupdate", "--metrics", METRICS, "--url", ORIGIN]
      : ["tunnel", "--no-autoupdate", "--metrics", METRICS, "run"];
  const env = { ...process.env, ...(config.mode === "token" ? { TUNNEL_TOKEN: config.token || "" } : {}) };
  delete env.SETUP_AGENT_TOKEN;
  const proc = spawn(CLOUDFLARED, args, { env, stdio: ["ignore", "pipe", "pipe"] });
  child = proc;
  const keep = (chunk) => {
    for (const line of String(chunk).split("\n")) {
      if (!line.trim()) continue;
      // cloudflared logs its token-derived id at times; keep only the tail, never the token.
      lastLines.push(line.replace(config.token || "\u0000", "[token]").slice(0, 300));
      if (lastLines.length > 20) lastLines.shift();
    }
  };
  proc.stdout.on("data", keep);
  proc.stderr.on("data", keep);
  proc.on("exit", (code) => {
    if (child !== proc) return;
    child = null;
    quickHost = "";
    if (stopping || config.mode === "off") return;
    failures += 1;
    // Back off so a bad token doesn't spin: 2 s, 4 s, … up to a minute.
    const wait = Math.min(60_000, 2000 * 2 ** Math.min(failures, 5));
    lastLines.push(`cloudflared stopped (exit ${code}); trying again in ${Math.round(wait / 1000)} s`);
    restartTimer = setTimeout(start, wait);
  });
  if (config.mode === "quick") void readQuickHost();
  setTimeout(() => {
    if (child === proc) failures = 0;
  }, 30_000);
}

function status() {
  return {
    available: existsSync(CLOUDFLARED),
    mode: config.mode,
    running: Boolean(child),
    url: config.mode === "quick" && quickHost ? `https://${quickHost}` : null,
    // The last lines cloudflared printed, for "why isn't it working".
    log: lastLines.slice(-6),
  };
}

const server = createServer((req, res) => {
  const send = (code, body) => {
    res.writeHead(code, { "content-type": "application/json" });
    res.end(JSON.stringify(body));
  };
  if (req.headers["x-setup-token"] !== TOKEN) return send(401, { error: "unauthorized" });
  if (req.method === "GET" && req.url === "/status") return send(200, status());
  if (req.method === "POST" && req.url === "/tunnel") {
    let body = "";
    req.on("data", (c) => {
      body += c;
      if (body.length > 8192) req.destroy();
    });
    req.on("end", () => {
      let input;
      try {
        input = JSON.parse(body || "{}");
      } catch {
        return send(400, { error: "bad json" });
      }
      const mode = input.mode;
      if (mode !== "off" && mode !== "quick" && mode !== "token") return send(400, { error: "mode must be off, quick or token" });
      if (mode === "token") {
        const token = typeof input.token === "string" ? input.token.trim() : config.token || "";
        if (!/^[A-Za-z0-9+/=_-]{40,4096}$/.test(token)) return send(400, { error: "That doesn't look like a Cloudflare Tunnel token." });
        config = { mode, token };
      } else {
        config = { mode, ...(config.token ? { token: config.token } : {}) };
      }
      save();
      failures = 0;
      start();
      send(200, status());
    });
    return;
  }
  send(404, { error: "not found" });
});

server.listen(PORT, "127.0.0.1", () => {
  if (config.mode !== "off") start();
});

for (const signal of ["SIGINT", "SIGTERM"]) {
  process.on(signal, () => {
    stop();
    process.exit(0);
  });
}
