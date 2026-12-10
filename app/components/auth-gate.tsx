"use client";

import { FederatedFields, startFederatedSignIn, useFederationEnabled } from "./federated-sign-in";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { Globe, KeyRound, Mail } from "lucide-react";
import { apiFetch, apiUrl } from "../lib/client";
import type { AccountSummary } from "@/lib/multi-account";
import { tNow, tRich, useI18n } from "../lib/i18n-context";
import type { TranslatableKey, TranslateVars } from "@/lib/i18n";
import { ACCEPTED_INVITE_KEY, extractInviteCodeFromUrl } from "../lib/chat/invites";
import {
  passkeyCancelled,
  passkeySecondFactor,
  passkeysNeedBrowser,
  passkeysSupported,
  signInWithPasskey,
  signInWithPasskeyInBrowser,
  type PasskeyHandoff,
} from "../lib/passkeys";
import type { PublicUser } from "@/lib/users";
import { FIRST_RUN_KEY, type FirstRun } from "./welcome-tutorial";
import { syncE2eeBackupWithPassword } from "../lib/dm-e2ee-store";
import { SITE } from "./site-chrome";
import { rememberTermsAccepted } from "./terms-consent";
import { Hoffy } from "./hoffy";

interface AuthGateProps {
  /** True when nobody has signed up yet: the first account skips the invite. */
  bootstrap: boolean;
  /** An admin switched open signup on: "Create account" needs no invite code. */
  openSignup?: boolean;
  /** Cloudflare Turnstile site key; when set, open signup shows the challenge. */
  turnstileSiteKey?: string | null;
  /** Configured OAuth 2.0 providers enabled on this instance. */
  oauth?: { google: boolean; discord: boolean };
  /** `defaultTheme` is the invite's starting theme id, on signup only. */
  onSignedIn: (user: PublicUser, defaultTheme?: string | null) => void;
}

interface TurnstileApi {
  render: (
    container: HTMLElement,
    options: {
      sitekey: string;
      theme?: "light" | "dark" | "auto";
      appearance?: "always" | "execute" | "interaction-only";
      callback: (token: string) => void;
      "expired-callback"?: () => void;
      "error-callback"?: () => void;
    },
  ) => string;
  reset: (widgetId?: string) => void;
  remove: (widgetId?: string) => void;
}

const TURNSTILE_SCRIPT = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";

/**
 * Light or dark, from the first solid background behind the challenge, so the
 * widget matches the sign-up card whatever theme it is in. Turnstile's own
 * "auto" follows the system setting instead, which can put a white box on a
 * dark card.
 */
function challengeTheme(el: HTMLElement): "light" | "dark" | "auto" {
  for (let node: HTMLElement | null = el; node; node = node.parentElement) {
    const match = getComputedStyle(node).backgroundColor.match(/^rgba?\(([^)]+)\)$/);
    if (!match) continue;
    const [r, g, b, a = 1] = match[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    if (!(a > 0.5)) continue;
    return 0.2126 * r + 0.7152 * g + 0.0722 * b < 128 ? "dark" : "light";
  }
  return "auto";
}

function loadTurnstile(): Promise<TurnstileApi | null> {
  const existing = (window as unknown as { turnstile?: TurnstileApi }).turnstile;
  if (existing) return Promise.resolve(existing);
  return new Promise((resolve) => {
    const script = document.createElement("script");
    script.src = TURNSTILE_SCRIPT;
    script.async = true;
    script.onload = () =>
      resolve((window as unknown as { turnstile?: TurnstileApi }).turnstile ?? null);
    script.onerror = () => resolve(null);
    document.head.appendChild(script);
  });
}

export function AuthGate({
  bootstrap,
  openSignup = false,
  turnstileSiteKey = null,
  oauth = { google: false, discord: false },
  onSignedIn,
}: AuthGateProps) {
  const { t } = useI18n();
  const open = openSignup && !bootstrap;
  const [mode, setMode] = useState<"signin" | "signup" | "forgot" | "reset" | "federated">(
    bootstrap || open ? "signup" : "signin",
  );
  // With open signup on, "signup" is Create account; this is the Invite code tab.
  const [haveInvite, setHaveInvite] = useState(false);
  // The invite in the link is for a server, not for an account: on an open
  // Hoffle the account is made like any other and the server joined after.
  const [serverInvite, setServerInvite] = useState<string | null>(null);
  const [serverInviteName, setServerInviteName] = useState("");
  // With a server invite on an open Hoffle, "Quick join" (just a name) comes first.
  const [quick, setQuick] = useState(true);
  const [challengeToken, setChallengeToken] = useState("");
  const [challengeFailed, setChallengeFailed] = useState(false);
  const challengeBox = useRef<HTMLDivElement | null>(null);
  const challengeWidget = useRef<{ api: TurnstileApi; id: string } | null>(null);
  const showInviteField = bootstrap || !open || (haveInvite && !serverInvite);
  const needsChallenge = open && (!haveInvite || Boolean(serverInvite)) && mode === "signup" && Boolean(turnstileSiteKey);
  const [resetToken, setResetToken] = useState("");
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  // A notice set before the language is known (on mount) is kept as a key and
  // translated when shown.
  const [notice, setNotice] = useState<string | { key: TranslatableKey; vars?: TranslateVars }>("");
  const [password, setPassword] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [invite, setInvite] = useState("");
  const [agreed, setAgreed] = useState(false);
  const [oldEnough, setOldEnough] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [savedAccounts, setSavedAccounts] = useState<AccountSummary[]>([]);
  // Set once the password was right on an account with two-factor on.
  // The "Other Hoffle" tab: sign in with an account on another Hoffle.
  const federation = useFederationEnabled(bootstrap);
  const [home, setHome] = useState("");
  const [twoFactor, setTwoFactor] = useState<{ ticket: string; passkey: boolean } | null>(null);
  const [code, setCode] = useState("");
  // Read after mounting: the server render cannot know what the browser can do.
  const [canPasskey, setCanPasskey] = useState(false);
  useEffect(() => setCanPasskey(passkeysSupported()), []);
  // A desktop app's passkey sign-in, waiting on the system browser.
  const [handoff, setHandoff] = useState<PasskeyHandoff | null>(null);
  const handoffStop = useRef<AbortController | null>(null);
  useEffect(() => () => handoffStop.current?.abort(), []);

  // A password reset mail links back here with ?reset=<token>.
  // An invite link directs here with ?invite=<code>, ?code=<code>, or ?<code>.
  useEffect(() => {
    try {
      const url = new URL(window.location.href);
      const token = url.searchParams.get("reset");
      if (token) {
        setResetToken(token);
        setMode("reset");
        url.searchParams.delete("reset");
        window.history.replaceState(null, "", url.toString());
        return;
      }

      // Back from signing in through another Hoffle, and it didn't work.
      const federationError = url.searchParams.get("federationError");
      if (federationError) {
        setError(federationError.slice(0, 300));
        url.searchParams.delete("federationError");
        window.history.replaceState(null, "", url.toString());
      }

      const oauthError = url.searchParams.get("oauthError");
      if (oauthError) {
        const errorKeyMap: Record<string, TranslatableKey> = {
          invite_required: "gate.oauth.error.invite_required",
          invalid_state: "gate.oauth.error.invalid_state",
          suspended: "gate.oauth.error.suspended",
          already_linked: "gate.oauth.error.already_linked",
          oauth_cancelled: "gate.oauth.error.oauth_cancelled",
          oauth_failed: "gate.oauth.error.oauth_failed",
        };
        setError(tNow(errorKeyMap[oauthError] ?? "gate.oauth.error.oauth_failed"));
        url.searchParams.delete("oauthError");
        window.history.replaceState(null, "", url.toString());
      }

      const inviteCode = extractInviteCodeFromUrl(window.location.search || window.location.href);
      if (inviteCode) {
        setInvite(inviteCode);
        setHaveInvite(true);
        setMode("signup");
        setNotice({ key: "gate.inviteApplied", vars: { code: inviteCode } });

        void apiFetch<{
          valid: boolean;
          error?: string;
          server?: { name: string } | null;
          inviter?: { displayName: string } | null;
        }>(`/api/invites/resolve?code=${encodeURIComponent(inviteCode)}`)
          .then((res) => {
            if (!res.valid) {
              setError(res.error || tNow("gate.inviteInvalid"));
              setNotice("");
            } else if (res.server) {
              if (open) {
                setServerInvite(inviteCode);
                setServerInviteName(res.server.name);
              }
              setNotice({ key: open ? "gate.inviteForServerOpen" : "gate.inviteForServer", vars: { server: res.server.name } });
            } else if (res.inviter?.displayName) {
              setNotice({ key: "gate.invitedBy", vars: { name: res.inviter.displayName } });
            }
          })
          .catch(() => undefined);
      }
    } catch {
      // ignore
    }
    void apiFetch<{ accounts: AccountSummary[] }>("/api/auth/accounts")
      .then((res) => setSavedAccounts(res.accounts ?? []))
      .catch(() => undefined);
  }, []);

  // The challenge lives only on the open Create account tab; leaving the tab
  // removes it, and coming back renders a fresh one.
  useEffect(() => {
    if (!needsChallenge || !turnstileSiteKey) return;
    let cancelled = false;
    void loadTurnstile().then((api) => {
      if (cancelled) return;
      if (!api || !challengeBox.current) {
        setChallengeFailed(true);
        return;
      }
      const id = api.render(challengeBox.current, {
        sitekey: turnstileSiteKey,
        theme: challengeTheme(challengeBox.current),
        // Most people pass without a click, so the box stays out of the form
        // unless Cloudflare needs one.
        appearance: "interaction-only",
        callback: (token) => setChallengeToken(token),
        "expired-callback": () => setChallengeToken(""),
        "error-callback": () => setChallengeToken(""),
      });
      challengeWidget.current = { api, id };
    });
    return () => {
      cancelled = true;
      const widget = challengeWidget.current;
      challengeWidget.current = null;
      setChallengeToken("");
      try {
        widget?.api.remove(widget.id);
      } catch {
        // Already gone.
      }
    };
  }, [needsChallenge, turnstileSiteKey, quick]);

  /** Quick join: a guest account with just a name, already in the invite's server. */
  async function joinAsGuest(event: FormEvent) {
    event.preventDefault();
    setError("");
    setBusy(true);
    try {
      const data = await apiFetch<{ user: PublicUser }>("/api/auth/guest", {
        method: "POST",
        body: JSON.stringify({
          displayName,
          invite: serverInvite,
          agreed,
          oldEnough,
          ...(needsChallenge ? { turnstileToken: challengeToken } : {}),
        }),
      });
      rememberTermsAccepted();
      try {
        const firstRun: FirstRun = { invite: true, joined: null };
        window.localStorage.setItem(FIRST_RUN_KEY, JSON.stringify(firstRun));
      } catch {
        // Storage blocked: the tutorial is still in Settings.
      }
      // The invite stays in the address bar: the shell finds them already a
      // member and opens the server.
      onSignedIn(data.user);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : t("gate.failed"));
      if (needsChallenge) {
        setChallengeToken("");
        try {
          challengeWidget.current?.api.reset(challengeWidget.current.id);
        } catch {
          // The widget is gone.
        }
      }
    } finally {
      setBusy(false);
    }
  }

  // One box covers the age and the terms; the server still gets both.
  function agreeToAll(checked: boolean) {
    setAgreed(checked);
    setOldEnough(checked);
  }
  // Everything is filled in and only the silent robot check is still running.
  const waitingForCheck = needsChallenge && !challengeToken && !challengeFailed && agreed && oldEnough;

  function switchMode(next: typeof mode) {
    setMode(next);
    setError("");
    setNotice("");
    setPassword("");
  }

  function pickTab(tab: "create" | "signin" | "invite" | "federated") {
    switchMode(tab === "signin" ? "signin" : tab === "federated" ? "federated" : "signup");
    setHaveInvite(tab === "invite");
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (mode === "federated") {
      startFederatedSignIn(home, invite);
      return;
    }
    setError("");
    setNotice("");
    setBusy(true);
    try {
      if (mode === "forgot") {
        await apiFetch("/api/auth/forgot", {
          method: "POST",
          body: JSON.stringify({ identifier: username }),
        });
        setNotice({ key: "gate.resetSent" });
        return;
      }
      if (mode === "reset") {
        const data = await apiFetch<{ user?: PublicUser; twoFactor?: { ticket: string; passkey: boolean } }>(
          "/api/auth/reset",
          { method: "POST", body: JSON.stringify({ token: resetToken, password }) },
        );
        if (data.twoFactor) {
          setTwoFactor(data.twoFactor);
          return;
        }
        if (data.user) onSignedIn(data.user);
        return;
      }
      const path = mode === "signup" ? "/api/auth/signup" : "/api/auth/login";
      const body =
        mode === "signup"
          ? {
              username,
              password,
              email,
              displayName,
              // Create account on an open Huddle sends no code at all.
              invite: showInviteField ? invite : "",
              ...(needsChallenge ? { turnstileToken: challengeToken } : {}),
            }
          : { username, password };
      const data = await apiFetch<{
        user?: PublicUser;
        defaultTheme?: string | null;
        twoFactor?: { ticket: string; passkey: boolean };
        joined?: { id: string; name: string } | null;
      }>(path, {
        method: "POST",
        body: JSON.stringify(mode === "signup" ? { ...body, oldEnough } : body),
      });
      if (data.twoFactor) {
        setTwoFactor(data.twoFactor);
        setCode("");
        return;
      }
      if (!data.user) throw new Error(t("gate.failed"));
      if (mode === "signup") {
        rememberTermsAccepted();
        // A brand-new account gets the welcome tutorial once it is in.
        try {
          const firstRun: FirstRun = { invite: Boolean(serverInvite), joined: data.joined?.name ?? null };
          window.localStorage.setItem(FIRST_RUN_KEY, JSON.stringify(firstRun));
        } catch {
          // Storage blocked: the tutorial is still in Settings.
        }
        if (serverInvite) {
          // A server invite stays in the address bar so the chat shell joins
          // it once the account exists; it was seen here, so no second question.
          try {
            window.sessionStorage.setItem(ACCEPTED_INVITE_KEY, serverInvite);
          } catch {
            // The shell asks before joining instead.
          }
        } else {
          // Clean invite parameters from URL so that subsequent chat-shell checks don't treat this used code as an expired server invite
          try {
            const url = new URL(window.location.href);
            url.searchParams.delete("invite");
            url.searchParams.delete("code");
            url.searchParams.delete("servercode");
            if (url.search && !url.search.includes("=")) {
              url.search = "";
            }
            window.history.replaceState(null, "", url.toString());
          } catch {
            // ignore
          }
        }
      }
      if (password) {
        await syncE2eeBackupWithPassword(data.user.id, password);
      }
      onSignedIn(data.user, data.defaultTheme || null);
    } catch (failure) {
      setError(
        failure instanceof Error ? failure.message : t("gate.failed"),
      );
      // A challenge token works once; ask for a new one.
      if (needsChallenge) {
        setChallengeToken("");
        try {
          challengeWidget.current?.api.reset(challengeWidget.current.id);
        } catch {
          // The widget is gone; reopening the tab renders another.
        }
      }
    } finally {
      setBusy(false);
    }
  }

  async function submitCode(event: FormEvent) {
    event.preventDefault();
    if (!twoFactor) return;
    setError("");
    setBusy(true);
    try {
      const data = await apiFetch<{ user: PublicUser }>("/api/auth/two-factor", {
        method: "POST",
        body: JSON.stringify({ ticket: twoFactor.ticket, code }),
      });
      if (password) {
        await syncE2eeBackupWithPassword(data.user.id, password);
      }
      onSignedIn(data.user);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : t("gate.failed"));
      setCode("");
    } finally {
      setBusy(false);
    }
  }

  async function passkeySignIn(ticket?: string) {
    setError("");
    if (passkeysNeedBrowser()) return passkeySignInInBrowser();
    setBusy(true);
    try {
      const data = ticket ? await passkeySecondFactor(ticket) : await signInWithPasskey();
      onSignedIn(data.user);
    } catch (failure) {
      if (!passkeyCancelled(failure)) {
        setError(failure instanceof Error ? failure.message : t("gate.passkeyFailed"));
      }
    } finally {
      setBusy(false);
    }
  }

  // A passkey signs in on its own, so from the two-step screen too this skips
  // the ticket and the password before it.
  async function passkeySignInInBrowser() {
    handoffStop.current?.abort();
    const stop = new AbortController();
    handoffStop.current = stop;
    setBusy(true);
    try {
      const started = await signInWithPasskeyInBrowser(stop.signal);
      setHandoff(started);
      const data = await started.done;
      onSignedIn(data.user);
    } catch (failure) {
      if (!stop.signal.aborted) setError(failure instanceof Error ? failure.message : t("gate.passkeyFailed"));
    } finally {
      if (handoffStop.current === stop) {
        handoffStop.current = null;
        setHandoff(null);
        setBusy(false);
      }
    }
  }

  if (handoff) {
    return (
      <div className="username-gate" role="dialog" aria-modal="true">
        <div className="username-card">
          <span className="username-mark">h</span>
          <p className="eyebrow">{t("gate.eyebrow.back")}</p>
          <h2>{t("gate.title.passkeyBrowser")}</h2>
          <p>{t("gate.lead.passkeyBrowser")}</p>
          <p className="auth-handoff-code" aria-label={t("gate.handoffCode")}>{handoff.code}</p>
          <button type="button" onClick={handoff.reopen}>
            {t("gate.button.openBrowserAgain")}
          </button>
          <button type="button" className="auth-switch" onClick={() => handoffStop.current?.abort()}>
            {t("gate.link.back")}
          </button>
        </div>
      </div>
    );
  }

  if (twoFactor) {
    const recovery = /[a-z]/i.test(code);
    return (
      <div className="username-gate" role="dialog" aria-modal="true">
        <form className="username-card" onSubmit={submitCode}>
          <span className="username-mark">h</span>
          <p className="eyebrow">{t("gate.eyebrow.twoStep")}</p>
          <h2>{t("gate.title.code")}</h2>
          <p>{t("gate.lead.code")}</p>
          <label htmlFor="huddle-2fa-code">{t("gate.label.code")}</label>
          <input
            id="huddle-2fa-code"
            value={code}
            onChange={(event) => setCode(event.target.value.slice(0, 12))}
            autoFocus
            autoComplete="one-time-code"
            inputMode={recovery ? "text" : "numeric"}
            placeholder="123456"
          />
          {error && <p className="auth-error">{error}</p>}
          <button type="submit" disabled={busy || code.replace(/[\s-]/g, "").length < 6}>
            {busy ? t("gate.busy") : t("gate.button.continue")}
          </button>
          {twoFactor.passkey && canPasskey && (
            <button type="button" className="auth-switch" disabled={busy} onClick={() => void passkeySignIn(twoFactor.ticket)}>
              <KeyRound size={14} aria-hidden /> {t("gate.button.passkeyInstead")}
            </button>
          )}
          <button
            type="button"
            className="auth-switch"
            onClick={() => {
              setTwoFactor(null);
              setError("");
              switchMode("signin");
            }}
          >
            {t("gate.link.back")}
          </button>
        </form>
      </div>
    );
  }

  if (serverInvite && open && quick && mode === "signup") {
    return (
      <div className="username-gate" role="dialog" aria-modal="true">
        <form className="username-card" onSubmit={joinAsGuest}>
          <Hoffy className="username-hoffy" size={76} motion="wave" id="hoffy-gate" />
          <p className="eyebrow">{t("guest.tab")}</p>
          <h2>{t("gate.title.joinServer", { server: serverInviteName })}</h2>
          <p>{t("guest.lead")}</p>
          <label htmlFor="huddle-guest-name">{t("guest.nameLabel")}</label>
          <input
            id="huddle-guest-name"
            value={displayName}
            onChange={(event) => setDisplayName(event.target.value)}
            maxLength={32}
            autoFocus
            autoComplete="nickname"
            placeholder={t("guest.namePlaceholder")}
          />
          {needsChallenge && (
            <>
              <div ref={challengeBox} className="auth-challenge" />
              {challengeFailed && <p className="auth-error">{t("gate.robotFailed")}</p>}
            </>
          )}
          <label className="auth-agree">
            <input type="checkbox" checked={agreed && oldEnough} onChange={(event) => agreeToAll(event.target.checked)} />
            <span>
              {tRich(t, "gate.agree", {
                terms: (
                  <a href={`${SITE}/terms`} target="_blank" rel="noopener noreferrer">
                    {t("gate.terms")}
                  </a>
                ),
                privacy: (
                  <a href={`${SITE}/privacy`} target="_blank" rel="noopener noreferrer">
                    {t("gate.privacy")}
                  </a>
                ),
              })}
            </span>
          </label>
          {error && <p className="auth-error">{error}</p>}
          <button type="submit" disabled={busy || !displayName.trim() || !agreed || !oldEnough || (needsChallenge && !challengeToken)}>
            {busy ? t("gate.busy") : waitingForCheck && displayName.trim() ? t("gate.button.checking") : t("guest.join", { server: serverInviteName })}
          </button>
          <button type="button" className="auth-switch guest-switch" onClick={() => { setQuick(false); setError(""); }}>
            {t("guest.fullAccount")}
          </button>
          <button type="button" className="auth-switch guest-switch" onClick={() => { setQuick(false); switchMode("signin"); }}>
            {t("guest.haveAccount")}
          </button>
        </form>
      </div>
    );
  }

  const entry = mode === "signin" || mode === "signup" || mode === "federated";
  // Create account only exists with open signup; Other Hoffle only with federation on.
  const tabs = (
    [
      open ? (["create", t("gate.tab.create")] as const) : null,
      ["signin", t("gate.tab.signIn")] as const,
      ["invite", t("gate.tab.invite")] as const,
      federation ? (["federated", t("gate.tab.federated")] as const) : null,
    ] as const
  ).filter((tab) => tab !== null);
  const tabActive = (tab: (typeof tabs)[number][0]) =>
    tab === "signin"
      ? mode === "signin"
      : tab === "federated"
        ? mode === "federated"
        : tab === "invite"
          ? mode === "signup" && (!open || (haveInvite && !serverInvite))
          : mode === "signup" && !(haveInvite && !serverInvite);
  const inviteQuery = invite.trim() ? `?invite=${encodeURIComponent(invite.trim())}` : "";

  return (
    <div className="username-gate" role="dialog" aria-modal="true">
      <form className="username-card auth-card" onSubmit={submit}>
        <header className="auth-head">
          <Hoffy className="username-hoffy" size={56} motion="wave" id="hoffy-gate" />
          <div>
            <p className="eyebrow">
              {bootstrap ? t("gate.eyebrow.setup") : mode === "signin" || mode === "forgot" || mode === "reset" ? t("gate.eyebrow.back") : t("gate.eyebrow.welcome")}
            </p>
            <h2>
              {mode === "forgot"
                ? t("gate.title.forgot")
                : mode === "reset"
                  ? t("gate.title.reset")
                  : mode === "federated"
                    ? t("federation.gate.heading")
                    : mode === "signup"
                      ? bootstrap
                        ? t("gate.title.claim")
                        : serverInvite
                          ? t("gate.title.joinServer", { server: serverInviteName })
                          : open && !haveInvite
                            ? t("gate.title.create")
                            : t("gate.title.invite")
                      : t("gate.title.signIn")}
            </h2>
          </div>
        </header>
        <p className="auth-lead">
          {mode === "forgot"
            ? t("gate.lead.forgot")
            : mode === "reset"
              ? t("gate.lead.reset")
              : mode === "federated"
                ? t("federation.gate.lead")
                : mode === "signup"
                  ? bootstrap
                    ? t("gate.lead.claim")
                    : serverInvite
                      ? t("gate.lead.serverInvite")
                      : open && !haveInvite
                        ? t("gate.lead.create")
                        : t("gate.lead.invite")
                  : t("gate.lead.signIn")}
        </p>

        {entry && !bootstrap && (
          <div className="auth-tabs" role="tablist" aria-label={t("gate.tabs")} data-count={tabs.length}>
            {tabs.map(([tab, label]) => {
              const active = tabActive(tab);
              return (
                <button
                  key={tab}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  className={`auth-tab${active ? " active" : ""}`}
                  onClick={() => pickTab(tab)}
                >
                  {tab === "federated" && <Globe size={13} aria-hidden />}
                  {label}
                </button>
              );
            })}
          </div>
        )}

        <div className="auth-fields">
          {mode === "federated" && <FederatedFields home={home} onHome={setHome} />}

          {mode !== "reset" && mode !== "federated" && (
            <>
              <label htmlFor="huddle-username">
                {mode === "forgot" ? t("gate.label.identifier") : t("gate.label.username")}
              </label>
              <input
                id="huddle-username"
                value={username}
                onChange={(event) => setUsername(event.target.value)}
                maxLength={mode === "forgot" ? 254 : 24}
                autoFocus
                autoComplete={mode === "forgot" ? "email" : "username"}
                placeholder={mode === "forgot" ? t("gate.placeholder.identifier") : t("gate.placeholder.username")}
              />
            </>
          )}

          {mode === "signup" && (
            <>
              <label htmlFor="huddle-email">{t("gate.label.email")}</label>
              <input
                id="huddle-email"
                type="email"
                value={email}
                onChange={(event) => setEmail(event.target.value)}
                maxLength={254}
                autoComplete="email"
                placeholder={t("gate.placeholder.email")}
              />
            </>
          )}

          {mode !== "forgot" && mode !== "federated" && (
            <>
              <label htmlFor="huddle-password">
                {mode === "reset" ? t("gate.label.newPassword") : t("gate.label.password")}
              </label>
              <input
                id="huddle-password"
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                autoFocus={mode === "reset"}
                autoComplete={mode === "signin" ? "current-password" : "new-password"}
                placeholder={mode === "signin" ? "••••••••" : t("gate.placeholder.newPassword")}
              />
            </>
          )}

          {mode === "signup" && showInviteField && (
            <>
              <label htmlFor="huddle-invite">
                {bootstrap ? t("gate.label.setupCode") : t("gate.label.inviteCode")}
              </label>
              <input
                id="huddle-invite"
                value={invite}
                onChange={(event) => setInvite(event.target.value.toUpperCase())}
                maxLength={32}
                placeholder="ABCD1234"
              />
            </>
          )}
        </div>

        {needsChallenge && (
          <>
            <div ref={challengeBox} className="auth-challenge" />
            {challengeFailed && <p className="auth-error">{t("gate.robotFailed")}</p>}
          </>
        )}

        {mode === "signup" && (
          <label className="auth-agree">
            <input type="checkbox" checked={agreed && oldEnough} onChange={(event) => agreeToAll(event.target.checked)} />
            <span>
              {tRich(t, "gate.agree", {
                terms: (
                  <a href={`${SITE}/terms`} target="_blank" rel="noopener noreferrer">
                    {t("gate.terms")}
                  </a>
                ),
                privacy: (
                  <a href={`${SITE}/privacy`} target="_blank" rel="noopener noreferrer">
                    {t("gate.privacy")}
                  </a>
                ),
              })}
            </span>
          </label>
        )}

        {error && <p className="auth-error">{error}</p>}
        {notice && <p className="modal-hint">{typeof notice === "string" ? notice : t(notice.key, notice.vars)}</p>}

        <button
          type="submit"
          className="auth-primary"
          disabled={
            busy ||
            (mode === "federated"
              ? !home.trim()
              : mode === "forgot"
                ? !username
                : mode === "reset"
                  ? !password
                  : !username || !password || (needsChallenge && !challengeToken) || (mode === "signup" && (!agreed || !oldEnough)))
          }
        >
          {busy
            ? t("gate.busy")
            : mode === "federated"
              ? t("federation.gate.button")
              : mode === "forgot"
                ? t("gate.button.sendReset")
                : mode === "reset"
                  ? t("gate.button.saveSignIn")
                  : mode === "signup"
                    ? waitingForCheck && username && password
                      ? t("gate.button.checking")
                      : t("gate.button.create")
                    : t("gate.button.signIn")}
        </button>

        {mode === "signin" && canPasskey && (
          <button type="button" className="auth-passkey auth-ghost" disabled={busy} onClick={() => void passkeySignIn()}>
            <KeyRound size={15} aria-hidden /> {t("gate.button.passkey")}
          </button>
        )}

        {(mode === "signin" || mode === "signup") && (oauth.google || oauth.discord) && (
          <div className="auth-oauth-box">
            <div className="auth-oauth-divider">
              <span>{t("gate.oauth.or")}</span>
            </div>
            <div className={`auth-oauth-row${oauth.google && oauth.discord ? " two" : ""}`}>
              {oauth.google && (
                <a className="auth-passkey auth-oauth-btn" href={apiUrl(`/api/auth/oauth/google${inviteQuery}`)}>
                  <GoogleMark /> Google
                </a>
              )}
              {oauth.discord && (
                <a className="auth-passkey auth-oauth-btn" href={apiUrl(`/api/auth/oauth/discord${inviteQuery}`)}>
                  <DiscordMark /> Discord
                </a>
              )}
            </div>
          </div>
        )}

        {(mode === "signin" || mode === "signup") && savedAccounts.length > 0 && (
          <div className="auth-saved-accounts">
            <div className="auth-oauth-divider">
              <span>{t("gate.oauth.savedAccounts")}</span>
            </div>
            <div className="auth-saved-list">
              {savedAccounts.map((acc) => (
                <button
                  key={acc.userId}
                  type="button"
                  className="auth-passkey auth-saved-btn"
                  disabled={busy}
                  onClick={() => {
                    setBusy(true);
                    void apiFetch<{ user: PublicUser }>("/api/auth/accounts", {
                      method: "POST",
                      body: JSON.stringify({ userId: acc.userId }),
                    })
                      .then((res) => onSignedIn(res.user))
                      .catch(() => setBusy(false));
                  }}
                >
                  <span>{acc.displayName}</span>
                  <span style={{ opacity: 0.65 }}>@{acc.username}</span>
                </button>
              ))}
            </div>
          </div>
        )}

        {mode === "signup" && !bootstrap && !open && (
          <div className="auth-request-try">
            <p className="auth-request-try-hint">{t("gate.requestHint")}</p>
            <a
              href="mailto:info@hoffle.online?subject=Requesting%20a%20try%20for%20Hoffle&body=Hello%20Hoffle%20Team%2C%0D%0A%0D%0AI%20would%20like%20to%20request%20access%20to%20try%20out%20Hoffle!%0D%0A%0D%0AThank%20you!"
              className="auth-request-try-link"
            >
              <Mail size={14} className="text-[var(--lavender)]" />
              <span>{t("gate.requestLink")}</span>
            </a>
          </div>
        )}

        {mode !== "signup" && (
          <footer className="auth-foot">
            {mode === "signin" ? (
              <button type="button" className="auth-switch" onClick={() => switchMode("forgot")}>
                {t("gate.link.forgot")}
              </button>
            ) : mode === "forgot" || mode === "reset" ? (
              <button type="button" className="auth-switch" onClick={() => switchMode("signin")}>
                {t("gate.link.back")}
              </button>
            ) : (
              <span />
            )}
            <p className="auth-legal">
              <a href={`${SITE}/terms`} target="_blank" rel="noopener noreferrer">{t("gate.legal.terms")}</a>
              <span aria-hidden> · </span>
              <a href={`${SITE}/privacy`} target="_blank" rel="noopener noreferrer">{t("gate.legal.privacy")}</a>
            </p>
          </footer>
        )}
      </form>
    </div>
  );
}

function GoogleMark() {
  return (
    <svg width="16" height="16" viewBox="0 0 48 48" aria-hidden>
      <path fill="#FFC107" d="M43.6 20.5H42V20H24v8h11.3C33.7 32.7 29.2 36 24 36c-6.6 0-12-5.4-12-12s5.4-12 12-12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 13 4 4 13 4 24s9 20 20 20 20-9 20-20c0-1.3-.1-2.4-.4-3.5z" />
      <path fill="#FF3D00" d="M6.3 14.7l6.6 4.8C14.7 15.1 19 12 24 12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 16.3 4 9.7 8.3 6.3 14.7z" />
      <path fill="#4CAF50" d="M24 44c5.2 0 9.9-2 13.4-5.2l-6.2-5.2C29.2 35.1 26.7 36 24 36c-5.2 0-9.6-3.3-11.3-8l-6.5 5C9.5 39.6 16.2 44 24 44z" />
      <path fill="#1976D2" d="M43.6 20.5H42V20H24v8h11.3c-.8 2.2-2.2 4.2-4.1 5.6l6.2 5.2C37 39.2 44 34 44 24c0-1.3-.1-2.4-.4-3.5z" />
    </svg>
  );
}

function DiscordMark() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" aria-hidden>
      <path
        fill="#5865F2"
        d="M20.32 4.37A19.8 19.8 0 0 0 15.4 2.85a13.7 13.7 0 0 0-.63 1.29 18.4 18.4 0 0 0-5.5 0 12.6 12.6 0 0 0-.64-1.29 19.7 19.7 0 0 0-4.92 1.52C.6 9.05-.24 13.6.18 18.1a19.9 19.9 0 0 0 6.03 3.05c.49-.66.92-1.36 1.3-2.1a12.9 12.9 0 0 1-2.04-.98c.17-.13.34-.26.5-.4a14.2 14.2 0 0 0 12.07 0l.5.4c-.65.39-1.33.71-2.05.98.38.74.81 1.44 1.3 2.1a19.8 19.8 0 0 0 6.03-3.05c.5-5.2-.84-9.72-3.5-13.73zM8.02 15.33c-1.18 0-2.16-1.09-2.16-2.42s.95-2.42 2.16-2.42 2.18 1.1 2.16 2.42c0 1.33-.95 2.42-2.16 2.42zm7.97 0c-1.18 0-2.15-1.09-2.15-2.42s.95-2.42 2.15-2.42c1.22 0 2.18 1.1 2.16 2.42 0 1.33-.94 2.42-2.16 2.42z"
      />
    </svg>
  );
}
