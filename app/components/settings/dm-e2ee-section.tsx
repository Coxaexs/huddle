"use client";

import { useCallback, useEffect, useState, type FormEvent } from "react";
import { useI18n } from "@/app/lib/i18n-context";
import {
  createKeyBackup,
  deleteKeyBackup,
  getKeyBackupStatus,
  isWebCryptoAvailable,
  restoreKeyBackup,
  type KeyBackupStatus,
} from "@/app/lib/dm-e2ee-store";

interface DmEncryptionBackupSectionProps {
  userId: string;
}

/**
 * Settings -> Password & Security section for managing Encrypted DM Backup:
 *   - By default, DMs auto-sync via the user's account password on login.
 *   - Users can optionally protect their DM history with a separate 6-digit PIN.
 */
export function DmEncryptionBackupSection({ userId }: DmEncryptionBackupSectionProps) {
  const { t } = useI18n();
  const [status, setStatus] = useState<KeyBackupStatus | null>(null);
  const [pin, setPin] = useState("");
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!userId || !isWebCryptoAvailable()) return;
    setStatus(await getKeyBackupStatus(userId));
  }, [userId]);

  useEffect(() => {
    void load();
  }, [load]);

  if (!isWebCryptoAvailable() || !status) return null;

  const needsRestore = status.hasBackup && !status.matchesThisDevice;
  const isPinMode = status.hasBackup && status.mode === "pin";
  const isPasswordMode = status.hasBackup && status.mode === "password";

  async function handleSavePin(e: FormEvent) {
    e.preventDefault();
    const cleaned = pin.replace(/\D/g, "");
    if (!/^\d{6}$/.test(cleaned)) {
      setError(t("header.e2eeBackupPinInvalid"));
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await createKeyBackup(userId, cleaned, "pin");
      setPin("");
      setEditing(false);
      setNotice(t("header.e2eeBackupSaved"));
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not save PIN.");
    } finally {
      setBusy(false);
    }
  }

  async function handleRestore(e: FormEvent) {
    e.preventDefault();
    const trimmed = pin.trim();
    if (!trimmed) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const res = await restoreKeyBackup(userId, trimmed);
      if (!res.ok) {
        setError(res.error || "Wrong PIN.");
      } else {
        setPin("");
        setNotice(t("header.e2eeBackupRestored"));
        await load();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not unlock backup.");
    } finally {
      setBusy(false);
    }
  }

  async function handleRemovePin() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await deleteKeyBackup();
      setEditing(false);
      setPin("");
      setNotice(t("header.e2eeBackupRemoved"));
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not remove PIN.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <section
      className="profile-studio-section"
      data-settings-anchor="dm-e2ee"
      data-settings-label={t("header.e2eeBackupTitle")}
    >
      <h3 className="profile-studio-section-title">{t("header.e2eeBackupTitle")}</h3>

      {needsRestore ? (
        <form onSubmit={handleRestore}>
          <p className="modal-hint">{t("header.e2eeBackupRestoreNeeded")}</p>
          <label htmlFor="settings-dm-pin-restore">{t("header.e2eeBackupPlaceholder")}</label>
          <input
            id="settings-dm-pin-restore"
            type="password"
            inputMode="numeric"
            value={pin}
            autoComplete="off"
            placeholder={t("header.e2eeBackupPinHint")}
            onChange={(e) => setPin(e.target.value)}
          />
          <button type="submit" className="primary" disabled={busy || !pin.trim()}>
            {busy ? t("header.e2eeBackupUnlocking") : t("header.e2eeBackupUnlock")}
          </button>
        </form>
      ) : isPinMode && !editing ? (
        <>
          <p className="modal-hint">{t("header.e2eeBackupActive")}</p>
          <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
            <button
              type="button"
              className="primary"
              onClick={() => {
                setEditing(true);
                setPin("");
                setError(null);
                setNotice(null);
              }}
            >
              {t("header.e2eeBackupChange")}
            </button>
            <button
              type="button"
              className="danger"
              disabled={busy}
              onClick={() => void handleRemovePin()}
            >
              {t("header.e2eeBackupDelete")}
            </button>
          </div>
        </>
      ) : (
        <form onSubmit={handleSavePin}>
          <p className="modal-hint">
            {isPasswordMode ? t("header.e2eeBackupAutoActive") : t("header.e2eeBackupMissing")}
          </p>
          <label htmlFor="settings-dm-pin">{t("header.e2eeBackupPlaceholder")}</label>
          <input
            id="settings-dm-pin"
            type="password"
            inputMode="numeric"
            maxLength={6}
            value={pin}
            autoComplete="off"
            placeholder={t("header.e2eeBackupPinHint")}
            onChange={(e) => setPin(e.target.value.replace(/\D/g, "").slice(0, 6))}
          />
          <button type="submit" className="primary" disabled={busy || pin.length !== 6}>
            {busy ? t("header.e2eeBackupSaving") : t("header.e2eeBackupSave")}
          </button>
        </form>
      )}

      {error && (
        <p className="modal-hint" style={{ color: "var(--rose, #f43f5e)", marginTop: "8px" }}>
          {error}
        </p>
      )}
      {notice && (
        <p className="modal-hint" style={{ color: "var(--mint, #34d399)", marginTop: "8px" }}>
          {notice}
        </p>
      )}
    </section>
  );
}
