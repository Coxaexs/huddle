/**
 * The "Finish setting up" page (app/finish-setup, also Admin → Setup): what a
 * fresh self-hosted Hoffle still needs, and buttons that do it.
 *
 * - Going online: asks the setup agent inside the Docker image
 *   (scripts/setup-agent.mjs) to run a Cloudflare quick tunnel or the owner's
 *   Cloudflare Tunnel. Outside Docker (hoffle.online, dev copies) there is no
 *   agent and the page says how to do it by hand instead.
 * - Voice relay: Cloudflare TURN keys pasted on the page are checked against
 *   Cloudflare first, then kept in `meta`; keys in .env still win.
 * - Federation: the same settings as Admin → Federation (lib/federation.ts).
 */
import type { D1Database } from "@cloudflare/workers-types";
import { cloudflareIceServers } from "./cloudflare-turn";
import { bindings } from "./storage";

const AGENT_URL = "http://127.0.0.1:8739";
const TURN_KEY = "cloudflare_turn";

export interface AgentStatus {
  available: boolean;
  mode: "off" | "quick" | "token";
  running: boolean;
  url: string | null;
  log: string[];
}

function agentToken(): string | null {
  const token = (bindings() as unknown as Record<string, unknown>).SETUP_AGENT_TOKEN;
  return typeof token === "string" && token ? token : null;
}

/** The agent's status, or null when this Hoffle has none (not the Docker image). */
export async function agentStatus(fetcher: typeof fetch = fetch): Promise<AgentStatus | null> {
  const token = agentToken();
  if (!token) return null;
  try {
    const res = await fetcher(`${AGENT_URL}/status`, { headers: { "x-setup-token": token }, signal: AbortSignal.timeout(3000) });
    return res.ok ? ((await res.json()) as AgentStatus) : null;
  } catch {
    return null;
  }
}

export async function setTunnel(
  mode: "off" | "quick" | "token",
  tunnelToken: string | undefined,
  fetcher: typeof fetch = fetch,
): Promise<AgentStatus | { error: string }> {
  const token = agentToken();
  if (!token) return { error: "This Hoffle can't start a tunnel by itself (it isn't running from the Docker image)." };
  try {
    const res = await fetcher(`${AGENT_URL}/tunnel`, {
      method: "POST",
      headers: { "x-setup-token": token, "content-type": "application/json" },
      body: JSON.stringify({ mode, ...(tunnelToken ? { token: tunnelToken } : {}) }),
      signal: AbortSignal.timeout(5000),
    });
    const data = (await res.json().catch(() => ({}))) as AgentStatus & { error?: string };
    return res.ok ? data : { error: data.error || "The setup agent said no." };
  } catch {
    return { error: "Couldn't reach the setup agent inside the container. Restart Hoffle and try again." };
  }
}

/* ─── Voice relay keys ────────────────────────────────────────────────── */

export interface TurnKeys {
  keyId: string;
  apiToken: string;
}

/** Relay keys: .env first, else the ones saved from the setup page. */
export async function turnKeys(db: D1Database | undefined): Promise<(TurnKeys & { source: "env" | "saved" }) | null> {
  const keyId = bindings().CLOUDFLARE_TURN_KEY_ID?.trim();
  const apiToken = bindings().CLOUDFLARE_TURN_API_TOKEN?.trim();
  if (keyId && apiToken) return { keyId, apiToken, source: "env" };
  if (!db) return null;
  const row = await db.prepare("SELECT value FROM meta WHERE key = ?").bind(TURN_KEY).first<{ value: string }>().catch(() => null);
  if (!row) return null;
  try {
    const saved = JSON.parse(row.value) as Partial<TurnKeys>;
    return saved.keyId && saved.apiToken ? { keyId: saved.keyId, apiToken: saved.apiToken, source: "saved" } : null;
  } catch {
    return null;
  }
}

/** Checks the keys with Cloudflare, and only keeps them if they work. */
export async function saveTurnKeys(db: D1Database, keys: TurnKeys, fetcher: typeof fetch = fetch): Promise<{ ok: true } | { error: string }> {
  const keyId = keys.keyId.trim();
  const apiToken = keys.apiToken.trim();
  if (!keyId || !apiToken) return { error: "Paste both the Turn Token ID and the API Token." };
  const test = await cloudflareIceServers(keyId, apiToken, { fetcher });
  if ("error" in test) return test;
  await db
    .prepare("INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
    .bind(TURN_KEY, JSON.stringify({ keyId, apiToken }))
    .run();
  return { ok: true };
}

export async function clearTurnKeys(db: D1Database): Promise<void> {
  await db.prepare("DELETE FROM meta WHERE key = ?").bind(TURN_KEY).run();
}
