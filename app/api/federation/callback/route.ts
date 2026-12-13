import { createSession, sessionResponseHeaders, touchUser } from "@/lib/auth";
import { finishRemoteJoin } from "@/lib/federation-join";
import { appBaseUrl } from "@/lib/oauth";
import { checkMemoryRateLimit, clientIp } from "@/lib/rate-limit";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/**
 * Back from someone's home Hoffle with a signed "yes, that's them". Signs them
 * in here (making their account the first time) and hands the invite to the
 * app, which joins the server the usual way: bans, raid lockdown and the
 * server's "people from other Hoffles" switch all apply.
 */
export async function GET(request: Request) {
  const base = appBaseUrl(request);
  const url = new URL(request.url);
  const db = bindings().DB;
  if (!db) return Response.redirect(`${base}/`, 302);
  await ensureSchema(db);
  const limited = !checkMemoryRateLimit({ action: "federation-callback", limit: 30, windowSeconds: 600 }, clientIp(request)).allowed;
  if (limited) return Response.redirect(`${base}/`, 302);
  const result = await finishRemoteJoin(db, {
    state: url.searchParams.get("state") || "",
    assertion: url.searchParams.get("assertion") || "",
    appUrl: base,
  });
  if (result.kind === "error") {
    const where = result.inviteCode ? `${base}/i/${encodeURIComponent(result.inviteCode)}` : `${base}/`;
    return Response.redirect(`${where}?federationError=${encodeURIComponent(result.message)}`, 302);
  }
  await touchUser(db, result.user.id);
  const token = await createSession(db, result.user.id, request);
  const headers = new Headers(await sessionResponseHeaders(db, request, result.user.id, token));
  headers.set("Location", result.inviteCode ? `${base}/?invite=${encodeURIComponent(result.inviteCode)}` : `${base}/`);
  return new Response(null, { status: 302, headers });
}
