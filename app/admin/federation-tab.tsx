"use client";

import { useEffect, useState } from "react";
import { Loader2 } from "lucide-react";
import type { FederationMode, FederationSettings } from "@/lib/federation";
import { apiFetch } from "../lib/client";

const MODES: Array<{ id: FederationMode; label: string; help: string }> = [
  { id: "off", label: "Off", help: "Nothing federates. People from other Hoffles can't join, and yours can't use their account elsewhere." },
  { id: "allowlist", label: "Only these Hoffles", help: "Only the instances listed below, both ways. Good for a few friends' servers." },
  { id: "open", label: "Any Hoffle", help: "Any Hoffle may, except the blocked ones. Each server still decides for itself." },
];

const lines = (text: string) =>
  text
    .split(/[\s,]+/)
    .map((s) => s.trim())
    .filter(Boolean);

/**
 * Federation (docs/federation.md): whether people from other Hoffles may join
 * servers here with their own account, and whether people here may do the
 * same elsewhere. Each server also has its own switch (Server Settings → Access).
 */
export function FederationTab() {
  const [settings, setSettings] = useState<FederationSettings | null>(null);
  const [host, setHost] = useState("");
  const [allow, setAllow] = useState("");
  const [block, setBlock] = useState("");
  const [status, setStatus] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    apiFetch<{ settings: FederationSettings; host: string | null }>("/api/federation/settings")
      .then((found) => {
        setSettings(found.settings);
        setHost(found.host || "");
        setAllow(found.settings.allow.join("\n"));
        setBlock(found.settings.block.join("\n"));
      })
      .catch((cause) => setStatus(cause instanceof Error ? cause.message : "Couldn't load federation settings."));
  }, []);

  async function save(mode: FederationMode) {
    setSaving(true);
    setStatus("");
    try {
      const saved = await apiFetch<{ settings: FederationSettings }>("/api/federation/settings", {
        method: "PUT",
        body: JSON.stringify({ settings: { mode, allow: lines(allow), block: lines(block) } }),
      });
      setSettings(saved.settings);
      setAllow(saved.settings.allow.join("\n"));
      setBlock(saved.settings.block.join("\n"));
      setStatus("Saved.");
    } catch (cause) {
      setStatus(cause instanceof Error ? cause.message : "Couldn't save.");
    } finally {
      setSaving(false);
    }
  }

  if (!settings) {
    return status ? (
      <p className="admin-error">{status}</p>
    ) : (
      <div className="portal-loading">
        <Loader2 size={24} className="animate-spin" /> Loading…
      </div>
    );
  }

  return (
    <section className="portal-card admin-section">
      <p className="admin-muted">
        Let people with an account on another Hoffle join servers here without making a second account. They show up as{" "}
        <code>name@their-hoffle</code>, and everything about the server still lives here. Your own people can do the same on the
        Hoffles you allow. This Hoffle is <strong>{host || "?"}</strong>.
      </p>
      <ul className="admin-features">
        {MODES.map((mode) => (
          <li key={mode.id}>
            <span>
              <strong>{mode.label}</strong> <span className="admin-muted">{mode.help}</span>
            </span>
            <button
              type="button"
              role="radio"
              aria-checked={settings.mode === mode.id}
              aria-label={mode.label}
              className={`admin-switch ${settings.mode === mode.id ? "on" : ""}`}
              disabled={saving}
              onClick={() => void save(mode.id)}
            >
              <span />
            </button>
          </li>
        ))}
      </ul>
      <div className="admin-split">
        <label>
          <strong>Allowed Hoffles</strong> <span className="admin-muted">(one per line, used in “Only these Hoffles”)</span>
          <textarea className="admin-input" rows={5} value={allow} onChange={(e) => setAllow(e.target.value)} placeholder={"hoffle.mycrew.net\nchat.friends.example"} />
        </label>
        <label>
          <strong>Blocked Hoffles</strong> <span className="admin-muted">(never, whatever the mode)</span>
          <textarea className="admin-input" rows={5} value={block} onChange={(e) => setBlock(e.target.value)} />
        </label>
      </div>
      <div className="admin-actions">
        <button className="portal-btn primary" type="button" disabled={saving} onClick={() => void save(settings.mode)}>
          Save lists
        </button>
        {status && <span className="admin-muted">{status}</span>}
      </div>
    </section>
  );
}
