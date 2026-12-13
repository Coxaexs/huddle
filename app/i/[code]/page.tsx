import type { Metadata } from "next";
import { headers } from "next/headers";
import { InvitePage, inviteLang, inviteMetaText } from "../../components/invite-page";
import { APP_URL } from "../../components/site-chrome";
import { isLandingHost } from "../../lib/landing-host";
import { loadInvitePreview } from "@/lib/invite-preview";
import { remoteJoinableInvite } from "@/lib/federation-join";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

type Params = { params: Promise<{ code: string }>; searchParams?: Promise<Record<string, string | string[] | undefined>> };

async function preview(code: string) {
  const db = bindings().DB;
  if (!db) return null;
  await ensureSchema(db);
  return loadInvitePreview(db, decodeURIComponent(code));
}

/** Where "Join" goes: the app on this host, or chat.hoffle.online from the landing domain. */
async function appBase() {
  const host = (await headers()).get("host");
  return isLandingHost(host) ? APP_URL : "";
}

export async function generateMetadata({ params }: Params): Promise<Metadata> {
  const { code } = await params;
  const found = await preview(code);
  const { title, tabTitle, description } = inviteMetaText(found);
  const requestHeaders = await headers();
  const host = requestHeaders.get("x-forwarded-host") || requestHeaders.get("host") || "hoffle.online";
  const origin = `${requestHeaders.get("x-forwarded-proto") || "https"}://${host}`;
  // The card (./card/route.tsx) is drawn per invite; /hangout/i/ works on every host.
  // Its query changes with what the card shows, so Discord and WhatsApp fetch a new one.
  const version = found
    ? [found.server?.name, found.server?.iconUrl, found.server?.bannerUrl, found.inviter?.displayName, found.inviter?.avatarUrl]
        .join("|")
        .split("")
        .reduce((hash, char) => (Math.imul(hash, 31) + char.charCodeAt(0)) | 0, 0)
        .toString(36)
    : "";
  const image = found ? `${origin}/hangout/i/${encodeURIComponent(found.code)}/card?v=${version}` : null;
  return {
    // The layout adds " · Hoffle" to the tab title.
    title: tabTitle,
    description,
    ...(found?.server?.isPublic
      ? {
          alternates: { canonical: `https://hoffle.online/i/${encodeURIComponent(found.code)}` },
          robots: { index: true, follow: true },
        }
      : { robots: { index: false, follow: false } }),
    openGraph: {
      title,
      description,
      siteName: "Hoffle",
      type: "website",
      images: [{ url: image || "/og.png", width: 1200, height: 630 }],
    },
    twitter: { card: "summary_large_image", title, description },
  };
}

/** The "join with your Hoffle account" form, when this invite's server takes people from other Hoffles. */
async function remoteJoin(code: string, base: string, error: string | null) {
  const db = bindings().DB;
  if (!db) return null;
  const invite = await remoteJoinableInvite(db, code).catch(() => null);
  if (!invite) return null;
  // Relative on the app's own host: /hangout/i/X and /i/X both land on the app's API.
  const action = base ? `${base}/api/federation/start` : "../api/federation/start";
  return { action, code: invite.code, error: error ? error.slice(0, 200) : null };
}

export default async function InviteRoute({ params, searchParams }: Params) {
  const { code } = await params;
  const query = (await searchParams) ?? {};
  const found = await preview(code);
  const base = await appBase();
  const lang = inviteLang((await headers()).get("accept-language"));
  const joinUrl = `${base}/?invite=${encodeURIComponent(found?.code || code)}`;
  const error = typeof query.federationError === "string" ? query.federationError : null;
  const remote = found ? await remoteJoin(found.code, base, error) : null;
  return <InvitePage preview={found} joinUrl={joinUrl} appUrl={base || "/"} lang={lang} remote={remote} />;
}
