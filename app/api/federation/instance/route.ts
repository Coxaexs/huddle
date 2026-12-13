import { instanceDocument } from "@/lib/federation";
import { hostOf } from "@/lib/federation-join";
import { appBaseUrl } from "@/lib/oauth";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/**
 * This instance's federation document: who it is, where its app lives and the
 * public key it signs with (lib/federation.ts, docs/federation.md). Served at
 * /.well-known/hoffle too (worker/index.ts). A 404 while federation is off,
 * so an instance that never opted in advertises nothing.
 */
export async function GET(request: Request) {
  const db = bindings().DB;
  if (!db) return new Response("Not found", { status: 404 });
  await ensureSchema(db);
  const appUrl = appBaseUrl(request);
  const host = hostOf(appUrl) ?? new URL(appUrl).host;
  const doc = await instanceDocument(db, host, host, appUrl);
  if (!doc) return new Response("Not found", { status: 404, headers: { "cache-control": "no-store" } });
  return Response.json(doc, {
    headers: { "cache-control": "public, max-age=300", "access-control-allow-origin": "*" },
  });
}
