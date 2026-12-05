"use client";

import { useEffect, useState } from "react";
import { Globe } from "lucide-react";
import type { RemoteServer } from "@/lib/federation-join";
import { apiFetch } from "../../lib/client";
import { useI18n } from "../../lib/i18n-context";

/**
 * Servers on other Hoffles you joined with this account (docs/federation.md,
 * phase 2). Each opens in its own Hoffle; a small globe marks them apart from
 * the servers that live here. Right-click takes one off the rail.
 */
export function RemoteServersRail() {
  const { t } = useI18n();
  const [servers, setServers] = useState<RemoteServer[]>([]);

  useEffect(() => {
    apiFetch<{ servers: RemoteServer[] }>("/api/federation/remote-servers")
      .then((found) => setServers(found.servers))
      .catch(() => setServers([]));
  }, []);

  if (!servers.length) return null;
  return (
    <>
      {servers.map((server) => {
        const label = t("federation.rail.title", { server: server.name, host: server.instance });
        const initials =
          server.name
            .split(/\s+/)
            .map((w) => w[0])
            .join("")
            .slice(0, 2)
            .toUpperCase() || "SV";
        return (
          <div key={`${server.instance}/${server.serverId}`} className="rail-item">
            <a
              className="space-mark remote-space"
              style={{ textDecoration: "none", color: "inherit" }}
              href={server.url}
              aria-label={label}
              title={label}
              onContextMenu={(event) => {
                event.preventDefault();
                if (!window.confirm(t("federation.rail.forget", { server: server.name }))) return;
                void apiFetch(`/api/federation/remote-servers?${new URLSearchParams({ instance: server.instance, server: server.serverId })}`, { method: "DELETE" }).then(() =>
                  setServers((all) => all.filter((s) => s !== server)),
                );
              }}
            >
              {server.iconUrl ? (
                <img src={server.iconUrl} alt="" style={{ width: "100%", height: "100%", borderRadius: "14px", objectFit: "cover" }} />
              ) : (
                initials
              )}
              <span className="rail-voice-badge" aria-hidden>
                <Globe size={11} />
              </span>
            </a>
          </div>
        );
      })}
    </>
  );
}
