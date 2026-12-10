import { currentUser, unauthorized } from "@/lib/auth";
import { songSuggestions } from "@/lib/musicbot";

export const dynamic = "force-dynamic";

/** Songs the bot already has that match what is typed after /play, like Discord's autocomplete. */
export async function GET(request: Request) {
  const user = await currentUser(request);
  if (!user) return unauthorized();
  const query = (new URL(request.url).searchParams.get("q") || "").trim().slice(0, 100);
  if (query.length < 2) return Response.json({ songs: [] });
  try {
    return Response.json({ songs: await songSuggestions(query) });
  } catch {
    // Only a nicety: a slow or missing bot just means no list.
    return Response.json({ songs: [] });
  }
}
