import { currentUser, unauthorized } from "@/lib/auth";
import { channelAudience, isDmMember } from "@/lib/dms";
import {
  computeKeyFingerprint,
  isValidPublicJwk,
  sanitizePublicJwk,
  type E2eePublicJwk,
} from "@/lib/e2ee";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/** Maximum active device keys stored per user (oldest pruned automatically). */
const MAX_KEYS_PER_USER = 20;

interface KeyRow {
  id: string;
  user_id: string;
  public_key: string;
  fingerprint: string;
  device_label: string;
  created_at: string;
  last_seen_at: string;
}

export interface PublicDeviceKey {
  id: string;
  publicKey: E2eePublicJwk;
  fingerprint: string;
  deviceLabel: string;
  createdAt: string;
}

function parseKeyRow(row: KeyRow): PublicDeviceKey | null {
  try {
    const parsed = JSON.parse(row.public_key) as unknown;
    if (!isValidPublicJwk(parsed)) return null;
    return {
      id: row.id,
      publicKey: sanitizePublicJwk(parsed),
      fingerprint: row.fingerprint,
      deviceLabel: row.device_label || "",
      createdAt: row.created_at,
    };
  } catch {
    return null;
  }
}

/**
 * Fetches E2EE public device keys for a DM channel's participants (or the caller's own keys).
 *   - `GET /api/e2ee/keys?channelId=<dmChannelId>` -> `{ channelId, members: [{ userId, keys }] }`
 *   - `GET /api/e2ee/keys` -> `{ keys }` (the signed-in user's own registered devices)
 */
export async function GET(request: Request) {
  const db = bindings().DB;
  if (!db) {
    return Response.json({ error: "Storage is not connected." }, { status: 503 });
  }
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const channelId = new URL(request.url).searchParams.get("channelId")?.trim().slice(0, 64);

  if (!channelId) {
    const rows = await db
      .prepare(
        `SELECT id, user_id, public_key, fingerprint, device_label, created_at, last_seen_at
           FROM user_e2ee_keys
          WHERE user_id = ?
          ORDER BY last_seen_at DESC`,
      )
      .bind(user.id)
      .all<KeyRow>();
    const keys = (rows.results || [])
      .map(parseKeyRow)
      .filter((k): k is PublicDeviceKey => k !== null);
    return Response.json({ keys });
  }

  if (!(await isDmMember(db, channelId, user.id))) {
    return Response.json({ error: "You are not a member of that DM." }, { status: 403 });
  }

  const memberIds = (await channelAudience(db, channelId)) || [user.id];
  const placeholders = memberIds.map(() => "?").join(",");
  const rows = await db
    .prepare(
      `SELECT id, user_id, public_key, fingerprint, device_label, created_at, last_seen_at
         FROM user_e2ee_keys
        WHERE user_id IN (${placeholders})
        ORDER BY last_seen_at DESC`,
    )
    .bind(...memberIds)
    .all<KeyRow>();

  const byUser = new Map<string, PublicDeviceKey[]>();
  for (const memberId of memberIds) {
    byUser.set(memberId, []);
  }
  for (const row of rows.results || []) {
    const parsed = parseKeyRow(row);
    if (!parsed) continue;
    const list = byUser.get(row.user_id);
    if (list) list.push(parsed);
  }

  const members = memberIds.map((memberId) => ({
    userId: memberId,
    keys: byUser.get(memberId) || [],
  }));
  return Response.json({ channelId, members });
}

/**
 * Registers or refreshes the signed-in user's device public key.
 * Rejects any payload containing private key material (`d`).
 */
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
    publicKey?: unknown;
    deviceLabel?: unknown;
  };

  const keyId = typeof body.keyId === "string" ? body.keyId.trim().slice(0, 64) : "";
  if (!keyId || !/^[a-zA-Z0-9_-]{8,64}$/.test(keyId)) {
    return Response.json({ error: "Invalid keyId." }, { status: 400 });
  }
  if (!isValidPublicJwk(body.publicKey)) {
    return Response.json(
      { error: "Invalid public key. Must be a public ECDH P-256 JWK without private fields." },
      { status: 400 },
    );
  }

  const publicKey = sanitizePublicJwk(body.publicKey);
  const fingerprint = await computeKeyFingerprint(publicKey);
  const deviceLabel =
    typeof body.deviceLabel === "string" ? body.deviceLabel.trim().slice(0, 64) : "";
  const now = new Date().toISOString();

  // Prevent overwriting another user's keyId.
  const existing = await db
    .prepare("SELECT user_id FROM user_e2ee_keys WHERE id = ?")
    .bind(keyId)
    .first<{ user_id: string }>();
  if (existing && existing.user_id !== user.id) {
    return Response.json({ error: "Key ID is already registered to another user." }, { status: 409 });
  }

  if (existing) {
    await db
      .prepare(
        `UPDATE user_e2ee_keys
            SET public_key = ?, fingerprint = ?, device_label = ?, last_seen_at = ?
          WHERE id = ? AND user_id = ?`,
      )
      .bind(JSON.stringify(publicKey), fingerprint, deviceLabel, now, keyId, user.id)
      .run();
  } else {
    await db
      .prepare(
        `INSERT INTO user_e2ee_keys
           (id, user_id, public_key, fingerprint, device_label, created_at, last_seen_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)`,
      )
      .bind(keyId, user.id, JSON.stringify(publicKey), fingerprint, deviceLabel, now, now)
      .run();

    // Prune oldest devices beyond MAX_KEYS_PER_USER so DM envelopes stay compact.
    const stale = await db
      .prepare(
        `SELECT id FROM user_e2ee_keys
          WHERE user_id = ?
          ORDER BY last_seen_at DESC
          LIMIT -1 OFFSET ?`,
      )
      .bind(user.id, MAX_KEYS_PER_USER)
      .all<{ id: string }>();
    const staleIds = (stale.results || []).map((r) => r.id);
    if (staleIds.length) {
      await db.batch(
        staleIds.map((staleId) =>
          db
            .prepare("DELETE FROM user_e2ee_keys WHERE id = ? AND user_id = ?")
            .bind(staleId, user.id),
        ),
      );
    }
  }

  return Response.json({ ok: true, keyId, fingerprint });
}

/** Revokes one of the signed-in user's own device keys. */
export async function DELETE(request: Request) {
  const db = bindings().DB;
  if (!db) {
    return Response.json({ error: "Storage is not connected." }, { status: 503 });
  }
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const keyId = new URL(request.url).searchParams.get("keyId")?.trim().slice(0, 64) || "";
  if (!keyId) {
    return Response.json({ error: "Missing keyId." }, { status: 400 });
  }

  const res = await db
    .prepare("DELETE FROM user_e2ee_keys WHERE id = ? AND user_id = ?")
    .bind(keyId, user.id)
    .run();

  return Response.json({ ok: true, deleted: Boolean(res.meta.changes) });
}
