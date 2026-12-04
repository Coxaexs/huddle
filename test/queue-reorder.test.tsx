// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ReorderableQueue, type QueueCommand } from "@/app/components/queue-reorder";
import type { Track } from "@/lib/protocol";

function track(id: string, title: string): Track {
  return { id, title, artist: "", thumbnail: null, duration: 100, audioUrl: "", pageUrl: null, requestedBy: "me" };
}
const songs = () => [track("a", "Alpha"), track("b", "Beta"), track("c", "Gamma"), track("d", "Delta")];

afterEach(cleanup);

function setup(command: ReturnType<typeof vi.fn>, inRoom = true) {
  const run = vi.fn(async () => true);
  const view = render(
    <ReorderableQueue queue={songs()} inRoom={inRoom} run={run} command={command as unknown as QueueCommand} renderMain={(item) => <span>{item.title}</span>} />,
  );
  const titles = () => Array.from(view.container.querySelectorAll(".mp-row-main")).map((n) => n.textContent);
  return { run, titles, view };
}
const grip = (title: string) => screen.getByLabelText(new RegExp(`^Move ${title}\\.`));

it("moves a song with the arrow keys, at once, and says so", async () => {
  const command = vi.fn(async () => ({}));
  const { titles } = setup(command);
  fireEvent.keyDown(grip("Beta"), { key: "ArrowDown" });
  expect(titles()).toEqual(["Alpha", "Gamma", "Beta", "Delta"]);
  expect(screen.getByRole("status").textContent).toBe("Moved Beta to position 3 of 4");
  await waitFor(() => expect(command).toHaveBeenCalledWith("/move 2 3"));
  // The handle keeps focus so the next press moves the same song.
  expect(document.activeElement).toBe(grip("Beta"));
});

it("sends quick presses one after another, each from the queue the last left", async () => {
  let release: (v: Record<string, unknown>) => void = () => {};
  const command = vi
    .fn()
    .mockImplementationOnce(() => new Promise((resolve) => (release = resolve)))
    .mockResolvedValue({});
  const { titles } = setup(command);
  fireEvent.keyDown(grip("Delta"), { key: "ArrowUp" });
  fireEvent.keyDown(grip("Delta"), { key: "ArrowUp" });
  expect(titles()).toEqual(["Alpha", "Delta", "Beta", "Gamma"]);
  expect(command).toHaveBeenCalledTimes(1);
  expect(command).toHaveBeenLastCalledWith("/move 4 3");
  await act(async () =>
    release({ state: { queue: [track("a", "Alpha"), track("b", "Beta"), track("d", "Delta"), track("c", "Gamma")] } }),
  );
  await waitFor(() => expect(command).toHaveBeenCalledTimes(2));
  expect(command).toHaveBeenLastCalledWith("/move 3 2");
});

it("puts the order back when the move fails", async () => {
  const command = vi.fn(async () => null);
  const { titles } = setup(command);
  fireEvent.keyDown(grip("Alpha"), { key: "End" });
  expect(titles()).toEqual(["Beta", "Gamma", "Delta", "Alpha"]);
  await waitFor(() => expect(titles()).toEqual(["Alpha", "Beta", "Gamma", "Delta"]));
});

it("plays a song next from its button, not offered for the first row", async () => {
  const command = vi.fn(async () => ({}));
  const { titles } = setup(command);
  expect(screen.queryByLabelText("Play Alpha next")).toBeNull();
  fireEvent.click(screen.getByLabelText("Play Gamma next"));
  expect(titles()).toEqual(["Gamma", "Alpha", "Beta", "Delta"]);
  await waitFor(() => expect(command).toHaveBeenCalledWith("/move 3 1"));
});

it("offers no reordering to people outside the room", () => {
  const { view } = setup(vi.fn(), false);
  expect(view.container.querySelector("[data-grip]")).toBeNull();
  expect(screen.queryByLabelText("Play Gamma next")).toBeNull();
});

it("keeps the play-now click on the row and drags from the handle only", async () => {
  const command = vi.fn(async () => ({}));
  const { run, titles, view } = setup(command);
  fireEvent.click(screen.getByText("Gamma"));
  expect(run).toHaveBeenCalledWith("/skipto 3");

  // Rows 40px tall, stacked from y=0.
  const rows = Array.from(view.container.querySelectorAll<HTMLElement>(".mp-row"));
  rows.forEach((row, n) => {
    row.getBoundingClientRect = () =>
      ({ top: n * 40, bottom: n * 40 + 40, height: 40, left: 0, right: 300, width: 300, x: 0, y: n * 40, toJSON() {} }) as DOMRect;
  });
  const handle = grip("Alpha");
  handle.setPointerCapture = vi.fn();
  handle.releasePointerCapture = vi.fn();
  fireEvent.pointerDown(handle, { pointerId: 1, pointerType: "touch", clientY: 20, button: 0 });
  fireEvent.pointerMove(handle, { pointerId: 1, clientY: 110 });
  expect(rows[0].className).toContain("mp-row-dragged");
  expect(rows[3].className).toContain("mp-drop-before");
  fireEvent.pointerUp(handle, { pointerId: 1, clientY: 110 });
  expect(titles()).toEqual(["Beta", "Gamma", "Alpha", "Delta"]);
  await waitFor(() => expect(command).toHaveBeenCalledWith("/move 1 3"));
});

it("drops the drag on Escape without moving anything", () => {
  const command = vi.fn(async () => ({}));
  const { titles } = setup(command);
  const handle = grip("Alpha");
  handle.setPointerCapture = vi.fn();
  fireEvent.pointerDown(handle, { pointerId: 1, pointerType: "mouse", clientY: 20, button: 0 });
  fireEvent.keyDown(window, { key: "Escape" });
  fireEvent.pointerUp(handle, { pointerId: 1, clientY: 100 });
  expect(titles()).toEqual(["Alpha", "Beta", "Gamma", "Delta"]);
  expect(command).not.toHaveBeenCalled();
});
