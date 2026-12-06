/**
 * Cloudflare's TURN relay, so voice connects through any network (mobile
 * data, campus Wi-Fi, carrier-grade NAT) without a self-hosted coturn or any
 * forwarded port. Free up to 1,000 GB a month; see docs/self-hosting.md#voice.
 *
 * Set CLOUDFLARE_TURN_KEY_ID and CLOUDFLARE_TURN_API_TOKEN (Cloudflare
 * dashboard → Realtime → TURN Server → Create). Each person who joins voice
 * gets their own short-lived login, minted here, so the API token never
 * reaches a browser.
 */

const API = "https://rtc.live.cloudflare.com/v1/turn/keys";
/** How long a minted login works. The app asks again on joining voice once it is close. */
export const CLOUDFLARE_TURN_TTL_S = 24 * 60 * 60;
const TIMEOUT_MS = 5000;

export interface CloudflareTurn {
  iceServers: RTCIceServer[];
  expiresAt: number;
}

function cleanServer(raw: unknown): RTCIceServer | null {
  if (!raw || typeof raw !== "object") return null;
  const entry = raw as { urls?: unknown; username?: unknown; credential?: unknown };
  const urls = (Array.isArray(entry.urls) ? entry.urls : [entry.urls]).filter(
    (url): url is string => typeof url === "string" && /^(stun|turns?):/i.test(url),
  );
  if (!urls.length) return null;
  return {
    urls,
    ...(typeof entry.username === "string" ? { username: entry.username } : {}),
    ...(typeof entry.credential === "string" ? { credential: entry.credential } : {}),
  };
}

/**
 * ICE servers with a fresh relay login from Cloudflare, or an error message
 * saying what went wrong (wrong key, wrong token, Cloudflare unreachable).
 */
export async function cloudflareIceServers(
  keyId: string,
  apiToken: string,
  { fetcher = fetch, now = Date.now() }: { fetcher?: typeof fetch; now?: number } = {},
): Promise<CloudflareTurn | { error: string }> {
  if (!/^[A-Za-z0-9_-]{8,128}$/.test(keyId)) return { error: "CLOUDFLARE_TURN_KEY_ID doesn't look like a TURN key id." };
  let response: Response;
  try {
    response = await fetcher(`${API}/${encodeURIComponent(keyId)}/credentials/generate-ice-servers`, {
      method: "POST",
      headers: { authorization: `Bearer ${apiToken}`, "content-type": "application/json" },
      body: JSON.stringify({ ttl: CLOUDFLARE_TURN_TTL_S }),
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch {
    return { error: "Couldn't reach Cloudflare's TURN service." };
  }
  if (response.status === 401 || response.status === 403 || response.status === 404) {
    return { error: "Cloudflare refused the TURN key: check CLOUDFLARE_TURN_KEY_ID and CLOUDFLARE_TURN_API_TOKEN." };
  }
  if (!response.ok) return { error: `Cloudflare's TURN service answered ${response.status}.` };
  const body = (await response.json().catch(() => null)) as { iceServers?: unknown } | null;
  const list = Array.isArray(body?.iceServers) ? body!.iceServers : body?.iceServers ? [body.iceServers] : [];
  const iceServers = list.map(cleanServer).filter((server): server is RTCIceServer => server !== null);
  if (!iceServers.some((server) => (Array.isArray(server.urls) ? server.urls : [server.urls]).some((url) => /^turns?:/i.test(url)))) {
    return { error: "Cloudflare's answer had no TURN server in it." };
  }
  return { iceServers, expiresAt: now + CLOUDFLARE_TURN_TTL_S * 1000 };
}
