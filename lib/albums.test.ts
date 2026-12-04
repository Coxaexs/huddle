import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { albumTracks, isAlbumLink, queueAlbum, searchAlbums } from "./albums";
import { HuddleHub } from "./hub";
import type { PlayerAction, PlayerState, Track } from "./protocol";

vi.mock("cloudflare:workers", () => ({
  DurableObject: class { constructor(public ctx: unknown) {} },
}));
const botFetch = vi.hoisted(() => vi.fn());
vi.mock("./musicbot", () => ({ botFetch, botSession: async () => "cookie", djControl: async () => ({}) }));
const playerCommand = vi.hoisted(() => vi.fn(async (_channel: string, _action: PlayerAction) => null as PlayerState | null));
const playerState = vi.hoisted(() => vi.fn(async (_channel: string) => null as PlayerState | null));
vi.mock("./hub-client", () => ({ playerCommand, playerState }));

beforeEach(() => {
  botFetch.mockReset();
  playerCommand.mockClear();
  playerState.mockReset();
  playerState.mockResolvedValue(null);
});
afterEach(() => vi.unstubAllGlobals());

const ALBUM = {
  name: "The Wall",
  artist: "Pink Floyd",
  cover: "https://img/1.jpg",
  year: 1979,
  total: 3,
  tracks: ["In the Flesh?", "The Thin Ice", "Another Brick in the Wall, Pt. 1"].map((title, index) => ({
    title, artist: "Pink Floyd", duration: 200 + index, thumbnail: "https://img/1.jpg", query: `${title} Pink Floyd`,
  })),
};
const FOUND = { id: "1", title: "The Wall", artist: "Pink Floyd", cover: null, year: 1979, tracks: 3, url: "https://www.deezer.com/album/1" };

it("knows album links of Deezer and Spotify, and nothing else", () => {
  for (const link of [
    "https://www.deezer.com/album/12114240",
    "https://www.deezer.com/en/album/12114240",
    "deezer:12114240",
    "https://open.spotify.com/album/4LH4d3cOWNNsVw41Gqt2kv?si=x",
    "spotify:album:4LH4d3cOWNNsVw41Gqt2kv",
  ]) expect(isAlbumLink(link), link).toBe(true);
  for (const text of [
    "the wall",
    "https://www.deezer.com/track/5",
    "https://open.spotify.com/playlist/abc",
    "https://www.youtube.com/playlist?list=PL123",
    "",
  ]) expect(isAlbumLink(text), text).toBe(false);
});

it("turns an album into placeholders in album order, tagged with the album", () => {
  const tracks = albumTracks(ALBUM, "Ada");
  expect(tracks.map((t) => t.title)).toEqual(["In the Flesh?", "The Thin Ice", "Another Brick in the Wall, Pt. 1"]);
  expect(tracks.map((t) => t.query)).toEqual(ALBUM.tracks.map((t) => t.query));
  expect(new Set(tracks.map((t) => t.id)).size).toBe(3);
  expect(tracks[0]).toMatchObject({ audioUrl: "", requestedBy: "Ada", playlist: { name: "The Wall", cover: "https://img/1.jpg" } });
});

it("keeps every song of a long album up to what the queue holds", () => {
  const long = { ...ALBUM, tracks: Array.from({ length: 130 }, (_, n) => ({ ...ALBUM.tracks[0], title: `T${n}`, query: `T${n}` })) };
  const tracks = albumTracks(long, "Ada");
  expect(tracks).toHaveLength(130);
  expect(tracks[129].title).toBe("T129");
});

it("lists albums from the bot, dropping entries without a link", async () => {
  botFetch.mockResolvedValue({ results: [FOUND, { title: "No link" }] });
  expect(await searchAlbums("the wall")).toEqual([FOUND]);
  expect(botFetch.mock.calls[0][0]).toBe("/api/albums?q=the+wall");
});

it("queues a whole album as one action at the end, and says when it started the room", async () => {
  botFetch.mockResolvedValue(ALBUM);
  const result = await queueAlbum("room", FOUND.url, "queue", "Ada");
  expect(playerCommand).toHaveBeenCalledTimes(1);
  const action = playerCommand.mock.calls[0][1] as Extract<PlayerAction, { name: "enqueueMany" }>;
  expect(action).toMatchObject({ name: "enqueueMany", startNow: false });
  expect(action).not.toHaveProperty("next");
  expect(action.tracks).toHaveLength(3);
  expect(result).toMatchObject({ added: 3, started: true });
  expect(result.album.name).toBe("The Wall");

  playerState.mockResolvedValue({ track: { id: "x" } } as PlayerState);
  expect((await queueAlbum("room", FOUND.url, "queue", "Ada")).started).toBe(false);
});

it("plays an album next, or in place of what is on", async () => {
  botFetch.mockResolvedValue(ALBUM);
  playerState.mockResolvedValue({ track: { id: "x" } } as PlayerState);
  await queueAlbum("room", FOUND.url, "next", "Ada");
  expect(playerCommand.mock.calls[0][1]).toMatchObject({ name: "enqueueMany", next: true, startNow: false });
  const now = await queueAlbum("room", FOUND.url, "play", "Ada");
  expect(playerCommand.mock.calls[1][1]).toMatchObject({ startNow: true });
  expect(now.started).toBe(true);
});

it("finds an album by name when given a name, and says when there is none", async () => {
  botFetch.mockImplementation(async (path: string) => (path.startsWith("/api/albums") ? { results: [FOUND] } : ALBUM));
  await queueAlbum("room", "the wall", "queue", "Ada");
  expect(botFetch.mock.calls[1][0]).toBe(`/api/huddle/album?${new URLSearchParams({ ref: FOUND.url })}`);

  botFetch.mockReset();
  botFetch.mockResolvedValue({ results: [] });
  await expect(queueAlbum("room", "zzzz nothing", "queue", "Ada")).rejects.toThrow(/No album found/);
  expect(playerCommand).toHaveBeenCalledTimes(1);
});

it("does not queue an album the bot could not list", async () => {
  botFetch.mockResolvedValue({ name: "Empty", tracks: [] });
  await expect(queueAlbum("room", FOUND.url, "queue", "Ada")).rejects.toThrow(/no songs/);
  expect(playerCommand).not.toHaveBeenCalled();
});

/* The room's side: where enqueueMany puts the songs. */

function room() {
  vi.stubGlobal("WebSocketRequestResponsePair", class {});
  vi.stubGlobal("WebSocket", { OPEN: 1 });
  const ctx = {
    setWebSocketAutoResponse: vi.fn(), getWebSockets: () => [],
    storage: {
      get: vi.fn(async () => undefined), put: vi.fn(async () => undefined),
      getAlarm: vi.fn(async () => null), setAlarm: vi.fn(async () => undefined),
    },
  };
  return new HuddleHub(ctx as unknown as DurableObjectState, {});
}

const song = (id: string): Track => ({
  id, title: id, artist: "", thumbnail: null, duration: 100, audioUrl: "https://example.com/a.mp3", pageUrl: null, requestedBy: "u1",
});

it("puts an album ahead of the queue in album order with next, and behind it without", async () => {
  const hub = room();
  await hub.applyPlayerAction("room", { name: "play", track: song("now") });
  await hub.applyPlayerAction("room", { name: "enqueue", track: song("later") });
  const album = ["a1", "a2", "a3"].map(song);

  let state = await hub.applyPlayerAction("room", { name: "enqueueMany", tracks: album, next: true });
  expect(state.track?.id).toBe("now");
  expect(state.queue.map((t) => t.id)).toEqual(["a1", "a2", "a3", "later"]);
  expect(state.queue[0].playNext).toBe(true);

  state = await hub.applyPlayerAction("room", { name: "enqueueMany", tracks: ["b1", "b2"].map(song) });
  expect(state.queue.map((t) => t.id)).toEqual(["a1", "a2", "a3", "later", "b1", "b2"]);
});

it("starts an empty room with the album's first song, and keeps the rest in order, with next too", async () => {
  const state = await room().applyPlayerAction("room", { name: "enqueueMany", tracks: ["a1", "a2", "a3"].map(song), next: true });
  expect(state.track?.id).toBe("a1");
  expect(state.queue.map((t) => t.id)).toEqual(["a2", "a3"]);
});

it("marks a song moved to the front for the DJ, and unmarks one moved away", async () => {
  const hub = room();
  await hub.applyPlayerAction("room", { name: "enqueueMany", tracks: ["now", "b1", "b2", "b3"].map(song) });
  let state = await hub.applyPlayerAction("room", { name: "move", from: 2, to: 0 });
  expect(state.queue.map((item) => [item.id, Boolean(item.playNext)])).toEqual([["b3", true], ["b1", false], ["b2", false]]);
  state = await hub.applyPlayerAction("room", { name: "move", from: 0, to: 2 });
  expect(state.queue.map((item) => [item.id, Boolean(item.playNext)])).toEqual([["b1", false], ["b2", false], ["b3", false]]);
});
