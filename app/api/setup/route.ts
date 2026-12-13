import { currentUser, isInstanceAdmin, unauthorized } from "@/lib/auth";
import { getFederationSettings } from "@/lib/federation";
import { hostOf, serverAllowsRemote } from "@/lib/federation-join";
import { appBaseUrl } from "@/lib/oauth";
import { publicOrigin } from "@/lib/public-origin";
import { ensureSchema } from "@/lib/schema";
import { agentStatus, clearTurnKeys, saveTurnKeys, setTunnel, turnKeys } from "@/lib/setup-assistant";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/** "Finish setting up" (lib/setup-assistant.ts): instance admins only. */
async function admin(request: Request) {
  const db = bindings().DB;
  if (!db) return { error: Response.json({ error: "Storage is not connected." }, { status: 503 }) };
  const user = await currentUser(request);
  if (!user) return { error: unauthorized() };
  if (!isInstanceAdmin(user)) return { error: Response.json({ error: "Only the owner or an instance admin can do this." }, { status: 403 }) };
  await ensureSchema(db);
  return { db, user };
}

export async function GET(request: Request) {
  const ctx = await admin(request);
  if ("error" in ctx) return ctx.error;
  const origin = publicOrigin(request);
  const hostname = new URL(origin).hostname;
  // The server the owner most likely wants to invite friends to: their oldest one.
  const server = await ctx.db
    .prepare("SELECT id, name FROM servers WHERE created_by = ? ORDER BY created_at ASC LIMIT 1")
    .bind(ctx.user.id)
    .first<{ id: string; name: string }>();
  const [agent, relay, federation] = await Promise.all([agentStatus(), turnKeys(ctx.db), getFederationSettings(ctx.db)]);
  return Response.json({
    origin,
    https: origin.startsWith("https://"),
    local: hostname === "localhost" || hostname === "127.0.0.1" || /^(10|192\.168|172\.(1[6-9]|2\d|3[01]))\./.test(hostname),
    publicUrl: bindings().PUBLIC_URL?.trim() || null,
    agent,
    relay: relay?.source ?? null,
    federation,
    host: hostOf(appBaseUrl(request)),
    server: server ? { ...server, allowRemote: await serverAllowsRemote(ctx.db, server.id) } : null,
  });
}

export async function POST(request: Request) {
  const ctx = await admin(request);
  if ("error" in ctx) return ctx.error;
  const origin = request.headers.get("origin");
  if (origin && origin !== publicOrigin(request) && origin !== new URL(request.url).origin) {
    return Response.json({ error: "Not allowed from there." }, { status: 403 });
  }
  const body = (await request.json().catch(() => ({}))) as Record<string, unknown>;
  if (body.action === "tunnel") {
    const mode = body.mode;
    if (mode !== "off" && mode !== "quick" && mode !== "token") return Response.json({ error: "Unknown tunnel mode." }, { status: 400 });
    const result = await setTunnel(mode, typeof body.token === "string" ? body.token : undefined);
    if ("error" in result) return Response.json(result, { status: 400 });
    return Response.json({ agent: result });
  }
  if (body.action === "relay") {
    const result = await saveTurnKeys(ctx.db, { keyId: String(body.keyId ?? ""), apiToken: String(body.apiToken ?? "") });
    if ("error" in result) return Response.json(result, { status: 400 });
    return Response.json(result);
  }
  if (body.action === "relay-clear") {
    await clearTurnKeys(ctx.db);
    return Response.json({ ok: true });
  }
  return Response.json({ error: "Unknown action." }, { status: 400 });
}
