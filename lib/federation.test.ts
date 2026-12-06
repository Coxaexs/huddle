import { DatabaseSync } from "node:sqlite";
import { beforeEach, describe, expect, it } from "vitest";
import {
  clearFederationCaches,
  discoverInstance,
  fetchInstanceDocument,
  instanceDocument,
  normalizeInstanceHost,
  peerAllowed,
  setFederationSettings,
  signAssertion,
  verifyAssertion,
  type FederationSettings,
  type InstanceDocument,
} from "./federation";

/** Just the `meta` table, which is all federation keeps. */
function metaDb(): D1Database {
  const sqlite = new DatabaseSync(":memory:");
  sqlite.exec("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)");
  const statement = (query: string, values: Array<string | number | null> = []) => ({
    bind: (...args: Array<string | number | null>) => statement(query, args),
    async first<T>() {
      return (sqlite.prepare(query).get(...values) ?? null) as T;
    },
    async run() {
      sqlite.prepare(query).run(...values);
      return { success: true };
    },
  });
  return { prepare: (query: string) => statement(query) } as unknown as D1Database;
}

const OPEN: FederationSettings = { mode: "open", allow: [], block: [] };

describe("instance hosts", () => {
  it("keeps real hostnames and drops the rest", () => {
    expect(normalizeInstanceHost("https://Chat.Hoffle.online/i/abc")).toBe("chat.hoffle.online");
    expect(normalizeInstanceHost("hoffle.mycrew.net")).toBe("hoffle.mycrew.net");
    for (const bad of ["localhost", "http://chat.hoffle.online", "10.0.0.5", "[::1]", "router.local", "intranet", "a@b.com:x@evil.com", "x.internal"]) {
      expect(normalizeInstanceHost(bad)).toBeNull();
    }
  });

  it("only keeps a port when asked", () => {
    expect(normalizeInstanceHost("dev.example.com:3038")).toBeNull();
    expect(normalizeInstanceHost("dev.example.com:3038", { allowPort: true })).toBe("dev.example.com:3038");
  });

  it("follows the admin's mode, allow list and block list", () => {
    expect(peerAllowed({ mode: "off", allow: ["a.example"], block: [] }, "a.example")).toBe(false);
    expect(peerAllowed({ mode: "allowlist", allow: ["a.example"], block: [] }, "A.example")).toBe(true);
    expect(peerAllowed({ mode: "allowlist", allow: ["a.example"], block: [] }, "b.example")).toBe(false);
    expect(peerAllowed({ mode: "open", allow: [], block: ["b.example"] }, "b.example")).toBe(false);
    expect(peerAllowed(OPEN, "c.example")).toBe(true);
  });
});

describe("assertions between two instances", () => {
  let home: D1Database;
  let homeDoc: InstanceDocument;
  const fetchDocument = async (host: string) => (host === "home.example" ? homeDoc : null);

  beforeEach(async () => {
    clearFederationCaches();
    home = metaDb();
    await setFederationSettings(home, OPEN);
    homeDoc = (await instanceDocument(home, "home.example", "Home"))!;
  });

  const claims = { iss: "home.example", aud: "away.example", sub: "u1", username: "mira", displayName: "Mira", avatarUrl: null, state: "s1" };

  it("publishes nothing while federation is off", async () => {
    await setFederationSettings(home, { mode: "off", allow: [], block: [] });
    expect(await instanceDocument(home, "home.example", "Home")).toBeNull();
  });

  it("keeps the same key between calls", async () => {
    clearFederationCaches();
    const again = await instanceDocument(home, "home.example", "Home");
    expect(again?.keys[0]).toEqual(homeDoc.keys[0]);
  });

  it("accepts a fresh assertion meant for us", async () => {
    const token = await signAssertion(home, claims);
    const result = await verifyAssertion(token, { audience: "away.example", state: "s1", settings: OPEN, fetchDocument });
    expect(result.ok && result.claims.username).toBe("mira");
  });

  it("refuses the wrong audience, state, age, instance or a tampered body", async () => {
    const token = await signAssertion(home, claims);
    const check = (t: string, over: Partial<Parameters<typeof verifyAssertion>[1]> = {}) =>
      verifyAssertion(t, { audience: "away.example", state: "s1", settings: OPEN, fetchDocument, ...over });

    expect(await check(token, { audience: "elsewhere.example" })).toEqual({ ok: false, reason: "wrong audience" });
    expect(await check(token, { state: "s2" })).toEqual({ ok: false, reason: "wrong state" });
    expect(await check(token, { now: Date.now() + 10 * 60_000 })).toEqual({ ok: false, reason: "expired" });
    expect(await check(token, { settings: { mode: "open", allow: [], block: ["home.example"] } })).toEqual({ ok: false, reason: "instance not allowed" });

    const [payload, signature] = token.split(".");
    const forged = JSON.parse(atob(payload.replace(/-/g, "+").replace(/_/g, "/")));
    forged.username = "admin";
    const forgedPayload = btoa(JSON.stringify(forged)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    expect(await check(`${forgedPayload}.${signature}`)).toEqual({ ok: false, reason: "bad signature" });
  });

  it("refuses an assertion signed by another instance's key", async () => {
    clearFederationCaches();
    const impostor = metaDb();
    await setFederationSettings(impostor, OPEN);
    await instanceDocument(impostor, "evil.example", "Evil");
    const token = await signAssertion(impostor, claims); // claims iss home.example
    const result = await verifyAssertion(token, { audience: "away.example", state: "s1", settings: OPEN, fetchDocument });
    expect(result.ok).toBe(false);
  });
});

describe("fetching another instance's document", () => {
  beforeEach(() => clearFederationCaches());

  it("takes only a matching, small document over https", async () => {
    const doc = { software: "hoffle", version: 1, host: "a.example", name: "A", federation: "open", keys: [{ id: "k1", alg: "Ed25519", publicKey: "x".repeat(43) }] };
    const seen: string[] = [];
    const fetcher = (async (url: string) => {
      seen.push(url);
      return new Response(JSON.stringify(doc), { headers: { "content-type": "application/json" } });
    }) as unknown as typeof fetch;
    expect((await fetchInstanceDocument("a.example", { fetcher }))?.keys[0].id).toBe("k1");
    expect(seen).toEqual(["https://a.example/.well-known/hoffle"]);
    // Cached: no second request.
    await fetchInstanceDocument("a.example", { fetcher });
    expect(seen).toHaveLength(1);
  });

  it("refuses a document that names another host, or is too big", async () => {
    const lying = (async () => new Response(JSON.stringify({ software: "hoffle", version: 1, host: "other.example", federation: "open", keys: [] }))) as unknown as typeof fetch;
    expect(await fetchInstanceDocument("b.example", { fetcher: lying })).toBeNull();
    const huge = (async () => new Response("x".repeat(40_000))) as unknown as typeof fetch;
    expect(await fetchInstanceDocument("c.example", { fetcher: huge })).toBeNull();
  });

  it("never asks a private address", async () => {
    let called = false;
    const fetcher = (async () => {
      called = true;
      return new Response("{}");
    }) as unknown as typeof fetch;
    expect(await fetchInstanceDocument("127.0.0.1", { fetcher })).toBeNull();
    expect(called).toBe(false);
  });
});

describe("finding an instance from what someone typed", () => {
  beforeEach(() => clearFederationCaches());
  const doc = (host: string) => ({ software: "hoffle", version: 1, host, name: host, federation: "open", appUrl: `https://${host}/hangout`, keys: [{ id: "k1", alg: "Ed25519", publicKey: "x".repeat(43) }] });

  it("follows a site address to the app's real host, once", async () => {
    const fetcher = (async (url: string) =>
      new Response(JSON.stringify(doc(url.includes("chat.example.com") ? "chat.example.com" : "chat.example.com")))) as unknown as typeof fetch;
    const found = await discoverInstance("example.com", { fetcher, dev: false });
    expect(found?.host).toBe("chat.example.com");
  });

  it("won't follow to a host that doesn't confirm itself", async () => {
    const fetcher = (async (url: string) =>
      new Response(JSON.stringify(doc(url.includes("liar.example") ? "someone-else.example" : "liar.example")))) as unknown as typeof fetch;
    expect(await discoverInstance("example.com", { fetcher, dev: false })).toBeNull();
  });
});
