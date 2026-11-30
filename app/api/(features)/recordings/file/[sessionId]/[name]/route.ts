import { currentUser, unauthorized } from "@/lib/auth";
import { findRecording } from "@/lib/recording";
import { ensureSchema } from "@/lib/schema";
import { isServerMember } from "@/lib/servers";
import { bindings } from "@/lib/storage";
import { featureFlags } from "@/lib/features";

export const dynamic = "force-dynamic";

const ALLOWED = new Set([
  "thumbnail.jpg",
  "preview.jpg",
  "session.webm",
  "session.mp4",
  "metadata.json",
  "chapters.txt",
  "highlights.json",
  "subtitles.vtt",
  "transcript.txt",
  "timeline.jsonl",
  "edit.json",
  "renders.json",
]);

/** Videos and stills made afterwards from the timeline (recorder-service/src/render.js), and the cameras recorded apart. */
const RENDERED = /^(render-[a-z0-9-]{1,48}\.(mp4|jpg)|camera-[A-Za-z0-9-]{1,64}\.webm|stem-[A-Za-z0-9_-]{8,80}\.m4a|music-[a-z0-9]{8,40}\.(mp3|m4a|ogg|opus|wav|flac|webm))$/;

const TYPES: Record<string, string> = {
  "thumbnail.jpg": "image/jpeg",
  "preview.jpg": "image/jpeg",
  "session.webm": "video/webm",
  "session.mp4": "video/mp4",
  "metadata.json": "application/json",
  "chapters.txt": "text/plain; charset=utf-8",
  "highlights.json": "application/json",
  "subtitles.vtt": "text/vtt; charset=utf-8",
  "transcript.txt": "text/plain; charset=utf-8",
  "timeline.jsonl": "application/x-ndjson; charset=utf-8",
  "edit.json": "application/json",
  "renders.json": "application/json",
};

/**
 * Proxies a recording's stored file from the loopback recorder service to the
 * browser. Only members of the recording's server may fetch it, and only the
 * allowlisted filenames are served.
 */
export async function GET(
  request: Request,
  context: { params: Promise<{ sessionId: string; name: string }> },
) {
  const db = bindings().DB;
  if (!db) return new Response("Storage is not connected.", { status: 503 });
  if (!featureFlags(bindings()).recordSessions) {
    return new Response("Session recording is disabled on this Hoffle.", {
      status: 404,
    });
  }
  const env = bindings();
  // The render page runs in the recorder's own browser, which has no session.
  const recorder = Boolean(
    env.RECORDER_SERVICE_TOKEN &&
      request.headers.get("authorization") === `Bearer ${env.RECORDER_SERVICE_TOKEN}`,
  );
  const user = recorder ? null : await currentUser(request);
  if (!recorder && !user) return unauthorized();
  await ensureSchema(db);

  const { sessionId, name } = await context.params;
  if (!ALLOWED.has(name) && !RENDERED.test(name)) return new Response("Not found.", { status: 404 });

  const row = await findRecording(db, sessionId);
  if (!row) return new Response("Not found.", { status: 404 });
  if (user && !(await isServerMember(db, row.server_id, user.id))) {
    return new Response("Forbidden", { status: 403 });
  }

  if (!env.RECORDER_SERVICE_URL || !env.RECORDER_SERVICE_TOKEN) {
    return new Response("Recorder service is not configured.", { status: 503 });
  }

  const upstream = await fetch(
    `${env.RECORDER_SERVICE_URL.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(sessionId)}/file/${encodeURIComponent(name)}`,
    {
      headers: {
        Authorization: `Bearer ${env.RECORDER_SERVICE_TOKEN}`,
        // Seeking in a video asks for a byte range; pass it through.
        ...(request.headers.get("range") ? { Range: request.headers.get("range")! } : {}),
      },
    },
  ).catch(() => null);
  if (!upstream || (!upstream.ok && upstream.status !== 206)) {
    return new Response("Recording file unavailable.", {
      status: upstream?.status || 404,
    });
  }

  const headers: Record<string, string> = {
    "Content-Type": TYPES[name] || upstream.headers.get("content-type") || "application/octet-stream",
    "Cache-Control": name === "edit.json" || name === "renders.json" ? "no-store" : "private, max-age=60",
    "X-Content-Type-Options": "nosniff",
    "Accept-Ranges": "bytes",
  };
  for (const header of ["content-length", "content-range"]) {
    const value = upstream.headers.get(header);
    if (value) headers[header] = value;
  }
  return new Response(upstream.body, { status: upstream.status, headers });
}