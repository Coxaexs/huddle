/**
 * End-to-End Encryption (E2EE) primitives for Direct Messages.
 *
 * Uses standard WebCrypto APIs only (works in browsers, Cloudflare Workers,
 * Electron/Tauri/Capacitor, and Node 22+):
 *   - Identity / device keys: ECDH P-256
 *   - Per-message key agreement: Ephemeral ECDH P-256 + HKDF-SHA256
 *   - Content & key wrapping: AES-256-GCM with 96-bit random IVs
 *   - Channel binding: `hoffle-dm-e2ee-v1:<channelId>` passed as AES-GCM AAD
 *     so ciphertext cannot be replayed across conversations.
 *
 * Wire format stored in `messages.content`:
 *   `e2ee:v1:<base64url(JSON.stringify(E2eeEnvelope))>`
 */

export const E2EE_PREFIX = "e2ee:v1:";

/** Placeholder shown when ciphertext cannot be rendered server-side (push, reply preview). */
export const ENCRYPTED_FALLBACK_TEXT = "Encrypted message";

/** Public ECDH P-256 JWK (never contains private parameter `d`). */
export interface E2eePublicJwk {
  kty: "EC";
  crv: "P-256";
  x: string;
  y: string;
}

export interface E2eeDeviceKey {
  id: string;
  publicKey: E2eePublicJwk;
  fingerprint?: string;
  deviceLabel?: string;
}

export interface E2eeWrappedKey {
  /** 12-byte AES-GCM IV for wrapping the content key, base64url. */
  iv: string;
  /** Wrapped 32-byte raw AES-256 content key, base64url. */
  wk: string;
}

export interface E2eeEnvelope {
  v: 1;
  alg: "ECDH-P256-HKDF-AES256GCM";
  /** Per-message ephemeral P-256 public key. */
  epk: E2eePublicJwk;
  /** 12-byte AES-GCM IV for message content, base64url. */
  iv: string;
  /** AES-256-GCM ciphertext of UTF-8 plaintext, base64url. */
  ct: string;
  /** Wrapped content key per recipient (and sender) device key ID. */
  keys: Record<string, E2eeWrappedKey>;
}

export interface GeneratedIdentityKey {
  keyId: string;
  publicKey: E2eePublicJwk;
  privateKey: JsonWebKey;
  fingerprint: string;
}

export type KeyBackupMode = "password" | "pin";

/** Client-encrypted private key backup stored on the server (zero-knowledge). */
export interface EncryptedKeyBackup {
  v: 1;
  kdf: "PBKDF2-SHA256";
  iterations: number;
  /** "password" = auto-unlocked with account login password; "pin" = protected by a 6-digit PIN or custom passphrase. */
  mode?: KeyBackupMode;
  /** 16-byte random salt, base64url. */
  salt: string;
  /** 12-byte AES-GCM IV, base64url. */
  iv: string;
  /** AES-256-GCM ciphertext of JSON-encoded GeneratedIdentityKey, base64url. */
  ct: string;
}

const BACKUP_KDF_ITERATIONS = 250_000;
const BACKUP_AAD = "hoffle-e2ee-backup-v1";
/** Unambiguous Crockford-like alphabet for human-readable recovery codes. */
const RECOVERY_ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

const encoder = new TextEncoder();
const decoder = new TextDecoder();

function toBase64Url(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function fromBase64Url(input: string): Uint8Array<ArrayBuffer> {
  const padded = input.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((input.length + 3) % 4);
  const binary = atob(padded);
  const buffer = new ArrayBuffer(binary.length);
  const out = new Uint8Array(buffer);
  for (let i = 0; i < binary.length; i += 1) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

function randomBytes(length: number): Uint8Array<ArrayBuffer> {
  const buffer = new ArrayBuffer(length);
  const out = new Uint8Array(buffer);
  crypto.getRandomValues(out);
  return out;
}

/** True when `text` is an E2EE DM envelope string. */
export function isEncryptedContent(text: string | null | undefined): text is string {
  return typeof text === "string" && text.startsWith(E2EE_PREFIX);
}

/**
 * Validates that an unknown object is strictly a public ECDH P-256 JWK.
 * Rejects any object containing private key material (`d`).
 */
export function isValidPublicJwk(raw: unknown): raw is E2eePublicJwk {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return false;
  const obj = raw as Record<string, unknown>;
  if ("d" in obj && obj.d !== undefined) return false;
  if (obj.kty !== "EC" || obj.crv !== "P-256") return false;
  if (typeof obj.x !== "string" || typeof obj.y !== "string") return false;
  // Base64url-encoded 32-byte P-256 coordinates are 43 chars (allow 40..64 for safety).
  if (obj.x.length < 40 || obj.x.length > 64 || obj.y.length < 40 || obj.y.length > 64) {
    return false;
  }
  return /^[A-Za-z0-9_-]+$/.test(obj.x) && /^[A-Za-z0-9_-]+$/.test(obj.y);
}

/** Strips any extra JWK fields, keeping only canonical `{ kty, crv, x, y }`. */
export function sanitizePublicJwk(jwk: E2eePublicJwk): E2eePublicJwk {
  return { kty: "EC", crv: "P-256", x: jwk.x, y: jwk.y };
}

/** Computes a human-readable SHA-256 fingerprint for a single public key (8 groups of 4 hex chars). */
export async function computeKeyFingerprint(jwk: E2eePublicJwk): Promise<string> {
  const canonical = `P-256:${jwk.x}:${jwk.y}`;
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", encoder.encode(canonical)));
  const hex = Array.from(digest.slice(0, 16))
    .map((b) => b.toString(16).padStart(2, "0").toUpperCase())
    .join("");
  return hex.match(/.{1,4}/g)?.join(" ") ?? hex;
}

/**
 * Computes a deterministic safety number for a conversation from all participant public keys.
 * Order-independent so both sides always see the exact same verification code.
 */
export async function computeSafetyNumber(publicKeys: E2eePublicJwk[]): Promise<string> {
  const canonicalList = publicKeys
    .map((k) => `P-256:${k.x}:${k.y}`)
    .sort();
  const digest = new Uint8Array(
    await crypto.subtle.digest("SHA-256", encoder.encode(`hoffle-safety-v1:${canonicalList.join("|")}`)),
  );
  // Format as 6 groups of 5 decimal digits (30 digits total), easy to compare aloud.
  const groups: string[] = [];
  for (let i = 0; i < 6; i += 1) {
    const offset = i * 4;
    const n =
      ((digest[offset] << 24) |
        (digest[offset + 1] << 16) |
        (digest[offset + 2] << 8) |
        digest[offset + 3]) >>>
      0;
    groups.push(String(n % 100000).padStart(5, "0"));
  }
  return groups.join(" ");
}

/** Generates a fresh ECDH P-256 device identity keypair. */
export async function generateIdentityKeyPair(): Promise<GeneratedIdentityKey> {
  const pair = await crypto.subtle.generateKey(
    { name: "ECDH", namedCurve: "P-256" },
    true,
    ["deriveBits"],
  );
  const rawPub = await crypto.subtle.exportKey("jwk", pair.publicKey);
  const privateKey = await crypto.subtle.exportKey("jwk", pair.privateKey);
  if (!isValidPublicJwk(rawPub)) {
    throw new Error("Generated public key is not a valid P-256 JWK.");
  }
  const publicKey = sanitizePublicJwk(rawPub);
  const fingerprint = await computeKeyFingerprint(publicKey);
  const keyId = crypto.randomUUID();
  return { keyId, publicKey, privateKey, fingerprint };
}

async function deriveWrapKey(
  privateKey: CryptoKey,
  peerPublicJwk: E2eePublicJwk,
  salt: Uint8Array<ArrayBuffer>,
  channelId: string,
  deviceKeyId: string,
): Promise<CryptoKey> {
  const peerKey = await crypto.subtle.importKey(
    "jwk",
    sanitizePublicJwk(peerPublicJwk),
    { name: "ECDH", namedCurve: "P-256" },
    false,
    [],
  );
  const sharedBits = await crypto.subtle.deriveBits(
    { name: "ECDH", public: peerKey },
    privateKey,
    256,
  );
  const hkdfBase = await crypto.subtle.importKey("raw", sharedBits, "HKDF", false, ["deriveKey"]);
  return crypto.subtle.deriveKey(
    {
      name: "HKDF",
      hash: "SHA-256",
      salt,
      info: encoder.encode(`hoffle-dm-e2ee-v1:${channelId}:${deviceKeyId}`),
    },
    hkdfBase,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
}

/**
 * Encrypts a DM plaintext for all target device keys (sender's devices + recipients' devices).
 * Returns the compact `e2ee:v1:...` wire string.
 */
export async function encryptDmMessage(
  plaintext: string,
  channelId: string,
  recipientKeys: E2eeDeviceKey[],
): Promise<string> {
  if (!recipientKeys.length) {
    throw new Error("Cannot encrypt DM without at least one recipient key.");
  }

  // Deduplicate keys by id while validating each public key.
  const uniqueKeys = new Map<string, E2eePublicJwk>();
  for (const entry of recipientKeys) {
    if (entry.id && isValidPublicJwk(entry.publicKey)) {
      uniqueKeys.set(entry.id, sanitizePublicJwk(entry.publicKey));
    }
  }
  if (!uniqueKeys.size) {
    throw new Error("No valid P-256 public keys provided for DM encryption.");
  }

  // 1. Generate a fresh 256-bit content key and encrypt the plaintext.
  const rawContentKey = randomBytes(32);
  const contentKey = await crypto.subtle.importKey(
    "raw",
    rawContentKey,
    { name: "AES-GCM" },
    false,
    ["encrypt"],
  );
  const contentIv = randomBytes(12);
  const aad = encoder.encode(`hoffle-dm-e2ee-v1:${channelId}`);
  const ciphertext = new Uint8Array(
    await crypto.subtle.encrypt(
      { name: "AES-GCM", iv: contentIv, additionalData: aad },
      contentKey,
      encoder.encode(plaintext),
    ),
  );

  // 2. Generate a one-time ephemeral ECDH P-256 keypair for this message.
  const ephemeral = await crypto.subtle.generateKey(
    { name: "ECDH", namedCurve: "P-256" },
    true,
    ["deriveBits"],
  );
  const rawEpk = await crypto.subtle.exportKey("jwk", ephemeral.publicKey);
  if (!isValidPublicJwk(rawEpk)) {
    throw new Error("Failed to export ephemeral public key.");
  }
  const epk = sanitizePublicJwk(rawEpk);

  // 3. Wrap the content key for every target device key.
  const keys: Record<string, E2eeWrappedKey> = {};
  await Promise.all(
    Array.from(uniqueKeys.entries()).map(async ([deviceKeyId, pubJwk]) => {
      const wrapKey = await deriveWrapKey(
        ephemeral.privateKey,
        pubJwk,
        contentIv,
        channelId,
        deviceKeyId,
      );
      const wrapIv = randomBytes(12);
      const wrapped = new Uint8Array(
        await crypto.subtle.encrypt(
          { name: "AES-GCM", iv: wrapIv },
          wrapKey,
          rawContentKey,
        ),
      );
      keys[deviceKeyId] = {
        iv: toBase64Url(wrapIv),
        wk: toBase64Url(wrapped),
      };
    }),
  );

  const envelope: E2eeEnvelope = {
    v: 1,
    alg: "ECDH-P256-HKDF-AES256GCM",
    epk,
    iv: toBase64Url(contentIv),
    ct: toBase64Url(ciphertext),
    keys,
  };
  return E2EE_PREFIX + toBase64Url(encoder.encode(JSON.stringify(envelope)));
}

/** Parses an `e2ee:v1:...` string into its envelope, or returns null if malformed. */
export function parseE2eeEnvelope(encoded: string): E2eeEnvelope | null {
  if (!isEncryptedContent(encoded)) return null;
  try {
    const json = decoder.decode(fromBase64Url(encoded.slice(E2EE_PREFIX.length)));
    const parsed = JSON.parse(json) as Partial<E2eeEnvelope>;
    if (
      parsed.v !== 1 ||
      parsed.alg !== "ECDH-P256-HKDF-AES256GCM" ||
      !isValidPublicJwk(parsed.epk) ||
      typeof parsed.iv !== "string" ||
      typeof parsed.ct !== "string" ||
      !parsed.keys ||
      typeof parsed.keys !== "object" ||
      Array.isArray(parsed.keys)
    ) {
      return null;
    }
    return parsed as E2eeEnvelope;
  } catch {
    return null;
  }
}

/**
 * Decrypts an `e2ee:v1:...` DM message using this device's keyId and private key.
 * Returns the UTF-8 plaintext, or `null` if the message wasn't encrypted for this
 * device, was tampered with, or belongs to a different channel.
 */
export async function decryptDmMessage(
  encoded: string,
  channelId: string,
  myKeyId: string,
  myPrivateKey: CryptoKey | JsonWebKey,
): Promise<string | null> {
  const envelope = parseE2eeEnvelope(encoded);
  if (!envelope) return null;
  const wrappedEntry = envelope.keys[myKeyId];
  if (!wrappedEntry || typeof wrappedEntry.iv !== "string" || typeof wrappedEntry.wk !== "string") {
    return null;
  }

  try {
    const privateCryptoKey =
      myPrivateKey instanceof CryptoKey
        ? myPrivateKey
        : await crypto.subtle.importKey(
            "jwk",
            myPrivateKey,
            { name: "ECDH", namedCurve: "P-256" },
            false,
            ["deriveBits"],
          );

    const contentIv = fromBase64Url(envelope.iv);
    const wrapKey = await deriveWrapKey(
      privateCryptoKey,
      envelope.epk,
      contentIv,
      channelId,
      myKeyId,
    );
    const rawContentKey = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: fromBase64Url(wrappedEntry.iv) },
      wrapKey,
      fromBase64Url(wrappedEntry.wk),
    );
    const contentKey = await crypto.subtle.importKey(
      "raw",
      rawContentKey,
      { name: "AES-GCM" },
      false,
      ["decrypt"],
    );
    const aad = encoder.encode(`hoffle-dm-e2ee-v1:${channelId}`);
    const plaintext = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: contentIv, additionalData: aad },
      contentKey,
      fromBase64Url(envelope.ct),
    );
    return decoder.decode(plaintext);
  } catch {
    return null;
  }
}

/** Validates the shape of a client-encrypted key backup payload. */
export function isValidEncryptedBackup(raw: unknown): raw is EncryptedKeyBackup {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return false;
  const obj = raw as Record<string, unknown>;
  const b64url = /^[A-Za-z0-9_-]+$/;
  return (
    obj.v === 1 &&
    obj.kdf === "PBKDF2-SHA256" &&
    (obj.mode === undefined || obj.mode === "password" || obj.mode === "pin") &&
    typeof obj.iterations === "number" &&
    Number.isInteger(obj.iterations) &&
    obj.iterations >= 100_000 &&
    obj.iterations <= 2_000_000 &&
    typeof obj.salt === "string" &&
    obj.salt.length >= 16 &&
    obj.salt.length <= 64 &&
    b64url.test(obj.salt) &&
    typeof obj.iv === "string" &&
    obj.iv.length >= 12 &&
    obj.iv.length <= 32 &&
    b64url.test(obj.iv) &&
    typeof obj.ct === "string" &&
    obj.ct.length >= 32 &&
    obj.ct.length <= 8192 &&
    b64url.test(obj.ct)
  );
}

/** Generates a 24-character human-readable recovery code (6 groups of 4 chars, ~120 bits entropy). */
export function generateRecoveryCode(): string {
  const bytes = randomBytes(24);
  let raw = "";
  for (let i = 0; i < 24; i += 1) {
    raw += RECOVERY_ALPHABET[bytes[i] % RECOVERY_ALPHABET.length];
  }
  return raw.match(/.{1,4}/g)?.join("-") ?? raw;
}

async function deriveBackupKey(
  passphrase: string,
  salt: Uint8Array<ArrayBuffer>,
  iterations: number,
): Promise<CryptoKey> {
  const baseKey = await crypto.subtle.importKey(
    "raw",
    encoder.encode(passphrase),
    "PBKDF2",
    false,
    ["deriveKey"],
  );
  return crypto.subtle.deriveKey(
    { name: "PBKDF2", hash: "SHA-256", salt, iterations },
    baseKey,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
}

/**
 * Encrypts a device's identity keypair with a user-chosen passphrase or recovery code.
 * The server stores only the returned ciphertext blob and never sees the passphrase or private key.
 */
export async function encryptKeyBackup(
  identity: GeneratedIdentityKey,
  passphrase: string,
  mode: KeyBackupMode = "pin",
): Promise<EncryptedKeyBackup> {
  const secret = mode === "password" ? passphrase : passphrase.trim();
  if (mode === "password" ? secret.length < 1 : secret.length < 6) {
    throw new Error("Recovery PIN or passphrase must be at least 6 characters.");
  }
  const salt = randomBytes(16);
  const iv = randomBytes(12);
  const key = await deriveBackupKey(secret, salt, BACKUP_KDF_ITERATIONS);
  const payload = JSON.stringify({
    keyId: identity.keyId,
    publicKey: sanitizePublicJwk(identity.publicKey),
    privateKey: identity.privateKey,
    fingerprint: identity.fingerprint,
  });
  const ct = new Uint8Array(
    await crypto.subtle.encrypt(
      { name: "AES-GCM", iv, additionalData: encoder.encode(BACKUP_AAD) },
      key,
      encoder.encode(payload),
    ),
  );
  return {
    v: 1,
    kdf: "PBKDF2-SHA256",
    iterations: BACKUP_KDF_ITERATIONS,
    mode,
    salt: toBase64Url(salt),
    iv: toBase64Url(iv),
    ct: toBase64Url(ct),
  };
}

/**
 * Decrypts a stored key backup using the user's recovery passphrase/code or account password.
 * Returns the restored identity keypair, or `null` if the secret is wrong.
 */
export async function decryptKeyBackup(
  backup: EncryptedKeyBackup,
  passphrase: string,
): Promise<GeneratedIdentityKey | null> {
  if (!isValidEncryptedBackup(backup)) return null;
  const secret = backup.mode === "password" ? passphrase : passphrase.trim();
  if (!secret) return null;
  try {
    const key = await deriveBackupKey(secret, fromBase64Url(backup.salt), backup.iterations);
    const plain = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: fromBase64Url(backup.iv), additionalData: encoder.encode(BACKUP_AAD) },
      key,
      fromBase64Url(backup.ct),
    );
    const parsed = JSON.parse(decoder.decode(plain)) as Partial<GeneratedIdentityKey>;
    if (
      typeof parsed.keyId !== "string" ||
      !isValidPublicJwk(parsed.publicKey) ||
      !parsed.privateKey ||
      typeof parsed.privateKey !== "object" ||
      typeof parsed.fingerprint !== "string"
    ) {
      return null;
    }
    return {
      keyId: parsed.keyId,
      publicKey: sanitizePublicJwk(parsed.publicKey),
      privateKey: parsed.privateKey,
      fingerprint: parsed.fingerprint,
    };
  } catch {
    return null;
  }
}
