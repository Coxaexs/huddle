import { currentUser, isInstanceAdmin, unauthorized } from "@/lib/auth";
import { federationDev, getFederationSettings, parseFederationSettings, setFederationSettings } from "@/lib/federation";
import { hostOf } from "@/lib/federation-join";
import { appBaseUrl } from "@/lib/oauth";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/** Instance admins: federation off / allowlist / open, and the allow and block lists. */
async function admin(request: Request) {
  const db = bindings().DB;
  if (!db) return { error: Response.json({ error: "Storage is not connected." }, { status: 503 }) };
  const user = await currentUser(request);
  if (!user) return { error: unauthorized() };
  if (!isInstanceAdmin(user)) return { error: Response.json({ error: "Only instance admins can change this." }, { status: 403 }) };
  await ensureSchema(db);
  return { db };
}

export async function GET(request: Request) {
  const ctx = await admin(request);
  if ("error" in ctx) return ctx.error;
  return Response.json({ settings: await getFederationSettings(ctx.db), host: hostOf(appBaseUrl(request)), dev: federationDev() });
}

export async function PUT(request: Request) {
  const ctx = await admin(request);
  if ("error" in ctx) return ctx.error;
  const body = await request.json().catch(() => ({}));
  const settings = await setFederationSettings(ctx.db, parseFederationSettings((body as { settings?: unknown }).settings ?? body));
  return Response.json({ settings });
}
