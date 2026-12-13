import type { Metadata } from "next";
import { headers } from "next/headers";
import type { ReactNode } from "react";
import "./globals.css";
import "./redesign.css";
import "./theme-flavors.css";
import "./retro-skins.css";
import "./refresh.css";
import "./theme-fx.css";
import "./cosmetics.css";
import "./cosmetics-extra.css";
import "./profile-style.css";
import "./theme-panels.css";
import "./achievements.css";
import "./command-buttons.css";
import "./hoffy.css";
import "./channel-permissions.css";
import "./easy.css";
import "./integrations.css";
import "./layout-custom.css";
import "./music-player.css";
import "./music-albums.css";
import { I18nProvider } from "./lib/i18n-context";
import { InstallPrompt } from "./components/install-prompt";
import { INSTALL_EVENT_SCRIPT } from "./lib/install-event";
import { isLandingHost } from "./lib/landing-host";

export const viewport = {
  themeColor: "#7b63e6",
  width: "device-width",
  initialScale: 1,
  // Stops iOS zooming in whenever a text box gets focus (it does that for
  // inputs under 16px) and then staying zoomed.
  maximumScale: 1,
  // Lets the page reach under the notch/status bar so env(safe-area-inset-*)
  // reports real values; the layout pads itself (see globals.css).
  viewportFit: "cover",
};

const LANDING_TITLE = "Hoffle: the free, open-source Discord alternative";
const LANDING_DESCRIPTION =
  "Voice chat, 1080p screen sharing with sound, music together and D&D tools for your friends. Free, open source, no Nitro. Browser, desktop or self-hosted.";

export async function generateMetadata(): Promise<Metadata> {
  const requestHeaders = await headers();
  const host =
    requestHeaders.get("x-forwarded-host") ||
    requestHeaders.get("host") ||
    "localhost:3000";
  const protocol =
    requestHeaders.get("x-forwarded-proto") ||
    (host.startsWith("localhost") ? "http" : "https");

  // The purple "H" app icon, the same one the desktop and phone apps use.
  // Browsers that skip SVG favicons fetch /favicon.ico; Safari wants a PNG.
  const icons = {
    icon: "/favicon.svg?v=3",
    shortcut: "/favicon.ico?v=3",
    apple: "/apple-touch-icon.png?v=3",
  };

  // Chat instances (chat.hoffle.online, deeppixel.online/hangout, anyone's
  // self-hosted server) are login screens; keep them out of search results so
  // they don't compete with the landing page or expose private servers.
  if (!isLandingHost(host)) {
    const cleanHost = host.split(":")[0].toLowerCase();
    const isPublicChatHost = cleanHost === "chat.hoffle.online";
    return {
      metadataBase: new URL(`${protocol}://${host}`),
      title: { default: "Hoffle Web App — Voice & Chat", template: "%s · Hoffle" },
      description: "Open Hoffle in your browser: free, open-source voice channels, 1080p screen sharing and text chat with servers, DMs and friends.",
      icons,
      robots: isPublicChatHost ? { index: true, follow: true } : { index: false, follow: false },
    };
  }

  const site = "https://hoffle.online";
  return {
    metadataBase: new URL(site),
    title: LANDING_TITLE,
    description: LANDING_DESCRIPTION,
    keywords: [
      "Hoffle",
      "Hoffle chat",
      "hoffle.online",
      "Discord alternative",
      "open-source Discord alternative",
      "free voice chat",
      "1080p screen sharing",
      "self-hosted chat",
    ],
    authors: [{ name: "Abdullah Türk", url: "https://abdullahturk.com" }, { name: "coxaexs", url: "https://github.com/Coxaexs" }],
    creator: "Abdullah Türk",
    publisher: "Hoffle",
    // www.hoffle.online and hoffle.com serve the same page; this is the one to index.
    alternates: {
      canonical: `${site}/`,
      languages: { en: `${site}/`, tr: `${site}/tr`, "x-default": `${site}/` },
    },
    icons,
    openGraph: {
      title: LANDING_TITLE,
      description: LANDING_DESCRIPTION,
      url: `${site}/`,
      siteName: "Hoffle",
      locale: "en_US",
      type: "website",
      images: [
        {
          url: "/og.png",
          width: 1200,
          height: 630,
          alt: "Hoffle in its Cozy and Y2K Chat themes",
        },
      ],
    },
    twitter: {
      card: "summary_large_image",
      title: LANDING_TITLE,
      description: LANDING_DESCRIPTION,
      images: ["/og.png"],
    },
    robots: {
      index: true,
      follow: true,
      googleBot: {
        index: true,
        follow: true,
        "max-video-preview": -1,
        "max-image-preview": "large",
        "max-snippet": -1,
      },
    },
    verification: {
      google:
        process.env.NEXT_PUBLIC_GOOGLE_SITE_VERIFICATION ||
        process.env.GOOGLE_SITE_VERIFICATION ||
        undefined,
    },
  };
}

/**
 * crypto.randomUUID only exists on secure pages (https or localhost). A
 * self-hosted Hoffle opened over plain http on a LAN address lacks it, and the
 * battlemap's paint tool (and other places) threw "crypto.randomUUID is not a
 * function". This fills it in from getRandomValues, which works everywhere.
 */
const RANDOM_UUID_SCRIPT = `(function(){var c=window.crypto;if(!c||typeof c.randomUUID==="function"||typeof c.getRandomValues!=="function")return;c.randomUUID=function(){var b=c.getRandomValues(new Uint8Array(16));b[6]=(b[6]&15)|64;b[8]=(b[8]&63)|128;var h=[];for(var i=0;i<16;i++)h.push((b[i]+256).toString(16).slice(1));return h.slice(0,4).join("")+"-"+h.slice(4,6).join("")+"-"+h.slice(6,8).join("")+"-"+h.slice(8,10).join("")+"-"+h.slice(10).join("")};})();`;

export default async function RootLayout({ children }: { children: ReactNode }) {
  // The worker marks hoffle.online/tr (worker/index.ts); everything else is English
  // until the app's own language setting takes over on the client.
  const requestHeaders = await headers();
  const lang = requestHeaders.get("x-hoffle-lang") === "tr" ? "tr" : "en";
  const app = !isLandingHost(requestHeaders.get("host"));
  return (
    <html lang={lang} data-site-lang={app ? undefined : lang}>
      <head>
        <link rel="manifest" href="/hangout/app.webmanifest" />
        {/* Safari skips SVG favicons and falls back to a letter, so it gets PNGs. */}
        <link rel="icon" type="image/png" sizes="32x32" href="/favicon-32.png?v=3" />
        <link rel="icon" type="image/png" sizes="192x192" href="/icon-192.png?v=3" />
        {app && <script dangerouslySetInnerHTML={{ __html: INSTALL_EVENT_SCRIPT }} />}
        {app && <script dangerouslySetInnerHTML={{ __html: RANDOM_UUID_SCRIPT }} />}
      </head>
      <body>
        <I18nProvider>
          {children}
          {app && <InstallPrompt />}
        </I18nProvider>
      </body>
    </html>
  );
}
