import { currentUser, memberFromRow, unauthorized, userColumns, type MemberRow } from "@/lib/auth";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/**
 * One person's public profile by exact username, for profile cards opened from
 * an @mention of someone the viewer shares no server with (a DM, for example).
 * Same fields a server member list shows; nothing private.
 */
export async function GET(
  request: Request,
  context: { params: Promise<{ username: string }> },
) {
  const db = bindings().DB;
  if (!db) return Response.json({ error: "Message storage is not connected." }, { status: 503 });
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const { username } = await context.params;
  const lower = decodeURIComponent(username || "").trim().toLowerCase();
  if (!lower || lower.length > 64) return Response.json({ error: "Not found." }, { status: 404 });

  const row = await db
    .prepare(`SELECT ${userColumns()} FROM users WHERE username_lower = ? AND suspended_at IS NULL`)
    .bind(lower)
    .first<MemberRow>();
  if (!row) return Response.json({ error: "Not found." }, { status: 404 });

  return Response.json({ member: memberFromRow(row, user.id) });
}
