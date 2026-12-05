"use client";

import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { SetupCopy, SetupOs, SetupReach } from "./setup-copy";

/**
 * The setup helper (hoffle.online/setup): three questions, then a checklist
 * with exactly the commands and the .env that fit the answers. Nothing is sent
 * anywhere; answers and ticks live in localStorage so people can come back.
 * Domains typed here only go into the text shown on the page.
 */

const REPO = "https://github.com/Coxaexs/huddle.git";
const STORE = "hoffle-setup-v1";
const OS_LIST: SetupOs[] = ["linux", "pi", "mac", "windows", "nas"];
const REACH_LIST: SetupReach[] = ["quick", "tunnel", "caddy", "lan"];

interface Saved {
  os: SetupOs | null;
  reach: SetupReach | null;
  domain: string;
  relay: boolean;
  done: string[];
}

const EMPTY: Saved = { os: null, reach: null, domain: "", relay: true, done: [] };

function cleanDomain(input: string): string {
  return input.trim().toLowerCase().replace(/^https?:\/\//, "").replace(/\/.*$/, "");
}

function validDomain(domain: string): boolean {
  return /^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,}$/.test(domain);
}

function CopyBlock({ code, labels }: { code: string; labels: { copy: string; copied: string } }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="sg-code">
      <pre>
        <code>{code}</code>
      </pre>
      <button
        type="button"
        className="fx-key fx-key-sm fx-key-ghost sg-copy"
        onClick={() => {
          void navigator.clipboard?.writeText(code).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
          });
        }}
      >
        {copied ? labels.copied : labels.copy}
      </button>
    </div>
  );
}

function Choice<T extends string>({
  name,
  value,
  current,
  label,
  hint,
  onPick,
}: {
  name: string;
  value: T;
  current: T | null;
  label: string;
  hint: string;
  onPick: (value: T) => void;
}) {
  const checked = current === value;
  return (
    <label className={`sg-choice${checked ? " is-on" : ""}`}>
      <input type="radio" name={name} value={value} checked={checked} onChange={() => onPick(value)} />
      <span>
        <b>{label}</b>
        <small>{hint}</small>
      </span>
    </label>
  );
}

interface Step {
  id: string;
  title: string;
  body: ReactNode;
}

export function SetupGuide({ copy, fullGuide, manual, singleContainer }: { copy: SetupCopy; fullGuide: string; manual: string; singleContainer: string }) {
  const [state, setState] = useState<Saved>(EMPTY);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    try {
      const raw = localStorage.getItem(STORE);
      if (raw) setState({ ...EMPTY, ...(JSON.parse(raw) as Partial<Saved>) });
    } catch {
      /* start fresh */
    }
    setLoaded(true);
  }, []);
  useEffect(() => {
    if (!loaded) return;
    try {
      localStorage.setItem(STORE, JSON.stringify(state));
    } catch {
      /* ticks just won't be remembered */
    }
  }, [state, loaded]);

  const update = (patch: Partial<Saved>) => setState((s) => ({ ...s, ...patch }));
  const domain = cleanDomain(state.domain);
  const needsDomain = state.reach === "tunnel" || state.reach === "caddy";
  const domainOk = !needsDomain || validDomain(domain);
  const shownDomain = domain && validDomain(domain) ? domain : copy.domain.placeholder;
  const relay = state.reach !== "lan" && state.relay;
  const windows = state.os === "windows";
  const labels = { copy: copy.plan.copy, copied: copy.plan.copied };
  const s = copy.steps;

  const steps = useMemo<Step[]>(() => {
    if (!state.os || !state.reach || state.os === "nas") return [];
    const list: Step[] = [];
    const os = state.os;
    list.push({
      id: "docker",
      title: s.docker.title,
      body: (
        <>
          <p>{s.docker[os]}</p>
          {(os === "linux" || os === "pi") && (
            <>
              <CopyBlock code="curl -fsSL https://get.docker.com | sh" labels={labels} />
              <CopyBlock code="sudo usermod -aG docker $USER" labels={labels} />
            </>
          )}
          <p>{s.docker.check}</p>
          <CopyBlock code={"docker --version\ndocker compose version"} labels={labels} />
        </>
      ),
    });
    list.push({
      id: "download",
      title: s.download.title,
      body: (
        <>
          <p>{s.download.body}</p>
          <CopyBlock code={`git clone ${REPO} hoffle\ncd hoffle`} labels={labels} />
        </>
      ),
    });
    if (state.reach === "tunnel") {
      list.push({
        id: "tunnel",
        title: s.cloudflareTunnel.title,
        body: (
          <ol className="sg-list">
            {s.cloudflareTunnel.items.map((item) => (
              <li key={item}>{item.replace("{domain}", shownDomain)}</li>
            ))}
          </ol>
        ),
      });
    }
    if (state.reach === "caddy") {
      list.push({
        id: "caddy",
        title: s.caddy.title,
        body: (
          <ol className="sg-list">
            {s.caddy.items.map((item) => (
              <li key={item}>{item.replace("{domain}", shownDomain)}</li>
            ))}
          </ol>
        ),
      });
    }
    if (relay) {
      list.push({
        id: "relay",
        title: s.relay.title,
        body: (
          <ol className="sg-list">
            {s.relay.items.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ol>
        ),
      });
    }
    // The .env: profiles so the start command stays plain, plus what each choice needs.
    const env: string[] = [];
    if (state.reach === "quick") env.push("COMPOSE_PROFILES=quicktunnel");
    if (state.reach === "tunnel") env.push("COMPOSE_PROFILES=tunnel", `CLOUDFLARE_TUNNEL_TOKEN=${s.env.token}`, `PUBLIC_URL=https://${shownDomain}`);
    if (state.reach === "caddy") env.push("COMPOSE_PROFILES=https", `HOFFLE_DOMAIN=${shownDomain}`, `PUBLIC_URL=https://${shownDomain}`);
    if (relay) env.push(`CLOUDFLARE_TURN_KEY_ID=${s.env.turnId}`, `CLOUDFLARE_TURN_API_TOKEN=${s.env.turnToken}`);
    if (env.length) {
      list.push({
        id: "env",
        title: s.env.title,
        body: (
          <>
            <p>{s.env.body}</p>
            <CopyBlock code={windows ? "notepad .env" : "nano .env"} labels={labels} />
            <p className="sg-muted">{windows ? s.env.windows : s.env.unix}</p>
            <p>{s.env.paste}</p>
            <CopyBlock code={env.join("\n")} labels={labels} />
          </>
        ),
      });
    }
    list.push({
      id: "start",
      title: s.start.title,
      body: (
        <>
          <p>{s.start.body}</p>
          <CopyBlock code="docker compose up -d" labels={labels} />
        </>
      ),
    });
    const where = state.reach === "lan" ? s.claim.lan : state.reach === "quick" ? s.claim.quick : s.claim.domain.replace("{domain}", shownDomain);
    list.push({
      id: "claim",
      title: s.claim.title,
      body: (
        <>
          <p>{state.reach === "quick" ? s.claim.logsQuick : s.claim.logs}</p>
          <CopyBlock code="docker compose logs hoffle" labels={labels} />
          <p>{where}</p>
          <p>{s.claim.code}</p>
        </>
      ),
    });
    list.push({
      id: "invite",
      title: s.invite.title,
      body: (
        <>
          <p>{s.invite.body}</p>
          {state.reach === "lan" && <p className="sg-note">{s.invite.lanNote}</p>}
          {state.reach === "quick" && <p className="sg-note">{s.invite.quickNote}</p>}
        </>
      ),
    });
    if (relay) list.push({ id: "voice", title: s.voiceCheck.title, body: <p>{s.voiceCheck.body}</p> });
    return list;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state.os, state.reach, shownDomain, relay, windows, copy]);

  const doneCount = steps.filter((step) => state.done.includes(step.id)).length;
  const toggle = (id: string) =>
    update({ done: state.done.includes(id) ? state.done.filter((d) => d !== id) : [...state.done, id] });

  return (
    <div className="sg">
      <div className="sg-questions">
        <fieldset className="fx-card sg-q">
          <legend>{copy.q1.title}</legend>
          {OS_LIST.map((os) => (
            <Choice key={os} name="os" value={os} current={state.os} label={copy.q1.options[os].label} hint={copy.q1.options[os].hint} onPick={(v) => update({ os: v })} />
          ))}
        </fieldset>

        <fieldset className="fx-card sg-q" disabled={state.os === "nas"}>
          <legend>{copy.q2.title}</legend>
          {REACH_LIST.map((reach) => (
            <Choice key={reach} name="reach" value={reach} current={state.reach} label={copy.q2.options[reach].label} hint={copy.q2.options[reach].hint} onPick={(v) => update({ reach: v })} />
          ))}
          {needsDomain && (
            <label className="sg-domain">
              <b>{copy.domain.label}</b>
              <input
                value={state.domain}
                onChange={(e) => update({ domain: e.target.value })}
                placeholder={copy.domain.placeholder}
                inputMode="url"
                autoCapitalize="none"
                autoCorrect="off"
                spellCheck={false}
                aria-invalid={Boolean(state.domain) && !domainOk}
              />
              <small>{state.domain && !domainOk ? copy.domain.invalid : copy.domain.help}</small>
            </label>
          )}
        </fieldset>

        <fieldset className="fx-card sg-q" disabled={state.os === "nas" || state.reach === "lan"}>
          <legend>{copy.q3.title}</legend>
          <label className={`sg-choice${relay ? " is-on" : ""}`}>
            <input type="checkbox" checked={relay} onChange={(e) => update({ relay: e.target.checked })} />
            <span>
              <b>{copy.q3.label}</b>
              <small>{copy.q3.hint}</small>
            </span>
          </label>
        </fieldset>
      </div>

      <section className="sg-plan" aria-live="polite">
        {state.os === "nas" ? (
          <div className="fx-card sg-step">
            <h3 className="fx-display">{copy.nas.title}</h3>
            <p>{copy.nas.body}</p>
            <a className="fx-key fx-key-sm" href={singleContainer}>
              {copy.nas.link}
            </a>
          </div>
        ) : steps.length ? (
          <>
            <div className="sg-plan-head">
              <h2 className="fx-display fx-h3">{copy.plan.title}</h2>
              <span className="sg-progress">{copy.plan.progress.replace("{done}", String(doneCount)).replace("{total}", String(steps.length))}</span>
            </div>
            <ol className="sg-steps">
              {steps.map((step, i) => {
                const done = state.done.includes(step.id);
                return (
                  <li key={step.id} className={`fx-card sg-step${done ? " is-done" : ""}`}>
                    <div className="sg-step-head">
                      <span className="sg-num" aria-hidden>
                        {done ? "✓" : i + 1}
                      </span>
                      <h3>{step.title}</h3>
                      <label className="sg-tick">
                        <input type="checkbox" checked={done} onChange={() => toggle(step.id)} />
                        {copy.plan.done}
                      </label>
                    </div>
                    <div className="sg-step-body">{step.body}</div>
                  </li>
                );
              })}
            </ol>
          </>
        ) : null}
        {(state.os || state.reach) && (
          <button type="button" className="sg-reset" onClick={() => setState(EMPTY)}>
            {copy.plan.reset}
          </button>
        )}
        <p className="sg-footer">
          <a href={fullGuide}>{copy.footer.full}</a> · <a href={manual}>{copy.footer.manual}</a>
          <br />
          <span>{copy.footer.stuck}</span>
        </p>
      </section>
    </div>
  );
}
