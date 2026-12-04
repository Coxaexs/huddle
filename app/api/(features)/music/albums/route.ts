import { searchAlbums } from "@/lib/albums";
import { currentUser, unauthorized } from "@/lib/auth";

export const dynamic = "force-dynamic";

/** Albums matching a name, for the full-screen player's search; "Add album" runs /album. */
export async function GET(request: Request) {
  const user = await currentUser(request);
  if (!user) return unauthorized();
  const query = (new URL(request.url).searchParams.get("q") || "").trim().slice(0, 200);
  if (!query) return Response.json({ results: [] });
  try {
    return Response.json({ results: await searchAlbums(query) });
  } catch (error) {
    return Response.json(
      { error: error instanceof Error ? error.message : "Album search failed." },
      { status: 502 },
    );
  }
}
