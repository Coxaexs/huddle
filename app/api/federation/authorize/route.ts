import { currentUser, unauthorized } from "@/lib/auth";
import { hostOf, isFederatedUser, mayVouchFor, parseAuthorizeRequest, vouch } from "@/lib/federation-join";
import { appBaseUrl } from "@/lib/oauth";
import { limitUser } from "@/lib/rate-limit";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/**
 * The home side of a remote join (docs/federation.md). The consent screen
 * (/federation/authorize) GETs what is being asked, and POSTs when the person
 * says yes; the answer is where to send the browser, with a signed assertion.
 */
async function setup(request: Request) {
  const db = bindings().DB;
  if (!db) return { error: Response.json({ error: "Storage is not connected." }, { status: 503 }) };
  const user = await currentUser(request);
  if (!user) return { error: unauthorized() };
  await ensureSchema(db);
  // A visitor from elsewhere can't vouch onwards: only home accounts can.
  if (isFederatedUser(user)) {
    return { error: Response.json({ error: "This account lives on another Hoffle. Sign in to your own Hoffle there instead." }, { status: 403 }) };
  }
  return { db, user };
}

export async function GET(request: Request) {
  const ctx = await setup(request);
  if ("error" in ctx) return ctx.error;
  const ask = parseAuthorizeRequest(new URL(request.url).searchParams);
  if (!ask) return Response.json({ error: "This sign-in link is broken. Go back and try again." }, { status: 400 });
  const allowed = await mayVouchFor(ctx.db, ask.aud);
  return Response.json({
    aud: ask.aud,
    serverName: ask.serverName,
    serverIcon: ask.serverIcon,
    allowed,
    home: hostOf(appBaseUrl(request)),
    user: { username: ctx.user.username, displayName: ctx.user.display_name, avatarUrl: ctx.user.avatar_url || null },
  });
}

export async function POST(request: Request) {
  const ctx = await setup(request);
  if ("error" in ctx) return ctx.error;
  // Only this site's own consent screen may ask for a signature.
  const origin = request.headers.get("origin");
  if (origin && origin !== new URL(appBaseUrl(request)).origin) {
    return Response.json({ error: "Not allowed from there." }, { status: 403 });
  }
  const limited = await limitUser(ctx.db, { action: "federation-vouch", limit: 30, windowSeconds: 3600 }, ctx.user.id);
  if (limited) return limited;
  const body = (await request.json().catch(() => ({}))) as Record<string, unknown>;
  const ask = parseAuthorizeRequest(body);
  if (!ask) return Response.json({ error: "This sign-in link is broken. Go back and try again." }, { status: 400 });
  if (!(await mayVouchFor(ctx.db, ask.aud))) {
    return Response.json({ error: `This Hoffle doesn't vouch for its people at ${ask.aud}. Ask your admin to allow it.` }, { status: 403 });
  }
  const homeAppUrl = appBaseUrl(request);
  const homeHost = hostOf(homeAppUrl);
  if (!homeHost) return Response.json({ error: "This Hoffle doesn't know its own address (PUBLIC_URL)." }, { status: 500 });
  const redirect = await vouch(ctx.db, ctx.user, ask, { homeHost, homeAppUrl });
  return Response.json({ redirect });
}
