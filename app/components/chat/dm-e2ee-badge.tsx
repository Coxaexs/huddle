"use client";

import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  Check,
  Copy,
  KeyRound,
  Lock,
  LockOpen,
  RefreshCw,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { generateRecoveryCode } from "@/lib/e2ee";
import { useI18n } from "@/app/lib/i18n-context";
import {
  createKeyBackup,
  deleteKeyBackup,
  getDmKeyBundle,
  getKeyBackupStatus,
  isWebCryptoAvailable,
  restoreKeyBackup,
  type DmKeyBundle,
  type KeyBackupStatus,
} from "@/app/lib/dm-e2ee-store";

interface DmE2eeBadgeProps {
  channelId: string;
  userId?: string;
}

/**
 * Compact E2EE status pill shown in DM headers.
 * Clicking it opens the E2EE dialog with Safety Number verification and
 * zero-knowledge Encrypted Key Backup / Restore for multi-device DM history.
 */
export function DmE2eeBadge({ channelId, userId }: DmE2eeBadgeProps) {
  const { t } = useI18n();
  const [bundle, setBundle] = useState<DmKeyBundle | null>(null);
  const [backupStatus, setBackupStatus] = useState<KeyBackupStatus | null>(null);
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const [copiedCode, setCopiedCode] = useState(false);

  const [passphrase, setPassphrase] = useState("");
  const [changingPassphrase, setChangingPassphrase] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);

  const refreshState = useCallback(async () => {
    if (!channelId || !isWebCryptoAvailable()) {
      setBundle(null);
      return;
    }
    const [b, bk] = await Promise.all([
      getDmKeyBundle(channelId),
      userId ? getKeyBackupStatus(userId) : Promise.resolve(null),
    ]);
    setBundle(b);
    if (bk) setBackupStatus(bk);
  }, [channelId, userId]);

  useEffect(() => {
    let cancelled = false;
    if (!channelId || !isWebCryptoAvailable()) {
      setBundle(null);
      return;
    }
    void Promise.all([
      getDmKeyBundle(channelId),
      userId ? getKeyBackupStatus(userId) : Promise.resolve(null),
    ]).then(([b, bk]) => {
      if (cancelled) return;
      setBundle(b);
      if (bk) setBackupStatus(bk);
    });
    return () => {
      cancelled = true;
    };
  }, [channelId, userId]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  if (!bundle) return null;

  const needsRestore = Boolean(backupStatus?.hasBackup && !backupStatus.matchesThisDevice);
  const isBackedUp = Boolean(backupStatus?.hasBackup && backupStatus.matchesThisDevice);

  const openModal = () => {
    setCopied(false);
    setCopiedCode(false);
    setError(null);
    setSuccess(null);
    setChangingPassphrase(false);
    setPassphrase("");
    setOpen(true);
    void refreshState();
  };

  async function handleSaveBackup(e: FormEvent) {
    e.preventDefault();
    if (!userId) return;
    const trimmed = passphrase.trim();
    if (trimmed.length < 6) {
      setError(t("header.e2eeBackupTooShort"));
      return;
    }
    setBusy(true);
    setError(null);
    setSuccess(null);
    try {
      await createKeyBackup(userId, trimmed, "pin");
      setSuccess(t("header.e2eeBackupSaved"));
      setChangingPassphrase(false);
      await refreshState();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not save backup.");
    } finally {
      setBusy(false);
    }
  }

  async function handleRestoreBackup(e: FormEvent) {
    e.preventDefault();
    if (!userId) return;
    const trimmed = passphrase.trim();
    if (!trimmed) return;
    setBusy(true);
    setError(null);
    setSuccess(null);
    try {
      const res = await restoreKeyBackup(userId, trimmed);
      if (!res.ok) {
        setError(res.error || "Could not unlock backup.");
      } else {
        setSuccess(t("header.e2eeBackupRestored"));
        setPassphrase("");
        await refreshState();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not unlock backup.");
    } finally {
      setBusy(false);
    }
  }

  async function handleDeleteBackup() {
    setBusy(true);
    setError(null);
    setSuccess(null);
    try {
      await deleteKeyBackup();
      setChangingPassphrase(false);
      setPassphrase("");
      await refreshState();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not delete backup.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <button
        type="button"
        onClick={openModal}
        className={
          bundle.ready
            ? "inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-semibold bg-emerald-500/15 text-emerald-400 border border-emerald-500/25 hover:bg-emerald-500/25 transition-colors flex-shrink-0 whitespace-nowrap cursor-pointer"
            : "inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-medium bg-[var(--line)]/60 text-[var(--muted)] hover:text-[var(--ink)] transition-colors flex-shrink-0 whitespace-nowrap cursor-pointer"
        }
        title={bundle.ready ? t("header.e2eeActiveTitle") : t("header.e2eePendingTitle")}
      >
        {bundle.ready ? (
          <Lock size={11} className="flex-shrink-0" />
        ) : (
          <LockOpen size={11} className="flex-shrink-0" />
        )}
        <span className="hidden sm:inline">
          {bundle.ready ? t("header.e2eeActive") : t("header.e2eePending")}
        </span>
        {needsRestore && (
          <span
            className="w-1.5 h-1.5 rounded-full bg-amber-400 flex-shrink-0"
            aria-hidden="true"
          />
        )}
      </button>

      {open && (
        <div
          className="fixed inset-0 z-[120] flex items-center justify-center bg-black/60 backdrop-blur-xs p-4"
          onClick={() => setOpen(false)}
          role="dialog"
          aria-modal="true"
          aria-label={t("header.e2eeDialogTitle")}
        >
          <div
            className="w-full max-w-md max-h-[90vh] overflow-y-auto rounded-2xl bg-[var(--panel)] border border-[var(--line)] shadow-2xl p-5 text-[var(--ink)]"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-3 mb-3">
              <div className="flex items-center gap-2">
                <ShieldCheck
                  size={20}
                  className={bundle.ready ? "text-emerald-400 flex-shrink-0" : "text-[var(--muted)] flex-shrink-0"}
                />
                <h2 className="text-base font-bold m-0">{t("header.e2eeDialogTitle")}</h2>
              </div>
              <button
                type="button"
                className="p-1 rounded-lg text-[var(--muted)] hover:text-[var(--ink)] hover:bg-[var(--line)]/50 cursor-pointer"
                onClick={() => setOpen(false)}
                aria-label={t("header.e2eeClose")}
              >
                <X size={16} />
              </button>
            </div>

            <p className="text-xs text-[var(--muted)] leading-relaxed mb-4">
              {bundle.ready ? t("header.e2eeDialogDesc") : t("header.e2eePendingTitle")}
            </p>

            {bundle.ready && bundle.safetyNumber && (
              <div className="rounded-xl bg-[var(--bg)] border border-[var(--line)] p-3.5 mb-4">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-[var(--muted)]">
                    {t("header.e2eeSafetyNumber")}
                  </span>
                  <button
                    type="button"
                    className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--lavender)] hover:underline cursor-pointer"
                    onClick={() => {
                      if (!bundle.safetyNumber) return;
                      void navigator.clipboard?.writeText(bundle.safetyNumber).then(() => {
                        setCopied(true);
                        window.setTimeout(() => setCopied(false), 2000);
                      });
                    }}
                  >
                    {copied ? <Check size={12} /> : <Copy size={12} />}
                    <span>{copied ? t("header.e2eeCopied") : t("header.e2eeCopy")}</span>
                  </button>
                </div>
                <div className="font-mono text-sm tracking-widest text-center py-1 select-all text-[var(--ink)]">
                  {bundle.safetyNumber}
                </div>
                <p className="text-[11px] text-[var(--muted)] text-center mt-2 mb-0">
                  {t("header.e2eeSafetyHint")}
                </p>
              </div>
            )}

            {userId && backupStatus && (
              <div className="rounded-xl bg-[var(--bg)] border border-[var(--line)] p-3.5 mb-3">
                <div className="flex items-center gap-2 mb-2">
                  <KeyRound size={15} className="text-[var(--lavender)] flex-shrink-0" />
                  <span className="text-xs font-bold text-[var(--ink)]">
                    {t("header.e2eeBackupTitle")}
                  </span>
                </div>

                {needsRestore ? (
                  <form onSubmit={handleRestoreBackup} className="space-y-2.5">
                    <p className="text-xs text-amber-300/90 leading-relaxed m-0">
                      {t("header.e2eeBackupRestoreNeeded")}
                    </p>
                    <input
                      type="password"
                      value={passphrase}
                      onChange={(e) => setPassphrase(e.target.value)}
                      placeholder={t("header.e2eeBackupPlaceholder")}
                      className="w-full px-3 py-2 rounded-lg text-xs bg-[var(--panel)] border border-[var(--line)] text-[var(--ink)] focus:outline-none focus:border-[var(--lavender)]"
                      autoComplete="off"
                    />
                    <button
                      type="submit"
                      disabled={busy || !passphrase.trim()}
                      className="w-full py-2 px-3 rounded-lg text-xs font-semibold bg-[var(--lavender)] text-[#0d0b1a] hover:opacity-90 disabled:opacity-50 cursor-pointer"
                    >
                      {busy ? t("header.e2eeBackupUnlocking") : t("header.e2eeBackupUnlock")}
                    </button>
                  </form>
                ) : isBackedUp && !changingPassphrase ? (
                  <div className="space-y-2.5">
                    <p className="text-xs text-emerald-400/90 leading-relaxed m-0">
                      {backupStatus.mode === "password"
                        ? t("header.e2eeBackupAutoActive")
                        : t("header.e2eeBackupActive")}
                    </p>
                    {backupStatus.mode === "pin" && (
                      <div className="flex items-center gap-2 pt-1">
                        <button
                          type="button"
                          onClick={() => {
                            setChangingPassphrase(true);
                            setPassphrase("");
                            setError(null);
                            setSuccess(null);
                          }}
                          className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-[11px] font-semibold bg-[var(--panel)] border border-[var(--line)] hover:border-[var(--lavender)] cursor-pointer"
                        >
                          <RefreshCw size={12} />
                          <span>{t("header.e2eeBackupChange")}</span>
                        </button>
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => void handleDeleteBackup()}
                          className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-[11px] font-semibold text-rose-400 bg-[var(--panel)] border border-[var(--line)] hover:border-rose-400/50 cursor-pointer"
                        >
                          <Trash2 size={12} />
                          <span>{t("header.e2eeBackupDelete")}</span>
                        </button>
                      </div>
                    )}
                  </div>
                ) : (
                  <form onSubmit={handleSaveBackup} className="space-y-2.5">
                    <p className="text-xs text-[var(--muted)] leading-relaxed m-0">
                      {t("header.e2eeBackupMissing")}
                    </p>
                    <div className="flex gap-1.5">
                      <input
                        type="text"
                        value={passphrase}
                        onChange={(e) => {
                          setPassphrase(e.target.value);
                          setCopiedCode(false);
                        }}
                        placeholder={t("header.e2eeBackupPlaceholder")}
                        className="flex-1 min-w-0 px-3 py-2 rounded-lg text-xs font-mono bg-[var(--panel)] border border-[var(--line)] text-[var(--ink)] focus:outline-none focus:border-[var(--lavender)]"
                        autoComplete="off"
                      />
                      <button
                        type="button"
                        onClick={() => {
                          const code = generateRecoveryCode();
                          setPassphrase(code);
                          setCopiedCode(false);
                        }}
                        className="px-2.5 py-2 rounded-lg text-[11px] font-semibold bg-[var(--panel)] border border-[var(--line)] hover:border-[var(--lavender)] whitespace-nowrap cursor-pointer"
                      >
                        {t("header.e2eeBackupGenerate")}
                      </button>
                    </div>
                    {passphrase.trim().length >= 6 && (
                      <div className="flex items-center justify-between gap-2">
                        <button
                          type="button"
                          onClick={() => {
                            void navigator.clipboard?.writeText(passphrase.trim()).then(() => {
                              setCopiedCode(true);
                              window.setTimeout(() => setCopiedCode(false), 2000);
                            });
                          }}
                          className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--lavender)] hover:underline cursor-pointer"
                        >
                          {copiedCode ? <Check size={12} /> : <Copy size={12} />}
                          <span>{copiedCode ? t("header.e2eeCopied") : t("header.e2eeCopy")}</span>
                        </button>
                      </div>
                    )}
                    <button
                      type="submit"
                      disabled={busy || passphrase.trim().length < 6}
                      className="w-full py-2 px-3 rounded-lg text-xs font-semibold bg-emerald-500 text-[#06251a] hover:bg-emerald-400 disabled:opacity-50 cursor-pointer"
                    >
                      {busy ? t("header.e2eeBackupSaving") : t("header.e2eeBackupSave")}
                    </button>
                  </form>
                )}

                {error && (
                  <p className="text-xs text-rose-400 mt-2 mb-0">{error}</p>
                )}
                {success && (
                  <p className="text-xs text-emerald-400 mt-2 mb-0">{success}</p>
                )}
              </div>
            )}

            <div className="flex justify-end mt-4">
              <button
                type="button"
                className="px-3.5 py-1.5 rounded-lg text-xs font-semibold bg-[var(--line)] hover:bg-[var(--line)]/80 text-[var(--ink)] cursor-pointer"
                onClick={() => setOpen(false)}
              >
                {t("header.e2eeClose")}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
