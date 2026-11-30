import { authenticateServerBot } from "@/lib/bot-auth";

export const dynamic = "force-dynamic";

// GET /api/v1/users/@me, the bot's own account. It sits behind a dynamic
// segment because the router reads a folder named `@me` as a parallel-route
// slot, not as a path, so that URL answered 404 live (found 2026-11-30 by
// scripts/smoke-live.mjs) while unit tests calling the handler passed.
export async function GET(
  request: Request,
  props: { params: Promise<{ userId: string }> },
) {
  const { userId } = await props.params;
  if (safeDecode(userId) !== "@me") {
    return Response.json({ error: "Not found" }, { status: 404 });
  }

  const bot = await authenticateServerBot(request);
  if (!bot) {
    return Response.json({ error: "Unauthorized" }, { status: 401 });
  }

  return Response.json({
    id: bot.id,
    username: bot.name,
    discriminator: "0000",
    avatar: bot.avatar,
    bot: true,
    system: bot.isMaster,
    server_id: bot.serverId,
    kind: bot.kind,
  });
}

function safeDecode(segment: string): string {
  try {
    return decodeURIComponent(segment);
  } catch {
    return segment;
  }
}
