#!/usr/bin/env node
// Smoke test against the LIVE Hoffle, for right after a deploy.
//
// The unit tests run on node:sqlite with mocks, so a few kinds of bug only
// show up live: D1 refusing a LIKE pattern over 50 bytes (2026-11-05, three
// hours of 500s on long file names), a build that serves a page but not its
// scripts, a route that 500s on real data. This walks the real site the way a
// signed-in member would, reads only, and then reads nginx and the app's own
// log for 5xx since the deploy.
//
//   node scripts/smoke-live.mjs                 # check now, logs of the last 10 min
//   node scripts/smoke-live.mjs --since 1764528000   # logs since that epoch second
//   node scripts/smoke-live.mjs --no-login      # public pages and logs only
//   node scripts/smoke-live.mjs --verbose       # also list every answer that was not 200
//
// Signing in: a 10-minute session row for the claude-listener account (a
// plain member, not an admin) is written straight into the database and
// deleted again at the end, also on Ctrl-C. No password is stored anywhere.
// Only GETs are sent, and none that reach a paid or rate-limited service
// (Musixmatch, Gemini, YouTube, GIF search, link previews).
//
// Exit code 0 = all good, 1 = something failed (each failure is listed).

import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SITE = process.env.HOFFLE_SMOKE_SITE || "https://hoffle.online";
const APP = process.env.HOFFLE_SMOKE_APP || "https://chat.hoffle.online/hangout";
const ACCOUNT = process.env.HOFFLE_SMOKE_ACCOUNT || "claude-listener";
const ACCESS_LOG = process.env.HOFFLE_SMOKE_ACCESS_LOG || "/var/log/nginx/access.log";
const UNIT = process.env.HUDDLE_UNIT || "huddle.service";
const UA = "hoffle-smoke";
// Longer than D1's 50-byte LIKE limit, so a search that builds `%q%` from it
// fails live exactly the way it would for a user.
const LONG_QUERY = "smoke-test-query-that-is-longer-than-fifty-bytes-on-purpose";

const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const option = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const sinceEpoch = Number(option("--since")) || Math.floor(Date.now() / 1000) - 600;

const failures = [];
let checked = 0;
const statuses = new Map();
const fail = (what, why) => {
  failures.push(`${what}: ${why}`);
  console.log(`  FAIL ${what}: ${why}`);
};

// ---------------------------------------------------------------- requests

async function get(url, { cookie, auth, expect, json = false, range = false } = {}) {
  checked++;
  const headers = { "user-agent": UA, accept: json ? "application/json" : "*/*" };
  if (cookie) headers.cookie = cookie;
  if (auth) headers.authorization = auth;
  if (range) headers.range = "bytes=0-0";
  let res;
  try {
    res = await fetch(url, { headers, redirect: "manual", signal: AbortSignal.timeout(15_000) });
  } catch (error) {
    fail(url, `no answer (${error.cause?.code || error.name})`);
    return null;
  }
  const body = await res.text().catch(() => "");
  statuses.set(res.status, (statuses.get(res.status) || 0) + 1);
  if (flag("--verbose") && res.status !== 200) console.log(`  ${res.status} ${url.replace(APP, "").replace(SITE, "")}`);
  const short = url.replace(APP, "").replace(SITE, "") || "/";
  if (res.status >= 500) {
    fail(short, `HTTP ${res.status} ${body.slice(0, 120).replace(/\s+/g, " ")}`);
    return null;
  }
  if (expect && !expect.includes(res.status)) {
    fail(short, `HTTP ${res.status}, expected ${expect.join(" or ")}`);
    return null;
  }
  if (!json || res.status !== 200) return { status: res.status, body };
  try {
    return { status: res.status, body, data: JSON.parse(body) };
  } catch {
    fail(short, "answered 200 but not with JSON");
    return null;
  }
}

/** Runs `jobs` (functions returning promises) a few at a time. */
async function pool(jobs, size = 6) {
  const queue = [...jobs];
  await Promise.all(
    Array.from({ length: size }, async () => {
      while (queue.length) await queue.shift()();
    }),
  );
}

// ----------------------------------------------------------- public pages

async function publicChecks() {
  console.log("Public pages");
  const pages = [`${SITE}/`, `${SITE}/help`, `${SITE}/discover`, `${SITE}/dnd`, `${SITE}/privacy`, `${APP}/`];
  const assets = new Set();
  for (const url of pages) {
    const res = await get(url, { expect: [200] });
    if (!res) continue;
    for (const [, src] of res.body.matchAll(/(?:src|href)="([^"]+\.(?:js|css|mjs))"/g)) {
      if (/^https?:\/\//.test(src) && !src.startsWith(SITE) && !src.startsWith(new URL(APP).origin)) continue;
      assets.add(new URL(src, url).href);
    }
  }
  if (assets.size === 0) fail("pages", "found no scripts or stylesheets in the HTML");
  // A page whose own scripts 404 is a blank page with a 200.
  await pool([...assets].map((url) => () => get(url, { expect: [200] })));
  console.log(`  ${assets.size} scripts and stylesheets load`);

  const health = await get(`${APP}/api/health`, { expect: [200], json: true });
  if (health?.data && health.data.checks?.database?.status !== "ok") fail("/api/health", "database is not ok");
  await get(`${APP}/api/version`, { expect: [200], json: true });
  await get(`${APP}/api/discover`, { expect: [200], json: true });
  await get(`${APP}/app.webmanifest`, { expect: [200] });
}

// ---------------------------------------------------------------- session

function findDatabase() {
  if (process.env.DB_PATH) return process.env.DB_PATH;
  // A worktree has no state/ of its own, so fall back to the live checkout's.
  const dir = [process.env.PERSIST_DIR, path.join(ROOT, "state"), path.join(process.env.HOME || "", "huddle/state")]
    .filter(Boolean)
    .map((base) => path.join(base, "v3/d1/miniflare-D1DatabaseObject"))
    .find((d) => fs.existsSync(d));
  if (!dir) throw new Error("no state/ folder with the database");
  const file = fs
    .readdirSync(dir)
    .find((f) => f.endsWith(".sqlite") && f !== "metadata.sqlite" && !f.startsWith("backup-"));
  if (!file) throw new Error(`no database in ${dir}`);
  return path.join(dir, file);
}

const sql = (db, statement) =>
  execFileSync("sqlite3", ["-cmd", ".timeout 10000", db, statement], { encoding: "utf8" }).trim();

/** Opens a short session for ACCOUNT; returns { cookie, close }. */
function openSession() {
  const db = findDatabase();
  if (!/^[a-z0-9_.-]+$/i.test(ACCOUNT)) throw new Error("odd account name");
  const userId = sql(db, `SELECT id FROM users WHERE username_lower = '${ACCOUNT.toLowerCase()}';`);
  if (!/^[0-9a-f-]{8,64}$/i.test(userId)) throw new Error(`no account ${ACCOUNT}`);
  // A run that was killed hard leaves its row behind; it expires anyway, but
  // clear it so Settings → Security does not list it.
  sql(db, `DELETE FROM sessions WHERE user_id = '${userId}' AND user_agent = '${UA}';`);
  const token = crypto.randomBytes(32).toString("hex");
  const hash = crypto.createHash("sha256").update(token).digest("hex");
  const now = new Date();
  const expires = new Date(now.getTime() + 10 * 60_000);
  sql(
    db,
    `INSERT INTO sessions (token_hash, user_id, created_at, expires_at, user_agent, last_used_at)
     VALUES ('${hash}', '${userId}', '${now.toISOString()}', '${expires.toISOString()}', '${UA}', '${now.toISOString()}');`,
  );
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    try {
      sql(db, `DELETE FROM sessions WHERE token_hash = '${hash}';`);
    } catch (error) {
      console.error(`Could not delete the smoke session (it expires by itself in 10 minutes): ${error.message}`);
    }
  };
  for (const signal of ["SIGINT", "SIGTERM"]) {
    process.on(signal, () => {
      close();
      process.exit(130);
    });
  }
  return { cookie: `hoffle_session=${token}`, userId, close };
}

// ------------------------------------------------------- signed-in checks

async function memberChecks({ cookie, userId }) {
  console.log(`Signed in as ${ACCOUNT}`);
  const api = (p, opts = {}) => get(`${APP}/api/${p}`, { cookie, json: true, ...opts });
  const q = encodeURIComponent(LONG_QUERY);

  const session = await api("auth/session", { expect: [200] });
  const me = session?.data?.user;
  if (session && me?.id !== userId) {
    fail("/api/auth/session", "the smoke session did not sign in");
    return;
  }

  // Things every member opens, not tied to a server.
  const personal = [
    "servers", "dms", "friends", "mentions", "channels/prefs", "channels/reads", "servers/folders",
    "settings/privacy", "settings/sessions", "settings/email", "settings/two-factor", "settings/discord",
    "voice/prefs", "features", `achievements?user=${userId}`, "saved", "reminders", "scheduled", "requests",
    "applications", "msn/contacts", "themes", "emoticons", "stickers", "guestbook", "auth/accounts",
    "invites/permissions", "servers/public", "events/calendar", "uploads/big", "push/ntfy",
    `users/search?q=${q}`, "users/search?q=a", `stickers?q=${q}`, `themes?query=${q}`, `discover?q=${q}`,
  ];
  await pool(personal.map((p) => () => api(p)));

  const servers = (await api("servers", { expect: [200] }))?.data?.servers ?? [];
  if (!servers.length) fail("/api/servers", `${ACCOUNT} is in no server, so most checks were skipped`);
  console.log(`  ${servers.length} servers`);

  const channels = [];
  const members = new Set();
  for (const server of servers.slice(0, 4)) {
    const s = encodeURIComponent(server.id);
    const perServer = [
      `members?serverId=${s}`, `members?serverId=${s}&q=${q}`, `events?serverId=${s}`, `widgets?serverId=${s}`,
      `emojis?serverId=${s}`, `stickers/packs?serverId=${s}`, `bot-menus?serverId=${s}`, `invites?serverId=${s}`,
      `audit?serverId=${s}`, `automod?serverId=${s}`, `bans?serverId=${s}`, `reports?serverId=${s}`,
      `leaderboard/${s}`, `servers/${s}/welcome`, `servers/${s}/role-picker`, `servers/${s}/bots`,
      `servers/${s}/community-bot`, `servers/${s}/discord-bridge`, `game-servers?serverId=${s}`,
      `feeds?serverId=${s}`, `sounds?serverId=${s}`, `webhooks?serverId=${s}`, `recordings/list?serverId=${s}`,
      `integrations/dnd/settings?serverId=${s}`, `integrations/dnd/stash?serverId=${s}`,
    ];
    await pool(perServer.map((p) => () => api(p)));
    const list = (await api(`members?serverId=${s}`))?.data?.members ?? [];
    for (const m of list.slice(0, 3)) if (m?.id && m.id !== userId) members.add(m.id);
    for (const c of server.channels ?? []) channels.push(c);
  }

  const text = channels.filter((c) => !c.kind || c.kind === "text" || c.type === "text").slice(0, 8);
  const voice = channels.filter((c) => c.kind === "voice" || c.type === "voice").slice(0, 3);
  console.log(`  ${text.length} text and ${voice.length} voice channels`);
  if (servers.length && !text.length) fail("/api/servers", "no text channels found in the answer");

  const messages = [];
  const files = new Set();
  await pool(
    text.map((c) => async () => {
      const id = encodeURIComponent(c.id);
      const res = await api(`messages?channelId=${id}`, { expect: [200] });
      const page = res?.data?.messages ?? [];
      messages.push(...page.slice(-5));
      for (const url of uploadUrls(res?.body ?? "")) files.add(url);
      for (const p of [
        `messages/search?channelId=${id}&q=${q}`, `messages/search?channelId=${id}&q=a`, `messages?channelId=${id}&pinned=1`,
        `activities?channelId=${id}`, `qa?channelId=${id}`, `commands?channelId=${id}`, `bot-activities?channelId=${id}`,
        `channels/${id}/permissions`, `battlemap?channelId=${id}`,
      ]) {
        await api(p);
      }
    }),
    4,
  );
  await api(`messages/search?q=${q}`);

  // One message's own pages, and the files people posted: the 2026-11-05 bug
  // was a file with a long name answering 500.
  const sample = messages.filter((m) => m?.id).slice(0, 4);
  await pool([
    ...sample.flatMap((m) => [() => api(`messages/${m.id}`), () => api(`messages/${m.id}/edits`)]),
    ...[...files].slice(0, 6).map((url) => () => get(new URL(url, APP).href, { cookie, range: true })),
    ...[...members].slice(0, 4).flatMap((id) => [() => api(`users/${id}/mutuals`), () => api(`users/${id}/note`)]),
  ]);
  console.log(`  ${sample.length} messages, ${Math.min(files.size, 6)} files, ${Math.min(members.size, 4)} people opened`);
  return { servers, text, voice };
}

// ----------------------------------------------------------------- bot API

/** BOT_TOKEN from .dev.vars (this checkout's, else the live one's). Never printed. */
function botToken() {
  if (process.env.HOFFLE_SMOKE_BOT_TOKEN) return process.env.HOFFLE_SMOKE_BOT_TOKEN;
  for (const file of [path.join(ROOT, ".dev.vars"), path.join(process.env.HOME || "", "huddle/.dev.vars")]) {
    if (!fs.existsSync(file)) continue;
    const line = fs.readFileSync(file, "utf8").split("\n").find((l) => l.startsWith("BOT_TOKEN="));
    if (line) return line.slice("BOT_TOKEN=".length).trim().replace(/^["']|["']$/g, "");
  }
  return null;
}

/** What the music bot and the D&D bot read through the bot API. */
async function botChecks(found) {
  const token = botToken();
  if (!token) {
    console.log("Bot API: no BOT_TOKEN found; skipped");
    return;
  }
  console.log("Bot API");
  const auth = `Bot ${token}`;
  const bot = (p, opts = {}) => get(`${APP}/api/${p}`, { auth, json: true, ...opts });
  await bot("bot/servers", { expect: [200] });
  await bot("v1/users/@me", { expect: [200] });
  const guilds = (await bot("v1/guilds", { expect: [200] }))?.data ?? [];
  const jobs = [];
  for (const g of (Array.isArray(guilds) ? guilds : []).slice(0, 2)) {
    jobs.push(() => bot(`v1/guilds/${encodeURIComponent(g.id)}/channels`, { expect: [200] }));
  }
  for (const c of found?.text?.slice(0, 3) ?? []) {
    jobs.push(() => bot(`v1/channels/${encodeURIComponent(c.id)}/messages?limit=5`));
  }
  for (const c of found?.voice ?? []) {
    jobs.push(() => bot(`bot/player?channelId=${encodeURIComponent(c.id)}`));
  }
  await pool(jobs);
}

/**
 * The uploaded files a messages answer links to. Read from the raw text, not
 * from field names, because images, files and voice notes each sit in their
 * own field.
 */
export function uploadUrls(text) {
  return [...new Set(text.match(/\/hangout\/api\/uploads\/[A-Za-z0-9%._~-]+/g) ?? [])];
}

// -------------------------------------------------------------------- logs

const MONTHS = { Jan: 0, Feb: 1, Mar: 2, Apr: 3, May: 4, Jun: 5, Jul: 6, Aug: 7, Sep: 8, Oct: 9, Nov: 10, Dec: 11 };

/**
 * Reads one nginx "combined" line. Returns { time (epoch s), method, path,
 * status, agent } or null for anything else.
 */
export function parseAccessLine(line) {
  const m = line.match(
    /^\S+ \S+ \S+ \[(\d{2})\/(\w{3})\/(\d{4}):(\d{2}):(\d{2}):(\d{2}) ([+-])(\d{2})(\d{2})\] "(\S+) (\S+)[^"]*" (\d{3}) \S+ "[^"]*" "([^"]*)"/,
  );
  if (!m) return null;
  const [, d, mon, y, h, mi, s, sign, oh, om, method, url, status, agent] = m;
  if (!(mon in MONTHS)) return null;
  const offset = (sign === "-" ? -1 : 1) * (Number(oh) * 60 + Number(om)) * 60;
  const time = Date.UTC(+y, MONTHS[mon], +d, +h, +mi, +s) / 1000 - offset;
  return { time, method, path: url.split("?")[0], status: Number(status), agent };
}

/**
 * Which logged requests count as Hoffle failing: 5xx on Hoffle's own paths.
 * The access log is shared with other sites and with scanners poking at
 * /.env and /wp-json, so anything outside /hangout/ is ignored, and a 503
 * from the recorder is its "not running" answer rather than a crash.
 */
export function isHoffleFailure(entry, since) {
  if (!entry || entry.time < since || entry.status < 500) return false;
  if (!entry.path.startsWith("/hangout/")) return false;
  if (entry.status === 503 && entry.path.startsWith("/hangout/api/recordings")) return false;
  return true;
}

function logChecks() {
  const when = new Date(sinceEpoch * 1000).toLocaleTimeString("en-GB");
  console.log(`Logs since ${when}`);
  let lines = [];
  try {
    // The tail is enough: a busy hour is a few thousand lines.
    lines = execFileSync("tail", ["-n", "50000", ACCESS_LOG], { encoding: "utf8", maxBuffer: 64 << 20 }).split("\n");
  } catch (error) {
    console.log(`  (cannot read ${ACCESS_LOG}: ${error.message.split("\n")[0]}; skipped)`);
  }
  const bad = lines.map(parseAccessLine).filter((e) => isHoffleFailure(e, sinceEpoch));
  const byPath = new Map();
  for (const e of bad) {
    const key = `${e.status} ${e.method} ${e.path.replace(/[0-9a-f-]{20,}/gi, ":id")}`;
    byPath.set(key, (byPath.get(key) || 0) + 1);
  }
  for (const [key, n] of byPath) fail("nginx", `${n}× ${key}`);
  // Not a deploy failure, but worth knowing: the recorder is a separate service.
  const recorder = lines
    .map(parseAccessLine)
    .filter((e) => e && e.time >= sinceEpoch && e.status === 503 && e.path.startsWith("/hangout/api/recordings")).length;
  if (recorder) console.log(`  note: ${recorder}× 503 from recordings (the recorder service is offline or not set up)`);
  if (!byPath.size && lines.length) console.log("  no 5xx from Hoffle in the access log");

  // The app logs its own caught errors (console.error) to the journal.
  try {
    const journal = execFileSync(
      "journalctl",
      ["-u", UNIT, "--since", `@${sinceEpoch}`, "--no-pager", "-o", "cat", "-p", "err"],
      { encoding: "utf8" },
    )
      .split("\n")
      .filter((l) => l.trim() && !/^-- No entries --$/.test(l));
    const errors = journal.filter((l) => !/^(Stopping|Stopped|Starting|Started|huddle\.service:)/.test(l));
    for (const l of errors.slice(0, 10)) fail("journal", l.slice(0, 200));
    if (errors.length > 10) fail("journal", `${errors.length - 10} more error lines`);
    if (!errors.length) console.log("  no errors in the app log");
  } catch (error) {
    console.log(`  (cannot read the journal: ${error.message.split("\n")[0]}; skipped)`);
  }
}

// -------------------------------------------------------------------- main

async function main() {
  const started = Date.now();
  await publicChecks();
  if (!flag("--no-login")) {
    let session;
    try {
      session = openSession();
    } catch (error) {
      fail("sign-in", error.message);
    }
    let found;
    if (session) {
      try {
        found = await memberChecks(session);
      } finally {
        session.close();
      }
    }
    await botChecks(found);
  }
  logChecks();
  const secs = ((Date.now() - started) / 1000).toFixed(1);
  const tally = [...statuses].sort(([a], [b]) => a - b).map(([code, n]) => `${n}×${code}`).join(", ");
  console.log(`\nAnswers: ${tally}`);
  if (failures.length) {
    console.log(`\nSmoke test FAILED: ${failures.length} of ${checked} checks (${secs}s).`);
    process.exit(1);
  }
  console.log(`\nSmoke test passed: ${checked} requests, nothing broken (${secs}s).`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(error);
    process.exit(1);
  });
}
