"use client";

import { useSyncExternalStore } from "react";
import { normalizeLoungeLayout, type LoungeLayout } from "@/lib/lounge-layouts";

/**
 * Which home the open server's Living Room is (lib/lounge-layouts.ts). The
 * shell tells it on every render; the room and its hook read it here, so it
 * need not be passed down through the call's components.
 */
let current: LoungeLayout = "classic";
const listeners = new Set<() => void>();

export function syncLoungeLayout(raw: unknown) {
  const next = normalizeLoungeLayout(raw);
  if (next === current) return;
  current = next;
  // Called while the shell renders, so tell subscribers after it has finished.
  queueMicrotask(() => listeners.forEach((listener) => listener()));
}

export const loungeLayout = () => current;

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function useLoungeLayout(): LoungeLayout {
  return useSyncExternalStore(subscribe, () => current, () => "classic" as LoungeLayout);
}
