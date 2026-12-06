"use client";

import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Check, Copy, ExternalLink, Globe, Loader2, Mic, Send, Wifi } from "lucide-react";
import type { AgentStatus } from "@/lib/setup-assistant";
import type { FederationMode, FederationSettings } from "@/lib/federation";
import { apiFetch, basePath } from "../lib/client";
import { useI18n } from "../lib/i18n-context";

/**
 * "Finish setting up your Hoffle" (app/finish-setup, and Admin → Setup): live
 * checks with buttons for the four things a fresh self-hosted Hoffle needs.
 * The server side is app/api/setup + lib/setup-assistant.ts.
 */

interface SetupStatus {
  origin: string;
  https: boolean;
  local: boolean;
  publicUrl: string | null;
  agent: AgentStatus | null;
  relay: "env" | "saved" | null;
  federation: FederationSettings;
  host: string | null;
  server: { id: string; name: string; allowRemote: boolean } | null;
}

const GUIDE = "https://hoffle.online/docs/self-hosting";

function CopyText({ text }: { text: string }) {
  const { t } = useI18n();
  const [copied, setCopied] = useState(false);
  return (
    <span className="sa-copyline">
      <code>{text}</code>
      <button
        type="button"
        className="sa-btn sa-btn-ghost"
        onClick={() => {
          void navigator.clipboard?.writeText(text).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
          });
        }}
      >
        {copied ? <Check size={14} /> : <Copy size={14} />} {copied ? t("setupA.copied") : t("setupA.copy")}
      </button>
    </span>
  );
}

function Step({ n, icon, title, done, optional, children }: { n: number; icon: ReactNode; title: string; done: boolean; optional?: boolean; children: ReactNode }) {
  const { t } = useI18n();
  return (
    <section className={`sa-step${done ? " is-done" : ""}`}>
      <header>
        <span className="sa-num" aria-hidden>
          {done ? <Check size={16} /> : n}
        </span>
        <span className="sa-icon" aria-hidden>
          {icon}
        </span>
        <h2>{title}</h2>
        <span className={`sa-badge${done ? " ok" : ""}`}>{done ? t("setupA.done") : optional ? t("setupA.optional") : t("setupA.todo")}</span>
      </header>
      <div className="sa-body">{children}</div>
    </section>
  );
}

const lines = (text: string) =>
  text
    .split(/[\s,]+/)
    .map((s) => s.trim())
    .filter(Boolean);

export function SetupAssistant({ embedded = false }: { embedded?: boolean }) {
  const { t } = useI18n();
  const [status, setStatus] = useState<SetupStatus | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState("");
  const [tunnelToken, setTunnelToken] = useState("");
  const [keyId, setKeyId] = useState("");
  const [apiToken, setApiToken] = useState("");
  const [allow, setAllow] = useState("");
  const [note, setNote] = useState<Record<string, string>>({});
  const [invite, setInvite] = useState("");
  const poll = useRef<number | null>(null);

  const load = useCallback(async () => {
    try {
      const data = await apiFetch<SetupStatus>("/api/setup");
      setStatus(data);
      setAllow((current) => current || data.federation.allow.join("\n"));
      return data;
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : t("setupA.onlyAdmin"));
      return null;
    }
  }, [t]);

  useEffect(() => {
    void load();
    return () => {
      if (poll.current) window.clearInterval(poll.current);
    };
  }, [load]);

  // While a quick tunnel is starting, ask again until it has an address.
  const waitForAddress = () => {
    if (poll.current) window.clearInterval(poll.current);
    let tries = 0;
    poll.current = window.setInterval(async () => {
      tries += 1;
      const data = await load();
      if (!data?.agent || data.agent.url || data.agent.mode !== "quick" || tries > 30) {
        if (poll.current) window.clearInterval(poll.current);
        poll.current = null;
      }
    }, 2000);
  };

  async function act(name: string, body: Record<string, unknown>) {
    setBusy(name);
    setNote((n) => ({ ...n, [name]: "" }));
    try {
      await apiFetch("/api/setup", { method: "POST", body: JSON.stringify(body) });
      const data = await load();
      if (name === "quick" && data?.agent && !data.agent.url) waitForAddress();
      return true;
    } catch (failure) {
      setNote((n) => ({ ...n, [name]: failure instanceof Error ? failure.message : String(failure) }));
      return false;
    } finally {
      setBusy("");
    }
  }

  async function federation(mode: FederationMode) {
    if (!status) return;
    setBusy(`fed-${mode}`);
    try {
      await apiFetch("/api/federation/settings", {
        method: "PUT",
        body: JSON.stringify({ settings: { mode, allow: lines(allow), block: status.federation.block } }),
      });
      setNote((n) => ({ ...n, fed: t("setupA.fed.saved") }));
      await load();
    } catch (failure) {
      setNote((n) => ({ ...n, fed: failure instanceof Error ? failure.message : String(failure) }));
    } finally {
      setBusy("");
    }
  }

  async function serverRemote(allowRemote: boolean) {
    if (!status?.server) return;
    setBusy("server");
    // Tick at once; load() below confirms (or puts it back if the save failed).
    setStatus((s) => (s && s.server ? { ...s, server: { ...s.server, allowRemote } } : s));
    try {
      await apiFetch(`/api/servers/${encodeURIComponent(status.server.id)}/federation`, { method: "PUT", body: JSON.stringify({ allowRemote }) });
      await load();
    } finally {
      setBusy("");
    }
  }

  async function makeInvite() {
    if (!status?.server) return;
    setBusy("invite");
    try {
      const data = await apiFetch<{ invite: { code: string } }>("/api/invites", { method: "POST", body: JSON.stringify({ serverId: status.server.id, maxUses: 0 }) });
      const base = status.agent?.url || status.publicUrl || status.origin;
      setInvite(`${base.replace(/\/+$/, "")}/i/${data.invite.code}`);
    } catch (failure) {
      setNote((n) => ({ ...n, invite: failure instanceof Error ? failure.message : String(failure) }));
    } finally {
      setBusy("");
    }
  }

  if (error) return <p className="sa-error">{error}</p>;
  if (!status) {
    return (
      <p className="sa-loading">
        <Loader2 size={18} className="animate-spin" />
      </p>
    );
  }

  const agent = status.agent;
  const publicAddress = agent?.url || (status.https && !status.local ? status.origin : null) || status.publicUrl;
  const online = Boolean(publicAddress) || Boolean(agent?.running && agent.mode === "token");
  const spin = (name: string) => (busy === name ? <Loader2 size={14} className="animate-spin" /> : null);

  return (
    <div className={`sa${embedded ? " sa-embedded" : ""}`}>
      {!embedded && (
        <header className="sa-head">
          <h1>{t("setupA.title")}</h1>
          <p>{t("setupA.lead")}</p>
        </header>
      )}

      <Step n={1} icon={<Wifi size={18} />} title={t("setupA.online.title")} done={online}>
        {publicAddress && <p className="sa-ok">{t("setupA.online.ok", { url: publicAddress })}</p>}
        {!online && <p>{t("setupA.online.why")}</p>}

        {agent?.available ? (
          <div className="sa-cards">
            <div className="sa-card">
              <h3>{t("setupA.online.quick.title")}</h3>
              <p>{t("setupA.online.quick.body")}</p>
              {agent.mode === "quick" && agent.url ? (
                <>
                  <p className="sa-label">{t("setupA.online.quick.ready")}</p>
                  <CopyText text={agent.url} />
                  <p className="sa-muted">{t("setupA.online.quick.signIn")}</p>
                  <a className="sa-btn" href={`${agent.url}${basePath}/`} target="_blank" rel="noreferrer">
                    <ExternalLink size={14} /> {agent.url.replace("https://", "")}
                  </a>
                </>
              ) : agent.mode === "quick" ? (
                <p className="sa-muted">
                  <Loader2 size={14} className="animate-spin inline" /> {t("setupA.online.quick.waiting")}
                </p>
              ) : (
                <button type="button" className="sa-btn" disabled={Boolean(busy)} onClick={() => void act("quick", { action: "tunnel", mode: "quick" })}>
                  {spin("quick")} {t("setupA.online.quick.button")}
                </button>
              )}
              {note.quick && <p className="sa-error">{note.quick}</p>}
            </div>

            <div className="sa-card">
              <h3>{t("setupA.online.token.title")}</h3>
              <p>{t("setupA.online.token.body")}</p>
              {agent.mode === "token" && agent.running ? (
                <p className="sa-ok">{t("setupA.online.token.running")}</p>
              ) : (
                <div className="sa-row">
                  <input
                    type="password"
                    value={tunnelToken}
                    onChange={(e) => setTunnelToken(e.target.value)}
                    placeholder={t("setupA.online.token.placeholder")}
                    autoComplete="off"
                    spellCheck={false}
                  />
                  <button
                    type="button"
                    className="sa-btn"
                    disabled={Boolean(busy) || tunnelToken.trim().length < 40}
                    onClick={() => void act("token", { action: "tunnel", mode: "token", token: tunnelToken.trim() }).then((ok) => ok && setTunnelToken(""))}
                  >
                    {spin("token")} {t("setupA.online.token.button")}
                  </button>
                </div>
              )}
              {note.token && <p className="sa-error">{note.token}</p>}
            </div>

            {agent.mode !== "off" && (
              <div className="sa-card sa-card-wide">
                <p>
                  <b>{t("setupA.online.running")}</b>{" "}
                  <button type="button" className="sa-btn sa-btn-ghost" disabled={Boolean(busy)} onClick={() => void act("off", { action: "tunnel", mode: "off" })}>
                    {spin("off")} {t("setupA.online.stop")}
                  </button>
                </p>
                {agent.log.length > 0 && !agent.url && (
                  <>
                    <p className="sa-label">{t("setupA.online.log")}</p>
                    <pre className="sa-log">{agent.log.join("\n")}</pre>
                  </>
                )}
              </div>
            )}
          </div>
        ) : (
          !online && (
            <>
              <p>{t("setupA.online.noAgent")}</p>
              <CopyText text="docker compose --profile quicktunnel up -d" />
            </>
          )
        )}
        <p className="sa-muted">
          {t("setupA.online.domain")}{" "}
          <a href={`${GUIDE}#c-your-own-domain-with-caddy`} target="_blank" rel="noreferrer">
            {t("setupA.guide")} →
          </a>
        </p>
      </Step>

      <Step n={2} icon={<Mic size={18} />} title={t("setupA.relay.title")} done={Boolean(status.relay)}>
        {status.relay === "env" ? (
          <p className="sa-ok">{t("setupA.relay.env")}</p>
        ) : status.relay === "saved" ? (
          <>
            <p className="sa-ok">{t("setupA.relay.ok")}</p>
            <button type="button" className="sa-btn sa-btn-ghost" disabled={Boolean(busy)} onClick={() => void act("relay-clear", { action: "relay-clear" })}>
              {t("setupA.relay.remove")}
            </button>
          </>
        ) : (
          <>
            <p>{t("setupA.relay.body")}</p>
            <a className="sa-link" href="https://dash.cloudflare.com/" target="_blank" rel="noreferrer">
              <ExternalLink size={14} /> {t("setupA.relay.openCloudflare")}
            </a>
            <div className="sa-grid2">
              <label>
                <span>{t("setupA.relay.keyId")}</span>
                <input value={keyId} onChange={(e) => setKeyId(e.target.value)} autoComplete="off" spellCheck={false} />
              </label>
              <label>
                <span>{t("setupA.relay.apiToken")}</span>
                <input type="password" value={apiToken} onChange={(e) => setApiToken(e.target.value)} autoComplete="off" spellCheck={false} />
              </label>
            </div>
            <button
              type="button"
              className="sa-btn"
              disabled={Boolean(busy) || !keyId.trim() || !apiToken.trim()}
              onClick={() =>
                void act("relay", { action: "relay", keyId: keyId.trim(), apiToken: apiToken.trim() }).then((ok) => {
                  if (ok) {
                    setKeyId("");
                    setApiToken("");
                  }
                })
              }
            >
              {spin("relay")} {t("setupA.relay.button")}
            </button>
            {note.relay && <p className="sa-error">{note.relay}</p>}
          </>
        )}
      </Step>

      <Step n={3} icon={<Globe size={18} />} title={t("setupA.fed.title")} done={status.federation.mode !== "off"} optional>
        <p>{t("setupA.fed.body")}</p>
        <div className="sa-choices" role="radiogroup" aria-label={t("setupA.fed.title")}>
          {(
            [
              ["open", t("setupA.fed.open"), t("setupA.fed.openHint")],
              ["allowlist", t("setupA.fed.allowlist"), t("setupA.fed.allowlistHint")],
              ["off", t("setupA.fed.off"), t("setupA.fed.offHint")],
            ] as const
          ).map(([mode, label, hint]) => (
            <button
              key={mode}
              type="button"
              role="radio"
              aria-checked={status.federation.mode === mode}
              className={`sa-choice${status.federation.mode === mode ? " is-on" : ""}`}
              disabled={Boolean(busy)}
              onClick={() => void federation(mode)}
            >
              <b>
                {spin(`fed-${mode}`)} {label}
              </b>
              <small>{hint}</small>
            </button>
          ))}
        </div>
        {status.federation.mode === "allowlist" && (
          <div className="sa-row">
            <textarea rows={3} value={allow} onChange={(e) => setAllow(e.target.value)} placeholder="chat.hoffle.online" />
            <button type="button" className="sa-btn" disabled={Boolean(busy)} onClick={() => void federation("allowlist")}>
              {t("setupA.fed.save")}
            </button>
          </div>
        )}
        {status.federation.mode !== "off" && status.server && (
          <label className="sa-check">
            <input type="checkbox" checked={status.server.allowRemote} disabled={Boolean(busy)} onChange={(e) => void serverRemote(e.target.checked)} />
            {t("setupA.fed.server", { server: status.server.name })}
          </label>
        )}
        {note.fed && <p className="sa-muted">{note.fed}</p>}
      </Step>

      <Step n={4} icon={<Send size={18} />} title={t("setupA.invite.title")} done={Boolean(invite)}>
        {status.server ? (
          <>
            <p>{t("setupA.invite.body", { server: status.server.name })}</p>
            {invite ? (
              <CopyText text={invite} />
            ) : (
              <button type="button" className="sa-btn" disabled={Boolean(busy)} onClick={() => void makeInvite()}>
                {spin("invite")} {t("setupA.invite.button")}
              </button>
            )}
            {!online && <p className="sa-muted">{t("setupA.invite.localNote")}</p>}
            {note.invite && <p className="sa-error">{note.invite}</p>}
          </>
        ) : (
          <p>{t("setupA.invite.noServer")}</p>
        )}
      </Step>

      {!embedded && (
        <p className="sa-foot">
          <a className="sa-btn" href={`${basePath}/`}>
            {t("setupA.open")} →
          </a>{" "}
          <a className="sa-link" href={GUIDE} target="_blank" rel="noreferrer">
            {t("setupA.guide")}
          </a>
        </p>
      )}
    </div>
  );
}
