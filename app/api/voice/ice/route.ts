import { currentUser, unauthorized } from "@/lib/auth";
import { cloudflareIceServers } from "@/lib/cloudflare-turn";
import { turnKeys } from "@/lib/setup-assistant";
import { bindings } from "@/lib/storage";
import { withTurnLogins } from "@/lib/turn-login";

export const dynamic = "force-dynamic";

const DEFAULT_ICE = [
  { urls: "stun:stun.l.google.com:19302" },
  { urls: "stun:stun.cloudflare.com:3478" },
];

/**
 * ICE servers for voice.
 *
 * Without a TURN server, two people behind carrier-grade NAT negotiate happily
 * and then sit there with black video and silence, because nothing can carry
 * the media. So this reports which configuration it actually used: a silent
 * fallback to plain STUN looks identical to a working setup until someone
 * cannot hear anyone.
 *
 * In order: HUDDLE_ICE_SERVERS (your own coturn, with logins minted from
 * HUDDLE_TURN_SECRET), plus Cloudflare's relay when CLOUDFLARE_TURN_KEY_ID and
 * CLOUDFLARE_TURN_API_TOKEN are set, else public STUN only.
 */
export async function GET(request: Request) {
  const user = await currentUser(request);
  const recorder = Boolean(
    bindings().RECORDER_SERVICE_TOKEN &&
      request.headers.get("authorization") ===
        `Bearer ${bindings().RECORDER_SERVICE_TOKEN}`,
  );
  if (!user && !recorder) return unauthorized();

  const notes: string[] = [];
  let servers: RTCIceServer[] = [];
  let expiresAt: number | undefined;

  const configured = bindings().HUDDLE_ICE_SERVERS?.trim();
  if (configured) {
    try {
      const parsed = JSON.parse(configured);
      if (Array.isArray(parsed) && parsed.length) {
        const minted = await withTurnLogins(parsed, bindings().HUDDLE_TURN_SECRET?.trim(), user ? user.id : "recorder");
        servers = minted.iceServers;
        expiresAt = minted.expiresAt;
      } else {
        notes.push("HUDDLE_ICE_SERVERS parsed but was not a non-empty array.");
      }
    } catch (error) {
      console.error("HUDDLE_ICE_SERVERS is not valid JSON", error);
      notes.push(
        `HUDDLE_ICE_SERVERS is set but is not valid JSON (${configured.length} characters, starts with ${JSON.stringify(configured.slice(0, 12))}).`,
      );
    }
  }

  // From .env, or saved on the Finish setting up page.
  const keys = await turnKeys(bindings().DB);
  let cloudflare = false;
  if (keys) {
    const relay = await cloudflareIceServers(keys.keyId, keys.apiToken);
    if ("error" in relay) {
      console.error(`Cloudflare TURN: ${relay.error}`);
      notes.push(relay.error);
    } else {
      servers = [...servers, ...relay.iceServers];
      expiresAt = expiresAt ? Math.min(expiresAt, relay.expiresAt) : relay.expiresAt;
      cloudflare = true;
    }
  }

  if (!servers.length) {
    return Response.json({
      iceServers: DEFAULT_ICE,
      source: "default",
      note:
        notes.join(" ") ||
        "No TURN relay is set up, so anyone behind a strict network will connect but hear nothing. The easy fix is Cloudflare's free relay: docs/self-hosting.md#voice-for-everyone-free-relay.",
    });
  }
  return Response.json({
    iceServers: servers,
    source: cloudflare && !configured ? "cloudflare" : "configured",
    ...(expiresAt ? { expiresAt } : {}),
    ...(notes.length ? { note: notes.join(" ") } : {}),
  });
}
