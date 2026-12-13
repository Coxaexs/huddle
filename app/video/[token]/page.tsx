import { notFound } from "next/navigation";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";
import "./video-page.css";

type Params = { params: Promise<{ token: string }> };

async function findShare(token: string) {
  if (!/^[A-Za-z0-9_-]{16,64}$/.test(token)) return null;
  const db = bindings().DB;
  if (!db) return null;
  await ensureSchema(db);
  return db
    .prepare("SELECT title, created_at FROM recording_shares WHERE token = ? AND revoked_at IS NULL")
    .bind(token)
    .first<{ title: string; created_at: string }>();
}

export async function generateMetadata({ params }: Params) {
  const { token } = await params;
  const share = await findShare(token);
  if (!share) return { title: "Hoffle", robots: { index: false } };
  const still = `/hangout/api/recordings/shared/${token}?part=still`;
  return {
    title: `${share.title} · Hoffle`,
    description: "A session recorded on Hoffle.",
    robots: { index: false, follow: false },
    openGraph: { title: share.title, type: "video.other", images: [still], videos: [`/hangout/api/recordings/shared/${token}`] },
    twitter: { card: "summary_large_image", title: share.title, images: [still] },
  };
}

/** A recording video shared by link: just the video, its title and where it is from. */
export default async function SharedVideoPage({ params }: Params) {
  const { token } = await params;
  const share = await findShare(token);
  if (!share) notFound();
  const src = `/hangout/api/recordings/shared/${token}`;
  return (
    <main className="shared-video">
      <section>
        <video controls playsInline preload="metadata" poster={`${src}?part=still`} src={src} />
        <header>
          <h1>{share.title}</h1>
          <p>
            <a href="https://hoffle.online">Hoffle</a> · {new Date(share.created_at).toLocaleDateString("tr-TR", { day: "numeric", month: "long", year: "numeric" })}
          </p>
        </header>
      </section>
    </main>
  );
}
