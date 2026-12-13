"use client";

import "../federated-sign-in.css";
import { useEffect, useState } from "react";
import { Globe } from "lucide-react";
import { apiFetch, apiUrl } from "../lib/client";
import { useI18n } from "../lib/i18n-context";

/**
 * "Have an account on another Hoffle?" on the sign-in screen (docs/federation.md).
 * Only shows when this Hoffle takes part in federation. Sends the browser to
 * /api/federation/start, which asks the person's own Hoffle to vouch for them.
 */
export function FederatedSignIn({ invite }: { invite: string }) {
  const { t } = useI18n();
  const [enabled, setEnabled] = useState(false);
  const [home, setHome] = useState("");

  useEffect(() => {
    apiFetch<{ enabled: boolean }>("/api/federation/login-info")
      .then((info) => setEnabled(info.enabled))
      .catch(() => setEnabled(false));
  }, []);

  if (!enabled) return null;
  const go = () => {
    if (!home.trim()) return;
    const query = new URLSearchParams({ home: home.trim(), ...(invite.trim() ? { invite: invite.trim() } : {}) });
    window.location.assign(apiUrl(`/api/federation/start?${query}`));
  };
  // A div, not a form: this sits inside the sign-in form, and forms can't nest.
  return (
    <div className="auth-oauth-box auth-federated">
      <div className="auth-oauth-divider">{t("federation.gate.title")}</div>
      <div className="auth-oauth-row">
        <input
          className="auth-federated-input"
          value={home}
          onChange={(event) => setHome(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              go();
            }
          }}
          placeholder={t("federation.gate.placeholder")}
          aria-label={t("federation.gate.title")}
          inputMode="url"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
        />
        <button type="button" className="auth-passkey auth-oauth-btn" disabled={!home.trim()} onClick={go}>
          <Globe size={16} aria-hidden /> {t("federation.gate.button")}
        </button>
      </div>
      <p className="auth-federated-hint">{t("federation.gate.hint")}</p>
    </div>
  );
}
