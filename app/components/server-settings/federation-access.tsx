"use client";

import { useEffect, useState } from "react";
import { Network } from "lucide-react";
import type { PublicServer } from "@/lib/servers";
import { apiFetch } from "../../lib/client";
import { useI18n } from "../../lib/i18n-context";

/**
 * Server Settings → Access: "Let people from other Hoffles join". Only shown
 * when this instance federates at all (an instance admin turns that on).
 */
export function FederationAccess({ server, canManageServer, setNotice }: { server: PublicServer; canManageServer: boolean; setNotice: (msg: string) => void }) {
  const { t } = useI18n();
  const [state, setState] = useState<{ instanceMode: string; allowRemote: boolean } | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!canManageServer) return;
    apiFetch<{ instanceMode: string; allowRemote: boolean }>(`/api/servers/${encodeURIComponent(server.id)}/federation`)
      .then(setState)
      .catch(() => setState(null));
  }, [server.id, canManageServer]);

  if (!state || state.instanceMode === "off") return null;

  return (
    <div className="mt-6 p-4 rounded-xl bg-white/5 border border-white/10">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h3 className="text-sm font-semibold flex items-center gap-2">
            <Network size={16} className={state.allowRemote ? "text-violet-400" : "opacity-60"} />
            {t("federation.server.title")}
          </h3>
          <p className="text-xs opacity-75 mt-1">{t("federation.server.desc")}</p>
        </div>
        <input
          type="checkbox"
          checked={state.allowRemote}
          disabled={saving}
          aria-label={t("federation.server.title")}
          onChange={async (e) => {
            const next = e.target.checked;
            setSaving(true);
            setState({ ...state, allowRemote: next });
            try {
              await apiFetch(`/api/servers/${encodeURIComponent(server.id)}/federation`, { method: "PUT", body: JSON.stringify({ allowRemote: next }) });
              setNotice(next ? t("federation.server.on") : t("federation.server.off"));
            } catch (err) {
              setState({ ...state, allowRemote: !next });
              setNotice(err instanceof Error ? err.message : t("federation.server.error"));
            } finally {
              setSaving(false);
            }
          }}
        />
      </div>
    </div>
  );
}
