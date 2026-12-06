import { getFederationSettings } from "@/lib/federation";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/** For the sign-in screen: does this Hoffle let people sign in with an account from another one? */
export async function GET() {
  const db = bindings().DB;
  if (!db) return Response.json({ enabled: false });
  await ensureSchema(db);
  const settings = await getFederationSettings(db);
  return Response.json({ enabled: settings.mode !== "off" }, { headers: { "cache-control": "no-store" } });
}
