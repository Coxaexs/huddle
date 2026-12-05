import { instanceDocument, normalizeInstanceHost } from "@/lib/federation";
import { ensureSchema } from "@/lib/schema";
import { bindings } from "@/lib/storage";

export const dynamic = "force-dynamic";

/**
 * This instance's federation document: who it is and the public key it signs
 * with (lib/federation.ts, docs/federation.md). Served at /.well-known/hoffle
 * too (worker/index.ts). A 404 while federation is off, so an instance that
 * never opted in advertises nothing.
 */
export async function GET(request: Request) {
  const db = bindings().DB;
  if (!db) return new Response("Not found", { status: 404 });
  await ensureSchema(db);
  const url = new URL(request.url);
  const host = normalizeInstanceHost(request.headers.get("host") || url.host, { allowPort: true }) ?? url.host;
  const doc = await instanceDocument(db, host, host);
  if (!doc) return new Response("Not found", { status: 404, headers: { "cache-control": "no-store" } });
  return Response.json(doc, {
    headers: { "cache-control": "public, max-age=300", "access-control-allow-origin": "*" },
  });
}
