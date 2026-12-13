import { currentUser, unauthorized } from "@/lib/auth";
import { hasConfiguredGmRole } from "@/lib/dnd-rules";
import { can, Permission } from "@/lib/permissions";
import { findRecording } from "@/lib/recording";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";
import { featureFlags } from "@/lib/features";

export const dynamic = "force-dynamic";

const EXTENSIONS = new Set(["mp3", "m4a", "ogg", "opus", "wav", "flac", "webm"]);
const MAX_BYTES = 80 * 1024 * 1024;

/**
 * Music to put under a recording's videos instead of the session's own (a
 * song the group may not publish): the file goes to the recorder beside the
 * session and its name comes back for the edit (EditDecisions.music.replace).
 * Only someone who may record the server (a GM) can do it.
 */
export async function POST(request: Request) {
  const env = bindings();
  if (!featureFlags(env).recordSessions) return Response.json({ error: "Session recording is disabled on this Hoffle." }, { status: 404 });
  const db = env.DB;
  if (!db) return Response.json({ error: "Storage is not connected." }, { status: 503 });
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const url = new URL(request.url);
  const row = await findRecording(db, url.searchParams.get("sessionId")?.slice(0, 64) || "");
  if (!row) return Response.json({ error: "That recording session no longer exists." }, { status: 404 });
  const allowed =
    (await can(db, user.id, row.server_id, Permission.RECORD_SESSIONS)) ||
    (await hasConfiguredGmRole(db, user.id, row.server_id));
  if (!allowed) return Response.json({ error: "You do not have permission to edit this recording." }, { status: 403 });

  const ext = (url.searchParams.get("ext") || "").toLowerCase();
  if (!EXTENSIONS.has(ext)) return Response.json({ error: "Use an mp3, m4a, ogg, opus, wav, flac or webm file." }, { status: 400 });
  const length = Number(request.headers.get("content-length") || 0);
  if (length > MAX_BYTES) return Response.json({ error: "The file is too big (80 MB at most)." }, { status: 413 });
  const data = await request.arrayBuffer();
  if (data.byteLength > MAX_BYTES) return Response.json({ error: "The file is too big (80 MB at most)." }, { status: 413 });

  if (!env.RECORDER_SERVICE_URL || !env.RECORDER_SERVICE_TOKEN) {
    return Response.json({ error: "Recorder service is not configured." }, { status: 503 });
  }
  const upstream = await fetch(
    `${env.RECORDER_SERVICE_URL.replace(/\/+$/, "")}/v1/sessions/${encodeURIComponent(row.id)}/music?ext=${ext}`,
    {
      method: "POST",
      headers: { Authorization: `Bearer ${env.RECORDER_SERVICE_TOKEN}`, "Content-Type": "application/octet-stream" },
      body: data,
    },
  ).catch(() => null);
  if (!upstream) return Response.json({ error: "Recorder service is offline." }, { status: 503 });
  const body = await upstream.json().catch(() => ({}));
  return Response.json(body, { status: upstream.status });
}
