import { currentUser, unauthorized } from "@/lib/auth";
import { forgetRemoteServer, listRemoteServers } from "@/lib/federation-join";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/** Servers on other Hoffles that you joined with this account, for the server rail. */
export async function GET(request: Request) {
  const db = bindings().DB;
  if (!db) return Response.json({ servers: [] });
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);
  return Response.json({ servers: await listRemoteServers(db, user.id) });
}

/** Take one off your rail (it doesn't leave the server over there). */
export async function DELETE(request: Request) {
  const db = bindings().DB;
  if (!db) return Response.json({ ok: true });
  const user = await currentUser(request);
  if (!user) return unauthorized();
  const url = new URL(request.url);
  await forgetRemoteServer(db, user.id, url.searchParams.get("instance") || "", url.searchParams.get("server") || "");
  return Response.json({ ok: true });
}
