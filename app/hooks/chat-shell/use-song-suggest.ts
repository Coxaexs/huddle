import { useEffect, useMemo, useState } from "react";
import { apiFetch } from "../../lib/client";

/**
 * Discord-style autocomplete for `/play` and `/playnext`: while you type a song
 * name, up to 10 songs the music bot already has (downloaded or with saved
 * lyrics) are listed above the composer. Picking one fills in its exact name,
 * which the bot plays straight from disk.
 */
export function useSongSuggest(
  draft: string,
  enabled: boolean,
  setDraft: (value: string) => void,
  focus: () => void,
) {
  const match = enabled && !draft.includes("\n") ? /^\/(play|playnext)\s+(.*)$/i.exec(draft) : null;
  const command = match ? match[1].toLowerCase() : null;
  const query = match ? match[2].trim() : "";
  // Links go straight to the bot; nothing on disk to suggest.
  const searchable = query.length >= 2 && !/^https?:|^spotify:/i.test(query);

  const [found, setFound] = useState<string[]>([]);
  const [index, setIndex] = useState(0);
  const [dismissed, setDismissed] = useState<string | null>(null);

  useEffect(() => {
    if (!searchable) return;
    let cancelled = false;
    const timer = setTimeout(() => {
      apiFetch<{ songs?: string[] }>(`/api/music/suggest?${new URLSearchParams({ q: query })}`)
        .then((data) => {
          if (cancelled) return;
          setFound(Array.isArray(data?.songs) ? data.songs : []);
          setIndex(0);
        })
        .catch(() => undefined);
    }, 180);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [searchable, query]);

  // Older answers stay up while typing on, but only the ones that still match.
  const songs = useMemo(() => {
    if (!searchable) return [];
    const needle = query.toLowerCase();
    return found.filter((name) => name.toLowerCase().includes(needle));
  }, [found, searchable, query]);

  const picked = songs.some((name) => name.toLowerCase() === query.toLowerCase());
  const active = Boolean(command) && songs.length > 0 && !picked && dismissed !== query;
  const highlighted = songs.length ? index % songs.length : 0;

  function pick(name: string | undefined) {
    if (!name || !command) return;
    setDraft(`/${command} ${name}`);
    focus();
  }

  return {
    active,
    songs,
    highlighted,
    setHighlighted: setIndex,
    pick,
    next: () => setIndex((highlighted + 1) % Math.max(songs.length, 1)),
    previous: () => setIndex((highlighted - 1 + songs.length) % Math.max(songs.length, 1)),
    pickHighlighted: () => pick(songs[highlighted]),
    dismiss: () => setDismissed(query),
  };
}

export type SongSuggest = ReturnType<typeof useSongSuggest>;
