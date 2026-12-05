"use client";

import { useEffect, useState } from "react";
import { Check, Copy, Lock, LockOpen, ShieldCheck, X } from "lucide-react";
import { useI18n } from "@/app/lib/i18n-context";
import {
  getDmKeyBundle,
  isWebCryptoAvailable,
  type DmKeyBundle,
} from "@/app/lib/dm-e2ee-store";

interface DmE2eeBadgeProps {
  channelId: string;
}

/**
 * Compact E2EE status pill shown in DM headers.
 * Clicking it when active opens the conversation's Safety Number dialog.
 */
export function DmE2eeBadge({ channelId }: DmE2eeBadgeProps) {
  const { t } = useI18n();
  const [bundle, setBundle] = useState<DmKeyBundle | null>(null);
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!channelId || !isWebCryptoAvailable()) {
      setBundle(null);
      return;
    }
    let cancelled = false;
    void getDmKeyBundle(channelId).then((res) => {
      if (!cancelled) setBundle(res);
    });
    return () => {
      cancelled = true;
    };
  }, [channelId]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  if (!bundle) return null;

  if (!bundle.ready) {
    return (
      <span
        className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-medium bg-[var(--line)]/60 text-[var(--muted)] flex-shrink-0 whitespace-nowrap select-none"
        title={t("header.e2eePendingTitle")}
      >
        <LockOpen size={11} className="flex-shrink-0" />
        <span className="hidden sm:inline">{t("header.e2eePending")}</span>
      </span>
    );
  }

  return (
    <>
      <button
        type="button"
        onClick={() => {
          setCopied(false);
          setOpen(true);
        }}
        className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-semibold bg-emerald-500/15 text-emerald-400 border border-emerald-500/25 hover:bg-emerald-500/25 transition-colors flex-shrink-0 whitespace-nowrap cursor-pointer"
        title={t("header.e2eeActiveTitle")}
      >
        <Lock size={11} className="flex-shrink-0" />
        <span className="hidden sm:inline">{t("header.e2eeActive")}</span>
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
            className="w-full max-w-md rounded-2xl bg-[var(--panel)] border border-[var(--line)] shadow-2xl p-5 text-[var(--ink)]"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-3 mb-3">
              <div className="flex items-center gap-2">
                <ShieldCheck size={20} className="text-emerald-400 flex-shrink-0" />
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
              {t("header.e2eeDialogDesc")}
            </p>

            {bundle.safetyNumber && (
              <div className="rounded-xl bg-[var(--bg)] border border-[var(--line)] p-3.5 mb-3">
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
