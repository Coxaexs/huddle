//! End-to-end encryption for DMs, compatible with the web (lib/e2ee.ts, app/lib/dm-e2ee-store.ts):
//!   - device identity: ECDH P-256, public key as a JWK {kty, crv, x, y}, registered at /api/e2ee/keys;
//!   - per message: an ephemeral ECDH P-256 key, HKDF-SHA256 (salt = the content IV, info =
//!     "hoffle-dm-e2ee-v1:<channelId>:<deviceKeyId>") to an AES-256-GCM key that wraps a random
//!     content key for every device key of every participant; the content is AES-256-GCM with the
//!     channel binding "hoffle-dm-e2ee-v1:<channelId>" as additional data;
//!   - wire format in the message text: "e2ee:v1:" + base64url(JSON envelope);
//!   - key backup: PBKDF2-SHA256 (250 000 rounds) to AES-256-GCM, AAD "hoffle-e2ee-backup-v1", the
//!     JSON {keyId, publicKey, privateKey, fingerprint} inside; stored on the server as opaque text.
//! Private keys stay on this computer: one JSON file per user (the same shape the web keeps in
//! IndexedDB), in `HOFFLE_E2EE_DIR` when set (tests), else next to the app's other settings.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Result, anyhow};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use p256::{PublicKey, SecretKey};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const PREFIX: &str = "e2ee:v1:";
pub const FALLBACK_TEXT: &str = "Encrypted message";
const BACKUP_AAD: &str = "hoffle-e2ee-backup-v1";
const BACKUP_ITERATIONS: u32 = 250_000;
const BUNDLE_TTL: Duration = Duration::from_secs(60);
const RECOVERY_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub fn is_encrypted(text: &str) -> bool {
    text.starts_with(PREFIX)
}

// ------------------------------------------------------------------ small helpers

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(text: &str) -> Result<Vec<u8>> {
    // The web pads on decode and never on encode; accept either.
    Ok(URL_SAFE_NO_PAD.decode(text.trim_end_matches('='))?)
}

fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    OsRng.fill_bytes(&mut out);
    out
}

fn uuid_v4() -> String {
    let mut b: [u8; 16] = random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// A public ECDH P-256 key as the web writes it: {kty, crv, x, y}.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicJwk {
    #[serde(default)]
    pub kty: String,
    #[serde(default)]
    pub crv: String,
    pub x: String,
    pub y: String,
}

impl PublicJwk {
    fn new(x: String, y: String) -> Self {
        Self { kty: "EC".into(), crv: "P-256".into(), x, y }
    }

    /// isValidPublicJwk(): the right curve, plausible coordinates, no private part.
    pub fn valid(&self) -> bool {
        let ok = |s: &str| (40..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
        self.kty == "EC" && self.crv == "P-256" && ok(&self.x) && ok(&self.y)
    }

    fn canonical(&self) -> String {
        format!("P-256:{}:{}", self.x, self.y)
    }

    fn to_key(&self) -> Result<PublicKey> {
        let (x, y) = (unb64(&self.x)?, unb64(&self.y)?);
        if x.len() != 32 || y.len() != 32 {
            return Err(anyhow!("bad coordinates"));
        }
        let mut sec1 = vec![4u8];
        sec1.extend_from_slice(&x);
        sec1.extend_from_slice(&y);
        PublicKey::from_sec1_bytes(&sec1).map_err(|e| anyhow!("bad public key: {e}"))
    }

    fn of(key: &PublicKey) -> Self {
        use p256::elliptic_curve::sec1::ToEncodedPoint;
        let point = key.to_encoded_point(false);
        Self::new(b64(point.x().map(|x| x.as_slice()).unwrap_or(&[])), b64(point.y().map(|y| y.as_slice()).unwrap_or(&[])))
    }
}

/// computeKeyFingerprint(): SHA-256 of "P-256:x:y", the first 16 bytes as 8 groups of 4 hex.
pub fn fingerprint(jwk: &PublicJwk) -> String {
    let digest = Sha256::digest(jwk.canonical().as_bytes());
    let hex: String = digest[..16].iter().map(|b| format!("{b:02X}")).collect();
    hex.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join(" ")
}

/// computeSafetyNumber(): the same 30 digits for both sides, from every participant key.
pub fn safety_number(keys: &[PublicJwk]) -> String {
    let mut list: Vec<String> = keys.iter().map(PublicJwk::canonical).collect();
    list.sort();
    let digest = Sha256::digest(format!("hoffle-safety-v1:{}", list.join("|")).as_bytes());
    (0..6)
        .map(|i| {
            let o = i * 4;
            let n = u32::from_be_bytes([digest[o], digest[o + 1], digest[o + 2], digest[o + 3]]);
            format!("{:05}", n % 100_000)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// generateRecoveryCode(): 24 characters in 6 groups of 4.
pub fn recovery_code() -> String {
    let bytes: [u8; 24] = random();
    let raw: String = bytes.iter().map(|b| RECOVERY_ALPHABET[*b as usize % RECOVERY_ALPHABET.len()] as char).collect();
    raw.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join("-")
}

// ------------------------------------------------------------------ identities

/// A device identity: id, public JWK, private JWK (kept as the web wrote it, with `d`), fingerprint.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub key_id: String,
    pub public_key: PublicJwk,
    pub private_key: Value,
    pub fingerprint: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_keys: Vec<Identity>,
}

impl Identity {
    /// generateIdentityKeyPair().
    pub fn generate() -> Self {
        let secret = SecretKey::random(&mut OsRng);
        let public = PublicJwk::of(&secret.public_key());
        let d = b64(secret.to_bytes().as_slice());
        let private_key = json!({ "key_ops": ["deriveBits"], "ext": true, "kty": "EC", "x": public.x, "y": public.y, "crv": "P-256", "d": d });
        let fingerprint = fingerprint(&public);
        Self { key_id: uuid_v4(), public_key: public, private_key, fingerprint, extra_keys: Vec::new() }
    }

    fn secret(&self) -> Result<SecretKey> {
        let d = unb64(self.private_key.get("d").and_then(Value::as_str).ok_or_else(|| anyhow!("no private part"))?)?;
        SecretKey::from_slice(&d).map_err(|e| anyhow!("bad private key: {e}"))
    }

    fn valid(&self) -> bool {
        self.key_id.len() >= 8 && self.public_key.valid() && self.private_key.is_object()
    }

    /// The backup payload: this key alone, never the extras.
    fn backup_payload(&self) -> Value {
        json!({ "keyId": self.key_id, "publicKey": self.public_key, "privateKey": self.private_key, "fingerprint": self.fingerprint })
    }

    fn has_key_id(&self, id: &str) -> bool {
        self.key_id == id || self.extra_keys.iter().any(|k| k.key_id == id)
    }
}

// ------------------------------------------------------------------ DM messages

fn aad(channel: &str) -> Vec<u8> {
    format!("hoffle-dm-e2ee-v1:{channel}").into_bytes()
}

fn wrap_key(secret: &SecretKey, peer: &PublicJwk, salt: &[u8], channel: &str, device_key_id: &str) -> Result<Aes256Gcm> {
    let shared = p256::ecdh::diffie_hellman(secret.to_nonzero_scalar(), peer.to_key()?.as_affine());
    let hk = Hkdf::<Sha256>::new(Some(salt), shared.raw_secret_bytes().as_slice());
    let mut okm = [0u8; 32];
    hk.expand(format!("hoffle-dm-e2ee-v1:{channel}:{device_key_id}").as_bytes(), &mut okm).map_err(|_| anyhow!("hkdf"))?;
    Ok(Aes256Gcm::new_from_slice(&okm).map_err(|_| anyhow!("key"))?)
}

#[derive(Clone, Debug)]
pub struct DeviceKey {
    pub id: String,
    pub public: PublicJwk,
    pub fingerprint: String,
    pub label: String,
}

/// encryptDmMessage(): the "e2ee:v1:…" string for every key given.
pub fn encrypt_message(plaintext: &str, channel: &str, keys: &[DeviceKey]) -> Result<String> {
    let mut unique: HashMap<&str, &PublicJwk> = HashMap::new();
    for key in keys {
        if !key.id.is_empty() && key.public.valid() {
            unique.insert(key.id.as_str(), &key.public);
        }
    }
    if unique.is_empty() {
        return Err(anyhow!("No valid P-256 public keys provided for DM encryption."));
    }
    let content_key: [u8; 32] = random();
    let content_iv: [u8; 12] = random();
    let cipher = Aes256Gcm::new_from_slice(&content_key).map_err(|_| anyhow!("key"))?;
    let ct = cipher
        .encrypt(Nonce::from_slice(&content_iv), Payload { msg: plaintext.as_bytes(), aad: &aad(channel) })
        .map_err(|_| anyhow!("encrypt"))?;
    let ephemeral = SecretKey::random(&mut OsRng);
    let epk = PublicJwk::of(&ephemeral.public_key());
    let mut wrapped = serde_json::Map::new();
    for (id, public) in unique {
        let wrap = wrap_key(&ephemeral, public, &content_iv, channel, id)?;
        let wrap_iv: [u8; 12] = random();
        let wk = wrap.encrypt(Nonce::from_slice(&wrap_iv), content_key.as_slice()).map_err(|_| anyhow!("wrap"))?;
        wrapped.insert(id.to_string(), json!({ "iv": b64(&wrap_iv), "wk": b64(&wk) }));
    }
    let envelope = json!({ "v": 1, "alg": "ECDH-P256-HKDF-AES256GCM", "epk": epk, "iv": b64(&content_iv), "ct": b64(&ct), "keys": wrapped });
    Ok(format!("{PREFIX}{}", b64(envelope.to_string().as_bytes())))
}

/// decryptDmMessage(): the text, or None when it was not for this key, was changed, or is another channel's.
pub fn decrypt_message(encoded: &str, channel: &str, key_id: &str, secret: &SecretKey) -> Option<String> {
    let body = encoded.strip_prefix(PREFIX)?;
    let envelope: Value = serde_json::from_slice(&unb64(body).ok()?).ok()?;
    if envelope["v"] != 1 || envelope["alg"] != "ECDH-P256-HKDF-AES256GCM" {
        return None;
    }
    let epk: PublicJwk = serde_json::from_value(envelope["epk"].clone()).ok().filter(PublicJwk::valid)?;
    let entry = envelope["keys"].get(key_id)?;
    let content_iv = unb64(envelope["iv"].as_str()?).ok()?;
    let wrap = wrap_key(secret, &epk, &content_iv, channel, key_id).ok()?;
    let wrap_iv = unb64(entry["iv"].as_str()?).ok()?;
    let content_key = wrap.decrypt(Nonce::from_slice(&wrap_iv), unb64(entry["wk"].as_str()?).ok()?.as_slice()).ok()?;
    let cipher = Aes256Gcm::new_from_slice(&content_key).ok()?;
    let plain = cipher.decrypt(Nonce::from_slice(&content_iv), Payload { msg: &unb64(envelope["ct"].as_str()?).ok()?, aad: &aad(channel) }).ok()?;
    String::from_utf8(plain).ok()
}

// ------------------------------------------------------------------ key backup

/// What the server keeps: opaque to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub v: u32,
    pub kdf: String,
    pub iterations: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    pub salt: String,
    pub iv: String,
    pub ct: String,
}

fn backup_cipher(secret: &str, salt: &[u8], iterations: u32) -> Result<Aes256Gcm> {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(secret.as_bytes(), salt, iterations, &mut key);
    Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow!("key"))
}

/// encryptKeyBackup().
pub fn encrypt_backup(identity: &Identity, passphrase: &str, mode: &str) -> Result<Backup> {
    let secret = if mode == "password" { passphrase.to_string() } else { passphrase.trim().to_string() };
    if if mode == "password" { secret.is_empty() } else { secret.chars().count() < 6 } {
        return Err(anyhow!("Recovery PIN or passphrase must be at least 6 characters."));
    }
    let salt: [u8; 16] = random();
    let iv: [u8; 12] = random();
    let cipher = backup_cipher(&secret, &salt, BACKUP_ITERATIONS)?;
    let payload = identity.backup_payload().to_string();
    let ct = cipher.encrypt(Nonce::from_slice(&iv), Payload { msg: payload.as_bytes(), aad: BACKUP_AAD.as_bytes() }).map_err(|_| anyhow!("encrypt"))?;
    Ok(Backup { v: 1, kdf: "PBKDF2-SHA256".into(), iterations: BACKUP_ITERATIONS, mode: Some(mode.to_string()), salt: b64(&salt), iv: b64(&iv), ct: b64(&ct) })
}

/// decryptKeyBackup(): the restored identity, or None when the secret is wrong.
pub fn decrypt_backup(backup: &Backup, passphrase: &str) -> Option<Identity> {
    if backup.v != 1 || backup.kdf != "PBKDF2-SHA256" || !(100_000..=2_000_000).contains(&backup.iterations) {
        return None;
    }
    let secret = if backup.mode.as_deref() == Some("password") { passphrase.to_string() } else { passphrase.trim().to_string() };
    if secret.is_empty() {
        return None;
    }
    let cipher = backup_cipher(&secret, &unb64(&backup.salt).ok()?, backup.iterations).ok()?;
    let plain = cipher.decrypt(Nonce::from_slice(&unb64(&backup.iv).ok()?), Payload { msg: &unb64(&backup.ct).ok()?, aad: BACKUP_AAD.as_bytes() }).ok()?;
    let identity: Identity = serde_json::from_slice(&plain).ok()?;
    (identity.valid() && identity.private_key.is_object()).then_some(Identity { extra_keys: Vec::new(), ..identity })
}

// ------------------------------------------------------------------ the store (this computer's keys)

#[derive(Default)]
struct State {
    user_id: String,
    identity: Option<Identity>,
    registered: HashSet<String>,
    bundles: HashMap<String, (Instant, Bundle)>,
    dm_channels: HashSet<String>,
    /// Channels the server said are not DMs (the keys call is refused): never encrypted.
    not_dm: HashSet<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE.lock().unwrap();
    f(guard.get_or_insert_with(State::default))
}

fn store_path(user_id: &str) -> Option<PathBuf> {
    let dir = match std::env::var_os("HOFFLE_E2EE_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => dirs::config_dir()?.join("Hoffle Lite").join("e2ee"),
    };
    let safe: String = user_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (!safe.is_empty()).then(|| dir.join(format!("{safe}.json")))
}

fn read_identity(user_id: &str) -> Option<Identity> {
    let text = std::fs::read_to_string(store_path(user_id)?).ok()?;
    serde_json::from_str::<Identity>(&text).ok().filter(Identity::valid)
}

fn write_identity(user_id: &str, identity: &Identity) {
    let Some(path) = store_path(user_id) else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(identity) {
        let _ = std::fs::write(&path, text);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
    }
}

/// Signed in as `user_id`: loads this computer's key for them, making one the first time.
pub fn init(user_id: &str) {
    if user_id.is_empty() {
        return;
    }
    with(|s| {
        if s.user_id == user_id && s.identity.is_some() {
            return;
        }
        let identity = read_identity(user_id).unwrap_or_else(|| {
            let fresh = Identity::generate();
            write_identity(user_id, &fresh);
            fresh
        });
        *s = State { user_id: user_id.to_string(), identity: Some(identity), dm_channels: std::mem::take(&mut s.dm_channels), ..State::default() };
    });
}

/// Which channels are DMs (only those are encrypted).
pub fn set_dm_channels(ids: impl IntoIterator<Item = String>) {
    with(|s| s.dm_channels = ids.into_iter().collect());
}

pub fn is_dm(channel: &str) -> bool {
    with(|s| s.dm_channels.contains(channel))
}

pub fn my_key_id() -> Option<String> {
    with(|s| s.identity.as_ref().map(|i| i.key_id.clone()))
}

/// ensureMyE2eeKey(): this device's public key registered with the server (once per run).
pub fn ensure_registered(client: &crate::api::Client) {
    let Some((user, identity)) = with(|s| s.identity.clone().map(|i| (s.user_id.clone(), i))) else { return };
    let reg = format!("{user}:{}", identity.key_id);
    if with(|s| s.registered.contains(&reg)) {
        return;
    }
    let body = json!({ "keyId": identity.key_id, "publicKey": identity.public_key, "deviceLabel": "Desktop App" });
    if client.settings_post("/api/e2ee/keys", body).is_ok() {
        with(|s| s.registered.insert(reg));
    }
}

// ------------------------------------------------------------------ DM key bundles

#[derive(Clone, Debug)]
pub struct Bundle {
    pub ready: bool,
    pub all_keys: Vec<DeviceKey>,
    pub safety_number: Option<String>,
}

pub fn invalidate_bundles() {
    with(|s| s.bundles.clear());
}

/// getDmKeyBundle(): the public keys of everyone in the DM, cached for a minute.
pub fn key_bundle(client: &crate::api::Client, channel: &str, force: bool) -> Option<Bundle> {
    fetch_bundle(client, channel, force).ok()
}

/// The same, with why it failed: the server refuses the keys of a channel that is not our DM.
fn fetch_bundle(client: &crate::api::Client, channel: &str, force: bool) -> Result<Bundle, String> {
    if !force && let Some(found) = with(|s| s.bundles.get(channel).filter(|(at, _)| at.elapsed() < BUNDLE_TTL).map(|(_, b)| b.clone())) {
        return Ok(found);
    }
    let reply = client.settings_get(&format!("/api/e2ee/keys?channelId={}", urlencode(channel))).map_err(|e| e.to_string())?;
    let members = reply["members"].as_array().cloned().unwrap_or_default();
    let mut all_keys = Vec::new();
    let mut ready = !members.is_empty();
    for member in &members {
        let keys = member["keys"].as_array().cloned().unwrap_or_default();
        if keys.is_empty() {
            ready = false;
        }
        for key in keys {
            if let (Some(id), Ok(public)) = (key["id"].as_str(), serde_json::from_value::<PublicJwk>(key["publicKey"].clone())) {
                all_keys.push(DeviceKey { id: id.to_string(), public, fingerprint: key["fingerprint"].as_str().unwrap_or("").to_string(), label: key["deviceLabel"].as_str().unwrap_or("").to_string() });
            }
        }
    }
    let safety = (ready && !all_keys.is_empty()).then(|| safety_number(&all_keys.iter().map(|k| k.public.clone()).collect::<Vec<_>>()));
    let bundle = Bundle { ready, all_keys, safety_number: safety };
    with(|s| s.bundles.insert(channel.to_string(), (Instant::now(), bundle.clone())));
    Ok(bundle)
}

fn urlencode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// encryptForDm(): the wire text and whether it was encrypted. As on the web, whatever channel it
/// is asked about, the server decides: it only hands out keys for our own DMs. The text goes out
/// plain only when the server says it is no DM, or the other side has no key yet (what the web
/// does); when the answer cannot be had at all the send fails rather than leak a DM's words.
pub fn encrypt_for_dm(client: &crate::api::Client, channel: &str, plaintext: &str) -> Result<(String, bool), String> {
    let plain = (plaintext.to_string(), false);
    if channel.is_empty() || plaintext.is_empty() {
        return Ok(plain);
    }
    let Some(identity) = with(|s| s.identity.clone()) else { return Ok(plain) };
    if with(|s| s.not_dm.contains(channel)) {
        return Ok(plain);
    }
    let not_member = |e: &str| e.contains("not a member of that DM");
    let mut bundle = match fetch_bundle(client, channel, false) {
        Ok(b) => b,
        Err(e) if not_member(&e) => {
            with(|s| s.not_dm.insert(channel.to_string()));
            return Ok(plain);
        }
        Err(_) => return Err("Could not check this conversation's encryption. Message not sent.".into()),
    };
    if !bundle.ready {
        // One forced refresh in case the other user just came online.
        bundle = fetch_bundle(client, channel, true).map_err(|_| "Could not check this conversation's encryption. Message not sent.".to_string())?;
    }
    if !bundle.ready {
        return Ok(plain);
    }
    let mut keys = bundle.all_keys;
    // This device's own key always goes in, even when the server's list lags.
    if !keys.iter().any(|k| k.id == identity.key_id) {
        keys.push(DeviceKey { id: identity.key_id.clone(), public: identity.public_key.clone(), fingerprint: identity.fingerprint.clone(), label: String::new() });
    }
    match encrypt_message(plaintext, channel, &keys) {
        Ok(content) => Ok((content, true)),
        Err(_) => Ok(plain),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decrypted {
    Plain,
    Decrypted,
    Undecryptable,
}

/// decryptDmText(): own key first, then the keys kept from earlier restores.
pub fn decrypt_text(channel: &str, text: &str) -> (String, Decrypted) {
    if !is_encrypted(text) {
        return (text.to_string(), Decrypted::Plain);
    }
    let Some(identity) = with(|s| s.identity.clone()) else { return (FALLBACK_TEXT.into(), Decrypted::Undecryptable) };
    for key in std::iter::once(&identity).chain(identity.extra_keys.iter()) {
        if let Ok(secret) = key.secret()
            && let Some(plain) = decrypt_message(text, channel, &key.key_id, &secret)
        {
            return (plain, Decrypted::Decrypted);
        }
    }
    (FALLBACK_TEXT.into(), Decrypted::Undecryptable)
}

/// Decrypts a message in place: its text (and the text of a reply it quotes).
pub fn decrypt_in_place(message: &mut crate::model::Message) {
    let channel = message.channel_id.clone().unwrap_or_default();
    if is_encrypted(&message.text) {
        let (text, state) = decrypt_text(&channel, &message.text);
        message.text = if state == Decrypted::Undecryptable { crate::i18n::t("message.e2eeUndecryptable") } else { text };
        message.e2ee = Some(if state == Decrypted::Undecryptable { "undecryptable" } else { "decrypted" }.to_string());
    }
    if let Some(reply) = message.reply_preview.as_mut()
        && is_encrypted(&reply.text)
    {
        let (text, state) = decrypt_text(&channel, &reply.text);
        reply.text = if state == Decrypted::Decrypted { text.chars().take(120).collect() } else { FALLBACK_TEXT.to_string() };
    }
}

/// A reply whose quoted text could not be opened gets the parent's text when the parent is in the page.
pub fn fill_reply_previews(messages: &mut [crate::model::Message]) {
    let parents: HashMap<String, String> = messages.iter().filter(|m| m.e2ee.as_deref() == Some("decrypted")).map(|m| (m.id.clone(), m.text.clone())).collect();
    for message in messages.iter_mut() {
        if let (Some(parent), Some(preview)) = (message.reply_to.as_ref().and_then(|id| parents.get(id)), message.reply_preview.as_mut())
            && preview.text == FALLBACK_TEXT
        {
            preview.text = parent.chars().take(120).collect();
        }
    }
}

// ------------------------------------------------------------------ backup, against the server

#[derive(Clone, Debug, Default)]
pub struct BackupStatus {
    pub has_backup: bool,
    pub matches_this_device: bool,
    /// "password" or "pin".
    pub mode: String,
    pub key_id: String,
    pub updated_at: String,
    pub backup: Option<Backup>,
}

/// getKeyBackupStatus().
pub fn backup_status(client: &crate::api::Client) -> BackupStatus {
    let Ok(reply) = client.settings_get("/api/e2ee/backup") else { return BackupStatus::default() };
    let backup: Option<Backup> = serde_json::from_value(reply["backup"].clone()).ok();
    let (Some(key_id), Some(backup)) = (reply["keyId"].as_str(), backup) else { return BackupStatus::default() };
    if reply["hasBackup"] != true {
        return BackupStatus::default();
    }
    let mine = with(|s| s.identity.as_ref().is_some_and(|i| i.has_key_id(key_id)));
    BackupStatus {
        has_backup: true,
        matches_this_device: mine,
        mode: backup.mode.clone().unwrap_or_else(|| "pin".into()),
        key_id: key_id.to_string(),
        updated_at: reply["updatedAt"].as_str().unwrap_or("").to_string(),
        backup: Some(backup),
    }
}

/// createKeyBackup(): this device's key under `passphrase`, saved on the server.
pub fn create_backup(client: &crate::api::Client, passphrase: &str, mode: &str) -> Result<()> {
    let identity = with(|s| s.identity.clone()).ok_or_else(|| anyhow!("Encryption is not available on this device."))?;
    let backup = encrypt_backup(&identity, passphrase, mode)?;
    client.settings_post("/api/e2ee/backup", json!({ "keyId": identity.key_id, "backup": backup }))?;
    Ok(())
}

/// restoreKeyBackup(): the backed-up key becomes this device's, the old one kept so no message is lost.
pub fn restore_backup(client: &crate::api::Client, passphrase: &str) -> Result<(), String> {
    let status = backup_status(client);
    let Some(backup) = status.backup.filter(|_| status.has_backup) else { return Err("No encrypted backup found.".into()) };
    let Some(restored) = decrypt_backup(&backup, passphrase) else { return Err("Wrong recovery passphrase or code.".into()) };
    let next = with(|s| {
        let current = s.identity.clone();
        let mut extras: Vec<Identity> = Vec::new();
        if let Some(cur) = &current {
            if cur.key_id != restored.key_id {
                extras.push(Identity { extra_keys: Vec::new(), ..cur.clone() });
            }
            for k in &cur.extra_keys {
                if k.key_id != restored.key_id {
                    extras.push(k.clone());
                }
            }
        }
        let next = Identity { extra_keys: extras, ..restored };
        write_identity(&s.user_id, &next);
        s.identity = Some(next.clone());
        s.bundles.clear();
        next
    });
    let _ = client.settings_post("/api/e2ee/keys", json!({ "keyId": next.key_id, "publicKey": next.public_key, "deviceLabel": "Desktop App" }));
    let reg = format!("{}:{}", with(|s| s.user_id.clone()), next.key_id);
    with(|s| s.registered.insert(reg));
    Ok(())
}

/// deleteKeyBackup().
pub fn delete_backup(client: &crate::api::Client) -> Result<()> {
    client.settings_delete("/api/e2ee/backup", json!({}))?;
    Ok(())
}

static PENDING_PASSWORD: Mutex<Option<String>> = Mutex::new(None);

/// A password that signed in but still waits for its second factor.
pub fn hold_password(password: &str) {
    *PENDING_PASSWORD.lock().unwrap() = Some(password.to_string());
}

pub fn take_held_password() -> Option<String> {
    PENDING_PASSWORD.lock().unwrap().take()
}

/// syncE2eeBackupWithPassword(): after a password sign-in. No backup yet: one under the password.
/// A password backup from another device this one lacks: restored. A PIN backup is left alone.
pub fn sync_with_password(client: &crate::api::Client, user_id: &str, password: &str) {
    if user_id.is_empty() || password.is_empty() {
        return;
    }
    init(user_id);
    let status = backup_status(client);
    if !status.has_backup {
        let _ = create_backup(client, password, "password");
    } else if status.mode == "password" && !status.matches_this_device {
        let _ = restore_backup(client, password);
    }
}

/// rekeyPasswordBackupIfActive(): a changed password re-protects a password-mode backup.
pub fn rekey_password_backup(client: &crate::api::Client, new_password: &str) {
    if new_password.is_empty() {
        return;
    }
    let status = backup_status(client);
    if status.has_backup && status.mode == "password" && status.matches_this_device {
        let _ = create_backup(client, new_password, "password");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(identity: &Identity) -> DeviceKey {
        DeviceKey { id: identity.key_id.clone(), public: identity.public_key.clone(), fingerprint: identity.fingerprint.clone(), label: String::new() }
    }

    #[test]
    fn message_round_trip_and_channel_binding() {
        let (a, b) = (Identity::generate(), Identity::generate());
        let wire = encrypt_message("merhaba 🌈", "chan-1", &[device(&a), device(&b)]).unwrap();
        assert!(wire.starts_with(PREFIX));
        for who in [&a, &b] {
            assert_eq!(decrypt_message(&wire, "chan-1", &who.key_id, &who.secret().unwrap()).as_deref(), Some("merhaba 🌈"));
        }
        assert!(decrypt_message(&wire, "chan-2", &a.key_id, &a.secret().unwrap()).is_none());
        let stranger = Identity::generate();
        assert!(decrypt_message(&wire, "chan-1", &stranger.key_id, &stranger.secret().unwrap()).is_none());
    }

    #[test]
    fn backup_round_trip() {
        let a = Identity::generate();
        let backup = encrypt_backup(&a, "123456", "pin").unwrap();
        let back = decrypt_backup(&backup, " 123456 ").unwrap();
        assert_eq!(back.key_id, a.key_id);
        assert!(decrypt_backup(&backup, "654321").is_none());
        let pw = encrypt_backup(&a, " space ", "password").unwrap();
        assert!(decrypt_backup(&pw, "space").is_none());
        assert!(decrypt_backup(&pw, " space ").is_some());
    }

    #[test]
    fn fingerprint_and_safety_shapes() {
        let a = Identity::generate();
        assert_eq!(a.fingerprint.split(' ').count(), 8);
        assert!(a.public_key.valid());
        let n = safety_number(&[a.public_key.clone()]);
        assert_eq!(n.split(' ').count(), 6);
        assert_eq!(recovery_code().len(), 29);
    }
}
