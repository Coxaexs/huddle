/**
 * The apartments a server can have as its Living Room instead of the classic
 * one-room lounge (lib/lounge-layouts.ts): floor plans only, shared by every
 * client. Rooms are rectangles; walls are lines with doors and windows in
 * them; people walk from room to room through the doors, and a voice in
 * another room is heard as if through a wall. How it all looks is
 * app/components/apartment-scene.ts.
 *
 * Same frame as the rest of the Living Room: metres, +X east, +Z south, a
 * heading of 0 faces north (-Z).
 */
import type { LoungeLayout } from "@/lib/lounge-layouts";

export type Spot = { x: number; z: number };
export type Box = { x0: number; x1: number; z0: number; z1: number };

export type FloorKind = "wood" | "darkwood" | "tile" | "checker" | "deck";

export interface PlanRoom extends Box {
  id: string;
  label: string;
  floor: FloorKind;
  /** Wall paint inside this room. */
  paint: string;
  /** Outdoors: no ceiling, no paint, a railing instead of walls. */
  open?: boolean;
}

export interface Opening {
  /** Centre along the wall (x for a wall running east-west, z for one running north-south). */
  at: number;
  width: number;
  /**
   * door: a doorway you walk through, with a door standing open against the wall;
   * glass: a glazed door you walk through (onto the balcony); arch: an open archway;
   * window: glass from `sill` up; hatch: an open hole from `sill` up (a kitchen pass-through);
   * front: the front door, shut (the way out of the flat is the Living Room's door, not this one).
   */
  kind: "door" | "glass" | "arch" | "window" | "hatch" | "front";
  sill?: number;
  top?: number;
}

export interface PlanWall {
  /** Axis-aligned: x0 === x1 (runs north-south) or z0 === z1 (runs east-west). */
  x0: number; z0: number; x1: number; z1: number;
  openings?: Opening[];
  /** On the edge of the flat: drawn, but the room's bounds hold people in. */
  outer?: boolean;
  /** A balcony's edge: a railing, not a wall. */
  railing?: boolean;
}

export interface PlanSeat { id: string; label: string; x: number; z: number; facing: number; height: number }

export interface ApartmentPlan {
  layout: Exclude<LoungeLayout, "classic">;
  label: string;
  halfX: number;
  halfZ: number;
  height: number;
  rooms: PlanRoom[];
  walls: PlanWall[];
  seats: PlanSeat[];
  /** Furniture you walk round, not through (walls are added from `walls`). */
  furniture: Box[];
  tv: { x: number; z: number; height: number };
  focus: Spot;
  spawn: Spot;
  /** Where the crowd gathers first. */
  centre: Spot;
}

/** A walkable gap in a wall, between two rooms. */
export interface PlanDoor { a: string; b: string; x: number; z: number; /** The wall runs along x (you cross it going along z), or along z. */ along: "x" | "z" }

export const headingTo = (from: Spot, to: Spot) => Math.atan2(to.x - from.x, -(to.z - from.z));
const r2 = (v: number) => Math.round(v * 100) / 100;
const seat = (id: string, label: string, x: number, z: number, facing: number | Spot, height = 0.45): PlanSeat =>
  ({ id, label, x: r2(x), z: r2(z), facing: typeof facing === "number" ? facing : headingTo({ x, z }, facing), height });
const around = (prefix: string, label: string, centre: Spot, spots: Array<[number, number]>, height = 0.45) =>
  spots.map(([dx, dz], i) => seat(`${prefix}-${i}`, label, centre.x + dx, centre.z + dz, centre, height));

/** Walls are this thick; bodies keep `WALL_PAD` from their faces. */
export const WALL_THICK = 0.14;
const WALL_PAD = 0.2;
const walkable = (o: Opening) => o.kind === "door" || o.kind === "glass" || o.kind === "arch";

/* ---------- the purple flat: a 90s walk-up in the Village ---------- */

const PURPLE_DINING = { x: -1.2, z: 2.2 };
const PURPLE_COFFEE = { x: 3, z: 3.3 };
const PURPLE_BALCONY_TABLE = { x: 6.6, z: 3.2 };

export const PURPLE: ApartmentPlan = {
  layout: "purple",
  label: "Purple apartment",
  halfX: 8,
  halfZ: 6,
  height: 2.8,
  rooms: [
    { id: "main", label: "Living room & kitchen", x0: -8, x1: 5, z0: -1.5, z1: 6, floor: "wood", paint: "#9483c9" },
    { id: "bed-a", label: "Big bedroom", x0: -8, x1: -2.5, z0: -6, z1: -1.5, floor: "wood", paint: "#c7b3dd" },
    { id: "bath", label: "Bathroom", x0: -2.5, x1: 0.8, z0: -6, z1: -1.5, floor: "checker", paint: "#bfe3dc" },
    { id: "bed-b", label: "Second bedroom", x0: 0.8, x1: 8, z0: -6, z1: -1.5, floor: "wood", paint: "#ead9ad" },
    { id: "balcony", label: "Balcony", x0: 5, x1: 8, z0: -1.5, z1: 6, floor: "deck", paint: "#8a8f99", open: true },
  ],
  walls: [
    // Bedrooms and bathroom off the big room, along its north side; the second bedroom looks onto the balcony.
    { x0: -8, z0: -1.5, x1: 8, z1: -1.5, openings: [{ at: -3.8, width: 1.05, kind: "door" }, { at: -0.9, width: 0.95, kind: "door" }, { at: 2.2, width: 1.05, kind: "door" }, { at: 6.5, width: 1.4, kind: "window" }] },
    { x0: -2.5, z0: -6, x1: -2.5, z1: -1.5 },
    { x0: 0.8, z0: -6, x1: 0.8, z1: -1.5 },
    // The big room's east wall: tall windows and a glass door onto the balcony.
    { x0: 5, z0: -1.5, x1: 5, z1: 6, openings: [{ at: 0.3, width: 1.2, kind: "glass" }, { at: 2.6, width: 2.0, kind: "window", sill: 0.55, top: 2.45 }, { at: 4.8, width: 1.4, kind: "window", sill: 0.55, top: 2.45 }] },
    // The outside.
    { x0: -8, z0: -6, x1: 8, z1: -6, outer: true, openings: [{ at: -5.3, width: 1.6, kind: "window" }, { at: -0.9, width: 0.6, kind: "window", sill: 1.5 }, { at: 3.2, width: 1.6, kind: "window" }] },
    { x0: -8, z0: -6, x1: -8, z1: 6, outer: true },
    { x0: -8, z0: 6, x1: 5, z1: 6, outer: true, openings: [{ at: -3, width: 1.0, kind: "front" }] },
    { x0: 8, z0: -6, x1: 8, z1: -1.5, outer: true, openings: [{ at: -3.8, width: 1.6, kind: "window" }] },
    { x0: 8, z0: -1.5, x1: 8, z1: 6, outer: true, railing: true },
    { x0: 5, z0: 6, x1: 8, z1: 6, outer: true, railing: true },
  ],
  seats: [
    // Best first: the couch, the armchairs, the table, the counter; the bedrooms last.
    seat("couch-1", "Couch", 2.2, 2.0, Math.PI), seat("couch-2", "Couch", 3, 2.0, Math.PI), seat("couch-3", "Couch", 3.8, 2.0, Math.PI),
    seat("arm-1", "Armchair", 1.15, 3.35, PURPLE_COFFEE),
    seat("arm-2", "Big armchair", 4.5, 3.6, PURPLE_COFFEE),
    ...around("dine", "Dining chair", PURPLE_DINING, [[-0.4, -0.72], [0.4, -0.72], [-0.4, 0.72], [0.4, 0.72], [-1.1, 0], [1.1, 0]]),
    ...[0.9, 1.8, 2.7].map((z, i) => seat(`stool-${i}`, "Kitchen stool", -4.4, z, -Math.PI / 2, 0.7)),
    ...around("balc", "Balcony chair", PURPLE_BALCONY_TABLE, [[0, -0.75], [0, 0.75]]),
    seat("bed-a-1", "Bed", -5.7, -4.55, Math.PI, 0.55), seat("bed-a-2", "Bed", -4.9, -4.55, Math.PI, 0.55),
    seat("bed-b-1", "Bed", 2.8, -4.55, Math.PI, 0.55), seat("bed-b-2", "Bed", 3.6, -4.55, Math.PI, 0.55),
    seat("bed-b-chair", "Reading chair", 6.7, -2.6, { x: 3.2, z: -4.2 }),
    seat("bath-tub", "Edge of the bath", -1.65, -4.95, Math.PI, 0.5),
    seat("bath-loo", "Toilet (lid down)", 0.3, -5.35, Math.PI, 0.45),
  ],
  furniture: [
    { x0: -8, x1: -7.35, z0: -1.5, z1: 3.0 }, // counters, stove and fridge along the west wall
    { x0: -8, x1: -5.2, z0: -1.5, z1: -0.85 }, // and along the north
    { x0: -5.4, x1: -4.8, z0: 0.4, z1: 3.2 }, // the breakfast bar
    { x0: -2.0, x1: -0.4, z0: 1.75, z1: 2.65 }, // dining table
    { x0: 1.7, x1: 4.3, z0: 1.55, z1: 2.5 }, // couch
    { x0: 2.45, x1: 3.55, z0: 3.0, z1: 3.6 }, // coffee table
    { x0: 2.1, x1: 3.9, z0: 5.5, z1: 6 }, // TV stand
    { x0: 0.75, x1: 1.55, z0: 2.95, z1: 3.75 }, // armchair
    { x0: 4.1, x1: 4.9, z0: 3.2, z1: 4.0 }, // big armchair
    { x0: -6.1, x1: -4.5, z0: -6, z1: -3.85 }, // big bedroom: bed
    { x0: -8, x1: -7.45, z0: -4.6, z1: -3.2 }, // dresser
    { x0: -2.5, x1: -0.8, z0: -6, z1: -5.2 }, // bath
    { x0: 0.05, x1: 0.55, z0: -6, z1: -5.45 }, // toilet
    { x0: -2.5, x1: -2.0, z0: -3.4, z1: -2.5 }, // basin
    { x0: 2.4, x1: 4.0, z0: -6, z1: -3.85 }, // second bedroom: bed
    { x0: 6.9, x1: 8, z0: -6, z1: -5.3 }, // desk
    { x0: 4.6, x1: 5.8, z0: -6, z1: -5.6 }, // bookcase
    { x0: 6.3, x1: 6.9, z0: 2.9, z1: 3.5 }, // balcony table
  ],
  tv: { x: 3, z: 5.72, height: 1.25 },
  focus: PURPLE_COFFEE,
  spawn: { x: -3, z: 5.2 },
  centre: { x: 1.5, z: 4 },
};

/* ---------- the uptown flat: brick red, a bay window, a kitchen through the hatch ---------- */

const UWS_DINING = { x: 0.6, z: 1.2 };
const UWS_KITCHEN_TABLE = { x: -4.8, z: 3.6 };
const UWS_TV = { x: 7.3, z: 2 };

export const UPPER_WEST: ApartmentPlan = {
  layout: "upperwest",
  label: "Upper West Side apartment",
  halfX: 7.5,
  halfZ: 6,
  height: 2.9,
  rooms: [
    { id: "living", label: "Living room", x0: -2.5, x1: 7.5, z0: -2, z1: 6, floor: "darkwood", paint: "#b4654a" },
    { id: "kitchen", label: "Kitchen", x0: -7.5, x1: -2.5, z0: -2, z1: 6, floor: "checker", paint: "#ecdca8" },
    { id: "bed-a", label: "Front bedroom", x0: -7.5, x1: -0.5, z0: -6, z1: -2, floor: "wood", paint: "#93abbd" },
    { id: "bath", label: "Bathroom", x0: -0.5, x1: 2.5, z0: -6, z1: -2, floor: "tile", paint: "#e9eef0" },
    { id: "bed-b", label: "Back bedroom", x0: 2.5, x1: 7.5, z0: -6, z1: -2, floor: "wood", paint: "#7d8b68" },
  ],
  walls: [
    { x0: -7.5, z0: -2, x1: 7.5, z1: -2, openings: [{ at: -1.45, width: 1.0, kind: "door" }, { at: 0.9, width: 0.95, kind: "door" }, { at: 3.35, width: 1.05, kind: "door" }] },
    { x0: -0.5, z0: -6, x1: -0.5, z1: -2 },
    { x0: 2.5, z0: -6, x1: 2.5, z1: -2 },
    // The kitchen: an archway in, and the hatch you pass plates (and gossip) through.
    { x0: -2.5, z0: -2, x1: -2.5, z1: 6, openings: [{ at: 0.6, width: 1.2, kind: "arch" }, { at: 3.5, width: 1.6, kind: "hatch", sill: 1.0, top: 1.9 }] },
    { x0: -7.5, z0: -6, x1: 7.5, z1: -6, outer: true, openings: [{ at: -4, width: 1.6, kind: "window" }, { at: 1.0, width: 0.6, kind: "window", sill: 1.5 }, { at: 5, width: 1.6, kind: "window" }] },
    { x0: -7.5, z0: -6, x1: -7.5, z1: 6, outer: true, openings: [{ at: 4.6, width: 1.2, kind: "window" }] },
    // The bay: three tall windows over the street, and the front door in the corner.
    { x0: -7.5, z0: 6, x1: 7.5, z1: 6, outer: true, openings: [{ at: -5, width: 1.4, kind: "window" }, { at: -0.6, width: 1.1, kind: "window", sill: 0.5, top: 2.5 }, { at: 0.75, width: 1.1, kind: "window", sill: 0.5, top: 2.5 }, { at: 2.1, width: 1.1, kind: "window", sill: 0.5, top: 2.5 }, { at: 6.4, width: 1.0, kind: "front" }] },
    { x0: 7.5, z0: -6, x1: 7.5, z1: 6, outer: true, openings: [{ at: -4, width: 1.3, kind: "window" }] },
  ],
  seats: [
    ...[1.2, 2.0, 2.8].map((z, i) => seat(`couch-${i + 1}`, "Couch", 3.7, z, Math.PI / 2)),
    seat("arm-1", "Armchair", 5.3, 4.1, UWS_TV),
    seat("win-1", "Window seat", 0.15, 5.55, 0), seat("win-2", "Window seat", 1.35, 5.55, 0),
    ...around("dine", "Dining chair", UWS_DINING, [[0, -0.8], [0.8, 0], [0, 0.8], [-0.8, 0]]),
    seat("hatch-1", "Stool at the hatch", -2.0, 3.1, -Math.PI / 2, 0.7), seat("hatch-2", "Stool at the hatch", -2.0, 3.9, -Math.PI / 2, 0.7),
    seat("desk", "Desk chair", 6.75, -0.85, 0),
    ...around("ktable", "Kitchen chair", UWS_KITCHEN_TABLE, [[-0.75, 0], [0.75, 0], [0, -0.65], [0, 0.65]]),
    seat("bed-a-1", "Bed", -4.4, -4.55, Math.PI, 0.55), seat("bed-a-2", "Bed", -3.6, -4.55, Math.PI, 0.55),
    seat("bed-b-1", "Bed", 4.6, -4.55, Math.PI, 0.55), seat("bed-b-2", "Bed", 5.4, -4.55, Math.PI, 0.55),
    seat("bed-b-chair", "Reading chair", 7.0, -2.65, { x: 5, z: -4.3 }),
    seat("bath-tub", "Edge of the bath", 0.35, -4.95, Math.PI, 0.5),
    seat("bath-loo", "Toilet (lid down)", 1.95, -5.35, Math.PI, 0.45),
  ],
  furniture: [
    { x0: 3.2, x1: 4.15, z0: 0.65, z1: 3.35 }, // couch
    { x0: 4.7, x1: 5.3, z0: 1.4, z1: 2.6 }, // coffee table
    { x0: 7.0, x1: 7.5, z0: 1.1, z1: 2.9 }, // TV unit
    { x0: 4.9, x1: 5.7, z0: 3.7, z1: 4.5 }, // armchair
    { x0: -0.7, x1: 2.6, z0: 5.35, z1: 6 }, // window seat
    { x0: 0.1, x1: 1.1, z0: 0.7, z1: 1.7 }, // dining table
    { x0: 6.0, x1: 7.5, z0: -2, z1: -1.4 }, // desk
    { x0: 4.3, x1: 5.9, z0: -2, z1: -1.62 }, // bookcase
    { x0: -7.5, x1: -6.9, z0: -2, z1: 3.2 }, // counters and fridge
    { x0: -7.5, x1: -4.6, z0: -2, z1: -1.4 },
    { x0: -3.55, x1: -2.6, z0: -2, z1: -1.25 }, // fridge
    { x0: -3.1, x1: -2.5, z0: 2.7, z1: 4.3 }, // the counter under the hatch
    { x0: -5.3, x1: -4.3, z0: 3.2, z1: 4.0 }, // kitchen table
    { x0: -4.8, x1: -3.2, z0: -6, z1: -3.85 }, // front bedroom: bed
    { x0: -7.5, x1: -6.95, z0: -4.4, z1: -3.0 }, // dresser
    { x0: -0.5, x1: 1.2, z0: -6, z1: -5.2 }, // bath
    { x0: 1.7, x1: 2.2, z0: -6, z1: -5.45 }, // toilet
    { x0: 2.0, x1: 2.5, z0: -3.4, z1: -2.5 }, // basin
    { x0: 4.2, x1: 5.8, z0: -6, z1: -3.85 }, // back bedroom: bed
  ],
  tv: { x: UWS_TV.x, z: UWS_TV.z, height: 1.35 },
  focus: { x: 5, z: 2 },
  spawn: { x: 6.4, z: 5.2 },
  centre: { x: 2, z: 3 },
};

export const APARTMENTS: Record<Exclude<LoungeLayout, "classic">, ApartmentPlan> = { purple: PURPLE, upperwest: UPPER_WEST };

/* ---------- the maths every client shares ---------- */

const alongX = (wall: PlanWall) => wall.z0 === wall.z1;

/** The walls as solid boxes, with gaps where the doors are. */
export function wallSolids(plan: ApartmentPlan): Box[] {
  const boxes: Box[] = [];
  const pad = WALL_THICK / 2 + WALL_PAD;
  for (const wall of plan.walls) {
    if (wall.outer) continue; // the flat's bounds hold people in
    const horizontal = alongX(wall);
    const start = horizontal ? Math.min(wall.x0, wall.x1) : Math.min(wall.z0, wall.z1);
    const end = horizontal ? Math.max(wall.x0, wall.x1) : Math.max(wall.z0, wall.z1);
    const gaps = (wall.openings ?? []).filter(walkable).map((o) => [o.at - o.width / 2, o.at + o.width / 2] as const).sort((a, b) => a[0] - b[0]);
    let from = start;
    for (const [g0, g1] of [...gaps, [end, end] as const]) {
      if (g0 > from + 0.01) {
        boxes.push(horizontal
          ? { x0: from, x1: g0, z0: wall.z0 - pad, z1: wall.z0 + pad }
          : { x0: wall.x0 - pad, x1: wall.x0 + pad, z0: from, z1: g0 });
      }
      from = Math.max(from, g1);
    }
  }
  return boxes;
}

/** The room a point is in (the nearest one, if it is in a wall). */
export function roomAt(rooms: PlanRoom[], spot: Spot): PlanRoom {
  let best = rooms[0];
  let bestDistance = Infinity;
  for (const room of rooms) {
    const dx = Math.max(room.x0 - spot.x, 0, spot.x - room.x1);
    const dz = Math.max(room.z0 - spot.z, 0, spot.z - room.z1);
    const distance = Math.hypot(dx, dz);
    if (distance === 0) return room;
    if (distance < bestDistance) { best = room; bestDistance = distance; }
  }
  return best;
}

/** Every walkable gap between two rooms. */
export function planDoors(plan: ApartmentPlan): PlanDoor[] {
  const doors: PlanDoor[] = [];
  for (const wall of plan.walls) {
    if (wall.outer) continue;
    for (const opening of wall.openings ?? []) {
      if (!walkable(opening)) continue;
      const horizontal = alongX(wall);
      const x = horizontal ? opening.at : wall.x0;
      const z = horizontal ? wall.z0 : opening.at;
      const a = roomAt(plan.rooms, horizontal ? { x, z: z - 0.4 } : { x: x - 0.4, z });
      const b = roomAt(plan.rooms, horizontal ? { x, z: z + 0.4 } : { x: x + 0.4, z });
      if (a.id !== b.id) doors.push({ a: a.id, b: b.id, x, z, along: horizontal ? "x" : "z" });
    }
  }
  return doors;
}

/**
 * The way from one spot to another: straight within a room, otherwise to each
 * door on the shortest run of rooms, through it, and on.
 */
export function routeThrough(rooms: PlanRoom[], doors: PlanDoor[], from: Spot, to: Spot): Spot[] {
  const start = roomAt(rooms, from).id;
  const goal = roomAt(rooms, to).id;
  if (start === goal) return [to];
  const previous = new Map<string, { room: string; door: PlanDoor }>();
  const queue = [start];
  const seen = new Set([start]);
  while (queue.length) {
    const room = queue.shift()!;
    if (room === goal) break;
    for (const door of doors) {
      const next = door.a === room ? door.b : door.b === room ? door.a : null;
      if (!next || seen.has(next)) continue;
      seen.add(next);
      previous.set(next, { room, door });
      queue.push(next);
    }
  }
  if (!previous.has(goal)) return [to];
  const steps: Array<{ from: string; door: PlanDoor }> = [];
  for (let room = goal; room !== start;) {
    const step = previous.get(room)!;
    steps.unshift({ from: step.room, door: step.door });
    room = step.room;
  }
  const path: Spot[] = [];
  for (const { from: room, door } of steps) {
    // Which side of the door we start on: the side of the room we are leaving.
    const here = rooms.find((r) => r.id === room)!;
    const sign = door.along === "x" ? (here.z0 + here.z1 < 2 * door.z ? -1 : 1) : (here.x0 + here.x1 < 2 * door.x ? -1 : 1);
    const before = door.along === "x" ? { x: door.x, z: door.z + sign * 0.6 } : { x: door.x + sign * 0.6, z: door.z };
    const after = door.along === "x" ? { x: door.x, z: door.z - sign * 0.6 } : { x: door.x - sign * 0.6, z: door.z };
    path.push(before, after);
  }
  path.push(to);
  return path;
}
