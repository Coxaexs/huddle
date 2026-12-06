import { startRemoteJoin } from "@/lib/federation-join";
import { appBaseUrl } from "@/lib/oauth";
import { checkMemoryRateLimit, clientIp } from "@/lib/rate-limit";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/**
 * The invite page's "Join with your Hoffle account" form: ?home=chat.hoffle.online&invite=CODE.
 * Sends the browser to the home instance's consent screen, or back to the
 * invite with the reason it can't.
 */
export async function GET(request: Request) {
  const base = appBaseUrl(request);
  const url = new URL(request.url);
  const invite = (url.searchParams.get("invite") || "").trim().toUpperCase().slice(0, 64);
  // Errors go back where the person came from: the invite page, or the sign-in screen.
  const back = (message: string) =>
    Response.redirect(`${base}${invite ? `/i/${encodeURIComponent(invite)}` : "/"}?federationError=${encodeURIComponent(message)}`, 303);
  const db = bindings().DB;
  if (!db) return back("Something went wrong. Try again.");
  await ensureSchema(db);
  const limited = !checkMemoryRateLimit({ action: "federation-start", limit: 20, windowSeconds: 600 }, clientIp(request)).allowed;
  if (limited) return back("Too many tries. Wait a few minutes.");
  const result = await startRemoteJoin(db, { homeInput: url.searchParams.get("home") || "", inviteCode: invite || null, appUrl: base });
  if ("error" in result) return back(result.error);
  return Response.redirect(result.redirect, 303);
}
