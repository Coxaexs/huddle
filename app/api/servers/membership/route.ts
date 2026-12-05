import { isFederatedUser, serverAllowsRemote } from "@/lib/federation-join";
import { awardAndNotify } from "@/lib/achievements";
import { afterResponse } from "@/lib/after-response";
import { currentUser, unauthorized } from "@/lib/auth";
import { recordAudit } from "@/lib/audit";
import { handleMemberJoin, handleMemberLeave } from "@/lib/community-bot/welcome";
import { publishStructureChange } from "@/lib/hub-client";
import { ensureSchema } from "@/lib/schema";
import {
  addServerMember,
  isServerMember,
  listServers,
  removeServerMember,
} from "@/lib/servers";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

interface Body {
  action?: "join" | "leave";
  serverId?: string;
  /** For "join": the invite code to redeem. */
  code?: string;
}

/**
 * Join a server by redeeming a server invite, or leave one you belong to.
 * Membership is real now, so these are the two ends of it a member controls.
 */
export async function POST(request: Request) {
  const db = bindings().DB;
  if (!db) {
    return Response.json(
      { error: "Message storage is not connected." },
      { status: 503 },
    );
  }
  const user = await currentUser(request);
  if (!user) return unauthorized();
  await ensureSchema(db);

  const body = (await request.json().catch(() => ({}))) as Body;

  // ---- join by invite code ------------------------------------------------
  if (body.action === "join") {
    const code = body.code?.trim().toUpperCase().slice(0, 40);
    if (!code) {
      return Response.json({ error: "Enter an invite code." }, { status: 400 });
    }
    const invite = await db
      .prepare(
        "SELECT code, server_id, max_uses, uses, revoked, channel_id FROM invites WHERE code = ?",
      )
      .bind(code)
      .first<{
        code: string;
        server_id: string | null;
        max_uses: number;
        uses: number;
        revoked: number;
        channel_id: string | null;
      }>();
    if (
      !invite ||
      invite.revoked ||
      (invite.max_uses > 0 && invite.uses >= invite.max_uses)
    ) {
      return Response.json(
        { error: "That invite code is not valid any more." },
        { status: 400 },
      );
    }
    if (!invite.server_id) {
      return Response.json(
        { error: "That code is for joining Hoffle, not a server." },
        { status: 400 },
      );
    }
    const server = await db
      .prepare("SELECT * FROM servers WHERE id = ?")
      .bind(invite.server_id)
      .first<{ id: string; name: string; raid_mode?: number }>();
    if (!server) {
      return Response.json({ error: "That server is gone." }, { status: 404 });
    }
    if (server.raid_mode) {
      return Response.json(
        { error: "This server has Raid Lockdown enabled and is temporarily pausing new joins." },
        { status: 403 },
      );
    }
    if (await isServerMember(db, server.id, user.id)) {
      return Response.json({
        alreadyMember: true,
        serverId: server.id,
        channelId: invite.channel_id,
        servers: await listServers(db, user.id),
      });
    }
    // People from another Hoffle only get into servers that said yes to them.
    if (isFederatedUser(user) && !(await serverAllowsRemote(db, server.id))) {
      return Response.json(
        { error: "This server only takes accounts from this Hoffle." },
        { status: 403 },
      );
    }
    // A banned user cannot invite themselves back in.
    const banned = await db
      .prepare("SELECT user_id FROM bans WHERE server_id = ? AND user_id = ?")
      .bind(server.id, user.id)
      .first();
    if (banned) {
      return Response.json(
        { error: "You are banned from that server." },
        { status: 403 },
      );
    }

    // Claim a use atomically so parallel joins can't overspend a limited invite.
    const claimed = await db
      .prepare(
        `UPDATE invites SET uses = uses + 1
          WHERE code = ? AND revoked = 0 AND (max_uses <= 0 OR uses < max_uses)`,
      )
      .bind(code)
      .run();
    if (!claimed.meta.changes) {
      return Response.json(
        { error: "That invite code is not valid any more." },
        { status: 400 },
      );
    }
    await addServerMember(db, server.id, user.id, code);
    await recordAudit(db, {
      serverId: server.id,
      actor: user,
      action: "member.join",
      targetId: user.id,
      targetName: user.display_name,
      detail: `via invite ${code}`,
    });
    await publishStructureChange(server.id);
    await awardAndNotify(db, user.id, { sources: ["people"] });
    afterResponse(
      handleMemberJoin(db, server.id, {
        id: user.id,
        username: user.username,
        displayName: user.display_name,
      }).catch(() => {}),
    );
    return Response.json({
      serverId: server.id,
      channelId: invite.channel_id,
      servers: await listServers(db, user.id),
    });
  }

  // ---- leave --------------------------------------------------------------
  if (body.action === "leave") {
    const serverId = body.serverId?.slice(0, 64);
    if (!serverId) {
      return Response.json({ error: "Which server?" }, { status: 400 });
    }
    const server = await db
      .prepare("SELECT id, name, created_by FROM servers WHERE id = ?")
      .bind(serverId)
      .first<{ id: string; name: string; created_by: string | null }>();
    if (!server) {
      return Response.json({ error: "That server is gone." }, { status: 404 });
    }
    // The owner can't walk out on their own server — they delete it instead.
    if (server.created_by && server.created_by === user.id) {
      return Response.json(
        { error: "You own this server. Delete it instead of leaving." },
        { status: 400 },
      );
    }
    await removeServerMember(db, serverId, user.id);
    await recordAudit(db, {
      serverId,
      actor: user,
      action: "member.leave",
      targetId: user.id,
      targetName: user.display_name,
    });
    await publishStructureChange(serverId);
    afterResponse(
      handleMemberLeave(db, serverId, {
        id: user.id,
        username: user.username,
        displayName: user.display_name,
      }).catch(() => {}),
    );
    return Response.json({ servers: await listServers(db, user.id) });
  }

  return Response.json({ error: "Unknown action." }, { status: 400 });
}
