"use client";

import "../federated-sign-in.css";
import { useEffect, useState } from "react";
import { apiFetch, apiUrl } from "../lib/client";
import { useI18n } from "../lib/i18n-context";

/**
 * The "Other Hoffle" tab on the sign-in screen (docs/federation.md). Only
 * offered when this Hoffle takes part in federation. Continuing sends the
 * browser to /api/federation/start, which asks the person's own Hoffle to
 * vouch for them.
 */
export function useFederationEnabled(skip: boolean) {
  const [enabled, setEnabled] = useState(false);
  useEffect(() => {
    if (skip) return;
    apiFetch<{ enabled: boolean }>("/api/federation/login-info")
      .then((info) => setEnabled(info.enabled))
      .catch(() => setEnabled(false));
  }, [skip]);
  return enabled && !skip;
}

export function startFederatedSignIn(home: string, invite: string) {
  if (!home.trim()) return;
  const query = new URLSearchParams({ home: home.trim(), ...(invite.trim() ? { invite: invite.trim() } : {}) });
  window.location.assign(apiUrl(`/api/federation/start?${query}`));
}

/** The address field; the card's own submit button continues. */
export function FederatedFields({ home, onHome }: { home: string; onHome: (value: string) => void }) {
  const { t } = useI18n();
  return (
    <>
      <label htmlFor="huddle-home">{t("federation.gate.label")}</label>
      <input
        id="huddle-home"
        value={home}
        onChange={(event) => onHome(event.target.value)}
        placeholder={t("federation.gate.placeholder")}
        inputMode="url"
        autoCapitalize="none"
        autoCorrect="off"
        autoComplete="url"
        spellCheck={false}
        autoFocus
      />
      <p className="auth-federated-hint">{t("federation.gate.hint")}</p>
    </>
  );
}
