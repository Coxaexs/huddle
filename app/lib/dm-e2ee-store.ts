/**
 * Client-side key storage and transparent DM encryption/decryption helpers.
 *
 * Private keys stay exclusively on this device (IndexedDB, with localStorage
 * fallback for restricted environments). Only public ECDH P-256 JWKs are
 * registered with `/api/e2ee/keys`.
 */

import {
  computeSafetyNumber,
  decryptDmMessage,
  ENCRYPTED_FALLBACK_TEXT,
  encryptDmMessage,
  generateIdentityKeyPair,
  isEncryptedContent,
  isValidPublicJwk,
  type E2eeDeviceKey,
  type E2eePublicJwk,
} from "@/lib/e2ee";
import type { PublicDeviceKey } from "@/app/api/e2ee/keys/route";
import { apiFetch } from "./client";
import type { DmSummary, Message } from "./chat/types";

const IDB_NAME = "hoffle-e2ee";
const IDB_STORE = "deviceKeys";
const IDB_VERSION = 1;
const LS_PREFIX = "hoffle_e2ee_v1:";
const KEY_BUNDLE_TTL_MS = 60_000;

export interface StoredIdentity {
  keyId: string;
  publicKey: E2eePublicJwk;
  privateKey: JsonWebKey;
  fingerprint: string;
  /** Cached non-extractable CryptoKey handle for fast decryption. */
  privateCryptoKey?: CryptoKey;
}

export interface DmKeyMember {
  userId: string;
  keys: PublicDeviceKey[];
}

export interface DmKeyBundle {
  channelId: string;
  members: DmKeyMember[];
  /** True when every participant in this DM has at least one registered public key. */
  ready: boolean;
  /** All active device keys across every participant (including the caller's own devices). */
  allKeys: E2eeDeviceKey[];
  /** Deterministic 30-digit safety number for out-of-band verification, or null when not ready. */
  safetyNumber: string | null;
  fetchedAt: number;
}

const identityCache = new Map<string, StoredIdentity>();
const ensureInFlight = new Map<string, Promise<StoredIdentity | null>>();
const registeredKeys = new Set<string>();
const bundleCache = new Map<string, DmKeyBundle>();
const bundleInFlight = new Map<string, Promise<DmKeyBundle | null>>();

/** True when browser WebCrypto `crypto.subtle` is available (HTTPS or localhost). */
export function isWebCryptoAvailable(): boolean {
  return typeof crypto !== "undefined" && typeof crypto.subtle !== "undefined";
}

function detectDeviceLabel(): string {
  if (typeof navigator === "undefined") return "Browser";
  const ua = navigator.userAgent || "";
  if (/Electron/i.test(ua)) return "Desktop App";
  if (/iPhone|iPad/i.test(ua)) return "iOS";
  if (/Android/i.test(ua)) return "Android";
  if (/Firefox/i.test(ua)) return "Firefox";
  if (/Edg\//i.test(ua)) return "Edge";
  if (/Chrome/i.test(ua)) return "Chrome";
  if (/Safari/i.test(ua)) return "Safari";
  return "Browser";
}

function openKeyDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    try {
      const req = indexedDB.open(IDB_NAME, IDB_VERSION);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(IDB_STORE)) {
          db.createObjectStore(IDB_STORE);
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

async function readStoredRecord(userId: string): Promise<StoredIdentity | null> {
  const db = await openKeyDb();
  if (db) {
    try {
      const record = await new Promise<unknown>((resolve) => {
        const tx = db.transaction(IDB_STORE, "readonly");
        const req = tx.objectStore(IDB_STORE).get(userId);
        req.onsuccess = () => resolve(req.result ?? null);
        req.onerror = () => resolve(null);
      });
      if (isValidStoredRecord(record)) return record;
    } catch {
      // Fall through to localStorage
    }
  }
  try {
    if (typeof localStorage !== "undefined") {
      const raw = localStorage.getItem(LS_PREFIX + userId);
      if (raw) {
        const parsed = JSON.parse(raw) as unknown;
        if (isValidStoredRecord(parsed)) return parsed;
      }
    }
  } catch {
    // Ignore storage errors
  }
  return null;
}

async function writeStoredRecord(userId: string, record: StoredIdentity): Promise<void> {
  const serializable = {
    keyId: record.keyId,
    publicKey: record.publicKey,
    privateKey: record.privateKey,
    fingerprint: record.fingerprint,
  };
  const db = await openKeyDb();
  if (db) {
    try {
      await new Promise<void>((resolve) => {
        const tx = db.transaction(IDB_STORE, "readwrite");
        tx.objectStore(IDB_STORE).put(serializable, userId);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      });
    } catch {
      // Fall through to localStorage mirror
    }
  }
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(LS_PREFIX + userId, JSON.stringify(serializable));
    }
  } catch {
    // Ignore quota / privacy mode errors
  }
}

function isValidStoredRecord(raw: unknown): raw is StoredIdentity {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return false;
  const r = raw as Record<string, unknown>;
  return (
    typeof r.keyId === "string" &&
    r.keyId.length >= 8 &&
    isValidPublicJwk(r.publicKey) &&
    Boolean(r.privateKey) &&
    typeof r.privateKey === "object" &&
    typeof r.fingerprint === "string"
  );
}

async function importPrivateKeyHandle(jwk: JsonWebKey): Promise<CryptoKey | undefined> {
  if (!isWebCryptoAvailable()) return undefined;
  try {
    return await crypto.subtle.importKey(
      "jwk",
      jwk,
      { name: "ECDH", namedCurve: "P-256" },
      false,
      ["deriveBits"],
    );
  } catch {
    return undefined;
  }
}

/**
 * Loads or generates this device's E2EE identity keypair for `userId` and
 * ensures its public key is registered with the server.
 */
export async function ensureMyE2eeKey(userId: string): Promise<StoredIdentity | null> {
  if (!userId || !isWebCryptoAvailable()) return null;

  const cached = identityCache.get(userId);
  if (cached && registeredKeys.has(`${userId}:${cached.keyId}`)) {
    return cached;
  }

  const existing = ensureInFlight.get(userId);
  if (existing) return existing;

  const task = (async (): Promise<StoredIdentity | null> => {
    try {
      let identity = cached || (await readStoredRecord(userId));
      if (!identity) {
        const generated = await generateIdentityKeyPair();
        identity = {
          keyId: generated.keyId,
          publicKey: generated.publicKey,
          privateKey: generated.privateKey,
          fingerprint: generated.fingerprint,
        };
        await writeStoredRecord(userId, identity);
      }
      if (!identity.privateCryptoKey) {
        identity.privateCryptoKey = await importPrivateKeyHandle(identity.privateKey);
      }
      identityCache.set(userId, identity);

      const regKey = `${userId}:${identity.keyId}`;
      if (!registeredKeys.has(regKey)) {
        try {
          await apiFetch("/api/e2ee/keys", {
            method: "POST",
            body: JSON.stringify({
              keyId: identity.keyId,
              publicKey: identity.publicKey,
              deviceLabel: detectDeviceLabel(),
            }),
          });
          registeredKeys.add(regKey);
        } catch {
          // Will retry on next call; local decryption still works.
        }
      }
      return identity;
    } catch {
      return null;
    } finally {
      ensureInFlight.delete(userId);
    }
  })();

  ensureInFlight.set(userId, task);
  return task;
}

/** Clears cached DM key bundles (e.g. after adding/removing a group DM member). */
export function invalidateDmKeyBundle(channelId?: string): void {
  if (channelId) {
    bundleCache.delete(channelId);
  } else {
    bundleCache.clear();
  }
}

/** Fetches (with short TTL caching) the E2EE public key bundle for a DM channel. */
export async function getDmKeyBundle(
  channelId: string,
  options?: { force?: boolean },
): Promise<DmKeyBundle | null> {
  if (!channelId || !isWebCryptoAvailable()) return null;

  if (!options?.force) {
    const cached = bundleCache.get(channelId);
    if (cached && Date.now() - cached.fetchedAt < KEY_BUNDLE_TTL_MS) {
      return cached;
    }
    const pending = bundleInFlight.get(channelId);
    if (pending) return pending;
  }

  const task = (async (): Promise<DmKeyBundle | null> => {
    try {
      const data = await apiFetch<{ channelId: string; members: DmKeyMember[] }>(
        `/api/e2ee/keys?channelId=${encodeURIComponent(channelId)}`,
      );
      const members = Array.isArray(data.members) ? data.members : [];
      const ready = members.length > 0 && members.every((m) => m.keys.length > 0);
      const allKeys: E2eeDeviceKey[] = [];
      for (const m of members) {
        for (const k of m.keys) {
          allKeys.push({
            id: k.id,
            publicKey: k.publicKey,
            fingerprint: k.fingerprint,
            deviceLabel: k.deviceLabel,
          });
        }
      }
      const safetyNumber =
        ready && allKeys.length > 0
          ? await computeSafetyNumber(allKeys.map((k) => k.publicKey))
          : null;
      const bundle: DmKeyBundle = {
        channelId,
        members,
        ready,
        allKeys,
        safetyNumber,
        fetchedAt: Date.now(),
      };
      bundleCache.set(channelId, bundle);
      return bundle;
    } catch {
      return null;
    } finally {
      bundleInFlight.delete(channelId);
    }
  })();

  bundleInFlight.set(channelId, task);
  return task;
}

/**
 * Encrypts plaintext for a DM channel when all participants have registered keys.
 * Falls back to plaintext transparently if WebCrypto is unavailable or a peer
 * has not yet logged in to register a device key.
 */
export async function encryptForDm(
  userId: string | undefined,
  channelId: string,
  plaintext: string,
): Promise<{ content: string; encrypted: boolean }> {
  if (!userId || !channelId || !plaintext || !isWebCryptoAvailable()) {
    return { content: plaintext, encrypted: false };
  }
  const identity = await ensureMyE2eeKey(userId);
  if (!identity) {
    return { content: plaintext, encrypted: false };
  }

  let bundle = await getDmKeyBundle(channelId);
  if (!bundle?.ready) {
    // One forced refresh in case the other user just came online.
    bundle = await getDmKeyBundle(channelId, { force: true });
  }
  if (!bundle || !bundle.ready) {
    return { content: plaintext, encrypted: false };
  }

  // Always include this device's own key even if the server cache lagged.
  const keys = bundle.allKeys.some((k) => k.id === identity.keyId)
    ? bundle.allKeys
    : [...bundle.allKeys, { id: identity.keyId, publicKey: identity.publicKey }];

  try {
    const content = await encryptDmMessage(plaintext, channelId, keys);
    return { content, encrypted: true };
  } catch {
    return { content: plaintext, encrypted: false };
  }
}

/** Decrypts a single string if it is an `e2ee:v1:...` envelope. */
export async function decryptDmText(
  userId: string | undefined,
  channelId: string | null | undefined,
  text: string,
): Promise<{ text: string; state: "plain" | "decrypted" | "undecryptable" }> {
  if (!isEncryptedContent(text)) {
    return { text, state: "plain" };
  }
  if (!userId || !channelId || !isWebCryptoAvailable()) {
    return { text: ENCRYPTED_FALLBACK_TEXT, state: "undecryptable" };
  }
  const identity = await ensureMyE2eeKey(userId);
  if (!identity) {
    return { text: ENCRYPTED_FALLBACK_TEXT, state: "undecryptable" };
  }
  const decrypted = await decryptDmMessage(
    text,
    channelId,
    identity.keyId,
    identity.privateCryptoKey || identity.privateKey,
  );
  if (decrypted === null) {
    return { text: ENCRYPTED_FALLBACK_TEXT, state: "undecryptable" };
  }
  return { text: decrypted, state: "decrypted" };
}

/** Transparently decrypts a single Message object if its text is an E2EE envelope. */
export async function decryptMessageForUser(
  userId: string | undefined,
  channelId: string | null | undefined,
  message: Message,
): Promise<Message> {
  const effectiveChannelId = message.channelId || channelId;
  const needsBody = isEncryptedContent(message.text);
  const needsReply = Boolean(message.replyPreview && isEncryptedContent(message.replyPreview.text));
  if (!needsBody && !needsReply) return message;

  const result = needsBody
    ? await decryptDmText(userId, effectiveChannelId, message.text)
    : null;
  let replyPreview = message.replyPreview;
  if (needsReply && replyPreview) {
    const r = await decryptDmText(userId, effectiveChannelId, replyPreview.text);
    replyPreview = {
      ...replyPreview,
      text: r.state === "decrypted" ? r.text.slice(0, 120) : ENCRYPTED_FALLBACK_TEXT,
    };
  }

  return {
    ...message,
    ...(result ? { text: result.text, e2ee: result.state === "plain" ? undefined : result.state } : {}),
    replyPreview,
  };
}

/**
 * Transparently decrypts a page of messages in parallel, and upgrades any
 * server-masked reply previews using decrypted parent messages on the same page.
 */
export async function decryptMessagesForUser(
  userId: string | undefined,
  channelId: string | null | undefined,
  messages: Message[],
): Promise<Message[]> {
  if (!messages.length) return messages;
  const hasAny = messages.some(
    (m) =>
      isEncryptedContent(m.text) ||
      Boolean(m.replyPreview && isEncryptedContent(m.replyPreview.text)),
  );
  if (!hasAny) return messages;

  const decrypted = await Promise.all(
    messages.map((m) => decryptMessageForUser(userId, channelId, m)),
  );

  // Fill in decrypted reply previews when the parent message is in this page.
  const byId = new Map<string, Message>();
  for (const m of decrypted) {
    byId.set(String(m.id), m);
  }
  return decrypted.map((m) => {
    if (m.replyTo && m.replyPreview && m.replyPreview.text === ENCRYPTED_FALLBACK_TEXT) {
      const parent = byId.get(m.replyTo);
      if (parent && parent.e2ee === "decrypted") {
        return {
          ...m,
          replyPreview: {
            ...m.replyPreview,
            text: parent.text.slice(0, 120),
          },
        };
      }
    }
    return m;
  });
}

/** Decrypts `lastMessage` previews in the DM sidebar list. */
export async function decryptDmSummariesForUser(
  userId: string | undefined,
  dms: DmSummary[],
): Promise<DmSummary[]> {
  if (!dms.length || !userId) return dms;
  const hasEncrypted = dms.some((d) => isEncryptedContent(d.lastMessage));
  if (!hasEncrypted) return dms;

  return Promise.all(
    dms.map(async (dm) => {
      if (!isEncryptedContent(dm.lastMessage)) return dm;
      const res = await decryptDmText(userId, dm.channelId, dm.lastMessage);
      return { ...dm, lastMessage: res.text };
    }),
  );
}
