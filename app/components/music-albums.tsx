"use client";

import { useState } from "react";
import { Disc3, ListPlus, Play } from "lucide-react";
import { proxiedImage } from "@/app/lib/image-proxy";
import type { AlbumResult } from "@/lib/albums";
import { tNow } from "../lib/i18n-context";

/**
 * Albums found by name, above the songs in the player's search. "Add album"
 * queues every song at once in album order (one `/album` command); "Next"
 * puts the whole album right after the current song, still in order.
 */
export function AlbumResults({
  albums,
  inRoom,
  playing,
  run,
}: {
  albums: AlbumResult[];
  inRoom: boolean;
  /** Something is on, so "next" means after it. */
  playing: boolean;
  run: (command: string, announce?: boolean) => Promise<boolean>;
}) {
  const [added, setAdded] = useState<Record<string, "next" | "queue">>({});
  const [busy, setBusy] = useState<string | null>(null);

  const add = async (album: AlbumResult, how: "next" | "queue") => {
    if (busy) return;
    setBusy(album.url);
    try {
      if (await run(`/${how === "next" ? "albumnext" : "album"} ${album.url}`, true)) {
        setAdded((old) => ({ ...old, [album.url]: how }));
      }
    } finally {
      setBusy(null);
    }
  };

  if (!albums.length) return null;
  return (
    <section className="mp-albums" aria-label={tNow("music.player.albums")}>
      <h3 className="mp-subhead">{tNow("music.player.albums")}</h3>
      <ol className="mp-list">
        {albums.map((album) => {
          const details = [
            album.year ? String(album.year) : "",
            album.tracks ? tNow("music.player.albumSongs", { count: album.tracks }) : "",
          ].filter(Boolean).join(" · ");
          return (
            <li key={album.url} className="mp-row">
              <div className="mp-row-main static">
                {album.cover ? (
                  <img className="mp-thumb mp-album-cover" src={proxiedImage(album.cover)} alt="" loading="lazy" />
                ) : (
                  <span className="mp-thumb mp-album-cover empty" aria-hidden="true">
                    <Disc3 size={18} />
                  </span>
                )}
                <span className="mp-row-text">
                  <strong>{album.title}</strong>
                  <small>{[album.artist, details].filter(Boolean).join(" · ")}</small>
                </span>
              </div>
              {added[album.url] ? (
                <span className="mp-added">
                  {added[album.url] === "next" ? tNow("music.player.albumPlaysNext") : tNow("music.player.albumAdded")}
                </span>
              ) : (
                <span className="mp-row-actions">
                  <button
                    type="button"
                    className="mp-button small"
                    disabled={!inRoom || busy !== null}
                    onClick={() => void add(album, "queue")}
                    title={tNow("music.player.addAlbumTitle")}
                    aria-label={tNow("music.player.addAlbumAria", { title: album.title })}
                  >
                    <ListPlus size={14} /> {tNow("music.player.addAlbum")}
                  </button>
                  {playing && (
                    <button
                      type="button"
                      className="mp-icon-btn small"
                      disabled={!inRoom || busy !== null}
                      onClick={() => void add(album, "next")}
                      aria-label={tNow("music.player.albumNextAria", { title: album.title })}
                      title={tNow("music.player.albumNextTitle")}
                    >
                      <Play size={16} />
                    </button>
                  )}
                </span>
              )}
            </li>
          );
        })}
      </ol>
    </section>
  );
}
