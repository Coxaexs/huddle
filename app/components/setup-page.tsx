import { Hoffy } from "./hoffy";
import { LANDING_FUN_CSS } from "./landing-styles";
import { SETUP_COPY, SETUP_PATH, type SetupLang } from "./setup-copy";
import { SetupGuide } from "./setup-guide";
import { SiteShell } from "./site-chrome";

/**
 * hoffle.online/setup and /tr/setup: the setup helper. Three questions, then a
 * checklist (setup-guide.tsx) with the commands and the .env for those
 * answers. Same look as the landing page (landing-styles.ts).
 */

const SETUP_CSS = `
.sg { display: grid; gap: 28px; align-items: start; }
@media (min-width: 1024px) { .sg { grid-template-columns: 5fr 7fr; } .sg-questions { position: sticky; top: 16px; } }
.sg-questions { display: grid; gap: 16px; }
.sg-q { padding: 18px; display: grid; gap: 8px; border-radius: 20px; }
.sg-q:disabled { opacity: .5; }
.sg-q legend { float: left; width: 100%; margin-bottom: 6px; font: 850 20px/1.2 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100, "WONK" 1; }
.sg-choice { display: flex; gap: 12px; align-items: flex-start; padding: 10px 12px; border-radius: 14px; border: 2px solid var(--line); cursor: pointer; transition: border-color .15s, background .15s; }
.sg-choice:hover { border-color: var(--ink-2); }
.sg-choice.is-on { border-color: var(--edge); background: var(--violet-tint); box-shadow: 0 3px 0 var(--edge); }
.sg-choice input { margin-top: 4px; accent-color: var(--violet-fill); width: 18px; height: 18px; flex: none; }
.sg-choice b { display: block; font-weight: 800; }
.sg-choice small { display: block; margin-top: 2px; color: var(--muted); font-size: 13px; line-height: 1.4; }
.sg-domain { display: grid; gap: 6px; margin-top: 6px; }
.sg-domain input { height: 44px; border-radius: 12px; border: 2px solid var(--edge); background: var(--paper); color: var(--ink); padding: 0 12px; font: 600 16px "JetBrains Mono", ui-monospace, monospace; }
.sg-domain input[aria-invalid="true"] { border-color: var(--berry); }
.sg-domain small { color: var(--muted); font-size: 13px; }
.sg-plan-head { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 8px; margin-bottom: 14px; }
.sg-progress { padding: 3px 12px; border-radius: 999px; background: var(--mint); color: #1f1533; border: 2px solid var(--edge); font-weight: 800; font-size: 13px; }
.sg-steps { display: grid; gap: 16px; }
.sg-step { padding: 18px 20px; border-radius: 20px; }
.sg-step.is-done { opacity: .72; }
.sg-step-head { display: flex; align-items: center; gap: 12px; }
.sg-step-head h3 { flex: 1; font-weight: 800; font-size: 18px; }
.sg-num { display: grid; place-items: center; width: 34px; height: 34px; flex: none; border-radius: 50%; background: var(--butter); color: #1f1533; border: 2px solid var(--edge); font-weight: 900; }
.sg-step.is-done .sg-num { background: var(--mint); }
.sg-tick { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; font-weight: 700; color: var(--muted); cursor: pointer; }
.sg-tick input { width: 18px; height: 18px; accent-color: var(--mint); }
.sg-step-body { margin-top: 10px; display: grid; gap: 10px; color: var(--ink-2); line-height: 1.6; }
.sg-step-body p { margin: 0; }
.sg-list { display: grid; gap: 6px; padding-left: 22px; list-style: decimal; }
.sg-muted { font-size: 14px; color: var(--muted); }
.sg-note { padding: 10px 12px; border-radius: 12px; background: var(--paper-2); border: 2px dashed var(--line); font-size: 14px; }
.sg-code { position: relative; border-radius: 14px; background: #0e0b16; border: 2px solid #000; overflow: hidden; }
.sg-code pre { margin: 0; padding: 14px 92px 14px 16px; overflow-x: auto; color: #b8f5c9; font: 14px/1.7 "JetBrains Mono", ui-monospace, monospace; white-space: pre; }
.sg-copy { position: absolute; top: 8px; right: 8px; }
.sg-reset { margin-top: 16px; font-size: 14px; font-weight: 700; color: var(--muted); text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
.sg-footer { margin-top: 20px; font-size: 14px; color: var(--muted); line-height: 1.7; }
.sg-footer a { color: var(--violet); font-weight: 700; text-decoration: underline; text-decoration-style: dotted; text-underline-offset: 3px; }
`;

export function SetupPage({ lang }: { lang: SetupLang }) {
  const copy = SETUP_COPY[lang];
  const other: SetupLang = lang === "en" ? "tr" : "en";
  return (
    <SiteShell lang={lang} alternate={{ href: SETUP_PATH[other], lang: other }} className="lp-fun">
      <style>{LANDING_FUN_CSS}</style>
      <style>{SETUP_CSS}</style>
      <main lang={lang} className="fx-waffle px-4 pb-24 pt-12 sm:px-6 sm:pt-16">
        <div className="mx-auto max-w-6xl">
          <div className="flex items-start justify-between gap-6">
            <div>
              <span className="fx-tag">{copy.tag}</span>
              <h1 className="fx-display fx-h2 mt-5">
                {copy.title[0]}
                <span className="fx-syrup">
                  {copy.title[1]}
                  <svg viewBox="0 0 300 30" preserveAspectRatio="none" aria-hidden>
                    <path d="M6 16 C 50 6, 95 26, 150 15 S 250 6, 294 15" />
                  </svg>
                  <span aria-hidden className="fx-drip fx-drip-1" />
                </span>
                {copy.title[2]}
              </h1>
              <p className="mt-5 max-w-2xl text-lg leading-relaxed text-(--ink-2)">{copy.lead}</p>
            </div>
            <span className="hidden shrink-0 md:block">
              <Hoffy size={140} motion="wave" pose="point" face="happy" costume="headset" id="hoffy-setup" />
            </span>
          </div>
          <div className="mt-10">
            <SetupGuide
              copy={copy}
              fullGuide="/docs/self-hosting"
              manual={lang === "tr" ? "/help/kendi-sunucun" : "/en/help/self-hosting"}
              singleContainer="/docs/self-hosting#single-container-install-unraid-truenas-synology"
            />
          </div>
        </div>
      </main>
    </SiteShell>
  );
}

export function setupMetadata(lang: SetupLang, site: string) {
  const meta = SETUP_COPY[lang].meta;
  return {
    title: meta.title,
    description: meta.description,
    alternates: {
      canonical: `${site}${SETUP_PATH[lang]}`,
      languages: { en: `${site}${SETUP_PATH.en}`, tr: `${site}${SETUP_PATH.tr}`, "x-default": `${site}${SETUP_PATH.en}` },
    },
    openGraph: { title: meta.title, description: meta.description, siteName: "Hoffle", type: "website" as const, images: [{ url: "/og.png", width: 1200, height: 630 }] },
  };
}
