"use client";

import { Sparkles, X } from "lucide-react";
import type { TableArea } from "@/lib/lounge-shared";
import { useI18n } from "../lib/i18n-context";

/**
 * The spells standing on the table: whose they are, whether they go by
 * themselves, who is in them. The caster and the game master take them off;
 * the game master can clear the lot (old ones left from another night too).
 */
export function TableAreaList({ areas, hits, isGm, myUserId, onRemove, onClear }: {
  areas: TableArea[];
  hits: Map<string, string[]>;
  isGm: boolean;
  myUserId: string | null;
  onRemove: (id: string) => void;
  onClear: () => void;
}) {
  const { t } = useI18n();
  if (!areas.length) return null;
  return (
    <section className="lr-held lr-areas" aria-label={t("tableAreas.title")}>
      <div className="lr-hero-head">
        <Sparkles size={13} />
        <strong>{t("tableAreas.title")}</strong>
        {isGm && areas.length > 1 && (
          <button type="button" onClick={onClear}>{t("tableAreas.clearAll")}</button>
        )}
      </div>
      <ul>
        {[...areas].sort((a, b) => a.at - b.at).map((area) => {
          const caught = hits.get(area.id) ?? [];
          const detail = [
            area.ownerName,
            area.fleeting ? t("tableAreas.instant") : t("tableAreas.lasting"),
            caught.length ? t("tableAreas.caught", { names: caught.join(", ") }) : "",
          ].filter(Boolean).join(" · ");
          return (
            <li key={area.id}>
              <i style={{ background: area.colour }} />
              <span>
                <b>{area.spell}</b>
                <small title={detail}>{detail}</small>
              </span>
              {(isGm || area.owner === myUserId) && (
                <button type="button" onClick={() => onRemove(area.id)} title={t("tableAreas.remove", { spell: area.spell })} aria-label={t("tableAreas.remove", { spell: area.spell })}>
                  <X size={12} />
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
