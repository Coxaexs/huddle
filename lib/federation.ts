/**
 * Federation, phase 0: who this instance is, and proof that a person really
 * comes from another Hoffle. See docs/federation.md for the whole plan.
 *
 * - Every instance has an Ed25519 key pair, made the first time it's needed
 *   and kept in `meta`. The public half is published at /.well-known/hoffle.
 * - A home instance vouches for one of its people with a short-lived signed
 *   **assertion** addressed to one other instance (`aud`). The other instance
 *   checks it against the key the issuer publishes on its own host.
 * - Nothing federates unless an instance admin switches it on (`off` by
 *   default), and then only with allowed, unblocked instances.
 *
 * Runs in workerd and in Node 22 tests: WebCrypto Ed25519 only.
 */
import type { D1Database } from "@cloudflare/workers-types";
import { bindings } from "./storage";

export type FederationMode = "off" | "allowlist" | "open";

export interface FederationSettings {
  mode: FederationMode;
  /** Hosts allowed in `allowlist` mode. */
  allow: string[];
  /** Hosts never allowed, whatever the mode. */
  block: string[];
}

export const DEFAULT_FEDERATION: FederationSettings = { mode: "off", allow: [], block: [] };

const SETTINGS_KEY = "federation_settings";
const KEY_KEY = "federation_key";

/** How long an assertion is good for. Long enough for a redirect, no longer. */
export const ASSERTION_TTL_SECONDS = 120;
/** Clock skew we forgive between two instances. */
const SKEW_SECONDS = 30;
const DOC_CACHE_MS = 60 * 60 * 1000;
const DOC_TIMEOUT_MS = 3000;
const DOC_MAX_BYTES = 32 * 1024;

/* ─── Settings ────────────────────────────────────────────────────────── */

function cleanHosts(list: unknown): string[] {
  if (!Array.isArray(list)) return [];
  const dev = federationDev();
  const hosts = new Set<string>();
  for (const item of list) {
    const host = typeof item === "string" ? normalizeInstanceHost(item, { dev }) : null;
    if (host) hosts.add(host);
  }
  return [...hosts].slice(0, 500);
}

export function parseFederationSettings(raw: unknown): FederationSettings {
  const value = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<keyof FederationSettings, unknown>>;
  const mode = value.mode === "allowlist" || value.mode === "open" ? value.mode : "off";
  return { mode, allow: cleanHosts(value.allow), block: cleanHosts(value.block) };
}

export async function getFederationSettings(db: D1Database): Promise<FederationSettings> {
  const row = await db.prepare("SELECT value FROM meta WHERE key = ?").bind(SETTINGS_KEY).first<{ value: string }>();
  if (!row) return { ...DEFAULT_FEDERATION };
  try {
    return parseFederationSettings(JSON.parse(row.value));
  } catch {
    return { ...DEFAULT_FEDERATION };
  }
}

export async function setFederationSettings(db: D1Database, settings: FederationSettings): Promise<FederationSettings> {
  const clean = parseFederationSettings(settings);
  await db
    .prepare("INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
    .bind(SETTINGS_KEY, JSON.stringify(clean))
    .run();
  return clean;
}

/** Whether this instance will deal with `host` at all. */
export function peerAllowed(settings: FederationSettings, host: string, dev = false): boolean {
  const peer = normalizeInstanceHost(host, { dev });
  if (!peer || settings.mode === "off" || settings.block.includes(peer)) return false;
  return settings.mode === "open" || settings.allow.includes(peer);
}

/* ─── Hosts ───────────────────────────────────────────────────────────── */

/**
 * FEDERATION_DEV=1 (dev copies only): instances may be plain http, on a port,
 * on localhost or an IP, and are reached at /hangout/api/federation/instance
 * because Vite dev has no worker to serve /.well-known. Never set it live.
 */
export function federationDev(): boolean {
  try {
    return (bindings() as unknown as Record<string, unknown>).FEDERATION_DEV === "1";
  } catch {
    return false;
  }
}

/** http(s)://host for an instance host from normalizeInstanceHost. */
export function instanceOrigin(host: string, dev = federationDev()): string {
  return `${dev ? "http" : "https"}://${host}`;
}

/**
 * "https://Chat.Hoffle.online/i/abc" → "chat.hoffle.online". Only real
 * hostnames: no IP addresses, no localhost, no single-label names, so a
 * federation lookup can't be pointed at something on the private network.
 * A port is kept only when `allowPort` (dev copies on one machine).
 */
export function normalizeInstanceHost(input: string, { allowPort = false, dev = false } = {}): string | null {
  let text = input.trim().toLowerCase();
  if (!text) return null;
  if (!/^[a-z][a-z0-9+.-]*:\/\//.test(text)) text = `https://${text}`;
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return null;
  }
  if (url.username || url.password) return null;
  if (dev) {
    if (url.protocol !== "https:" && url.protocol !== "http:") return null;
    return url.port ? `${url.hostname}:${url.port}` : url.hostname;
  }
  if (url.protocol !== "https:") return null;
  const hostname = url.hostname.replace(/\.$/, "");
  if (!hostname.includes(".") || hostname.endsWith(".localhost") || hostname.endsWith(".local") || hostname.endsWith(".internal")) return null;
  // IPv4 literals and anything bracketed (IPv6) are refused outright.
  if (/^\d+(\.\d+){3}$/.test(hostname) || hostname.startsWith("[")) return null;
  if (!/^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+$/.test(hostname)) return null;
  if (url.port && !allowPort) return null;
  return url.port ? `${hostname}:${url.port}` : hostname;
}

/* ─── Encoding ────────────────────────────────────────────────────────── */

function toBase64Url(bytes: ArrayBuffer | Uint8Array): string {
  const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  let binary = "";
  for (const byte of view) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function fromBase64Url(text: string): Uint8Array<ArrayBuffer> {
  if (!/^[A-Za-z0-9_-]*$/.test(text)) throw new Error("not base64url");
  const padded = text.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((text.length + 3) % 4);
  const binary = atob(padded);
  const bytes = new Uint8Array(new ArrayBuffer(binary.length));
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

const utf8 = new TextEncoder();

/* ─── Instance keys ───────────────────────────────────────────────────── */

interface StoredKey {
  id: string;
  /** PKCS#8, base64url. */
  privateKey: string;
  /** Raw 32 bytes, base64url. */
  publicKey: string;
}

export interface InstanceKey {
  id: string;
  publicKey: string;
  sign(data: Uint8Array<ArrayBuffer>): Promise<Uint8Array>;
}

let keyCache: { db: D1Database; key: Promise<InstanceKey> } | null = null;

async function loadKey(db: D1Database): Promise<InstanceKey> {
  const read = async () => {
    const row = await db.prepare("SELECT value FROM meta WHERE key = ?").bind(KEY_KEY).first<{ value: string }>();
    return row ? (JSON.parse(row.value) as StoredKey) : null;
  };
  let stored = await read();
  if (!stored) {
    const pair = (await crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"])) as CryptoKeyPair;
    const candidate: StoredKey = {
      id: `k${Date.now().toString(36)}`,
      privateKey: toBase64Url(await crypto.subtle.exportKey("pkcs8", pair.privateKey) as ArrayBuffer),
      publicKey: toBase64Url(await crypto.subtle.exportKey("raw", pair.publicKey) as ArrayBuffer),
    };
    // Two isolates starting at once: the first insert wins and both use it.
    await db.prepare("INSERT OR IGNORE INTO meta (key, value) VALUES (?, ?)").bind(KEY_KEY, JSON.stringify(candidate)).run();
    stored = await read();
    if (!stored) throw new Error("federation key was not saved");
  }
  const privateKey = await crypto.subtle.importKey("pkcs8", fromBase64Url(stored.privateKey), { name: "Ed25519" }, false, ["sign"]);
  return {
    id: stored.id,
    publicKey: stored.publicKey,
    sign: async (data) => new Uint8Array(await crypto.subtle.sign({ name: "Ed25519" }, privateKey, data)),
  };
}

/** This instance's signing key, made on first use. */
export function instanceKey(db: D1Database): Promise<InstanceKey> {
  if (!keyCache || keyCache.db !== db) {
    const key = loadKey(db);
    keyCache = { db, key };
    key.catch(() => {
      if (keyCache?.key === key) keyCache = null;
    });
  }
  return keyCache.key;
}

/* ─── The instance document (/.well-known/hoffle) ─────────────────────── */

export interface InstanceDocument {
  software: "hoffle";
  version: 1;
  host: string;
  name: string;
  federation: Exclude<FederationMode, "off">;
  /** Where the app lives, e.g. "https://chat.hoffle.online/hangout"; same origin as host. */
  appUrl: string;
  keys: { id: string; alg: "Ed25519"; publicKey: string }[];
}

/** What /.well-known/hoffle serves, or null while federation is off. */
export async function instanceDocument(db: D1Database, host: string, name: string, appUrl = `https://${host}/hangout`): Promise<InstanceDocument | null> {
  const settings = await getFederationSettings(db);
  if (settings.mode === "off") return null;
  const key = await instanceKey(db);
  return {
    software: "hoffle",
    version: 1,
    host,
    name: name.slice(0, 80) || host,
    federation: settings.mode,
    appUrl,
    keys: [{ id: key.id, alg: "Ed25519", publicKey: key.publicKey }],
  };
}

export function parseInstanceDocument(raw: unknown, expectedHost: string, dev = false): InstanceDocument | null {
  if (!raw || typeof raw !== "object") return null;
  const doc = raw as Partial<InstanceDocument>;
  if (doc.software !== "hoffle" || doc.version !== 1 || doc.host !== expectedHost) return null;
  if (doc.federation !== "allowlist" && doc.federation !== "open") return null;
  if (!Array.isArray(doc.keys) || doc.keys.length === 0 || doc.keys.length > 8) return null;
  const keys = doc.keys.filter(
    (k): k is InstanceDocument["keys"][number] =>
      !!k && typeof k.id === "string" && k.id.length <= 64 && k.alg === "Ed25519" && typeof k.publicKey === "string" && k.publicKey.length === 43,
  );
  if (keys.length === 0) return null;
  // The app must be on the instance's own origin, so a document can't send people elsewhere.
  const origin = instanceOrigin(expectedHost, dev);
  let appUrl = `${origin}/hangout`;
  if (typeof doc.appUrl === "string") {
    try {
      const parsed = new URL(doc.appUrl);
      if (parsed.origin !== origin) return null;
      appUrl = `${parsed.origin}${parsed.pathname.replace(/\/+$/, "")}`;
    } catch {
      return null;
    }
  }
  return {
    software: "hoffle",
    version: 1,
    host: expectedHost,
    name: typeof doc.name === "string" ? doc.name.slice(0, 80) : expectedHost,
    federation: doc.federation,
    appUrl,
    keys,
  };
}

export type DocumentFetcher = (host: string) => Promise<InstanceDocument | null>;

const docCache = new Map<string, { at: number; doc: InstanceDocument | null }>();

/**
 * Another instance's document, over HTTPS from its own host, small and quick
 * or not at all. Cached for an hour (a miss for a minute).
 */
export async function fetchInstanceDocument(
  hostInput: string,
  { fetcher = fetch, now = Date.now(), allowPort = false, dev = federationDev() }: { fetcher?: typeof fetch; now?: number; allowPort?: boolean; dev?: boolean } = {},
): Promise<InstanceDocument | null> {
  const host = normalizeInstanceHost(hostInput, { allowPort, dev });
  if (!host) return null;
  const cached = docCache.get(host);
  if (cached && now - cached.at < (cached.doc ? DOC_CACHE_MS : 60_000)) return cached.doc;
  let doc: InstanceDocument | null = null;
  try {
    const url = dev ? `${instanceOrigin(host, true)}/hangout/api/federation/instance` : `https://${host}/.well-known/hoffle`;
    const response = await fetcher(url, {
      headers: { accept: "application/json" },
      // workerd has no redirect: "error"; a redirect is simply not an answer (ok is false for 3xx).
      redirect: "manual",
      signal: AbortSignal.timeout(DOC_TIMEOUT_MS),
    });
    const declared = Number(response.headers.get("content-length") || 0);
    if (response.ok && declared <= DOC_MAX_BYTES) {
      const text = await response.text();
      if (text.length <= DOC_MAX_BYTES) doc = parseInstanceDocument(JSON.parse(text), host, dev);
    }
  } catch {
    doc = null;
  }
  docCache.set(host, { at: now, doc });
  if (docCache.size > 1000) docCache.delete(docCache.keys().next().value as string);
  return doc;
}

/**
 * Finds the instance someone typed, following one hop when the document there
 * names another host as the real one (hoffle.online's says chat.hoffle.online).
 * The second host must confirm itself, so a page can't point at someone else.
 */
export async function discoverInstance(
  hostInput: string,
  { fetcher = fetch, dev = federationDev() }: { fetcher?: typeof fetch; dev?: boolean } = {},
): Promise<{ host: string; doc: InstanceDocument } | null> {
  const host = normalizeInstanceHost(hostInput, { dev });
  if (!host) return null;
  const direct = await fetchInstanceDocument(host, { fetcher, dev });
  if (direct) return { host, doc: direct };
  // Not a document for this host; maybe one for its real home.
  try {
    const url = dev ? `${instanceOrigin(host, true)}/hangout/api/federation/instance` : `https://${host}/.well-known/hoffle`;
    const res = await fetcher(url, { headers: { accept: "application/json" }, redirect: "manual", signal: AbortSignal.timeout(DOC_TIMEOUT_MS) });
    if (!res.ok) return null;
    const text = await res.text();
    if (text.length > DOC_MAX_BYTES) return null;
    const named = normalizeInstanceHost(String((JSON.parse(text) as { host?: unknown }).host ?? ""), { dev, allowPort: dev });
    if (!named || named === host) return null;
    const real = await fetchInstanceDocument(named, { fetcher, dev });
    return real ? { host: named, doc: real } : null;
  } catch {
    return null;
  }
}

/** For tests. */
export function clearFederationCaches() {
  docCache.clear();
  keyCache = null;
}

/* ─── Assertions ──────────────────────────────────────────────────────── */

export interface AssertionClaims {
  /** The home instance (the signer). */
  iss: string;
  /** The instance this is for. */
  aud: string;
  /** The person's user id on the home instance. */
  sub: string;
  username: string;
  displayName: string;
  avatarUrl: string | null;
  /** The audience's one-time state, echoed back. */
  state: string;
  iat: number;
  exp: number;
  kid: string;
}

/**
 * Signs `claims` as this instance: "payload.signature", both base64url. The
 * key id, times and issuer are filled in here so a caller can't get them wrong.
 */
export async function signAssertion(
  db: D1Database,
  claims: Omit<AssertionClaims, "iat" | "exp" | "kid">,
  now = Date.now(),
): Promise<string> {
  const key = await instanceKey(db);
  const iat = Math.floor(now / 1000);
  const full: AssertionClaims = { ...claims, iat, exp: iat + ASSERTION_TTL_SECONDS, kid: key.id };
  const payload = toBase64Url(utf8.encode(JSON.stringify(full)));
  const signature = toBase64Url(await key.sign(utf8.encode(payload)));
  return `${payload}.${signature}`;
}

export type VerifyResult = { ok: true; claims: AssertionClaims } | { ok: false; reason: string };

/**
 * Checks an assertion that claims to come from another instance: well formed,
 * meant for `audience`, from an instance we federate with, with the expected
 * one-time state, not expired, and signed by a key the issuer publishes.
 */
export async function verifyAssertion(
  token: string,
  {
    audience,
    state,
    settings,
    fetchDocument = (host) => fetchInstanceDocument(host),
    now = Date.now(),
    dev = false,
  }: { audience: string; state: string; settings: FederationSettings; fetchDocument?: DocumentFetcher; now?: number; dev?: boolean },
): Promise<VerifyResult> {
  const parts = token.split(".");
  if (parts.length !== 2 || token.length > 4096) return { ok: false, reason: "malformed" };
  let claims: AssertionClaims;
  try {
    claims = JSON.parse(new TextDecoder().decode(fromBase64Url(parts[0]))) as AssertionClaims;
  } catch {
    return { ok: false, reason: "malformed" };
  }
  const strings = ["iss", "aud", "sub", "username", "displayName", "state", "kid"] as const;
  if (!claims || strings.some((field) => typeof claims[field] !== "string") || typeof claims.iat !== "number" || typeof claims.exp !== "number") {
    return { ok: false, reason: "malformed" };
  }
  if (claims.aud !== audience) return { ok: false, reason: "wrong audience" };
  if (claims.state !== state) return { ok: false, reason: "wrong state" };
  const seconds = Math.floor(now / 1000);
  if (claims.exp < seconds - SKEW_SECONDS || claims.iat > seconds + SKEW_SECONDS || claims.exp - claims.iat > ASSERTION_TTL_SECONDS) {
    return { ok: false, reason: "expired" };
  }
  if (!peerAllowed(settings, claims.iss, dev)) return { ok: false, reason: "instance not allowed" };
  const doc = await fetchDocument(claims.iss);
  const published = doc?.keys.find((k) => k.id === claims.kid);
  if (!published) return { ok: false, reason: "unknown key" };
  let valid = false;
  try {
    const key = await crypto.subtle.importKey("raw", fromBase64Url(published.publicKey), { name: "Ed25519" }, false, ["verify"]);
    valid = await crypto.subtle.verify({ name: "Ed25519" }, key, fromBase64Url(parts[1]), utf8.encode(parts[0]));
  } catch {
    valid = false;
  }
  if (!valid) return { ok: false, reason: "bad signature" };
  return { ok: true, claims: { ...claims, avatarUrl: typeof claims.avatarUrl === "string" ? claims.avatarUrl : null } };
}

/** How a federated person is named outside their home: "mira@chat.hoffle.online". */
export function federatedHandle(username: string, home: string): string {
  return `${username}@${home}`;
}
