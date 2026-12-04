/**
 * Pure helpers for reordering the music queue from the player.
 *
 * The queue changes under people (a song ends and everything shifts up, others
 * edit it too), so a drag never remembers positions: it remembers which song
 * moved and which songs were after it, and the indexes for the room's
 * `move` action are worked out from the queue as it is when the move is sent.
 */

export interface QueueMove {
  /** 0-based position in the queue now. */
  from: number;
  /** 0-based position the song takes once it has been taken out of the queue. */
  to: number;
}

/** Ids joined into one comparable string. */
export function queueSignature(queue: ReadonlyArray<{ id: string }>): string {
  return queue.map((item) => item.id).join("\n");
}

/**
 * Shows an optimistic order on top of the server's queue: songs still queued
 * take the order they were given, any song the order does not know (queued
 * since) stays at the end, and songs that are gone vanish.
 */
export function applyOrder<T extends { id: string }>(queue: readonly T[], order: readonly string[] | null): T[] {
  if (!order) return [...queue];
  const byId = new Map(queue.map((item) => [item.id, item] as const));
  const out: T[] = [];
  for (const id of order) {
    const item = byId.get(id);
    if (item) {
      out.push(item);
      byId.delete(id);
    }
  }
  for (const item of queue) if (byId.has(item.id)) out.push(item);
  return out;
}

/** The ids with `id` taken out and put just before `beforeId` (the end when null or unknown). */
export function moveBefore(ids: readonly string[], id: string, beforeId: string | null): string[] {
  if (!ids.includes(id)) return [...ids];
  const rest = ids.filter((other) => other !== id);
  const at = beforeId === null ? -1 : rest.indexOf(beforeId);
  rest.splice(at < 0 ? rest.length : at, 0, id);
  return rest;
}

/** The ids that follow `id` in `ids`, in order. */
export function followers(ids: readonly string[], id: string): string[] {
  const at = ids.indexOf(id);
  return at < 0 ? [] : ids.slice(at + 1);
}

/**
 * The `move` for taking song `id` to just before the first of `successors`
 * still in `queue` (to the end when none is). Null when the song has left the
 * queue or would not change place — never a guess at another song.
 */
export function planMove(
  queue: ReadonlyArray<{ id: string }>,
  id: string,
  successors: readonly string[],
): QueueMove | null {
  const ids = queue.map((item) => item.id);
  const from = ids.indexOf(id);
  if (from < 0) return null;
  const rest = ids.filter((other) => other !== id);
  const before = successors.find((other) => other !== id && rest.includes(other));
  const to = before === undefined ? rest.length : rest.indexOf(before);
  return to === from ? null : { from, to };
}

/** The slash command for a move (the command counts from 1). */
export function moveCommand(move: QueueMove): string {
  return `/move ${move.from + 1} ${move.to + 1}`;
}
