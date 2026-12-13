/**
 * Finding an album by name and queueing all of it, in album order.
 *
 * The music bot (webui.py) searches Deezer's catalogue and lists an album's
 * songs; the songs go into the room as placeholders at once (one action, like
 * a saved playlist) and the bot finds each one's audio as it comes up.
 */

import { playerCommand, playerState } from "./hub-client";
import { botFetch, botSession } from "./musicbot";
import type { PlayerState, Track } from "./protocol";

export interface AlbumResult {
  id: string;
  title: string;
  artist: string;
  cover: string | null;
  year: number | null;
  /** Songs on it, when the catalogue says. */
  tracks: number | null;
  /** What the queue commands take: the bot expands it to the whole album. */
  url: string;
}

export interface AlbumSongs {
  name: string;
  artist: string;
  cover: string | null;
  year: number | null;
  total: number;
  tracks: Array<{
    title: string;
    artist: string;
    duration: number | null;
    thumbnail: string | null;
    query: string;
  }>;
}

export type AlbumMode = "queue" | "next" | "play";

/** A Deezer or Spotify album page or URI: what the bot lists an album's songs from. */
export function isAlbumLink(text: string): boolean {
  return /^(?:https?:\/\/)?(?:www\.)?deezer\.com\/(?:[a-z]{2}(?:-[a-z]{2})?\/)?album\/\d+/i.test(text.trim())
    || /^deezer:(?:album:)?\d+$/i.test(text.trim())
    || /^https:\/\/open\.spotify\.com\/(?:intl-[a-z]+\/)?album\/[A-Za-z0-9]+/i.test(text.trim())
    || /^spotify:album:[A-Za-z0-9]+$/i.test(text.trim());
}

/** Albums matching a name, best match first. */
export async function searchAlbums(query: string): Promise<AlbumResult[]> {
  const data = await botFetch(
    `/api/albums?${new URLSearchParams({ q: query })}`,
    await botSession(),
  );
  return ((data.results || []) as Array<Record<string, unknown>>)
    .filter((item) => typeof item.url === "string" && item.url)
    .slice(0, 8)
    .map((item) => ({
      id: String(item.id || item.url),
      title: String(item.title || "Unknown album"),
      artist: String(item.artist || ""),
      cover: typeof item.cover === "string" ? item.cover : null,
      year: Number(item.year) || null,
      tracks: Number(item.tracks) || null,
      url: item.url as string,
    }));
}

/** Every song of an album, in album order. */
export async function albumSongs(ref: string): Promise<AlbumSongs> {
  const data = await botFetch(
    `/api/huddle/album?${new URLSearchParams({ ref })}`,
    await botSession(),
  );
  const tracks = ((data.tracks || []) as Array<Record<string, unknown>>)
    .filter((item) => typeof item.query === "string" && item.query.trim())
    .map((item) => ({
      title: String(item.title || item.query),
      artist: String(item.artist || ""),
      duration: Number(item.duration) || null,
      thumbnail: typeof item.thumbnail === "string" ? item.thumbnail : null,
      query: String(item.query),
    }));
  if (!tracks.length) throw new Error("That album has no songs.");
  return {
    name: String(data.name || "Album"),
    artist: String(data.artist || ""),
    cover: typeof data.cover === "string" ? data.cover : null,
    year: Number(data.year) || null,
    total: Number(data.total) || tracks.length,
    tracks,
  };
}

/** The album's songs as queue placeholders, keeping the album's order. */
export function albumTracks(album: AlbumSongs, requestedBy: string): Track[] {
  const playlist = { name: album.name.slice(0, 80), cover: album.cover };
  return album.tracks.slice(0, 500).map((song) => ({
    id: crypto.randomUUID(),
    title: song.title.slice(0, 200),
    artist: song.artist.slice(0, 200),
    thumbnail: song.thumbnail,
    duration: song.duration,
    audioUrl: "",
    pageUrl: null,
    requestedBy,
    query: song.query.slice(0, 500),
    playlist,
  }));
}

/**
 * Puts a whole album in the room's queue as one action: at the end ("queue"),
 * right after the current song ("next") or in place of what is on ("play").
 * `ref` is an album link, or an album's name (the best match is used).
 */
export async function queueAlbum(
  channelId: string,
  ref: string,
  mode: AlbumMode,
  requestedBy: string,
): Promise<{ album: AlbumSongs; added: number; started: boolean; state: PlayerState | null }> {
  let link = ref.trim();
  if (!isAlbumLink(link)) {
    const [best] = await searchAlbums(link);
    if (!best) throw new Error(`No album found for “${link.slice(0, 80)}”.`);
    link = best.url;
  }
  const album = await albumSongs(link);
  const tracks = albumTracks(album, requestedBy);
  const before = await playerState(channelId);
  const state = await playerCommand(channelId, {
    name: "enqueueMany",
    tracks,
    startNow: mode === "play",
    ...(mode === "next" ? { next: true } : {}),
  });
  return { album, added: tracks.length, started: mode === "play" || !before?.track, state };
}
