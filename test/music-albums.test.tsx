// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

const apiFetch = vi.fn();
vi.mock("@/app/lib/client", () => ({ apiFetch: (...args: unknown[]) => apiFetch(...args) }));

import { MusicPlayerLayer, closeMusicPlayer, openMusicPlayer } from "@/app/components/music-player";
import type { PlayerState } from "@/lib/protocol";

const room = "room-1";
const WALL = {
  id: "1", title: "The Wall", artist: "Pink Floyd", cover: null, year: 1979, tracks: 26,
  url: "https://www.deezer.com/album/12114248",
};
const SONG = { title: "Another Brick in the Wall", artist: "Pink Floyd", duration: 200, thumbnail: null, url: "https://www.youtube.com/watch?v=abcdefghijk" };
const seed = { trackId: "t1", lines: [] };

function answers(songs: unknown, albums: unknown) {
  apiFetch.mockImplementation(async (path?: string) => {
    if (typeof path !== "string") return {};
    if (path.startsWith("/api/music/search")) {
      if (songs instanceof Error) throw songs;
      return { results: songs };
    }
    if (path.startsWith("/api/music/albums")) {
      if (albums instanceof Error) throw albums;
      return { results: albums };
    }
    if (path.startsWith("/api/music/playlists")) return { playlists: [] };
    return { text: "Queued the album The Wall — Pink Floyd (26 songs)." };
  });
}

function show(playing = true) {
  const state: PlayerState = {
    channelId: room,
    track: playing
      ? { id: "t1", title: "Now", artist: "A", thumbnail: null, duration: 300, audioUrl: "", pageUrl: null, requestedBy: "x" }
      : null,
    queue: [], history: [], paused: false, positionMs: 0, updatedAt: Date.now(), volume: 100, loop: "off",
  };
  render(
    <MusicPlayerLayer
      players={{ [room]: state }}
      voiceChannelId={room}
      voiceRooms={[{ id: room, name: "Lounge" }]}
      position={0}
      onSeek={() => {}}
      joinVoice={() => {}}
      volume={80}
      onVolume={() => {}}
    />,
  );
  act(() => openMusicPlayer({ seed, tab: "search" }));
  fireEvent.change(screen.getByLabelText("Search for music"), { target: { value: "the wall" } });
  fireEvent.submit(screen.getByRole("search"));
}

const commands = () =>
  apiFetch.mock.calls
    .filter(([path]) => path === "/api/music/command")
    .map(([, init]) => JSON.parse((init as RequestInit).body as string).command);

beforeEach(() => apiFetch.mockReset());
afterEach(() => {
  act(() => closeMusicPlayer());
  cleanup();
  localStorage.clear();
});

it("shows albums beside songs, and Add album queues the whole album with one command", async () => {
  answers([SONG], [WALL]);
  show();
  expect(await screen.findByText("The Wall")).toBeTruthy();
  expect(screen.getByText("Pink Floyd · 1979 · 26 songs")).toBeTruthy();
  expect(screen.getByText("Another Brick in the Wall")).toBeTruthy();
  expect(apiFetch.mock.calls.map(([path]) => path)).toContain("/api/music/albums?q=the+wall");

  fireEvent.click(screen.getByText("Add album"));
  await waitFor(() => expect(commands()).toEqual([`/album ${WALL.url}`]));
  expect(await screen.findByText("Album added")).toBeTruthy();
});

it("can play the whole album next while something is on, and only then", async () => {
  answers([], [WALL]);
  show();
  fireEvent.click(await screen.findByLabelText("Play the album The Wall next"));
  await waitFor(() => expect(commands()).toEqual([`/albumnext ${WALL.url}`]));
  expect(await screen.findByText("Album plays next")).toBeTruthy();

  cleanup();
  apiFetch.mockClear();
  answers([], [WALL]);
  show(false);
  await screen.findByText("The Wall");
  expect(screen.queryByLabelText("Play the album The Wall next")).toBeNull();
});

it("keeps the songs when the album search fails, and the albums when the song search fails", async () => {
  answers([SONG], new Error("Album search failed."));
  show();
  expect(await screen.findByText("Another Brick in the Wall")).toBeTruthy();
  expect(screen.queryByText("Add album")).toBeNull();

  cleanup();
  answers(new Error("Search failed."), [WALL]);
  show();
  expect(await screen.findByText("Add album")).toBeTruthy();
  expect(screen.queryByText("Search failed.")).toBeNull();
});

it("says so when neither songs nor albums are found, or when both searches fail", async () => {
  answers([], []);
  show();
  expect(await screen.findByText("Nothing found for “the wall”")).toBeTruthy();

  cleanup();
  answers(new Error("Search failed."), new Error("Album search failed."));
  show();
  expect(await screen.findByText("Search failed.")).toBeTruthy();
});
