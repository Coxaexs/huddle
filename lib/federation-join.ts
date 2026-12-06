/**
 * Federation, phase 1: joining a server on this Hoffle with an account from
 * another one, and the other half, vouching for your own people when they
 * join elsewhere (docs/federation.md).
 *
 * Away side (the server's instance, "B"):
 *   startRemoteJoin → browser goes to the home instance's consent screen
 *   finishRemoteJoin ← browser comes back with a signed assertion; we check
 *   it, find or make the shadow account, sign them in here.
 *
 * Home side ("A"):
 *   authorizeDetails / signForPeer: the consent screen asks, then we sign.
 *   remote memberships: which servers elsewhere our people joined, for the rail.
 *
 * Shadow accounts are ordinary users rows with signup_source
 * "federation:<home>", no usable password and no email, linked through
 * oauth_accounts (provider "hoffle:<home>", provider_user_id = their id at home).
 */
import type { D1Database } from "@cloudflare/workers-types";
import { AVATAR_COLORS, hashPassword, userColumns, type User } from "./auth";
import {
  discoverInstance,
  fetchInstanceDocument,
  federationDev,
  getFederationSettings,
  normalizeInstanceHost,
  peerAllowed,
  signAssertion,
  verifyAssertion,
  type DocumentFetcher,
} from "./federation";
import { allocateUniqueUsername } from "./oauth";

/** How long the away side waits for someone to come back from home. */
const STATE_TTL_MS = 10 * 60 * 1000;
export const FEDERATED_SOURCE_PREFIX = "federation:";
export const PROVIDER_PREFIX = "hoffle:";

const tablesReady = new WeakMap<D1Database, Promise<void>>();

/** Federation's own small tables, made on first use (idempotent). */
export function ensureFederationTables(db: D1Database): Promise<void> {
  let ready = tablesReady.get(db);
  if (!ready) {
    ready = (async () => {
      await db.batch([
        // Per server: may people from other Hoffles join? Off unless the owner says so.
        db.prepare(`CREATE TABLE IF NOT EXISTS federation_servers (
          server_id TEXT PRIMARY KEY,
          allow_remote INTEGER NOT NULL DEFAULT 0
        )`),
        // Home side: servers on other instances our people joined, for the server rail.
        db.prepare(`CREATE TABLE IF NOT EXISTS federation_remote_servers (
          user_id TEXT NOT NULL,
          instance TEXT NOT NULL,
          server_id TEXT NOT NULL,
          name TEXT NOT NULL,
          icon_url TEXT,
          app_url TEXT NOT NULL,
          added_at INTEGER NOT NULL,
          PRIMARY KEY (user_id, instance, server_id)
        )`),
      ]);
    })();
    ready.catch(() => tablesReady.delete(db));
    tablesReady.set(db, ready);
  }
  return ready;
}

/** "chat.hoffle.online" from an app base URL like https://chat.hoffle.online/hangout. */
export function hostOf(appUrl: string): string | null {
  try {
    return normalizeInstanceHost(new URL(appUrl).host, { allowPort: true, dev: federationDev() });
  } catch {
    return null;
  }
}

export function isFederatedUser(user: Pick<User, "signup_source">): boolean {
  return Boolean(user.signup_source?.startsWith(FEDERATED_SOURCE_PREFIX));
}

/** Their home instance, for people who came from another Hoffle. */
export function homeOf(user: Pick<User, "signup_source">): string | null {
  return isFederatedUser(user) ? user.signup_source!.slice(FEDERATED_SOURCE_PREFIX.length) : null;
}

/* ─── Per-server switch ───────────────────────────────────────────────── */

export async function serverAllowsRemote(db: D1Database, serverId: string): Promise<boolean> {
  await ensureFederationTables(db);
  const row = await db.prepare("SELECT allow_remote FROM federation_servers WHERE server_id = ?").bind(serverId).first<{ allow_remote: number }>();
  return Boolean(row?.allow_remote);
}

export async function setServerAllowsRemote(db: D1Database, serverId: string, allow: boolean): Promise<void> {
  await ensureFederationTables(db);
  await db
    .prepare("INSERT INTO federation_servers (server_id, allow_remote) VALUES (?, ?) ON CONFLICT(server_id) DO UPDATE SET allow_remote = excluded.allow_remote")
    .bind(serverId, allow ? 1 : 0)
    .run();
}

/* ─── Invites that can take remote people ─────────────────────────────── */

export interface RemoteInvite {
  code: string;
  serverId: string;
  serverName: string;
  iconUrl: string | null;
}

/** A live server invite whose server lets people from other Hoffles in, on an instance that federates. */
export async function remoteJoinableInvite(db: D1Database, code: string): Promise<RemoteInvite | null> {
  const settings = await getFederationSettings(db);
  if (settings.mode === "off") return null;
  const invite = await db
    .prepare(
      `SELECT i.code, i.server_id, s.name, s.icon_url
         FROM invites i JOIN servers s ON s.id = i.server_id
        WHERE i.code = ? AND i.revoked = 0 AND (i.max_uses <= 0 OR i.uses < i.max_uses)`,
    )
    .bind(code.trim().toUpperCase().slice(0, 64))
    .first<{ code: string; server_id: string; name: string; icon_url: string | null }>()
    .catch(() => null);
  if (!invite?.server_id || !(await serverAllowsRemote(db, invite.server_id))) return null;
  return { code: invite.code, serverId: invite.server_id, serverName: invite.name, iconUrl: invite.icon_url };
}

/* ─── Away side ───────────────────────────────────────────────────────── */

export type StartResult = { redirect: string } | { error: string; status: number };

/**
 * Someone on the invite page said "my account is on <home>". Make a one-time
 * state and send them to their home's consent screen.
 */
export async function startRemoteJoin(
  db: D1Database,
  { homeInput, inviteCode, appUrl }: { homeInput: string; inviteCode: string | null; appUrl: string },
): Promise<StartResult> {
  const dev = federationDev();
  const settings = await getFederationSettings(db);
  if (settings.mode === "off") return { error: "This Hoffle doesn't take accounts from other Hoffles.", status: 403 };
  const typed = normalizeInstanceHost(homeInput, { dev });
  const self = hostOf(appUrl);
  if (!typed || !self) return { error: "That doesn't look like a Hoffle address. Try something like chat.hoffle.online.", status: 400 };
  // With an invite: it must be one whose server takes people from other Hoffles.
  // Without one (the sign-in screen): the person comes back, or arrives with no servers yet.
  const invite = inviteCode ? await remoteJoinableInvite(db, inviteCode) : null;
  if (inviteCode && !invite) return { error: "This invite doesn't take people from other Hoffles.", status: 403 };
  const found = await discoverInstance(typed);
  if (!found) return { error: `Couldn't reach a Hoffle at ${typed}, or it doesn't take part in federation.`, status: 502 };
  const { host: home, doc } = found;
  if (home === self) return { error: "That's this Hoffle. Sign in normally.", status: 400 };
  if (!peerAllowed(settings, home, dev)) return { error: `This Hoffle doesn't accept accounts from ${home}.`, status: 403 };

  const now = Date.now();
  await db.prepare("DELETE FROM oauth_states WHERE expires_at <= ?").bind(now).run();
  const state = randomToken();
  await db
    .prepare(
      `INSERT INTO oauth_states (state, provider, mode, code_verifier, invite_code, user_id, redirect_to, created_at, expires_at)
       VALUES (?, ?, 'signin', '', ?, NULL, NULL, ?, ?)`,
    )
    .bind(state, `${PROVIDER_PREFIX}${home}`, invite?.code ?? null, now, now + STATE_TTL_MS)
    .run();

  const params = new URLSearchParams({
    aud: self,
    state,
    return: `${appUrl}/api/federation/callback`,
    app: appUrl,
  });
  // Only for the consent screen and the home rail; the home side treats them as labels.
  if (invite) {
    params.set("server", invite.serverId);
    params.set("server_name", invite.serverName);
    if (invite.iconUrl && /^https?:\/\//.test(invite.iconUrl)) params.set("server_icon", invite.iconUrl);
  }
  return { redirect: `${doc.appUrl}/federation/authorize?${params}` };
}

export type FinishResult =
  | { kind: "signed_in"; user: User; inviteCode: string; isNew: boolean }
  | { kind: "error"; message: string; inviteCode?: string };

/**
 * Back from home with an assertion: check everything, then find or make the
 * shadow account. The caller signs them in and lets the app redeem the invite
 * (which checks bans, raid mode and the per-server switch again).
 */
export async function finishRemoteJoin(
  db: D1Database,
  { state, assertion, appUrl, fetchDocument = (h) => fetchInstanceDocument(h) }: { state: string; assertion: string; appUrl: string; fetchDocument?: DocumentFetcher },
): Promise<FinishResult> {
  await ensureFederationTables(db);
  let inviteCode: string | undefined;
  const fail = (message: string): FinishResult => ({ kind: "error", message, inviteCode });
  const row = await db
    .prepare("SELECT provider, invite_code, expires_at FROM oauth_states WHERE state = ?")
    .bind(state)
    .first<{ provider: string; invite_code: string | null; expires_at: number }>();
  if (!row || !row.provider.startsWith(PROVIDER_PREFIX)) return fail("That sign-in link has expired. Open the invite again.");
  inviteCode = row.invite_code || undefined;
  // Single use, whatever happens next.
  const deleted = await db.prepare("DELETE FROM oauth_states WHERE state = ?").bind(state).run();
  if (!deleted.meta.changes || row.expires_at <= Date.now()) return fail("That sign-in link has expired. Open the invite again.");

  const home = row.provider.slice(PROVIDER_PREFIX.length);
  const self = hostOf(appUrl);
  if (!self) return fail("This Hoffle doesn't know its own address (PUBLIC_URL).");
  const settings = await getFederationSettings(db);
  const checked = await verifyAssertion(assertion, { audience: self, state, settings, fetchDocument, dev: federationDev() });
  if (!checked.ok) return fail(`Couldn't confirm who you are (${checked.reason}).`);
  const claims = checked.claims;
  if (claims.iss !== home) return fail("That answer came from a different Hoffle than the one you picked.");

  const provider = `${PROVIDER_PREFIX}${home}`;
  const displayName = cleanText(claims.displayName, 32) || claims.username.slice(0, 32);
  const avatarUrl = claims.avatarUrl && /^https:\/\//.test(claims.avatarUrl) ? claims.avatarUrl.slice(0, 500) : null;

  const existing = await db
    .prepare(`SELECT ${userColumns("u")} FROM oauth_accounts oa JOIN users u ON u.id = oa.user_id WHERE oa.provider = ? AND oa.provider_user_id = ?`)
    .bind(provider, claims.sub)
    .first<User>();
  if (existing) {
    if (existing.suspended_at) return fail("This account is suspended here.");
    // Home is the source of truth for their name and picture.
    await db.prepare("UPDATE users SET display_name = ?, avatar_url = COALESCE(?, avatar_url) WHERE id = ?").bind(displayName, avatarUrl, existing.id).run();
    await db
      .prepare("UPDATE oauth_accounts SET display_name = ?, avatar_url = ? WHERE provider = ? AND provider_user_id = ?")
      .bind(displayName, avatarUrl, provider, claims.sub)
      .run();
    return { kind: "signed_in", user: { ...existing, display_name: displayName, avatar_url: avatarUrl ?? existing.avatar_url }, inviteCode: row.invite_code || "", isNew: false };
  }

  const username = await allocateUniqueUsername(db, claims.username);
  const createdAt = new Date().toISOString();
  const total = await db.prepare("SELECT COUNT(*) AS count FROM users").first<{ count: number }>();
  const user: User = {
    id: crypto.randomUUID(),
    username,
    display_name: displayName,
    avatar: displayName.slice(0, 1).toUpperCase() || "H",
    avatar_url: avatarUrl,
    color: AVATAR_COLORS[(total?.count ?? 0) % AVATAR_COLORS.length],
    is_admin: 0,
    can_invite: 0,
    created_at: createdAt,
    last_seen_at: createdAt,
    email: null,
    signup_source: `${FEDERATED_SOURCE_PREFIX}${home}`,
    ui_mode: "simple",
  };
  // Nobody knows this password, so a shadow account can only come in through its home.
  const passwordHash = await hashPassword(randomToken());
  await db
    .prepare(
      `INSERT INTO users
         (id, username, username_lower, display_name, password_hash, email, avatar, avatar_url, color, is_admin, can_invite, created_at, last_seen_at, signup_source, ui_mode)
       VALUES (?, ?, ?, ?, ?, NULL, ?, ?, ?, 0, 0, ?, ?, ?, ?)`,
    )
    .bind(user.id, username, username.toLowerCase(), displayName, passwordHash, user.avatar, avatarUrl, user.color, createdAt, createdAt, user.signup_source, user.ui_mode)
    .run();
  await db
    .prepare(
      `INSERT INTO oauth_accounts (provider, provider_user_id, user_id, email, display_name, avatar_url, created_at)
       VALUES (?, ?, ?, NULL, ?, ?, ?)`,
    )
    .bind(provider, claims.sub, user.id, displayName, avatarUrl, Date.now())
    .run();
  return { kind: "signed_in", user, inviteCode: row.invite_code || "", isNew: true };
}

/* ─── Home side ───────────────────────────────────────────────────────── */

export interface AuthorizeRequest {
  aud: string;
  state: string;
  returnUrl: string;
  serverId: string;
  serverName: string;
  serverIcon: string | null;
  appUrl: string;
}

/** Reads and checks the consent screen's query. Null when it isn't a sane request. */
export function parseAuthorizeRequest(params: URLSearchParams | Record<string, unknown>): AuthorizeRequest | null {
  const get = (key: string) => {
    const value = params instanceof URLSearchParams ? params.get(key) : params[key];
    return typeof value === "string" ? value : "";
  };
  const dev = federationDev();
  const aud = normalizeInstanceHost(get("aud"), { allowPort: dev, dev });
  const state = get("state");
  if (!aud || !/^[A-Za-z0-9_-]{16,128}$/.test(state)) return null;
  // The answer may only go back to the asking instance's own callback.
  let returnUrl: URL;
  let appUrl: URL;
  try {
    returnUrl = new URL(get("return"));
    appUrl = new URL(get("app"));
  } catch {
    return null;
  }
  const origin = `${dev ? "http" : "https"}://${aud}`;
  if (returnUrl.origin !== origin || !returnUrl.pathname.endsWith("/api/federation/callback") || returnUrl.search || returnUrl.hash) return null;
  if (appUrl.origin !== origin) return null;
  const icon = get("server_icon");
  return {
    aud,
    state,
    returnUrl: `${returnUrl.origin}${returnUrl.pathname}`,
    serverId: get("server").slice(0, 64),
    serverName: cleanText(get("server_name"), 100) || aud,
    serverIcon: /^https?:\/\//.test(icon) ? icon.slice(0, 500) : null,
    appUrl: `${appUrl.origin}${appUrl.pathname.replace(/\/+$/, "")}`,
  };
}

/** Whether this instance will vouch for its people at `aud`. */
export async function mayVouchFor(db: D1Database, aud: string): Promise<boolean> {
  return peerAllowed(await getFederationSettings(db), aud, federationDev());
}

/**
 * The person said yes on the consent screen: sign an assertion for the
 * asking instance, remember the server for their rail, and say where to go.
 */
export async function vouch(
  db: D1Database,
  user: User,
  request: AuthorizeRequest,
  { homeHost, homeAppUrl }: { homeHost: string; homeAppUrl: string },
): Promise<string> {
  await ensureFederationTables(db);
  const avatarUrl = user.avatar_url
    ? /^https?:\/\//.test(user.avatar_url)
      ? user.avatar_url
      : `${new URL(homeAppUrl).origin}${user.avatar_url.startsWith("/") ? "" : "/"}${user.avatar_url}`
    : null;
  const token = await signAssertion(db, {
    iss: homeHost,
    aud: request.aud,
    sub: user.id,
    username: user.username,
    displayName: user.display_name || user.username,
    avatarUrl,
    state: request.state,
  });
  if (request.serverId) {
    await db
      .prepare(
        `INSERT INTO federation_remote_servers (user_id, instance, server_id, name, icon_url, app_url, added_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(user_id, instance, server_id) DO UPDATE SET name = excluded.name, icon_url = excluded.icon_url, app_url = excluded.app_url`,
      )
      .bind(user.id, request.aud, request.serverId, request.serverName, request.serverIcon, request.appUrl, Date.now())
      .run();
  }
  const back = new URLSearchParams({ state: request.state, assertion: token });
  return `${request.returnUrl}?${back}`;
}

export interface RemoteServer {
  instance: string;
  serverId: string;
  name: string;
  iconUrl: string | null;
  /** Opens the server in its own Hoffle. */
  url: string;
}

export async function listRemoteServers(db: D1Database, userId: string): Promise<RemoteServer[]> {
  await ensureFederationTables(db);
  const { results } = await db
    .prepare("SELECT instance, server_id, name, icon_url, app_url FROM federation_remote_servers WHERE user_id = ? ORDER BY added_at")
    .bind(userId)
    .all<{ instance: string; server_id: string; name: string; icon_url: string | null; app_url: string }>();
  return (results ?? []).map((row) => ({
    instance: row.instance,
    serverId: row.server_id,
    name: row.name,
    iconUrl: row.icon_url,
    url: `${row.app_url}/?server=${encodeURIComponent(row.server_id)}`,
  }));
}

export async function forgetRemoteServer(db: D1Database, userId: string, instance: string, serverId: string): Promise<void> {
  await ensureFederationTables(db);
  await db.prepare("DELETE FROM federation_remote_servers WHERE user_id = ? AND instance = ? AND server_id = ?").bind(userId, instance, serverId).run();
}

/* ─── Bits ────────────────────────────────────────────────────────────── */

function randomToken(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(24));
  return btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** One line of plain text: no control characters, trimmed, capped. */
function cleanText(value: string, max: number): string {
  // eslint-disable-next-line no-control-regex
  return value.replace(/[\u0000-\u001f\u007f‪-‮⁦-⁩]/g, "").trim().slice(0, max);
}
