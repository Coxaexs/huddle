import { describe, expect, it } from "vitest";
import {
  computeKeyFingerprint,
  computeSafetyNumber,
  decryptDmMessage,
  decryptKeyBackup,
  E2EE_PREFIX,
  encryptDmMessage,
  encryptKeyBackup,
  generateIdentityKeyPair,
  generateRecoveryCode,
  isEncryptedContent,
  isValidEncryptedBackup,
  isValidPublicJwk,
  parseE2eeEnvelope,
} from "./e2ee";

describe("DM End-to-End Encryption (lib/e2ee)", () => {
  it("encrypts and decrypts a 1-on-1 DM for both sender and recipient", async () => {
    const alice = await generateIdentityKeyPair();
    const bob = await generateIdentityKeyPair();
    const channelId = "dm-alice-bob";
    const plaintext = "Meet at 8pm? 🔐✨ Merhaba!";

    const ciphertext = await encryptDmMessage(plaintext, channelId, [
      { id: alice.keyId, publicKey: alice.publicKey },
      { id: bob.keyId, publicKey: bob.publicKey },
    ]);

    expect(isEncryptedContent(ciphertext)).toBe(true);
    expect(ciphertext.startsWith(E2EE_PREFIX)).toBe(true);
    expect(ciphertext).not.toContain("Meet at 8pm");

    const alicePlain = await decryptDmMessage(ciphertext, channelId, alice.keyId, alice.privateKey);
    const bobPlain = await decryptDmMessage(ciphertext, channelId, bob.keyId, bob.privateKey);

    expect(alicePlain).toBe(plaintext);
    expect(bobPlain).toBe(plaintext);
  });

  it("supports multi-device and group DMs in a single envelope", async () => {
    const alicePhone = await generateIdentityKeyPair();
    const aliceDesktop = await generateIdentityKeyPair();
    const bob = await generateIdentityKeyPair();
    const charlie = await generateIdentityKeyPair();
    const channelId = "dm-group-1";
    const plaintext = "Group secret message";

    const ciphertext = await encryptDmMessage(plaintext, channelId, [
      { id: alicePhone.keyId, publicKey: alicePhone.publicKey },
      { id: aliceDesktop.keyId, publicKey: aliceDesktop.publicKey },
      { id: bob.keyId, publicKey: bob.publicKey },
      { id: charlie.keyId, publicKey: charlie.publicKey },
    ]);

    for (const dev of [alicePhone, aliceDesktop, bob, charlie]) {
      const dec = await decryptDmMessage(ciphertext, channelId, dev.keyId, dev.privateKey);
      expect(dec).toBe(plaintext);
    }
  });

  it("refuses decryption when replayed into a different channel (AAD binding)", async () => {
    const alice = await generateIdentityKeyPair();
    const bob = await generateIdentityKeyPair();

    const ciphertext = await encryptDmMessage("secret", "dm-channel-a", [
      { id: alice.keyId, publicKey: alice.publicKey },
      { id: bob.keyId, publicKey: bob.publicKey },
    ]);

    expect(await decryptDmMessage(ciphertext, "dm-channel-b", bob.keyId, bob.privateKey)).toBeNull();
  });

  it("refuses decryption for an unauthorized third party or tampered ciphertext", async () => {
    const alice = await generateIdentityKeyPair();
    const bob = await generateIdentityKeyPair();
    const eve = await generateIdentityKeyPair();
    const channelId = "dm-ab";

    const ciphertext = await encryptDmMessage("top secret", channelId, [
      { id: alice.keyId, publicKey: alice.publicKey },
      { id: bob.keyId, publicKey: bob.publicKey },
    ]);

    expect(await decryptDmMessage(ciphertext, channelId, eve.keyId, eve.privateKey)).toBeNull();
    // Eve tries using Bob's keyId with her own private key.
    expect(await decryptDmMessage(ciphertext, channelId, bob.keyId, eve.privateKey)).toBeNull();

    // Tamper with envelope ciphertext.
    const env = parseE2eeEnvelope(ciphertext)!;
    env.ct = env.ct.slice(0, -2) + (env.ct.endsWith("AA") ? "BB" : "AA");
    const tampered = E2EE_PREFIX + Buffer.from(JSON.stringify(env)).toString("base64url");
    expect(await decryptDmMessage(tampered, channelId, bob.keyId, bob.privateKey)).toBeNull();
  });

  it("rejects private key material in isValidPublicJwk", async () => {
    const alice = await generateIdentityKeyPair();
    expect(isValidPublicJwk(alice.publicKey)).toBe(true);
    expect(isValidPublicJwk(alice.privateKey)).toBe(false);
    expect(isValidPublicJwk({ ...alice.publicKey, d: "secret" })).toBe(false);
    expect(isValidPublicJwk({ kty: "RSA", crv: "P-256", x: alice.publicKey.x, y: alice.publicKey.y })).toBe(false);
  });

  it("computes deterministic, order-independent safety numbers and fingerprints", async () => {
    const alice = await generateIdentityKeyPair();
    const bob = await generateIdentityKeyPair();

    const fp1 = await computeKeyFingerprint(alice.publicKey);
    const fp2 = await computeKeyFingerprint(alice.publicKey);
    expect(fp1).toBe(fp2);
    expect(fp1).toMatch(/^[0-9A-F]{4}( [0-9A-F]{4}){7}$/);

    const snAB = await computeSafetyNumber([alice.publicKey, bob.publicKey]);
    const snBA = await computeSafetyNumber([bob.publicKey, alice.publicKey]);
    expect(snAB).toBe(snBA);
    expect(snAB).toMatch(/^\d{5}( \d{5}){5}$/);
  });

  it("encrypts and restores a key backup with a recovery code and decrypts old DMs", async () => {
    const alice = await generateIdentityKeyPair();
    const bob = await generateIdentityKeyPair();
    const channelId = "dm-backup-test";

    const oldMessage = await encryptDmMessage("Old message before switching phones", channelId, [
      { id: alice.keyId, publicKey: alice.publicKey },
      { id: bob.keyId, publicKey: bob.publicKey },
    ]);

    const code = generateRecoveryCode();
    expect(code).toMatch(/^[A-Z2-9]{4}(-[A-Z2-9]{4}){5}$/);

    const backup = await encryptKeyBackup(alice, code);
    expect(isValidEncryptedBackup(backup)).toBe(true);

    // Wrong passphrase fails cleanly
    expect(await decryptKeyBackup(backup, "WRONG-CODE-1234")).toBeNull();

    // Correct passphrase restores Alice's keypair and decrypts the old DM
    const restored = await decryptKeyBackup(backup, code);
    expect(restored).not.toBeNull();
    expect(restored!.keyId).toBe(alice.keyId);
    expect(restored!.fingerprint).toBe(alice.fingerprint);

    const decrypted = await decryptDmMessage(
      oldMessage,
      channelId,
      restored!.keyId,
      restored!.privateKey,
    );
    expect(decrypted).toBe("Old message before switching phones");
  });
});
