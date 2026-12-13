import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/**
 * A shared recording video, for anyone with its link (/video/<token>): the
 * video itself (?part=video, with byte ranges for seeking), its first frame
 * (?part=still) or what the page needs (?part=info). Nothing else of the
 * session is reachable through a share, and a revoked share answers 404.
 */
export async function GET(request: Request, context: { params: Promise<{ token: string }> }) {
  const env = bindings();
  const db = env.DB;
  if (!db) return new Response("Storage is not connected.", { status: 503 });
  await ensureSchema(db);
  const { token } = await context.params;
  if (!/^[A-Za-z0-9_-]{16,64}$/.test(token)) return new Response("Not found.", { status: 404 });
  const share = await db
    .prepare("SELECT session_id, filename, title, created_at FROM recording_shares WHERE token = ? AND revoked_at IS NULL")
    .bind(token)
    .first<{ session_id: string; filename: string; title: string; created_at: string }>();
  if (!share) return new Response("Not found.", { status: 404 });

  const part = new URL(request.url).searchParams.get("part") || "video";
  if (part === "info") {
    return Response.json({ title: share.title, createdAt: share.created_at }, { headers: { "Cache-Control": "no-store" } });
  }
  const name = part === "still" ? share.filename.replace(/\.mp4$/, ".jpg") : share.filename;
  if (!env.RECORDER_SERVICE_URL || !env.RECORDER_SERVICE_TOKEN) return new Response("Unavailable.", { status: 503 });
  const upstream = await fetch(
    `${env.RECORDER_SERVICE_URL.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(share.session_id)}/file/${encodeURIComponent(name)}`,
    {
      headers: {
        Authorization: `Bearer ${env.RECORDER_SERVICE_TOKEN}`,
        ...(request.headers.get("range") ? { Range: request.headers.get("range")! } : {}),
      },
    },
  ).catch(() => null);
  if (!upstream || (!upstream.ok && upstream.status !== 206)) return new Response("Not found.", { status: upstream?.status || 404 });
  const headers: Record<string, string> = {
    "Content-Type": part === "still" ? "image/jpeg" : "video/mp4",
    "Cache-Control": "public, max-age=300",
    "X-Content-Type-Options": "nosniff",
    "Accept-Ranges": "bytes",
  };
  for (const header of ["content-length", "content-range"]) {
    const value = upstream.headers.get(header);
    if (value) headers[header] = value;
  }
  return new Response(upstream.body, { status: upstream.status, headers });
}
