import { currentUser, unauthorized } from "@/lib/auth";
import {
  hubState,
  publishMessageEvent,
  publishRecordingState,
} from "@/lib/hub-client";
import { hasConfiguredGmRole } from "@/lib/dnd-rules";
import { can, Permission } from "@/lib/permissions";
import {
  activeRecording,
  appendRecordingEvent,
  elapsedMs,
  findRecording,
  notifyRecorder,
  recordingState,
  safeScene,
  type RecordingRow,
  recorderPost,
} from "@/lib/recording";
import { ensureSchema } from "@/lib/schema";
import { findChannel, isServerMember } from "@/lib/servers";
import { bindings } from "@/lib/storage";
import { featureFlags } from "@/lib/features";
import type { RecordingScene, RecordingState } from "@/lib/protocol";
import { normalizeEdit } from "@/lib/recording-timeline";

export const dynamic = "force-dynamic";

function error(message: string, status: number): Response {
  return Response.json({ error: message }, { status });
}

/** The D&D recorder is a per-host feature; return 404 while it is off. */
function recorderDisabled(): Response {
  return error("Session recording is disabled on this Hoffle.", 404);
}

async function publish(db: D1Database, row: RecordingRow): Promise<RecordingState> {
  const state = await recordingState(db, row);
  await publishRecordingState(row.channel_id, state);
  return state;
}

async function canRecordServer(
  db: D1Database,
  userId: string,
  serverId: string,
): Promise<boolean> {
  if (await can(db, userId, serverId, Permission.RECORD_SESSIONS)) return true;
  return hasConfiguredGmRole(db, userId, serverId);
}

async function controllerAllowed(
  db: D1Database,
  userId: string,
  row: RecordingRow,
): Promise<boolean> {
  return canRecordServer(db, userId, row.server_id);
}

/** Active state for a room, or a completed-session summary by id. */
export async function GET(request: Request) {
  if (!featureFlags(bindings()).recordSessions) return recorderDisabled();
  const db = bindings().DB;
  if (!db) return error("Recording metadata storage is not connected.", 503);
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const url = new URL(request.url);
  const sessionId = url.searchParams.get("sessionId")?.slice(0, 64);
  const channelId = url.searchParams.get("channelId")?.slice(0, 64);
  const row = sessionId
    ? await findRecording(db, sessionId)
    : channelId
      ? await activeRecording(db, channelId)
      : null;
  if (!row) return Response.json({ recording: null });
  if (!(await isServerMember(db, row.server_id, user.id))) {
    return error("That recording does not belong to one of your servers.", 403);
  }

  const state = await recordingState(db, row);
  if (!sessionId) {
    return Response.json({
      recording: state,
      canControl: await controllerAllowed(db, user.id, row),
    });
  }
  const [events, outputs, diagnostics] = await Promise.all([
    db
      .prepare(
        `SELECT id, kind, actor_id AS actorId, at_ms AS atMs,
                payload_json AS payload, automatic, created_at AS createdAt
           FROM recording_events WHERE session_id = ?
          ORDER BY at_ms, created_at`,
      )
      .bind(row.id)
      .all(),
    db
      .prepare(
        `SELECT id, kind, filename, content_type AS contentType, bytes,
                checksum, completed_at AS completedAt
           FROM recording_outputs WHERE session_id = ? ORDER BY completed_at`,
      )
      .bind(row.id)
      .all(),
    db
      .prepare(
        `SELECT level, code, message, created_at AS createdAt
           FROM recorder_diagnostics WHERE session_id = ?
          ORDER BY created_at`,
      )
      .bind(row.id)
      .all(),
  ]);
  return Response.json({
    recording: state,
    events: (events.results || []).map((entry: Record<string, unknown>) => ({
      ...entry,
      automatic: Boolean(entry.automatic),
      payload: JSON.parse(String(entry.payload || "{}")),
    })),
    outputs: outputs.results || [],
    diagnostics: diagnostics.results || [],
    canControl: await controllerAllowed(db, user.id, row),
  });
}

export async function POST(request: Request) {
  if (!featureFlags(bindings()).recordSessions) return recorderDisabled();
  const db = bindings().DB;
  if (!db) return error("Recording metadata storage is not connected.", 503);
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const body = (await request.json().catch(() => ({}))) as {
    action?: string;
    sessionId?: string;
    channelId?: string;
    title?: string;
    campaign?: string;
    episodeNumber?: number;
    resolution?: string;
    frameRate?: number;
    theme?: string;
    separateAudio?: boolean;
    retentionDays?: number;
    automaticDirection?: boolean;
    participantIds?: string[];
    decision?: string;
    scene?: RecordingScene;
    name?: string;
    kind?: "chapter" | "highlight";
    lockedSpeakerId?: string | null;
    eventId?: string;
    atMs?: number;
    edit?: unknown;
    outputs?: Array<Record<string, unknown>>;
    filename?: string;
    token?: string;
  };

  if (body.action === "setup") {
    const channelId = body.channelId?.slice(0, 64) || "";
    const channel = await findChannel(db, channelId);
    if (!channel || channel.kind !== "voice") return error("Choose a voice room.", 400);
    if (!(await canRecordServer(db, user.id, channel.server_id))) {
      return error("You do not have permission to record sessions here.", 403);
    }
    if (await activeRecording(db, channelId)) {
      return error("This room already has an active recording session.", 409);
    }

    const live = await hubState();
    const people = (live?.voice[channelId] || []).filter(
      (participant) => !participant.bot && !participant.recorder,
    );
    const requested = new Set((body.participantIds || []).slice(0, 32));
    const selected = people.filter(
      (participant) => !requested.size || requested.has(participant.id),
    );
    if (!selected.length) {
      return error("Select at least one participant who is currently in the room.", 400);
    }
    const id = crypto.randomUUID();
    const now = new Date().toISOString();
    const title = body.title?.trim().slice(0, 120);
    if (!title) return error("Give the session a title.", 400);
    const resolution = body.resolution === "1280x720" ? "1280x720" : "1920x1080";
    const frameRate = body.frameRate === 60 ? 60 : 30;
    const theme = ["parchment", "minimal", "arcane", "noir"].includes(
      body.theme || "",
    )
      ? body.theme!
      : "tavern";
    const episode = Number.isInteger(body.episodeNumber)
      ? Math.max(0, Math.min(9999, Number(body.episodeNumber)))
      : null;
    const campaignName = body.campaign?.trim().slice(0, 120) || null;
    const campaignStorageName = campaignName || `Session · ${title}`;
    const existingCampaign = await db
      .prepare(
        "SELECT id FROM dnd_campaigns WHERE server_id = ? AND lower(name) = lower(?) LIMIT 1",
      )
      .bind(channel.server_id, campaignStorageName)
      .first<{ id: string }>();
    const campaignId = existingCampaign?.id || crypto.randomUUID();
    if (!existingCampaign) {
      await db
        .prepare(
          `INSERT INTO dnd_campaigns
             (id, server_id, name, created_by, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?)`,
        )
        .bind(
          campaignId,
          channel.server_id,
          campaignStorageName,
          user.id,
          now,
          now,
        )
        .run();
    }

    await db.batch([
      db
        .prepare(
          `INSERT INTO recording_sessions
             (id, server_id, channel_id, controller_id, title, campaign_id, campaign_name,
              episode_number, resolution, frame_rate, theme, separate_audio, retention_days,
              automatic_direction, scene, status, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'party',
                   'awaiting-consent', ?, ?)`,
        )
        .bind(
          id,
          channel.server_id,
          channelId,
          user.id,
          title,
          campaignId,
          campaignName,
          episode,
          resolution,
          frameRate,
          theme,
          body.separateAudio ? 1 : 0,
          Math.max(1, Math.min(3650, Number(body.retentionDays) || 90)),
          body.automaticDirection === false ? 0 : 1,
          now,
          now,
        ),
      // Only someone who may record here (a GM) gets this far, so the room is
      // in from the start: nobody is asked one by one. The banner shows the
      // recording to everyone, and anyone can still leave it (decline/withdraw).
      ...selected.map((participant) =>
        db
          .prepare(
            `INSERT INTO recording_participants
               (session_id, user_id, display_name, required, decision, decided_at)
             VALUES (?, ?, ?, 1, 'accepted', ?)`,
          )
          .bind(id, participant.id, participant.displayName, now),
      ),
    ]);
    const row = (await findRecording(db, id))!;
    await appendRecordingEvent(db, row, "setup", user.id, {
      participantCount: selected.length,
      consent: "started-by-gm",
      resolution,
      frameRate,
      theme,
    });
    return Response.json({ recording: await publish(db, row), canControl: true }, { status: 201 });
  }

  const sessionId = body.sessionId?.slice(0, 64) || "";
  let row = await findRecording(db, sessionId);
  if (!row) return error("That recording session no longer exists.", 404);

  if (body.action === "consent") {
    const decision =
      body.decision === "accepted" || body.decision === "declined"
        ? body.decision
        : body.decision === "withdrawn"
          ? "withdrawn"
          : null;
    if (!decision) return error("Choose accept, decline, or withdraw.", 400);
    const participant = await db
      .prepare(
        "SELECT user_id FROM recording_participants WHERE session_id = ? AND user_id = ?",
      )
      .bind(row.id, user.id)
      .first();
    const now = new Date().toISOString();
    if (participant) {
      await db
        .prepare(
          `UPDATE recording_participants
              SET decision = ?, decided_at = ?
            WHERE session_id = ? AND user_id = ?`,
        )
        .bind(decision, now, row.id, user.id)
        .run();
    } else {
      // Someone who joined the room after setup is recorded too (the capture
      // takes everyone in the room but those who opted out); let them opt out.
      const live = await hubState();
      const here = (live?.voice[row.channel_id] || []).find(
        (person) => person.id === user.id && !person.bot && !person.recorder,
      );
      if (!here) return error("Join the recorded room first.", 403);
      await db
        .prepare(
          `INSERT INTO recording_participants
             (session_id, user_id, display_name, required, decision, decided_at)
           VALUES (?, ?, ?, 0, ?, ?)`,
        )
        .bind(row.id, user.id, here.displayName, decision, now)
        .run();
    }
    await appendRecordingEvent(db, row, `consent.${decision}`, user.id);

    // Leaving is fail-closed: stop writing immediately, but keep voice live.
    // The director resumes without them (the capture skips anyone who left).
    if (
      (decision === "withdrawn" || decision === "declined") &&
      (row.status === "recording" || row.status === "countdown")
    ) {
      const accumulated = elapsedMs(row);
      await db
        .prepare(
          `UPDATE recording_sessions
              SET status = 'paused', paused_at = ?, active_since_at = NULL,
                  accumulated_ms = ?, updated_at = ?
            WHERE id = ?`,
        )
        .bind(now, accumulated, now, row.id)
        .run();
      row = (await findRecording(db, row.id))!;
      const state = await recordingState(db, row);
      await notifyRecorder("pause", state);
    }
    return Response.json({ recording: await publish(db, row) });
  }

  if (!(await controllerAllowed(db, user.id, row))) {
    return error("You do not have permission to direct this recording.", 403);
  }
  const now = new Date().toISOString();

  if (body.action === "event-update" || body.action === "event-delete") {
    const eventId = body.eventId?.slice(0, 64) || "";
    const event = await db
      .prepare(
        `SELECT id, kind, payload_json, at_ms
           FROM recording_events WHERE id = ? AND session_id = ?`,
      )
      .bind(eventId, row.id)
      .first<{
        id: string;
        kind: string;
        payload_json: string;
        at_ms: number;
      }>();
    if (!event) return error("Timeline event not found.", 404);
    if (body.action === "event-delete") {
      await db
        .prepare(
          "DELETE FROM recording_events WHERE id = ? AND session_id = ?",
        )
        .bind(event.id, row.id)
        .run();
      await appendRecordingEvent(db, row, "timeline.delete", user.id, {
        eventId: event.id,
        kind: event.kind,
      });
      return Response.json({ ok: true });
    }
    let payload: Record<string, unknown> = {};
    try {
      payload = JSON.parse(event.payload_json || "{}") as Record<string, unknown>;
    } catch {
      payload = {};
    }
    if (body.name?.trim()) payload.name = body.name.trim().slice(0, 100);
    const atMs = Number.isFinite(body.atMs)
      ? Math.max(0, Math.min(elapsedMs(row), Math.floor(Number(body.atMs))))
      : event.at_ms;
    await db
      .prepare(
        `UPDATE recording_events
            SET at_ms = ?, payload_json = ?
          WHERE id = ? AND session_id = ?`,
      )
      .bind(atMs, JSON.stringify(payload).slice(0, 8_000), event.id, row.id)
      .run();
    await appendRecordingEvent(db, row, "timeline.edit", user.id, {
      eventId: event.id,
      atMs,
    });
    return Response.json({ ok: true });
  }

  // ── Remaking the video afterwards from the timeline ───────────────────────
  if (body.action === "edit-save") {
    if (row.status !== "completed") return error("Edit a recording once it is complete.", 409);
    // A day is the longest recording the editor takes; the service checks the rest.
    const edit = normalizeEdit(body.edit, 24 * 3_600_000);
    if (!edit) return error("That edit is not valid.", 400);
    const saved = await recorderPost(row.id, "edit", edit);
    if (!saved.ok) return error(saved.error, saved.status);
    await appendRecordingEvent(db, row, "edit.saved", user.id, { segments: edit.segments.length });
    return Response.json({ ok: true });
  }

  if (body.action === "render") {
    if (row.status !== "completed") return error("Render a recording once it is complete.", 409);
    const outputs = (Array.isArray(body.outputs) ? body.outputs : []).slice(0, 4).map((output) => ({
      name: String(output.name || "").toLowerCase().replace(/[^a-z0-9-]+/g, "-").slice(0, 48) || "episode",
      layout: output.layout === "vertical" ? "vertical" : "landscape",
      height: Number(output.height) || undefined,
      fps: Number(output.fps) || undefined,
      what: output.what === "highlights" || output.what === "range" ? output.what : "all",
      range: output.range && typeof output.range === "object" ? output.range : undefined,
      captions: output.captions === true,
    }));
    if (!outputs.length) return error("Choose something to render.", 400);
    const started = await recorderPost(row.id, "render", { outputs });
    if (!started.ok) return error(started.error, started.status);
    await appendRecordingEvent(db, row, "render.queued", user.id, { outputs: outputs.map((o) => o.name) });
    return Response.json(started.data);
  }

  // ── Sharing a video by link (/video/<token>) ─────────────────────────────
  if (body.action === "shares") {
    const shares = await db
      .prepare("SELECT token, filename, title, created_at AS createdAt FROM recording_shares WHERE session_id = ? AND revoked_at IS NULL ORDER BY created_at DESC")
      .bind(row.id)
      .all<{ token: string; filename: string; title: string; createdAt: string }>();
    return Response.json({ shares: shares.results || [] });
  }

  if (body.action === "share") {
    const filename = String(body.filename || "");
    if (!/^(render-[a-z0-9-]{1,48}|session)\.mp4$/.test(filename)) return error("Only a finished video can be shared.", 400);
    const output = await db
      .prepare("SELECT 1 AS ok FROM recording_outputs WHERE session_id = ? AND filename = ?")
      .bind(row.id, filename)
      .first();
    if (!output) return error("That video is not ready yet.", 404);
    const existing = await db
      .prepare("SELECT token FROM recording_shares WHERE session_id = ? AND filename = ? AND revoked_at IS NULL")
      .bind(row.id, filename)
      .first<{ token: string }>();
    const bytes = crypto.getRandomValues(new Uint8Array(18));
    const token = existing?.token || btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    if (!existing) {
      await db
        .prepare("INSERT INTO recording_shares (token, session_id, filename, title, created_by, created_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(token, row.id, filename, row.title, user.id, now)
        .run();
      await appendRecordingEvent(db, row, "share.created", user.id, { filename });
    }
    return Response.json({ token, path: `/hangout/video/${token}` });
  }

  if (body.action === "unshare") {
    await db
      .prepare("UPDATE recording_shares SET revoked_at = ? WHERE token = ? AND session_id = ? AND revoked_at IS NULL")
      .bind(now, String(body.token || ""), row.id)
      .run();
    await appendRecordingEvent(db, row, "share.revoked", user.id, {});
    return Response.json({ ok: true });
  }

  if (body.action === "delete") {
    if (!["completed", "failed", "cancelled"].includes(row.status)) {
      return error("Stop and finalize the recording before deleting its media.", 409);
    }
    const recorder = await notifyRecorder("delete", await recordingState(db, row));
    if (!recorder.ok) return error(recorder.error, 503);
    await db.batch([
      db
        .prepare(
          "UPDATE recording_sessions SET deleted_at = ?, updated_at = ? WHERE id = ?",
        )
        .bind(now, now, row.id),
      db
        .prepare("DELETE FROM recording_outputs WHERE session_id = ?")
        .bind(row.id),
    ]);
    await appendRecordingEvent(db, row, "media.deleted", user.id);
    return Response.json({ ok: true });
  }

  if (body.action === "start" || body.action === "resume") {
    const expected = body.action === "start" ? "awaiting-consent" : "paused";
    if (row.status !== expected) {
      return error(`The session cannot ${body.action} from ${row.status}.`, 409);
    }
    const missing = await db
      .prepare(
        `SELECT COUNT(*) AS count FROM recording_participants
          WHERE session_id = ? AND required = 1 AND decision = 'pending'`,
      )
      .bind(row.id)
      .first<{ count: number }>();
    if (missing?.count) {
      return error("Every required participant must consent before recording.", 409);
    }
    const before = await recordingState(db, row);
    const recorder = await notifyRecorder(body.action, before);
    if (!recorder.ok) return error(recorder.error, 503);
    await db
      .prepare(
        `UPDATE recording_sessions
            SET status = 'countdown', started_at = COALESCE(started_at, ?),
                active_since_at = ?, paused_at = NULL, error = NULL, updated_at = ?
          WHERE id = ?`,
      )
      .bind(now, now, now, row.id)
      .run();
    row = (await findRecording(db, row.id))!;
    await appendRecordingEvent(db, row, body.action, user.id);
    return Response.json({ recording: await publish(db, row) });
  }

  if (body.action === "pause") {
    if (row.status !== "recording" && row.status !== "countdown") {
      return error(`The session cannot pause from ${row.status}.`, 409);
    }
    const accumulated = elapsedMs(row);
    const current = await recordingState(db, row);
    const recorder = await notifyRecorder("pause", current);
    if (!recorder.ok) return error(recorder.error, 503);
    await db
      .prepare(
        `UPDATE recording_sessions
            SET status = 'paused', paused_at = ?, active_since_at = NULL,
                accumulated_ms = ?, updated_at = ?
          WHERE id = ?`,
      )
      .bind(now, accumulated, now, row.id)
      .run();
    row = (await findRecording(db, row.id))!;
    await appendRecordingEvent(db, row, "pause", user.id);
    return Response.json({ recording: await publish(db, row) });
  }

  if (body.action === "stop") {
    if (!["awaiting-consent", "countdown", "recording", "paused"].includes(row.status)) {
      return error(`The session cannot stop from ${row.status}.`, 409);
    }
    const accumulated = elapsedMs(row);
    if (row.status !== "awaiting-consent") {
      const recorder = await notifyRecorder("stop", await recordingState(db, row));
      if (!recorder.ok) return error(recorder.error, 503);
    }
    const next = row.status === "awaiting-consent" ? "cancelled" : "finalizing";
    await db
      .prepare(
        `UPDATE recording_sessions
            SET status = ?, stopped_at = ?, active_since_at = NULL,
                accumulated_ms = ?, updated_at = ?
          WHERE id = ?`,
      )
      .bind(next, now, accumulated, now, row.id)
      .run();
    row = (await findRecording(db, row.id))!;
    await appendRecordingEvent(db, row, next === "cancelled" ? "cancel" : "stop", user.id);
    const state = await publish(db, row);
    if (next === "cancelled") await publishRecordingState(row.channel_id, null);
    return Response.json({ recording: state });
  }

  if (body.action === "scene") {
    if (!["countdown", "recording", "paused"].includes(row.status)) {
      return error("Scenes can only change during an active session.", 409);
    }
    const scene = safeScene(body.scene);
    await db
      .prepare(
        "UPDATE recording_sessions SET scene = ?, updated_at = ? WHERE id = ?",
      )
      .bind(scene, now, row.id)
      .run();
    row = (await findRecording(db, row.id))!;
    await appendRecordingEvent(db, row, "scene", user.id, { scene });
    const state = await publish(db, row);
    await publishMessageEvent(row.channel_id, {
      t: "recording-scene",
      sessionId: row.id,
      scene,
      automatic: false,
    });
    void notifyRecorder("scene", state);
    return Response.json({ recording: state });
  }

  if (body.action === "marker") {
    if (!["recording", "paused"].includes(row.status)) {
      return error("Markers require a started session.", 409);
    }
    const kind = body.kind === "highlight" ? "highlight" : "chapter";
    const name = body.name?.trim().slice(0, 100) || (kind === "highlight" ? "Highlight" : "Chapter");
    const marker = {
      id: crypto.randomUUID(),
      kind,
      name,
      atMs: elapsedMs(row),
    };
    await appendRecordingEvent(db, row, "marker", user.id, marker);
    await publishMessageEvent(row.channel_id, {
      t: "recording-marker",
      sessionId: row.id,
      marker,
    });
    return Response.json({ recording: await publish(db, row), marker });
  }

  if (body.action === "direction") {
    const automatic =
      typeof body.automaticDirection === "boolean"
        ? body.automaticDirection
        : Boolean(row.automatic_direction);
    const lockedSpeakerId = body.lockedSpeakerId?.slice(0, 64) || null;
    await db
      .prepare(
        `UPDATE recording_sessions
            SET automatic_direction = ?, locked_speaker_id = ?, updated_at = ?
          WHERE id = ?`,
      )
      .bind(automatic ? 1 : 0, lockedSpeakerId, now, row.id)
      .run();
    row = (await findRecording(db, row.id))!;
    await appendRecordingEvent(db, row, "direction", user.id, {
      automatic,
      lockedSpeakerId,
    });
    const state = await publish(db, row);
    void notifyRecorder("direction", state);
    return Response.json({ recording: state });
  }

  return error("Unknown recording action.", 400);
}
