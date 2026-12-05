"use client";

import { useEffect, useState } from "react";
import "../developers.css";
import { apiFetch, basePath } from "../lib/client";
import { useI18n } from "../lib/i18n-context";
import { SignedIn } from "./signed-in";

interface Ask {
  aud: string;
  serverName: string;
  serverIcon: string | null;
  allowed: boolean;
  home: string | null;
  user: { username: string; displayName: string; avatarUrl: string | null };
}

/**
 * The home side of joining a server on another Hoffle: says who is asking and
 * what they'll see, and on "Continue" sends you back there, vouched for.
 */
function Consent() {
  const { t } = useI18n();
  const [ask, setAsk] = useState<Ask | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void apiFetch<Ask>(`/api/federation/authorize${window.location.search}`)
      .then(setAsk)
      .catch((failure) => setError(failure instanceof Error ? failure.message : t("federation.consent.failed")));
  }, [t]);

  async function proceed() {
    setBusy(true);
    setError("");
    try {
      const query = Object.fromEntries(new URLSearchParams(window.location.search));
      const { redirect } = await apiFetch<{ redirect: string }>("/api/federation/authorize", { method: "POST", body: JSON.stringify(query) });
      window.location.assign(redirect);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : t("federation.consent.failed"));
      setBusy(false);
    }
  }

  if (!ask) {
    return (
      <main className="dev-page">
        <section className="dev-card dev-narrow">{error ? <p className="dev-error">{error}</p> : null}</section>
      </main>
    );
  }

  const handle = ask.home ? `${ask.user.username}@${ask.home}` : ask.user.username;
  return (
    <main className="dev-page">
      <section className="dev-card dev-narrow">
        <div className="dev-bot-head">
          {ask.serverIcon ? (
            <img src={ask.serverIcon} alt="" width={56} height={56} className="dev-avatar" style={{ objectFit: "cover" }} />
          ) : (
            <span className="dev-avatar" aria-hidden>
              🌐
            </span>
          )}
          <div>
            <h1>{t("federation.consent.title", { server: ask.serverName })}</h1>
            <p className="dev-muted">{t("federation.consent.on", { host: ask.aud })}</p>
          </div>
        </div>
        {ask.allowed ? (
          <>
            <p>{t("federation.consent.body", { host: ask.aud })}</p>
            <ul className="dev-list">
              <li>{t("federation.consent.seesName", { name: ask.user.displayName })}</li>
              <li>{t("federation.consent.seesHandle", { handle })}</li>
              <li>{t("federation.consent.seesPicture")}</li>
            </ul>
            <p className="dev-muted">{t("federation.consent.notShared")}</p>
            {error && <p className="dev-error">{error}</p>}
            <button type="button" className="dev-button" disabled={busy} onClick={() => void proceed()}>
              {t("federation.consent.continue")}
            </button>{" "}
            <a className="dev-muted" href={`${basePath}/`}>
              {t("federation.consent.cancel")}
            </a>
          </>
        ) : (
          <p className="dev-error">{t("federation.consent.notAllowed", { host: ask.aud })}</p>
        )}
      </section>
    </main>
  );
}

export function FederationAuthorize() {
  return (
    <SignedIn>
      <Consent />
    </SignedIn>
  );
}
