import { beforeEach, describe, expect, it, vi } from "vitest";
import { generateIdentityKeyPair } from "@/lib/e2ee";

vi.mock("cloudflare:workers", () => ({ env: {} }));
vi.mock("@/lib/schema", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/schema")>();
  return { ...actual, ensureSchema: vi.fn(async () => {}) };
});

interface KeyRecord {
  id: string;
  user_id: string;
  public_key: string;
  fingerprint: string;
  device_label: string;
  created_at: string;
  last_seen_at: string;
}

const keysTable = new Map<string, KeyRecord>();
const dmMembers = new Map<string, string[]>();
let activeUserId: string | null = "alice";

const fakeDb = {
  prepare(sql: string) {
    return {
      bind(...args: unknown[]) {
        return {
          async first<T>() {
            if (sql.includes("FROM dm_members WHERE channel_id = ? AND user_id = ?")) {
              const members = dmMembers.get(String(args[0])) || [];
              return (members.includes(String(args[1])) ? { ok: 1 } : null) as T;
            }
            if (sql.includes("SELECT user_id FROM user_e2ee_keys WHERE id = ?")) {
              const row = keysTable.get(String(args[0]));
              return (row ? { user_id: row.user_id } : null) as T;
            }
            return null as T;
          },
          async all<T>() {
            if (sql.includes("SELECT user_id FROM dm_members WHERE channel_id = ?")) {
              const members = dmMembers.get(String(args[0])) || [];
              return { results: members.map((user_id) => ({ user_id })) as T[] };
            }
            if (sql.includes("FROM user_e2ee_keys") && sql.includes("WHERE user_id = ?")) {
              const userId = String(args[0]);
              const rows = [...keysTable.values()].filter((r) => r.user_id === userId);
              if (sql.includes("OFFSET")) {
                const offset = Number(args[1]) || 0;
                return { results: rows.slice(offset) as T[] };
              }
              return { results: rows as T[] };
            }
            if (sql.includes("FROM user_e2ee_keys") && sql.includes("WHERE user_id IN")) {
              const wanted = new Set(args.map(String));
              const rows = [...keysTable.values()].filter((r) => wanted.has(r.user_id));
              return { results: rows as T[] };
            }
            return { results: [] as T[] };
          },
          async run() {
            if (sql.includes("INSERT INTO user_e2ee_keys")) {
              const [id, user_id, public_key, fingerprint, device_label, created_at, last_seen_at] =
                args.map(String);
              keysTable.set(id, {
                id,
                user_id,
                public_key,
                fingerprint,
                device_label,
                created_at,
                last_seen_at,
              });
              return { success: true, meta: { changes: 1 } };
            }
            if (sql.includes("UPDATE user_e2ee_keys")) {
              const [public_key, fingerprint, device_label, last_seen_at, id, user_id] =
                args.map(String);
              const existing = keysTable.get(id);
              if (existing && existing.user_id === user_id) {
                keysTable.set(id, {
                  ...existing,
                  public_key,
                  fingerprint,
                  device_label,
                  last_seen_at,
                });
                return { success: true, meta: { changes: 1 } };
              }
              return { success: true, meta: { changes: 0 } };
            }
            if (sql.includes("DELETE FROM user_e2ee_keys")) {
              const [id, user_id] = args.map(String);
              const existing = keysTable.get(id);
              if (existing && existing.user_id === user_id) {
                keysTable.delete(id);
                return { success: true, meta: { changes: 1 } };
              }
              return { success: true, meta: { changes: 0 } };
            }
            return { success: true, meta: { changes: 0 } };
          },
        };
      },
    };
  },
  async batch(stmts: Array<{ run: () => Promise<unknown> }>) {
    for (const s of stmts) await s.run();
  },
};

vi.mock("@/lib/storage", () => ({ bindings: () => ({ DB: fakeDb }) }));
vi.mock("@/lib/auth", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/auth")>();
  return {
    ...actual,
    currentUser: vi.fn(async () =>
      activeUserId ? ({ id: activeUserId, username: activeUserId } as never) : null,
    ),
  };
});

import { DELETE, GET, POST } from "@/app/api/e2ee/keys/route";

describe("/api/e2ee/keys", () => {
  beforeEach(() => {
    keysTable.clear();
    dmMembers.clear();
    dmMembers.set("dm-1", ["alice", "bob"]);
    activeUserId = "alice";
  });

  it("registers a public key and rejects private key material", async () => {
    const alice = await generateIdentityKeyPair();

    // Reject if private JWK (`d`) is accidentally sent
    const badRes = await POST(
      new Request("https://hoffle.test/api/e2ee/keys", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ keyId: alice.keyId, publicKey: alice.privateKey }),
      }),
    );
    expect(badRes.status).toBe(400);

    // Accept valid public JWK
    const okRes = await POST(
      new Request("https://hoffle.test/api/e2ee/keys", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          keyId: alice.keyId,
          publicKey: alice.publicKey,
          deviceLabel: "Firefox",
        }),
      }),
    );
    expect(okRes.status).toBe(200);
    const data = (await okRes.json()) as { ok: boolean; keyId: string; fingerprint: string };
    expect(data.ok).toBe(true);
    expect(data.fingerprint).toBe(alice.fingerprint);
  });

  it("returns participant keys only to DM members", async () => {
    const alice = await generateIdentityKeyPair();
    const bob = await generateIdentityKeyPair();

    activeUserId = "alice";
    await POST(
      new Request("https://hoffle.test/api/e2ee/keys", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ keyId: alice.keyId, publicKey: alice.publicKey }),
      }),
    );
    activeUserId = "bob";
    await POST(
      new Request("https://hoffle.test/api/e2ee/keys", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ keyId: bob.keyId, publicKey: bob.publicKey }),
      }),
    );

    // Non-member Eve is denied
    activeUserId = "eve";
    const denied = await GET(new Request("https://hoffle.test/api/e2ee/keys?channelId=dm-1"));
    expect(denied.status).toBe(403);

    // Member Alice gets both Alice's and Bob's public keys
    activeUserId = "alice";
    const allowed = await GET(new Request("https://hoffle.test/api/e2ee/keys?channelId=dm-1"));
    expect(allowed.status).toBe(200);
    const payload = (await allowed.json()) as {
      channelId: string;
      members: Array<{ userId: string; keys: Array<{ id: string }> }>;
    };
    expect(payload.members).toHaveLength(2);
    expect(payload.members.find((m) => m.userId === "alice")?.keys[0].id).toBe(alice.keyId);
    expect(payload.members.find((m) => m.userId === "bob")?.keys[0].id).toBe(bob.keyId);
  });

  it("allows revoking only your own device key", async () => {
    const alice = await generateIdentityKeyPair();
    activeUserId = "alice";
    await POST(
      new Request("https://hoffle.test/api/e2ee/keys", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ keyId: alice.keyId, publicKey: alice.publicKey }),
      }),
    );

    // Bob cannot delete Alice's key
    activeUserId = "bob";
    const bobDel = await DELETE(
      new Request(`https://hoffle.test/api/e2ee/keys?keyId=${encodeURIComponent(alice.keyId)}`),
    );
    expect((await bobDel.json()) as { deleted: boolean }).toEqual({ ok: true, deleted: false });
    expect(keysTable.has(alice.keyId)).toBe(true);

    // Alice can delete her own key
    activeUserId = "alice";
    const aliceDel = await DELETE(
      new Request(`https://hoffle.test/api/e2ee/keys?keyId=${encodeURIComponent(alice.keyId)}`),
    );
    expect((await aliceDel.json()) as { deleted: boolean }).toEqual({ ok: true, deleted: true });
    expect(keysTable.has(alice.keyId)).toBe(false);
  });
});
