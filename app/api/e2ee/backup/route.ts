import { currentUser, unauthorized } from "@/lib/auth";
import { isValidEncryptedBackup, type EncryptedKeyBackup } from "@/lib/e2ee";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

interface BackupRow {
  user_id: string;
  key_id: string;
  encrypted_backup: string;
  updated_at: string;
}

/**
 * Returns the signed-in user's zero-knowledge encrypted key backup, if one exists.
 * The server only ever stores and returns opaque ciphertext encrypted client-side.
 */
export async function GET(request: Request) {
  const db = bindings().DB;
  if (!db) {
    return Response.json({ error: "Storage is not connected." }, { status: 503 });
  }
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const row = await db
    .prepare(
      "SELECT user_id, key_id, encrypted_backup, updated_at FROM user_e2ee_backups WHERE user_id = ?",
    )
    .bind(user.id)
    .first<BackupRow>();

  if (!row) {
    return Response.json({ hasBackup: false });
  }

  let backup: EncryptedKeyBackup | null = null;
  try {
    const parsed = JSON.parse(row.encrypted_backup) as unknown;
    if (isValidEncryptedBackup(parsed)) backup = parsed;
  } catch {
    backup = null;
  }

  if (!backup) {
    return Response.json({ hasBackup: false });
  }

  return Response.json({
    hasBackup: true,
    keyId: row.key_id,
    backup,
    updatedAt: row.updated_at,
  });
}

/** Saves or updates the signed-in user's client-encrypted key backup. */
export async function POST(request: Request) {
  const db = bindings().DB;
  if (!db) {
    return Response.json({ error: "Storage is not connected." }, { status: 503 });
  }
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const body = (await request.json().catch(() => ({}))) as {
    keyId?: unknown;
    backup?: unknown;
  };
  const keyId = typeof body.keyId === "string" ? body.keyId.trim().slice(0, 64) : "";
  if (!keyId || !/^[a-zA-Z0-9_-]{8,64}$/.test(keyId)) {
    return Response.json({ error: "Invalid keyId." }, { status: 400 });
  }
  if (!isValidEncryptedBackup(body.backup)) {
    return Response.json({ error: "Invalid encrypted backup payload." }, { status: 400 });
  }

  const now = new Date().toISOString();
  await db
    .prepare(
      `INSERT INTO user_e2ee_backups (user_id, key_id, encrypted_backup, updated_at)
       VALUES (?, ?, ?, ?)
       ON CONFLICT(user_id) DO UPDATE SET
         key_id = excluded.key_id,
         encrypted_backup = excluded.encrypted_backup,
         updated_at = excluded.updated_at`,
    )
    .bind(user.id, keyId, JSON.stringify(body.backup), now)
    .run();

  return Response.json({ ok: true, keyId, updatedAt: now });
}

/** Deletes the signed-in user's encrypted key backup from the server. */
export async function DELETE(request: Request) {
  const db = bindings().DB;
  if (!db) {
    return Response.json({ error: "Storage is not connected." }, { status: 503 });
  }
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  await db
    .prepare("DELETE FROM user_e2ee_backups WHERE user_id = ?")
    .bind(user.id)
    .run();

  return Response.json({ ok: true });
}
