"use client";

import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { ArrowUpToLine, GripVertical, X } from "lucide-react";
import type { Track } from "@/lib/protocol";
import { applyOrder, followers, moveBefore, moveCommand, planMove, queueSignature } from "@/lib/queue-order";
import { tNow } from "../lib/i18n-context";

/** Pixels from the edge of the list where dragging starts to scroll it. */
const EDGE = 56;
/** How long the optimistic order stays if the room's state never answers. */
const SETTLE_MS = 3000;

export type QueueCommand = (
  text: string,
  options?: { announce?: boolean; read?: boolean },
) => Promise<Record<string, any> | null>;

interface Target {
  id: string;
  /** Songs that were after it, in order: it goes before the first still queued. */
  successors: string[];
}

interface Drag {
  id: string;
  dy: number;
  /** The song it would land in front of, null for the end. */
  beforeId: string | null;
}

/** The nearest ancestor that scrolls, or null for the page. */
function scrollParent(node: HTMLElement | null): HTMLElement | null {
  for (let el = node?.parentElement ?? null; el; el = el.parentElement) {
    if (/(auto|scroll)/.test(getComputedStyle(el).overflowY) && el.scrollHeight > el.clientHeight) return el;
  }
  return null;
}

/**
 * The "Up next" list with reordering: a drag handle (pointer events, so mouse,
 * pen and touch alike), arrow keys on the handle and a play-next button.
 * Songs are tracked by id, so a queue that shifts mid-gesture never moves the
 * wrong song; indexes are worked out when the move is sent.
 */
export function ReorderableQueue({
  queue,
  inRoom,
  run,
  command,
  renderMain,
}: {
  queue: Track[];
  inRoom: boolean;
  run: (command: string, announce?: boolean) => Promise<boolean>;
  command: QueueCommand;
  /** What goes inside a row's play-now button. */
  renderMain: (item: Track, index: number) => ReactNode;
}) {
  const [pending, setPending] = useState<{ order: string[]; base: string } | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const shown = useMemo(() => applyOrder(queue, pending?.order ?? null), [queue, pending]);
  const signature = queueSignature(queue);

  const queueRef = useRef(queue);
  queueRef.current = queue;
  const shownRef = useRef(shown);
  shownRef.current = shown;
  const pendingRef = useRef(pending);
  pendingRef.current = pending;
  const rows = useRef(new Map<string, HTMLLIElement>());
  const flight = useRef(false);
  const waiting = useRef<Target | null>(null);
  const focusId = useRef<string | null>(null);
  const settle = useRef<ReturnType<typeof setTimeout> | null>(null);
  const live = useRef<{ stop: () => void } | null>(null);

  // The room's own state wins once it has answered.
  useEffect(() => {
    if (pendingRef.current && !flight.current && signature !== pendingRef.current.base) setPending(null);
  }, [signature]);
  useEffect(
    () => () => {
      if (settle.current) clearTimeout(settle.current);
      live.current?.stop();
    },
    [],
  );
  // Moving a row can drop keyboard focus from its handle.
  useLayoutEffect(() => {
    if (!focusId.current) return;
    const handle = rows.current.get(focusId.current)?.querySelector<HTMLElement>("[data-grip]");
    if (handle && document.activeElement !== handle) handle.focus({ preventScroll: true });
  });

  /** Sends moves one at a time, each worked out from the queue the last one left. */
  const send = useCallback(
    async (first: Target) => {
      if (flight.current) {
        waiting.current = first;
        return;
      }
      flight.current = true;
      let known: Track[] | null = null;
      let ok = true;
      for (let target: Target | null = first; target; target = waiting.current) {
        waiting.current = null;
        const plan = planMove(known ?? queueRef.current, target.id, target.successors);
        if (!plan) continue;
        const data = await command(moveCommand(plan));
        if (!data) {
          ok = false;
          waiting.current = null;
          break;
        }
        if (Array.isArray(data.state?.queue)) known = data.state.queue as Track[];
      }
      flight.current = false;
      if (!ok) {
        // Put it back: the command already said why.
        setPending(null);
        return;
      }
      if (known) {
        const ids = known.map((item) => item.id);
        setPending((old) => (old ? { ...old, order: ids } : old));
      }
      if (pendingRef.current && queueSignature(queueRef.current) !== pendingRef.current.base) setPending(null);
      if (settle.current) clearTimeout(settle.current);
      settle.current = setTimeout(() => setPending(null), SETTLE_MS);
    },
    [command],
  );

  /** Shows the new order at once and sends it. False when nothing changes place. */
  const commit = useCallback(
    (id: string, beforeId: string | null) => {
      const ids = shownRef.current.map((item) => item.id);
      const order = moveBefore(ids, id, beforeId);
      if (order.join("\n") === ids.join("\n")) return false;
      if (settle.current) clearTimeout(settle.current);
      setPending((old) => ({ order, base: old?.base ?? queueSignature(queueRef.current) }));
      void send({ id, successors: followers(order, id) });
      return true;
    },
    [send],
  );

  const announce = useCallback((id: string, order: string[]) => {
    const item = shownRef.current.find((entry) => entry.id === id);
    if (!item) return;
    setAnnouncement(
      tNow("music.player.movedAnnounce", {
        title: item.title,
        position: order.indexOf(id) + 1,
        total: order.length,
      }),
    );
  }, []);

  const moveByKey = (event: ReactKeyboardEvent<HTMLButtonElement>, item: Track, index: number) => {
    const last = shown.length - 1;
    let to: number;
    if (event.key === "ArrowUp") to = index - 1;
    else if (event.key === "ArrowDown") to = index + 1;
    else if (event.key === "Home") to = 0;
    else if (event.key === "End") to = last;
    else return;
    event.preventDefault();
    event.stopPropagation();
    to = Math.max(0, Math.min(last, to));
    if (to === index) return;
    const ids = shown.map((entry) => entry.id);
    const rest = ids.filter((id) => id !== item.id);
    const beforeId = to >= rest.length ? null : rest[to];
    focusId.current = item.id;
    if (commit(item.id, beforeId)) announce(item.id, moveBefore(ids, item.id, beforeId));
  };

  const startDrag = (event: ReactPointerEvent<HTMLButtonElement>, item: Track) => {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    const grip = event.currentTarget;
    const row = rows.current.get(item.id);
    if (!row) return;
    event.preventDefault();
    live.current?.stop();
    const scroller = scrollParent(row);
    const startY = event.clientY;
    const startScroll = scroller?.scrollTop ?? window.scrollY;
    const startIds = shownRef.current.map((entry) => entry.id);
    let y = startY;
    let frame = 0;
    let last: Drag = { id: item.id, dy: 0, beforeId: followers(startIds, item.id)[0] ?? null };
    grip.setPointerCapture(event.pointerId);
    setDrag(last);

    const update = () => {
      const scrolled = (scroller?.scrollTop ?? window.scrollY) - startScroll;
      let beforeId: string | null = null;
      for (const entry of shownRef.current) {
        if (entry.id === item.id) continue;
        const box = rows.current.get(entry.id)?.getBoundingClientRect();
        if (box && box.top + box.height / 2 > y) {
          beforeId = entry.id;
          break;
        }
      }
      last = { id: item.id, dy: y - startY + scrolled, beforeId };
      setDrag(last);
    };
    // Scrolls while the pointer sits near an edge of a long list.
    const tick = () => {
      const box = scroller ? scroller.getBoundingClientRect() : { top: 0, bottom: window.innerHeight };
      const speed = y < box.top + EDGE ? -(box.top + EDGE - y) : y > box.bottom - EDGE ? y - (box.bottom - EDGE) : 0;
      if (speed) {
        const step = Math.max(-18, Math.min(18, speed / 3));
        if (scroller) scroller.scrollTop += step;
        else window.scrollBy(0, step);
        update();
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);

    const finish = (apply: boolean) => {
      live.current = null;
      cancelAnimationFrame(frame);
      grip.removeEventListener("pointermove", onMove);
      grip.removeEventListener("pointerup", onUp);
      grip.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKey, true);
      if (grip.hasPointerCapture?.(event.pointerId)) grip.releasePointerCapture(event.pointerId);
      setDrag(null);
      if (apply) {
        const order = moveBefore(startIds, item.id, last.beforeId);
        if (commit(item.id, last.beforeId)) announce(item.id, order);
      } else {
        setAnnouncement(tNow("music.player.dragCancelled"));
      }
    };
    const onMove = (move: PointerEvent) => {
      y = move.clientY;
      update();
    };
    const onUp = () => finish(true);
    const onCancel = () => finish(false);
    // Escape drops the song back where it was instead of closing the player.
    const onKey = (key: KeyboardEvent) => {
      if (key.key !== "Escape") return;
      key.preventDefault();
      key.stopImmediatePropagation();
      finish(false);
    };
    grip.addEventListener("pointermove", onMove);
    grip.addEventListener("pointerup", onUp);
    grip.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKey, true);
    live.current = { stop: () => finish(false) };
  };

  const lastOther = drag ? [...shown].reverse().find((entry) => entry.id !== drag.id)?.id : null;

  return (
    <>
      <ol className={`mp-list${drag ? " dragging" : ""}`}>
        {shown.map((item, index) => {
          const dragged = drag?.id === item.id;
          const classes = ["mp-row"];
          if (dragged) classes.push("mp-row-dragged");
          if (drag && !dragged && drag.beforeId === item.id) classes.push("mp-drop-before");
          if (drag && !dragged && drag.beforeId === null && lastOther === item.id) classes.push("mp-drop-after");
          return (
            <li
              key={item.id}
              ref={(node) => {
                if (node) rows.current.set(item.id, node);
                else rows.current.delete(item.id);
              }}
              className={classes.join(" ")}
              style={dragged ? { transform: `translateY(${drag.dy}px)` } : undefined}
            >
              {inRoom && shown.length > 1 && (
                <button
                  type="button"
                  data-grip=""
                  className="mp-icon-btn small mp-grip"
                  onPointerDown={(event) => startDrag(event, item)}
                  onKeyDown={(event) => moveByKey(event, item, index)}
                  onBlur={() => {
                    if (focusId.current === item.id) focusId.current = null;
                  }}
                  aria-label={tNow("music.player.dragHandleAria", {
                    title: item.title,
                    position: index + 1,
                    total: shown.length,
                  })}
                  aria-keyshortcuts="ArrowUp ArrowDown Home End"
                  title={tNow("music.player.dragHandleTitle")}
                >
                  <GripVertical size={16} />
                </button>
              )}
              <button
                type="button"
                className="mp-row-main"
                disabled={!inRoom}
                onClick={() => {
                  // The room's own position, not the one on screen.
                  const at = queue.findIndex((entry) => entry.id === item.id);
                  if (at >= 0) void run(`/skipto ${at + 1}`);
                }}
                title={inRoom ? tNow("music.player.playThisNow") : undefined}
              >
                {renderMain(item, index)}
              </button>
              {inRoom && (
                <>
                  {index > 0 && (
                    <button
                      type="button"
                      className="mp-icon-btn small mp-playnext"
                      onClick={() => {
                        const ids = shown.map((entry) => entry.id);
                        if (commit(item.id, ids[0])) announce(item.id, moveBefore(ids, item.id, ids[0]));
                      }}
                      aria-label={tNow("music.player.playNextAria", { title: item.title })}
                      title={tNow("music.player.playNextTitle")}
                    >
                      <ArrowUpToLine size={15} />
                    </button>
                  )}
                  <button
                    type="button"
                    className="mp-icon-btn small"
                    onClick={() => {
                      const at = queue.findIndex((entry) => entry.id === item.id);
                      if (at >= 0) void run(`/remove ${at + 1}`);
                    }}
                    aria-label={tNow("music.player.removeFromQueueAria", { title: item.title })}
                    title={tNow("music.player.removeFromQueueTitle")}
                  >
                    <X size={15} />
                  </button>
                </>
              )}
            </li>
          );
        })}
      </ol>
      <div className="mp-sr" role="status" aria-live="polite">
        {announcement}
      </div>
    </>
  );
}
