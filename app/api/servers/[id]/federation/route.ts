import { currentUser, unauthorized } from "@/lib/auth";
import { recordAudit } from "@/lib/audit";
import { getFederationSettings } from "@/lib/federation";
import { serverAllowsRemote, setServerAllowsRemote } from "@/lib/federation-join";
import { can, Permission } from "@/lib/permissions";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

type Context = { params: Promise<{ id: string }> };

/** Server Settings: "Let people from other Hoffles join". Off unless the owner turns it on. */
async function setup(request: Request, context: Context) {
  const db = bindings().DB;
  if (!db) return { error: Response.json({ error: "Storage is not connected." }, { status: 503 }) };
  const user = await currentUser(request);
  if (!user) return { error: unauthorized() };
  await ensureSchema(db);
  const { id } = await context.params;
  const server = await db.prepare("SELECT id, created_by FROM servers WHERE id = ?").bind(id).first<{ id: string; created_by: string | null }>();
  if (!server) return { error: Response.json({ error: "That server is gone." }, { status: 404 }) };
  const manager = server.created_by === user.id || (await can(db, user.id, server.id, Permission.MANAGE_SERVER));
  if (!manager) return { error: Response.json({ error: "Only people who manage the server can change this." }, { status: 403 }) };
  return { db, user, server };
}

export async function GET(request: Request, context: Context) {
  const ctx = await setup(request, context);
  if ("error" in ctx) return ctx.error;
  const settings = await getFederationSettings(ctx.db);
  return Response.json({ instanceMode: settings.mode, allowRemote: await serverAllowsRemote(ctx.db, ctx.server.id) });
}

export async function PUT(request: Request, context: Context) {
  const ctx = await setup(request, context);
  if ("error" in ctx) return ctx.error;
  const body = (await request.json().catch(() => ({}))) as { allowRemote?: unknown };
  const allow = body.allowRemote === true;
  await setServerAllowsRemote(ctx.db, ctx.server.id, allow);
  await recordAudit(ctx.db, {
    serverId: ctx.server.id,
    actor: ctx.user,
    action: "server.update",
    detail: allow ? "Let people from other Hoffles join" : "Stopped people from other Hoffles joining",
  });
  return Response.json({ allowRemote: allow });
}
