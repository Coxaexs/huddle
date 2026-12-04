import { describe, expect, it } from "vitest";
import { applyOrder, followers, moveBefore, moveCommand, planMove, queueSignature } from "./queue-order";

const q = (...ids: string[]) => ids.map((id) => ({ id }));

/** What the room's `move` action does (lib/hub.ts), to prove the plan lands the song right. */
function hubMove(ids: string[], from: number, to: number): string[] {
  const out = [...ids];
  const f = Math.max(0, Math.min(out.length - 1, from));
  const t = Math.max(0, Math.min(out.length - 1, to));
  const [moved] = out.splice(f, 1);
  if (moved) out.splice(t, 0, moved);
  return out;
}

describe("moveBefore", () => {
  it("puts a song in front of another, or at the end", () => {
    expect(moveBefore(["a", "b", "c", "d"], "d", "b")).toEqual(["a", "d", "b", "c"]);
    expect(moveBefore(["a", "b", "c", "d"], "a", null)).toEqual(["b", "c", "d", "a"]);
    expect(moveBefore(["a", "b", "c"], "b", "zzz")).toEqual(["a", "c", "b"]);
  });
  it("ignores a song that is not there", () => {
    expect(moveBefore(["a", "b"], "x", "a")).toEqual(["a", "b"]);
  });
});

describe("planMove", () => {
  it("moves down and up with the indexes the room's move expects", () => {
    const queue = q("a", "b", "c", "d");
    for (const [id, successors, want] of [
      ["a", ["c", "d"], ["b", "a", "c", "d"]],
      ["a", [], ["b", "c", "d", "a"]],
      ["d", ["a", "b", "c"], ["d", "a", "b", "c"]],
      ["c", ["b", "c", "d"], ["a", "c", "b", "d"]],
    ] as const) {
      const plan = planMove(queue, id, successors)!;
      expect(hubMove(["a", "b", "c", "d"], plan.from, plan.to)).toEqual(want);
    }
  });

  it("is null when nothing changes place or the song is gone", () => {
    expect(planMove(q("a", "b", "c"), "b", ["c"])).toBeNull();
    expect(planMove(q("a", "b", "c"), "c", [])).toBeNull();
    expect(planMove(q("a", "b"), "gone", ["a"])).toBeNull();
  });

  it("moves the same song when the queue shifted after the drag began", () => {
    // Dragged "d" in front of "b" while the playing song ended and "a" left the queue,
    // and someone queued "e" at the end.
    const shifted = q("b", "c", "d", "e");
    const plan = planMove(shifted, "d", followers(["a", "d", "b", "c"], "d"))!;
    expect(plan).toEqual({ from: 2, to: 0 });
    expect(hubMove(["b", "c", "d", "e"], plan.from, plan.to)).toEqual(["d", "b", "c", "e"]);
  });

  it("falls back to the next song still queued when the neighbour is gone", () => {
    // Wanted "c" before "a" and "b"; both left. It becomes first of what is left.
    const plan = planMove(q("x", "c", "y"), "c", ["a", "b", "x"])!;
    expect(hubMove(["x", "c", "y"], plan.from, plan.to)).toEqual(["c", "x", "y"]);
  });

  it("goes to the end when every follower is gone", () => {
    const plan = planMove(q("a", "b", "c"), "a", ["gone"])!;
    expect(hubMove(["a", "b", "c"], plan.from, plan.to)).toEqual(["b", "c", "a"]);
  });
});

describe("applyOrder", () => {
  it("shows the optimistic order, keeps new songs last and drops finished ones", () => {
    const queue = q("b", "c", "d", "new");
    expect(applyOrder(queue, ["d", "a", "b", "c"]).map((i) => i.id)).toEqual(["d", "b", "c", "new"]);
    expect(applyOrder(queue, null)).toEqual(queue);
  });
});

describe("helpers", () => {
  it("counts from 1 in the command and signs a queue by its ids", () => {
    expect(moveCommand({ from: 0, to: 3 })).toBe("/move 1 4");
    expect(queueSignature(q("a", "b"))).not.toBe(queueSignature(q("b", "a")));
    expect(followers(["a", "b", "c"], "b")).toEqual(["c"]);
  });
});
