import type { ReactNode } from "react";
import { Bot, Chat, Check, Coffee, Heart, Palette } from "./site-icons";
import { Hoffy } from "./hoffy";
import { VS_DISCORD_PATH } from "./vs-discord-page";
import { DND_LANDING_PATH } from "./dnd-landing-page";
import { CopyButton, DownloadButton } from "./landing-client";
import { LiveChannel, MatrixRain, ThemeTour, type JoinLinks } from "./landing-demo";
import { HeroPlayground, TonightMenu, type MenuPlate } from "./landing-fun";
import { LANDING_FUN_CSS } from "./landing-styles";
import { SETUP_PATH } from "./setup-copy";
import { LANDING_COPY, LANDING_PATH, type LandingCopy, type LandingLang } from "./landing-copy";
import {
  APP_URL,
  GithubMark,
  REPO,
  SITE,
  SiteShell,
  KOFI_URL,
  GITHUB_SPONSORS_URL,
  STATUS_URL,
  COMMUNITY_INVITE,
  COMMUNITY_URL,
  helpPath,
  sectionHref,
} from "./site-chrome";
import { loadInvitePreview, type InvitePreview } from "@/lib/invite-preview";
import { readDownloadManifest, RELEASES_PAGE, type DownloadManifest, type DownloadPlatform } from "@/lib/downloads";
import { bindings } from "@/lib/storage";
import { BUILTIN_THEMES } from "@/lib/themes";

/**
 * hoffle.online — the public landing page.
 *
 * Every claim on here should be something the app actually does today; if a
 * feature is removed, remove it here too. The screenshots in /public/shots are
 * of a throwaway demo instance with made-up people, never of real chats.
 *
 * This is a server component on purpose: all the copy is in the first HTML
 * response, which is what search engines and link previews read. The live
 * #say-hi channel, the theme tour, the download button and the copy button
 * hydrate, and so do the toys (landing-fun.tsx): the hero's sticker
 * playground and the "tonight's menu" demos. The words are in
 * landing-copy.ts, in English (/) and Turkish (/tr); the look ("Hoffy's
 * diner": syrup, butter, keycap buttons, a waffle grid) is landing-styles.ts.
 */

const SELF_HOST_GUIDE = "/docs/self-hosting";

/** Real screenshots of a throwaway demo instance, listed for search engines. */
const SCREENSHOTS = [
  "/shots/hoffle-cozy-theme",
  "/shots/hoffle-msn-messenger-theme",
  "/shots/hoffle-light-theme",
  "/shots/hoffle-classic-theme",
];

const ROOM_IMAGES: Record<LandingCopy["rooms"]["items"][number]["id"], string> = {
  living: "/help-media/img/oda-gozunden.webp",
  tabletop: "/help-media/img/oda-masa.webp",
  club: "/help-media/img/oda-kulup.webp",
  cinema: "/help-media/img/oda-sinema.webp",
};

const JOIN_LINKS: JoinLinks = {
  kofi: KOFI_URL,
  sponsors: GITHUB_SPONSORS_URL,
  selfHost: SELF_HOST_GUIDE,
  app: APP_URL,
  email: "info@hoffle.online",
};

const MUSIC_BOT_REPO = "https://github.com/Coxaexs/musicwatchtogether";

/** Where "Install Hoffle" goes: the app, which then offers the browser's own install. */
const INSTALL_URL = `${APP_URL}/?install`;

const SELF_HOST = `git clone ${REPO}.git hoffle
cd hoffle
docker compose up -d`;

function jsonLd(lang: LandingLang, copy: LandingCopy) {
  const url = lang === "en" ? `${SITE}/` : `${SITE}${LANDING_PATH[lang]}`;
  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "WebSite",
        "@id": `${SITE}/#website`,
        url: `${SITE}/`,
        name: "Hoffle",
        alternateName: ["Hoffle Chat", "hoffle.online"],
        inLanguage: ["en", "tr"],
      },
      {
        "@type": "SoftwareApplication",
        "@id": `${SITE}/#app`,
        name: "Hoffle",
        url: `${SITE}/`,
        description:
          "A free, open-source chat app for friend groups: voice chat through LiveKit, 1080p60 screen sharing with sound, a shared music bot, D&D tools, and themes including Y2K Chat. Use it in the browser, on the desktop, or self-host it.",
        applicationCategory: "CommunicationApplication",
        operatingSystem: "Web, Windows, macOS, Linux, Android, iOS",
        isAccessibleForFree: true,
        license: "https://www.gnu.org/licenses/agpl-3.0.html",
        offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
        downloadUrl: `${SITE}${sectionHref(lang, "download")}`,
        installUrl: APP_URL,
        screenshot: [
          ...SCREENSHOTS.map((image) => `${SITE}${image}-1280.webp`),
          ...Object.values(ROOM_IMAGES).map((path) => `${SITE}${path}`),
        ],
        image: `${SITE}/og.png`,
        sameAs: [REPO],
      },
      {
        "@type": "FAQPage",
        "@id": `${url}#faq`,
        inLanguage: lang,
        mainEntity: copy.faq.items.map((item) => ({
          "@type": "Question",
          name: item.q,
          acceptedAnswer: { "@type": "Answer", text: item.a },
        })),
      },
    ],
  };
}

/* ─── Theme tour ───────────────────────────────────────────────────────── */

const tourTitle = "lp-display text-3xl font-normal leading-tight sm:text-[44px]";

function TourCopy({ title, titleClass, intro, points, tone }: { title: ReactNode; titleClass: string; intro: string; points: string[]; tone: string }) {
  return (
    <div className={tone}>
      <h2 className={titleClass}>{title}</h2>
      <p className="mt-5 max-w-md text-[17px] leading-relaxed opacity-90">{intro}</p>
      <ul className="mt-5 max-w-md list-disc space-y-1.5 pl-5 text-[15px] leading-relaxed opacity-90">
        {points.map((point) => (
          <li key={point}>{point}</li>
        ))}
      </ul>
    </div>
  );
}

/** A real screenshot in a window drawn for its theme, with a sign-in toast, like the MSN slide. */
function ThemeShot({
  image,
  alt,
  frame,
  titleBar,
  title,
  controls,
  toast,
}: {
  image: string;
  alt: string;
  frame: string;
  titleBar: string;
  title: ReactNode;
  controls: ReactNode;
  toast: ReactNode;
}) {
  return (
    <div className="relative">
      <figure className={`overflow-hidden ${frame}`}>
        <div className={`flex h-8 items-center gap-2 px-3 text-[13px] ${titleBar}`}>
          <span className="truncate">{title}</span>
          <span className="ml-auto flex items-center gap-[5px]" aria-hidden>{controls}</span>
        </div>
        <img
          src={`${image}-1280.webp`}
          srcSet={`${image}-1280.webp 1280w, ${image}-2560.webp 2560w`}
          sizes="(min-width: 1024px) 660px, 100vw"
          width={1280}
          height={800}
          loading="lazy"
          decoding="async"
          alt={alt}
          className="block h-auto w-full"
        />
      </figure>
      <div aria-hidden className="absolute -bottom-10 right-3 w-60 sm:-right-4">{toast}</div>
    </div>
  );
}

function tourSlides(t: LandingCopy["tour"]) {
  return [
    {
      id: "msn",
      label: "Y2K Chat",
      background: "linear-gradient(180deg,#1f5fcf 0%,#4a8fe8 45%,#a9d0f5 78%,#d9ecfb 100%)",
      content: (
        <>
          <div
            aria-hidden
            className="pointer-events-none absolute -bottom-[46%] left-1/2 h-[66%] w-[160%] -translate-x-1/2 rounded-[50%]"
            style={{ background: "radial-gradient(ellipse at 50% 20%,#8fd35a 0%,#5aa82e 45%,#3b7f1c 100%)" }}
          />
          <div className="relative mx-auto grid max-w-6xl items-center gap-12 lg:grid-cols-[5fr_7fr]">
            <div className="text-white">
              <h2 className="lp-display text-3xl font-normal leading-tight [text-shadow:0_1px_0_rgba(0,40,120,.35)] sm:text-[44px]">
                {t.msn.title}
              </h2>
              <p className="mt-5 max-w-md text-[17px] leading-relaxed text-white/90">{t.msn.intro}</p>
              <ul className="mt-5 max-w-md list-disc space-y-1.5 pl-5 text-[15px] leading-relaxed text-white/90">
                {t.msn.points.map((point) => (
                  <li key={point}>{point}</li>
                ))}
              </ul>
              <ul className="lp-msn mt-6 flex flex-wrap gap-2 text-sm" aria-label={t.msn.emoticons}>
                {[
                  [";)", "😉"],
                  ["(Y)", "👍"],
                  ["<3", "❤️"],
                  [":$", "😳"],
                ].map(([typed, shown]) => (
                  <li key={typed} className="rounded border border-white/40 bg-white/15 px-2.5 py-1 font-semibold">
                    <code className="font-mono">{typed}</code> <span aria-hidden>→</span> {shown}
                  </li>
                ))}
              </ul>
            </div>

            {/* An XP-style window around the real screenshot. */}
            <div className="relative">
              <figure className="lp-msn overflow-hidden rounded-t-[9px] rounded-b-[3px] border border-[#0831d9] bg-[#ece9d8] shadow-[0_30px_60px_-20px_rgba(0,30,90,.6)]">
                <div
                  className="flex h-8 items-center gap-2 px-2.5 text-[13px] font-bold text-white [text-shadow:1px_1px_0_#0a1e6e]"
                  style={{ background: "linear-gradient(180deg,#3d95ff 0%,#0a5fe8 12%,#0654d8 55%,#0a4fc8 88%,#0843b0 100%)" }}
                >
                  <Buddy className="h-5 w-5" />
                  <span className="truncate">general - Conversation</span>
                  <span className="ml-auto flex gap-[3px]" aria-hidden>
                    <span className="grid h-[21px] w-[21px] place-items-center rounded-[3px] border border-white/80 bg-[#2a74f0] text-[11px] leading-none">_</span>
                    <span className="grid h-[21px] w-[21px] place-items-center rounded-[3px] border border-white/80 bg-[#2a74f0] text-[11px] leading-none">□</span>
                    <span className="grid h-[21px] w-[21px] place-items-center rounded-[3px] border border-white/80 bg-[#e0441c] text-[12px] leading-none">×</span>
                  </span>
                </div>
                <img
                  src="/shots/hoffle-msn-messenger-theme-1280.webp"
                  srcSet="/shots/hoffle-msn-messenger-theme-1280.webp 1280w, /shots/hoffle-msn-messenger-theme-2560.webp 2560w"
                  sizes="(min-width: 1024px) 660px, 100vw"
                  width={1280}
                  height={800}
                  loading="lazy"
                  decoding="async"
                  alt={t.msn.alt}
                  className="block h-auto w-full"
                />
                <figcaption className="sr-only">{t.msn.title}</figcaption>
              </figure>
              {/* The sign-in toast. */}
              <div
                aria-hidden
                className="lp-msn absolute -bottom-10 right-3 flex w-56 items-center gap-2.5 rounded-[3px] border border-[#7f9db9] p-3 text-[13px] shadow-lg sm:-right-4"
                style={{ background: "linear-gradient(180deg,#ffffff 0%,#dce9fb 100%)" }}
              >
                <Buddy className="h-9 w-9 shrink-0" />
                <p className="leading-snug text-[#1a1a1a]">
                  <b>Kai</b> {t.msn.toast}
                </p>
              </div>
            </div>
          </div>
        </>
      ),
    },
    {
      id: "vampire",
      label: "Vampire",
      background: "radial-gradient(120% 70% at 50% 115%, #6a0f20 0%, #2a070e 45%, #0a0607 100%)",
      content: (
        <div className="relative mx-auto grid max-w-6xl items-center gap-12 lg:grid-cols-[5fr_7fr]">
          <TourCopy
            tone="text-[#f3e7e7]"
            titleClass={`${tourTitle} font-normal [font-family:'Pirata_One',Georgia,serif] [text-shadow:0_0_24px_rgba(200,16,46,.6)] sm:text-[60px]`}
            title="Vampire"
            intro={t.vampire.intro}
            points={t.vampire.points}
          />
          <ThemeShot
            image="/shots/hoffle-vampire-theme"
            alt={t.vampire.alt}
            frame="rounded-lg border border-[#c8102e]/50 bg-[#0a0607] shadow-[0_30px_70px_-20px_rgba(200,16,46,.55)]"
            titleBar="border-b border-[#c8102e]/30 bg-[linear-gradient(180deg,#2a070e,#140609)] text-[#f3e7e7] [font-family:'Pirata_One',Georgia,serif] text-[16px] tracking-[.02em]"
            title="general · Tuesday Crew"
            controls={["#5e1421", "#5e1421", "#c8102e"].map((color, i) => (
              <span key={i} className="h-3 w-3 rounded-full" style={{ background: color }} />
            ))}
            toast={
              <div className="flex items-center gap-3 rounded-lg border border-[#c8102e]/50 bg-[#140a0d] p-3 text-[13px] text-[#f3e7e7] shadow-[0_10px_30px_rgba(0,0,0,.6),0_0_20px_rgba(200,16,46,.25)]">
                <span className="grid h-9 w-9 shrink-0 place-items-center rounded-full bg-[#b9a6f7] font-bold text-[#15121f]">L</span>
                <p className="leading-snug"><b>Lou</b> {t.vampire.toast}</p>
              </div>
            }
          />
        </div>
      ),
    },
    {
      id: "cyberpunk",
      label: "Cyberpunk",
      background:
        "repeating-linear-gradient(0deg, rgba(0,0,0,.25) 0 1px, transparent 1px 3px), linear-gradient(160deg, #07070b 0%, #0c0c16 55%, #1a1a05 100%)",
      content: (
        <div className="relative mx-auto grid max-w-6xl items-center gap-12 lg:grid-cols-[5fr_7fr]">
          <TourCopy
            tone="text-[#eafcff] [font-family:Rajdhani,sans-serif] font-medium"
            titleClass={`${tourTitle} uppercase tracking-[.06em] text-[#fcee0a] [text-shadow:-2px_0_rgba(255,42,109,.8),2px_0_rgba(0,240,255,.8)] sm:text-[56px]`}
            title="Cyberpunk"
            intro={t.cyberpunk.intro}
            points={t.cyberpunk.points}
          />
          <ThemeShot
            image="/shots/hoffle-cyberpunk-theme"
            alt={t.cyberpunk.alt}
            frame="border border-[#00f0ff]/50 bg-[#07070b] shadow-[0_0_40px_rgba(0,240,255,.15)] [clip-path:polygon(0_0,calc(100%-16px)_0,100%_16px,100%_100%,0_100%)]"
            titleBar="bg-[#fcee0a] font-bold uppercase tracking-[.08em] text-[#07070b] [font-family:Rajdhani,sans-serif]"
            title="#general // Tuesday Crew"
            controls={["▁", "▢", "✕"].map((glyph) => (
              <span key={glyph} className="mr-3 font-mono text-[12px]">{glyph}</span>
            ))}
            toast={
              <div className="flex items-center gap-3 border border-[#00f0ff]/60 bg-[#0c0c13] p-3 text-[13px] text-[#eafcff] shadow-[0_0_24px_rgba(0,240,255,.2)] [clip-path:polygon(0_0,calc(100%-12px)_0,100%_12px,100%_100%,0_100%)] [font-family:Rajdhani,sans-serif]">
                <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[2px] bg-[#7fd6c2] font-bold text-[#07070b]">K</span>
                <p className="font-mono text-[12px] uppercase leading-snug tracking-[.08em] text-[#00f0ff]">
                  <b className="text-[#fcee0a]">Kai</b> {t.cyberpunk.toast}
                </p>
              </div>
            }
          />
        </div>
      ),
    },
    {
      id: "matrix",
      label: "Matrix",
      background: "radial-gradient(90% 70% at 50% 0%, #022b10 0%, #000c04 55%, #000400 100%)",
      content: (
        <>
          <div aria-hidden className="pointer-events-none absolute inset-0 opacity-60">
            <MatrixRain />
          </div>
          <div className="relative mx-auto grid max-w-6xl items-center gap-12 lg:grid-cols-[5fr_7fr]">
            <TourCopy
              tone="text-[#c8ffd8] font-mono"
              titleClass={`${tourTitle} font-normal [font-family:'Share_Tech_Mono',ui-monospace,monospace] text-[#b9ffd0] [text-shadow:0_0_14px_rgba(0,255,102,.6)] sm:text-[56px]`}
              title={<>Matrix<span className="animate-pulse text-[#00ff66]">_</span></>}
              intro={t.matrix.intro}
              points={t.matrix.points}
            />
            <ThemeShot
              image="/shots/hoffle-matrix-theme"
              alt={t.matrix.alt}
              frame="rounded border border-[#00ff66]/35 bg-[#000400] shadow-[0_0_50px_rgba(0,255,102,.15)]"
              titleBar="border-b border-[#00ff66]/25 bg-[#010a04] text-[#7dffae] [font-family:'Share_Tech_Mono',ui-monospace,monospace]"
              title="~/tuesday-crew/general"
              controls={[0, 1, 2].map((i) => (
                <span key={i} className="h-2.5 w-2.5 rounded-full border border-[#00ff66]/60" />
              ))}
              toast={
                <div className="rounded border border-[#00ff66]/40 bg-[#000c05] p-3 text-[13px] text-[#c8ffd8] shadow-[0_0_24px_rgba(0,255,102,.2)] [font-family:'Share_Tech_Mono',ui-monospace,monospace]">
                  <p className="leading-snug">{t.matrix.toast[0]} <b className="text-[#00ff66]">Mira</b>…</p>
                  <p className="mt-0.5 text-[#5fae7a]">{t.matrix.toast[1]}</p>
                </div>
              }
            />
          </div>
        </>
      ),
    },
  ];
}

/* ─── Bits ─────────────────────────────────────────────────────────────── */

/** The two-person Messenger buddy icon, drawn from scratch. */
function Buddy({ className = "" }: { className?: string }) {
  return (
    <svg viewBox="0 0 32 32" aria-hidden className={className}>
      <circle cx="12" cy="9" r="5" fill="#3fa82f" />
      <path d="M3 27c0-6 4-10 9-10s9 4 9 10z" fill="#3fa82f" />
      <circle cx="21" cy="11" r="4.5" fill="#2b7fd9" />
      <path d="M13 28c0-5.5 3.6-9 8-9s8 3.5 8 9z" fill="#2b7fd9" />
    </svg>
  );
}

const button =
  "inline-flex h-11 items-center justify-center gap-2 rounded-lg px-5 text-[15px] font-semibold transition";
const secondaryButton = `${button} border border-(--line) bg-(--card) text-(--ink) hover:border-(--ink)`;
const sectionTitle = "fx-display fx-h2";
const link = "font-semibold text-(--violet) underline decoration-dotted underline-offset-2";

/** Small icons for the "on the side" plates, in the order of features.groups 3–5. */
const SIDE_ICONS = [Chat, Bot, Palette];

/** A headline with one phrase poured over in syrup, drips and all. */
function Syrupy({ parts, className = "" }: { parts: readonly [string, string, string]; className?: string }) {
  return (
    <>
      {parts[0]}
      <span className={`fx-syrup ${className}`}>
        {parts[1]}
        <svg viewBox="0 0 300 30" preserveAspectRatio="none" aria-hidden>
          <path d="M6 16 C 50 6, 95 26, 150 15 S 250 6, 294 15" />
        </svg>
        <span aria-hidden className="fx-drip fx-drip-1" />
        <span aria-hidden className="fx-drip fx-drip-2" />
      </span>
      {parts[2]}
    </>
  );
}

/** The sticker label that sits above each section's heading. */
function Tag({ children, tone = "" }: { children: ReactNode; tone?: string }) {
  return <span className={`fx-tag ${tone}`}>{children}</span>;
}

/** A tiny waffle, the ticker's separator. */
function WaffleDot() {
  return (
    <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden>
      <rect x="1" y="1" width="18" height="18" rx="5" fill="#ffae42" stroke="#1f1533" strokeWidth="2" />
      <path d="M7 2v16M13 2v16M2 7h16M2 13h16" stroke="#c96f14" strokeWidth="1.6" />
    </svg>
  );
}

function Ticker({ items }: { items: string[] }) {
  const row = (hidden: boolean) => (
    <ul aria-hidden={hidden || undefined}>
      {items.map((item) => (
        <li key={item}>
          {item} <WaffleDot />
        </li>
      ))}
    </ul>
  );
  // Two copies of the row, so the loop has no seam; screen readers get one.
  return (
    <div className="fx-tickers">
      <div className="fx-ticker fx-ticker-b" aria-hidden>
        <div className="fx-ticker-track">
          {row(true)}
          {row(true)}
        </div>
      </div>
      <div className="fx-ticker fx-ticker-a">
        <div className="fx-ticker-track">
          {row(false)}
          {row(true)}
        </div>
      </div>
    </div>
  );
}

/* ─── Downloads ────────────────────────────────────────────────────────── */

const MB = 1024 * 1024;

/** The desktop downloads on this server, or GitHub's release page until a copy is in. */
async function downloads(): Promise<DownloadManifest | null> {
  try {
    return await readDownloadManifest(bindings().UPLOADS);
  } catch {
    return null;
  }
}

function downloadRows(copy: LandingCopy["download"], manifest: DownloadManifest | null) {
  const size = (platform: DownloadPlatform) => {
    const file = manifest?.files.find((f) => f.platform === platform);
    return file ? `, ${Math.round(file.size / MB)} MB` : "";
  };
  const href = (platform: DownloadPlatform) =>
    manifest?.files.some((f) => f.platform === platform) ? `/download/${platform}` : RELEASES_PAGE;
  return [
    { name: copy.rows.windows, file: copy.files.windows + size("windows"), href: href("windows") },
    { name: copy.rows.macArm, file: copy.files.macArm + size("mac-arm64"), href: href("mac-arm64") },
    { name: copy.rows.macIntel, file: copy.files.macIntel + size("mac-intel"), href: href("mac-intel") },
    { name: copy.rows.linux, file: copy.files.linux + size("linux"), href: href("linux") },
    { name: copy.rows.lite, file: copy.files.lite, href: href("windows-lite"), extras: [{ label: "Mac", href: href("mac-lite") }] },
    {
      name: copy.rows.native,
      file: copy.files.native,
      href: href("windows-native"),
      extras: [
        { label: "Mac", href: href("mac-native") },
        { label: "Linux", href: href("linux-native") },
      ],
    },
  ];
}

/** Below this many members "3 members" reads as empty, so the line leaves the numbers out. */
const COMMUNITY_COUNT_FROM = 25;

/** The community server, once its invite exists; until then the site doesn't mention it. */
async function community(): Promise<NonNullable<InvitePreview["server"]> | null> {
  try {
    const db = bindings().DB;
    return db ? ((await loadInvitePreview(db, COMMUNITY_INVITE))?.server ?? null) : null;
  } catch {
    return null;
  }
}


/* ─── Page ─────────────────────────────────────────────────────────────── */

export async function LandingPage({ lang = "en" }: { lang?: LandingLang }) {
  const copy = LANDING_COPY[lang];
  const fun = copy.fun;
  const other: LandingLang = lang === "en" ? "tr" : "en";
  const [manifest, lounge] = await Promise.all([downloads(), community()]);
  const themeNames = BUILTIN_THEMES.map((theme) => theme.name);
  const themesLine = copy.themesLine(
    themeNames.length,
    `${themeNames.slice(0, -1).join(", ")} ${lang === "tr" ? "ve" : "and"} ${themeNames[themeNames.length - 1]}`,
  );
  const downloadHrefs = {
    windows: manifest ? "/download/windows" : sectionHref(lang, "download"),
    linux: manifest ? "/download/linux" : sectionHref(lang, "download"),
    mac: sectionHref(lang, "download"),
    phone: sectionHref(lang, "on-your-phone"),
    generic: sectionHref(lang, "download"),
  };
  const downloadLabels = {
    windows: copy.hero.downloadFor("Windows"),
    mac: copy.hero.downloadFor("Mac"),
    linux: copy.hero.downloadFor("Linux"),
    phone: copy.hero.onPhone,
    generic: copy.hero.downloadGeneric,
  };

  // The menu's plates carry the real feature lists; the toys only show them off.
  const groups = copy.features.groups;
  const plates: MenuPlate[] = [
    { id: "voice", emoji: "🎙️", points: groups[0].items },
    { id: "music", emoji: "🎵", points: groups[1].items.slice(0, 1) },
    { id: "dice", emoji: "🎲", points: groups[2].items },
    { id: "party", emoji: "🎉", points: fun.menu.party.points },
  ];
  const musicBotLine = (
    <>
      {copy.features.musicBotLead} <a href={MUSIC_BOT_REPO}>{copy.features.musicBotLink}</a> {copy.features.musicBotTail}
    </>
  );
  const sides = groups.slice(3);

  return (
    <SiteShell lang={lang} alternate={{ href: LANDING_PATH[other], lang: other }} className="lp-fun">
      <style>{LANDING_FUN_CSS}</style>
      <style>{`.lp-msn { font-family: "Segoe UI", Tahoma, Verdana, "DejaVu Sans", sans-serif; }`}</style>
      <script type="application/ld+json" dangerouslySetInnerHTML={{ __html: JSON.stringify(jsonLd(lang, copy)) }} />

      <main lang={lang}>
        {/* ── Hero ──────────────────────────────────────────────────── */}
        <section className="fx-waffle px-4 pb-6 pt-12 sm:px-6 sm:pt-16">
          <div className="mx-auto grid max-w-6xl items-center gap-6 lg:grid-cols-[1.08fr_1fr] lg:gap-4">
            <div>
              <Tag>{fun.kicker}</Tag>
              <h1 className="fx-display fx-h1 mt-6">
                <Syrupy parts={fun.title} />
              </h1>
              <p className="mt-7 max-w-[56ch] text-lg leading-relaxed text-(--ink-2)">{fun.sub}</p>
              <div className="fx-hero-actions mt-8 flex flex-wrap gap-4">
                <a href={APP_URL} className="fx-key">
                  {copy.hero.open} →
                </a>
                <DownloadButton labels={downloadLabels} hrefs={downloadHrefs} className={`${secondaryButton} px-5`} />
              </div>
              <ul className="mt-6 flex flex-wrap gap-x-5 gap-y-2 text-sm font-semibold text-(--ink-2)">
                {copy.hero.perks.map((perk) => (
                  <li key={perk} className="inline-flex items-center gap-1.5">
                    <Check className="h-4 w-4 text-(--mint)" strokeWidth={2.5} /> {perk}
                  </li>
                ))}
              </ul>
              <p className="mt-5 text-sm italic text-(--muted) [font-family:Fraunces,Georgia,serif]">{fun.hint}</p>
            </div>
            <HeroPlayground copy={fun} />
          </div>
        </section>

        <Ticker items={fun.ticker} />

        {/* ── The live channel ─────────────────────────────────────── */}
        <section id="say-hi" className="scroll-mt-4 px-4 pb-16 pt-14 sm:px-6 sm:pb-24">
          <div className="mx-auto max-w-6xl">
            <Tag tone="fx-tag-mint">
              <span className="fx-live-dot" aria-hidden /> {fun.tags.live}
            </Tag>
            <h2 className={`${sectionTitle} mt-5 max-w-[20ch]`}>{fun.live.title}</h2>
            <div className="fx-live-wrap mt-8">
              <LiveChannel links={JOIN_LINKS} copy={copy.live} />
            </div>
            {lounge && (
              <div className="fx-card mt-8 flex flex-col gap-4 p-5 sm:flex-row sm:items-center sm:justify-between">
                <p className="max-w-[70ch] leading-relaxed text-(--ink-2)">{copy.community.line(lounge.memberCount >= COMMUNITY_COUNT_FROM ? lounge.memberCount : null, lounge.onlineCount)}</p>
                <div className="flex shrink-0 flex-wrap gap-3">
                  {/* The web page is also how search engines find the community from here. */}
                  {lounge.webPath && <a href={lounge.webPath} className="fx-key fx-key-sm fx-key-ghost">{copy.community.read}</a>}
                  <a href={COMMUNITY_URL} className="fx-key fx-key-sm">{copy.community.button}</a>
                </div>
              </div>
            )}
          </div>
        </section>

        {/* ── Tonight's menu (the features) ───────────────────────── */}
        <section id="features" className="scroll-mt-4 border-y-2 border-(--edge) bg-(--paper-2) px-4 py-20 sm:px-6 sm:py-24">
          <div className="mx-auto max-w-6xl">
            <Tag>{fun.tags.menu}</Tag>
            <h2 className={`${sectionTitle} mt-5`}>{fun.menu.title}</h2>
            <p className="mt-4 max-w-2xl text-lg leading-relaxed text-(--ink-2)">{fun.menu.lead}</p>
            <div className="mt-10">
              <TonightMenu copy={fun.menu} plates={plates} extra={{ music: musicBotLine }} />
            </div>

            <h3 className="fx-display fx-h3 mt-16">{fun.menu.sides}</h3>
            <div className="mt-6 grid gap-5 md:grid-cols-3">
              {sides.map((group, i) => {
                const Icon = SIDE_ICONS[i % SIDE_ICONS.length];
                return (
                  <div key={group.title} className="fx-card p-6">
                    <div className="flex items-center gap-3">
                      <span className="grid h-10 w-10 shrink-0 place-items-center rounded-xl border-2 border-(--edge) bg-(--butter) text-[#1f1533]">
                        <Icon className="h-5 w-5" strokeWidth={2} />
                      </span>
                      <h4 className="text-lg font-extrabold">{group.title}</h4>
                    </div>
                    <ul className="fx-plate-points !mt-4">
                      {group.lead === "themes" && <li>{themesLine}</li>}
                      {group.items.map((item) => (
                        <li key={item}>{item}</li>
                      ))}
                    </ul>
                  </div>
                );
              })}
            </div>
          </div>
        </section>

        {/* ── 3D Rooms ─────────────────────────────────────────────── */}
        <section id="rooms" className="scroll-mt-4 px-4 py-20 sm:px-6 sm:py-28">
          <div className="mx-auto max-w-6xl">
            <Tag tone="fx-tag-violet">{fun.tags.rooms}</Tag>
            <h2 className={`${sectionTitle} mt-5`}>{copy.rooms.title}</h2>
            <p className="mt-4 max-w-2xl text-lg leading-relaxed text-(--ink-2)">{copy.rooms.lead}</p>
            <div className="mt-12 grid gap-8 sm:grid-cols-2 sm:gap-10">
              {copy.rooms.items.map((room) => (
                <figure key={room.id} className="fx-polaroid">
                  <img
                    src={ROOM_IMAGES[room.id]}
                    alt={room.alt}
                    loading="lazy"
                    decoding="async"
                    className="block aspect-[16/10] w-full object-cover"
                  />
                  <figcaption className="px-1 pt-4">
                    <h3 className="fx-display text-2xl">{room.title}</h3>
                    <p className="mt-1.5 text-[15px] leading-relaxed text-[#4b4063]">{room.body}</p>
                    {room.id === "tabletop" && (
                      <a href={DND_LANDING_PATH[lang]} className="mt-2.5 inline-block text-sm font-bold underline decoration-dotted underline-offset-2">
                        {lang === "tr" ? "D&D ve VTT özelliklerini keşfet →" : "Explore D&D & VTT features →"}
                      </a>
                    )}
                  </figcaption>
                </figure>
              ))}
            </div>
          </div>
        </section>

        {/* ── Theme tour ───────────────────────────────────────────── */}
        <div className="border-y-2 border-(--edge)">
          <ThemeTour slides={tourSlides(copy.tour)} controls={copy.tour.controls} />
        </div>

        {/* ── Moving over + the bill ───────────────────────────────── */}
        <section id="move" className="scroll-mt-4 px-4 py-20 sm:px-6 sm:py-28">
          <div className="mx-auto grid max-w-6xl gap-14 lg:grid-cols-[1fr_1.1fr] lg:items-start">
            <div>
              <Tag tone="fx-tag-berry">{fun.tags.move}</Tag>
              <h2 className={`${sectionTitle} mt-5`}>{copy.moving.title}</h2>
              <p className="mt-4 max-w-md text-lg leading-relaxed text-(--ink-2)">{copy.moving.lead}</p>
              <ol className="mt-10 grid gap-7">
                {copy.moving.steps.map((step, i) => (
                  <li key={step} className="fx-note">
                    <span className="fx-note-num">{i + 1}</span>
                    <p className="mt-2 text-[15px] font-medium leading-relaxed">{step}</p>
                  </li>
                ))}
              </ol>
              <a href={VS_DISCORD_PATH[lang]} className={`${link} mt-8 inline-block`}>{copy.moving.compare}</a>
            </div>

            <div id="compare" className="scroll-mt-4">
              <Tag>{fun.tags.bill}</Tag>
              <h2 className="fx-display fx-h3 mt-5">{copy.compare.title}</h2>
              <p className="mt-3 leading-relaxed text-(--ink-2)">{copy.compare.lead}</p>
              <div className="fx-receipt mt-8">
                <p className="fx-receipt-head">{fun.bill.head}</p>
                <p className="fx-receipt-sub">{fun.bill.table}</p>
                <hr />
                <div className="overflow-x-auto">
                  <table>
                    <caption className="sr-only">{copy.compare.caption}</caption>
                    <thead>
                      <tr>
                        <th scope="col"><span className="sr-only">{copy.compare.featureColumn}</span></th>
                        <th scope="col">{copy.compare.discord}</th>
                        <th scope="col" className="fx-hoffle-col">Hoffle</th>
                      </tr>
                    </thead>
                    <tbody>
                      {copy.compare.rows.map((row) => (
                        <tr key={row.label}>
                          <th scope="row">{row.label}</th>
                          <td>{row.discord}</td>
                          <td className="fx-hoffle-col">{row.hoffle}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
                <hr />
                <p className="fx-receipt-total">
                  <span>{fun.bill.total} · Hoffle</span>
                  <b>{fun.bill.totalValue}</b>
                </p>
                <p className="fx-receipt-thanks">{fun.bill.thanks}</p>
              </div>
              <a href={VS_DISCORD_PATH[lang]} className={`${link} mt-10 inline-block`}>{copy.compare.full}</a>
              <p className="mt-3 text-sm text-(--muted)">{copy.compare.source}</p>
            </div>
          </div>
        </section>

        {/* ── Download ─────────────────────────────────────────────── */}
        <section id="download" className="scroll-mt-4 border-y-2 border-(--edge) bg-(--paper-2) px-4 py-20 sm:px-6 sm:py-24">
          <div className="mx-auto grid max-w-6xl items-start gap-14 lg:grid-cols-[7fr_5fr]">
            <div>
              <Tag tone="fx-tag-mint">{fun.tags.download}</Tag>
              <h2 className={`${sectionTitle} mt-5`}>{copy.download.title}</h2>
              <p className="mt-4 max-w-xl text-lg leading-relaxed text-(--ink-2)">{copy.download.lead}</p>

              <div className="fx-card mt-8 p-6">
                <h3 className="text-lg font-extrabold">{copy.download.browserTitle}</h3>
                <p className="mt-1.5 max-w-xl text-[15px] leading-relaxed text-(--ink-2)">{copy.download.browserBody}</p>
                <a href={INSTALL_URL} className="fx-key mt-5">{copy.download.browserButton}</a>
              </div>

              <h3 className="mt-12 text-lg font-extrabold">{copy.download.desktopTitle}</h3>
              <p className="mt-1.5 max-w-xl text-[15px] leading-relaxed text-(--ink-2)">{copy.download.desktopBody}</p>
              <ul className="fx-card mt-5 divide-y-2 divide-dashed divide-(--line) px-5">
                {downloadRows(copy.download, manifest).map((row) => (
                  <li key={row.name} className="flex flex-wrap items-center gap-x-4 gap-y-1 py-4">
                    {/* On a phone: the name and links on one line, what it is on the next. */}
                    <span className="font-extrabold max-sm:flex-1 sm:w-36 sm:shrink-0">{row.name}</span>
                    <span className="min-w-0 text-sm text-(--muted) max-sm:order-last max-sm:basis-full sm:flex-1">{row.file}</span>
                    <a href={row.href} className="shrink-0 text-sm font-bold text-(--violet) hover:underline">
                      {row.extras ? "Windows" : copy.download.action} →
                    </a>
                    {row.extras?.map((extra) => (
                      <a key={extra.label} href={extra.href} className="shrink-0 text-sm font-bold text-(--violet) hover:underline">
                        {extra.label} →
                      </a>
                    ))}
                  </li>
                ))}
              </ul>
              {manifest && <p className="mt-3 text-sm text-(--muted)">{copy.download.version(manifest.version)}</p>}
              {(!manifest?.signed.windows || !manifest?.signed.mac) && (
                <div className="mt-4 space-y-2 text-sm leading-relaxed text-(--ink-2)">
                  {!manifest?.signed.windows && <p>{copy.download.windowsUnsigned}</p>}
                  {!manifest?.signed.mac && <p>{copy.download.macUnsigned}</p>}
                </div>
              )}

              <h3 id="on-your-phone" className="mt-12 scroll-mt-4 text-lg font-extrabold">{copy.download.phoneTitle}</h3>
              <p className="mt-1.5 max-w-xl text-[15px] leading-relaxed text-(--ink-2)">{copy.download.phoneBody}</p>
            </div>
            <div className="mx-auto w-full max-w-[300px] lg:mt-24">
              <div className="fx-phone">
                <img
                  src="/shots/hoffle-phone-780.webp"
                  width={390}
                  height={844}
                  loading="lazy"
                  decoding="async"
                  alt={copy.download.phoneAlt}
                  className="block h-auto w-full rounded-[34px]"
                />
              </div>
            </div>
          </div>
        </section>

        {/* ── Will it last? ────────────────────────────────────────── */}
        <section id="staying" className="scroll-mt-4 px-4 py-20 sm:px-6 sm:py-24">
          <div className="mx-auto grid max-w-6xl gap-10 lg:grid-cols-[2fr_3fr]">
            <div>
              <Tag tone="fx-tag-violet">{fun.tags.serious}</Tag>
              <h2 className={`${sectionTitle} mt-5`}>{copy.staying.title}</h2>
              <p className="mt-4 max-w-md text-lg leading-relaxed text-(--ink-2)">{copy.staying.lead}</p>
              <a href={STATUS_URL} className="fx-key fx-key-ghost fx-key-sm mt-7">
                <span aria-hidden className="fx-live-dot" />
                {copy.staying.status}
              </a>
            </div>
            <dl className="fx-points-grid">
              {copy.staying.points.map((point) => (
                <div key={point.title} className="fx-card fx-point">
                  <dt>{point.title}</dt>
                  <dd>{point.body}</dd>
                </div>
              ))}
            </dl>
          </div>
        </section>

        {/* ── Voice (LiveKit) ──────────────────────────────────────── */}
        <section id="voice" className="scroll-mt-4 border-t-2 border-(--edge) bg-(--paper-2) px-4 py-20 sm:px-6 sm:py-24">
          <div className="mx-auto grid max-w-6xl gap-10 lg:grid-cols-[2fr_3fr]">
            <div>
              <Tag tone="fx-tag-mint">{fun.tags.voice}</Tag>
              <h2 className={`${sectionTitle} mt-5`}>{copy.voice.title}</h2>
              <p className="mt-4 max-w-md text-lg leading-relaxed text-(--ink-2)">{copy.voice.lead}</p>
            </div>
            <dl className="fx-points-grid">
              {copy.voice.points.map((point) => (
                <div key={point.title} className="fx-card fx-point">
                  <dt>{point.title}</dt>
                  <dd>{point.body}</dd>
                </div>
              ))}
            </dl>
          </div>
        </section>

        {/* ── Self-host ────────────────────────────────────────────── */}
        <section id="self-host" className="scroll-mt-4 border-y-2 border-(--edge) bg-(--slab) px-4 py-20 text-white sm:px-6 sm:py-24">
          <div className="mx-auto grid max-w-6xl items-center gap-12 lg:grid-cols-2">
            <div>
              <Tag tone="fx-tag-violet">{fun.tags.selfHost}</Tag>
              <h2 className={`${sectionTitle} mt-5`}>{copy.selfHost.title}</h2>
              <p className="mt-4 max-w-lg text-lg leading-relaxed text-white/75">{copy.selfHost.body}</p>
              <ul className="fx-plate-points">
                {copy.selfHost.points.map((point) => (
                  <li key={point} className="!text-white/85">{withCode(point)}</li>
                ))}
              </ul>
              <div className="mt-8 flex flex-wrap gap-4">
                <a href={SETUP_PATH[lang]} className="fx-key fx-key-butter">
                  {copy.selfHost.helper}
                </a>
                <a href={SELF_HOST_GUIDE} className="fx-key fx-key-ghost">
                  {copy.selfHost.guide}
                </a>
              </div>
            </div>
            <div className="fx-terminal">
              <div className="fx-terminal-bar">
                <i className="bg-[#ff5d6c]" />
                <i className="bg-[#ffd84d]" />
                <i className="bg-[#3ccf9e]" />
                <span className="ml-2 font-mono text-xs text-white/50">terminal</span>
                <span className="ml-auto">
                  <CopyButton text={SELF_HOST} labels={{ copy: copy.selfHost.copy, copied: copy.selfHost.copied }} />
                </span>
              </div>
              <pre className="overflow-x-auto p-5 font-mono text-[14px] leading-7 text-[#b8f5c9]">
                {SELF_HOST.split("\n").map((line) => (
                  <div key={line}><span className="select-none text-white/35">$ </span>{line}</div>
                ))}
                <div className="text-white/45">{copy.selfHost.after}</div>
              </pre>
            </div>
          </div>
        </section>

        {/* ── FAQ ──────────────────────────────────────────────────── */}
        <section id="faq" className="scroll-mt-4 px-4 py-20 sm:px-6 sm:py-28">
          <div className="mx-auto grid max-w-6xl gap-10 lg:grid-cols-[1fr_2fr]">
            <div>
              <Tag tone="fx-tag-berry">{fun.tags.faq}</Tag>
              <h2 className={`${sectionTitle} mt-5`}>{copy.faq.title}</h2>
            </div>
            <div className="fx-faq">
              {copy.faq.items.map((item, i) => (
                <details key={item.q} open={i === 0}>
                  <summary>{item.q}</summary>
                  <p className="max-w-[62ch] pb-5 leading-relaxed text-(--ink-2)">{item.a}</p>
                </details>
              ))}
              <p className="pt-6 leading-relaxed text-(--ink-2)">
                {copy.faq.moreBefore}
                <a href={helpPath(lang)} className="font-semibold text-(--violet) underline underline-offset-2">
                  {copy.faq.moreLink}
                </a>
                {copy.faq.moreAfter}
              </p>
            </div>
          </div>
        </section>

        {/* ── One last nudge ───────────────────────────────────────── */}
        <section className="px-4 pb-20 sm:px-6 sm:pb-28">
          <div className="fx-closing mx-auto flex max-w-6xl flex-col items-center gap-8 px-6 py-14 text-center md:flex-row md:gap-12 md:px-14 md:text-left">
            <span className="relative shrink-0">
              <Hoffy size={170} motion="wave" pose="cheer" face="excited" costume="party" id="hoffy-closing" />
            </span>
            <div className="relative min-w-0 flex-1">
              <h2 className={sectionTitle}>
                <Syrupy parts={fun.closing.title} />
              </h2>
              <p className="mt-8 max-w-xl text-lg leading-relaxed text-white/85 max-md:mx-auto">{fun.closing.body}</p>
            </div>
            <div className="relative flex shrink-0 flex-col flex-wrap justify-center gap-4">
              <a href={APP_URL} className="fx-key fx-key-butter">{copy.hero.open} →</a>
              <a href={sectionHref(lang, "download")} className="fx-key fx-key-ghost">{copy.hero.downloadGeneric}</a>
            </div>
          </div>
        </section>

        {/* ── About ────────────────────────────────────────────────── */}
        <section className="border-t-2 border-(--edge) px-4 py-16 sm:px-6">
          <div className="mx-auto flex max-w-6xl flex-col gap-6 sm:flex-row sm:items-center sm:justify-between">
            <div className="flex items-center gap-4">
              <Hoffy size={64} motion="idle" face="wink" pose="rest" legs={false} id="hoffy-about" />
              <p className="max-w-2xl leading-relaxed text-(--ink-2)">{copy.about.body}</p>
            </div>
            <div className="flex flex-wrap gap-3">
              {lounge && <a href={COMMUNITY_URL} className="fx-key fx-key-sm fx-key-ghost">{copy.community.button}</a>}
              <a href={REPO} className="fx-key fx-key-sm fx-key-ghost">
                <GithubMark className="h-4 w-4" /> {copy.about.github}
              </a>
              {KOFI_URL && (
                <a href={KOFI_URL} target="_blank" rel="noopener noreferrer" className="fx-key fx-key-sm fx-key-ghost">
                  <Coffee className="h-4 w-4" /> {copy.about.kofi}
                </a>
              )}
              {GITHUB_SPONSORS_URL && (
                <a href={GITHUB_SPONSORS_URL} target="_blank" rel="noopener noreferrer" className="fx-key fx-key-sm fx-key-ghost">
                  <Heart className="h-4 w-4 text-[#ea4aaa]" /> {copy.about.sponsors}
                </a>
              )}
            </div>
          </div>
        </section>
      </main>
    </SiteShell>
  );
}

/** Self-host bullets name Docker flags ("--profile livekit"); those read as code. */
function withCode(text: string): ReactNode {
  const match = text.match(/^(.*?)(--profile \w+)$/);
  if (!match) return text;
  return (
    <>
      {match[1]}
      <code className="whitespace-nowrap text-[14px]">{match[2]}</code>
    </>
  );
}
