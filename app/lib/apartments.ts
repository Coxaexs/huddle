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
   * door: a doorway with a door in it, shut until someone walks up to it; glass: the same, glazed
   * (onto a balcony); arch: an open archway; window: glass from `sill` up; hatch: an open hole from
   * `sill` up (a kitchen pass-through); shut: a door that stays shut (a neighbour's).
   */
  kind: "door" | "glass" | "arch" | "window" | "hatch" | "shut";
  sill?: number;
  top?: number;
  /** The room the door swings into (default: the smaller one). */
  into?: string;
  /** A flat's front door: its paint, the number on it, and (the purple one) a little gilt frame round the peephole. */
  front?: { colour: string; number: string; peepFrame?: boolean };
}

export interface PlanWall {
  /** Axis-aligned: x0 === x1 (runs north-south) or z0 === z1 (runs east-west). */
  x0: number; z0: number; x1: number; z1: number;
  openings?: Opening[];
  /** On the edge of the building: brick outside, the city beyond its windows. */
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

/* ---------- the purple flat: a 90s walk-up in the Village, the flat across the hall, the corridor between ---------- */

// The purple flat (east of the corridor).
const M_DINING = { x: 6.2, z: -3.4 };
const M_COFFEE = { x: 10.6, z: 0.35 };
const M_BALCONY_TABLE = { x: 15.1, z: -0.9 };
// The flat across the hall (west of it).
const J_TV = { x: -7.6, z: 2.35 };

export const PURPLE: ApartmentPlan = {
  layout: "purple",
  label: "Purple apartment",
  halfX: 16.6,
  halfZ: 7,
  height: 2.8,
  rooms: [
    { id: "main", label: "Living room & kitchen", x0: 1.2, x1: 13.6, z0: -6.5, z1: 2.5, floor: "wood", paint: "#9483c9" },
    { id: "bed-a", label: "Big bedroom", x0: 1.2, x1: 6.2, z0: 2.5, z1: 7, floor: "wood", paint: "#c7b3dd" },
    { id: "bath", label: "Bathroom", x0: 6.2, x1: 8.6, z0: 2.5, z1: 7, floor: "checker", paint: "#bfe3dc" },
    { id: "bed-b", label: "Second bedroom", x0: 8.6, x1: 13.6, z0: 2.5, z1: 7, floor: "wood", paint: "#ead9ad" },
    { id: "balcony", label: "Balcony", x0: 13.6, x1: 16.6, z0: -3.5, z1: 1.8, floor: "deck", paint: "#8a8f99", open: true },
    { id: "hall", label: "Corridor", x0: -1.2, x1: 1.2, z0: -6.5, z1: 7, floor: "tile", paint: "#d8c69c" },
    { id: "across", label: "Across the hall", x0: -11.4, x1: -1.2, z0: -6.5, z1: 2.5, floor: "wood", paint: "#e6dfcc" },
    { id: "across-bed-a", label: "Bedroom across the hall", x0: -11.4, x1: -6.6, z0: 2.5, z1: 7, floor: "wood", paint: "#b9c6cf" },
    { id: "across-bath", label: "Bathroom across the hall", x0: -6.6, x1: -4.2, z0: 2.5, z1: 7, floor: "tile", paint: "#e9eef0" },
    { id: "across-bed-b", label: "Small bedroom across the hall", x0: -4.2, x1: -1.2, z0: 2.5, z1: 7, floor: "wood", paint: "#cdb89a" },
  ],
  walls: [
    // The corridor, the two front doors facing each other across it.
    { x0: 1.2, z0: -6.5, x1: 1.2, z1: 7, openings: [{ at: -3.8, width: 1.0, kind: "door", into: "main", front: { colour: "#6b3fa0", number: "20", peepFrame: true } }] },
    { x0: -1.2, z0: -6.5, x1: -1.2, z1: 7, openings: [{ at: -3.8, width: 1.0, kind: "door", into: "across", front: { colour: "#7a4b2e", number: "19" } }] },
    { x0: -1.2, z0: -6.5, x1: 1.2, z1: -6.5, outer: true, openings: [{ at: 0, width: 1.0, kind: "window", sill: 1.0 }] },
    { x0: -1.2, z0: 7, x1: 1.2, z1: 7, outer: true },
    // The purple flat: bedrooms and bathroom side by side off the big room, big windows and the balcony door.
    { x0: 1.2, z0: 2.5, x1: 13.6, z1: 2.5, openings: [{ at: 3.2, width: 1.0, kind: "door" }, { at: 7.4, width: 0.9, kind: "door" }, { at: 9.2, width: 1.0, kind: "door" }] },
    { x0: 6.2, z0: 2.5, x1: 6.2, z1: 7 },
    { x0: 8.6, z0: 2.5, x1: 8.6, z1: 7 },
    { x0: 13.6, z0: -6.5, x1: 13.6, z1: 7, outer: true, openings: [{ at: -5.0, width: 1.3, kind: "window" }, { at: -2.4, width: 1.0, kind: "glass", into: "balcony" }, { at: 0.5, width: 2.0, kind: "window", sill: 0.5, top: 2.5 }, { at: 4.8, width: 1.4, kind: "window" }] },
    { x0: 1.2, z0: -6.5, x1: 13.6, z1: -6.5, outer: true, openings: [{ at: 6.4, width: 1.4, kind: "window", sill: 1.15 }, { at: 11.8, width: 1.6, kind: "window" }] },
    { x0: 1.2, z0: 7, x1: 13.6, z1: 7, outer: true, openings: [{ at: 3.7, width: 1.4, kind: "window" }, { at: 7.4, width: 0.6, kind: "window", sill: 1.5 }, { at: 11.1, width: 1.4, kind: "window" }] },
    { x0: 16.6, z0: -3.5, x1: 16.6, z1: 1.8, outer: true, railing: true },
    { x0: 13.6, z0: -3.5, x1: 16.6, z1: -3.5, outer: true, railing: true },
    { x0: 13.6, z0: 1.8, x1: 16.6, z1: 1.8, outer: true, railing: true },
    // Across the hall: the same plan the other way round.
    { x0: -11.4, z0: 2.5, x1: -1.2, z1: 2.5, openings: [{ at: -9.0, width: 1.0, kind: "door" }, { at: -5.4, width: 0.9, kind: "door" }, { at: -2.7, width: 1.0, kind: "door" }] },
    { x0: -6.6, z0: 2.5, x1: -6.6, z1: 7 },
    { x0: -4.2, z0: 2.5, x1: -4.2, z1: 7 },
    { x0: -11.4, z0: -6.5, x1: -11.4, z1: 7, outer: true, openings: [{ at: -4.8, width: 1.4, kind: "window" }, { at: -0.9, width: 1.4, kind: "window" }, { at: 4.8, width: 1.3, kind: "window" }] },
    { x0: -11.4, z0: -6.5, x1: -1.2, z1: -6.5, outer: true, openings: [{ at: -8.2, width: 1.3, kind: "window", sill: 1.15 }, { at: -3.4, width: 1.4, kind: "window" }] },
    { x0: -11.4, z0: 7, x1: -1.2, z1: 7, outer: true, openings: [{ at: -9.0, width: 1.4, kind: "window" }, { at: -5.4, width: 0.6, kind: "window", sill: 1.5 }, { at: -2.7, width: 1.1, kind: "window" }] },
  ],
  seats: [
    // Best first: the couch, the armchairs, the table; across the hall; the bedrooms last.
    seat("couch-1", "Couch", 9.8, -0.9, Math.PI), seat("couch-2", "Couch", 10.6, -0.9, Math.PI), seat("couch-3", "Couch", 11.4, -0.9, Math.PI),
    seat("arm-1", "Armchair", 12.6, 0.1, M_COFFEE),
    seat("arm-2", "Big armchair", 8.6, 0.1, M_COFFEE),
    ...around("dine", "Dining chair", M_DINING, [[-0.42, -0.75], [0.42, -0.75], [-0.42, 0.75], [0.42, 0.75], [-1.2, 0], [1.2, 0]]),
    seat("recliner-1", "Recliner", -8.3, -0.6, Math.PI), seat("recliner-2", "Recliner", -6.9, -0.6, Math.PI),
    ...[-7.4, -6.6].map((x, i) => seat(`bar-${i}`, "Kitchen stool", x, -3.3, 0, 0.7)),
    ...around("balc", "Balcony chair", M_BALCONY_TABLE, [[0, -0.75], [0, 0.75]]),
    seat("bed-a-1", "Bed", 3.3, 5.45, 0, 0.55), seat("bed-a-2", "Bed", 4.1, 5.45, 0, 0.55),
    seat("bed-b-1", "Bed", 10.7, 5.45, 0, 0.55), seat("bed-b-2", "Bed", 11.5, 5.45, 0, 0.55),
    seat("bath-tub", "Edge of the bath", 7.4, 6.0, 0, 0.5),
    seat("bath-loo", "Toilet (lid down)", 8.25, 4.35, -Math.PI / 2, 0.45),
    seat("across-bed-a-1", "Bed", -9.4, 5.45, 0, 0.55), seat("across-bed-a-2", "Bed", -8.6, 5.45, 0, 0.55),
    seat("across-bed-b", "Bed", -2.7, 5.5, 0, 0.55),
    seat("across-tub", "Edge of the bath", -5.4, 6.0, 0, 0.5),
    seat("across-loo", "Toilet (lid down)", -4.55, 4.35, -Math.PI / 2, 0.45),
  ],
  furniture: [
    // The purple flat.
    { x0: 2.6, x1: 9.4, z0: -6.5, z1: -5.85 }, // kitchen units along the north wall
    { x0: 9.65, x1: 10.8, z0: -6.5, z1: -5.75 }, // fridge
    { x0: 5.4, x1: 7.0, z0: -3.88, z1: -2.92 }, // dining table
    { x0: 9.3, x1: 11.9, z0: -1.35, z1: -0.4 }, // couch
    { x0: 10.05, x1: 11.15, z0: 0.05, z1: 0.65 }, // coffee table
    { x0: 9.9, x1: 11.3, z0: 2.05, z1: 2.5 }, // TV stand
    { x0: 12.2, x1: 13.0, z0: -0.3, z1: 0.5 }, // armchair
    { x0: 8.2, x1: 9.0, z0: -0.3, z1: 0.5 }, // big armchair
    { x0: 2.9, x1: 4.5, z0: 4.9, z1: 7 }, // big bedroom: bed
    { x0: 1.2, x1: 1.75, z0: 3.0, z1: 4.3 }, // dresser
    { x0: 6.55, x1: 8.25, z0: 6.2, z1: 7 }, // bath
    { x0: 8.05, x1: 8.6, z0: 4.1, z1: 4.6 }, // toilet
    { x0: 6.2, x1: 6.7, z0: 3.4, z1: 4.3 }, // basin
    { x0: 10.3, x1: 11.9, z0: 4.9, z1: 7 }, // second bedroom: bed
    { x0: 12.95, x1: 13.6, z0: 2.8, z1: 4.0 }, // desk
    { x0: 8.6, x1: 9.0, z0: 3.1, z1: 4.3 }, // bookcase
    { x0: 14.8, x1: 15.4, z0: -1.2, z1: -0.6 }, // balcony table
    // The corridor: the stairs at the end.
    { x0: -1.2, x1: 1.2, z0: 5.2, z1: 7 },
    // Across the hall.
    { x0: -10.45, x1: -5.95, z0: -6.5, z1: -5.85 }, // kitchen units
    { x0: -11.4, x1: -10.6, z0: -6.5, z1: -5.75 }, // fridge
    { x0: -8.05, x1: -5.95, z0: -4.38, z1: -3.62 }, // the counter they eat at
    { x0: -8.8, x1: -7.8, z0: -1.1, z1: -0.1 }, // recliners
    { x0: -7.4, x1: -6.4, z0: -1.1, z1: -0.1 },
    { x0: -8.05, x1: -7.15, z0: 0.48, z1: 0.92 }, // a low table, mostly pizza boxes
    { x0: -8.3, x1: -6.9, z0: 2.05, z1: 2.5 }, // TV
    { x0: -4.05, x1: -2.75, z0: -2.6, z1: -1.8 }, // foosball
    { x0: -9.8, x1: -8.2, z0: 4.9, z1: 7 }, // beds
    { x0: -3.3, x1: -2.1, z0: 4.9, z1: 7 },
    { x0: -6.25, x1: -4.55, z0: 6.2, z1: 7 }, // bath
    { x0: -4.75, x1: -4.2, z0: 4.1, z1: 4.6 }, // toilet
    { x0: -6.6, x1: -6.1, z0: 3.4, z1: 4.3 }, // basin
  ],
  tv: { x: 10.6, z: 2.25, height: 1.2 },
  focus: M_COFFEE,
  spawn: { x: 2.3, z: -3.8 },
  centre: { x: 8.0, z: -1.5 },
};

/** The TV across the hall: its own screen shows the same as the purple flat's. */
export const PURPLE_SECOND_TV = J_TV;

/* ---------- the uptown flat: brick red, a bay window, a kitchen through the hatch ---------- */

const UWS_DINING = { x: 0.6, z: 1.2 };
const UWS_KITCHEN_TABLE = { x: -4.8, z: 3.6 };
const UWS_TV = { x: 7.3, z: 2 };

export const UPPER_WEST: ApartmentPlan = {
  layout: "upperwest",
  label: "Upper West Side apartment",
  halfX: 7.5,
  halfZ: 9.2,
  height: 2.9,
  rooms: [
    { id: "living", label: "Living room", x0: -2.5, x1: 7.5, z0: -2, z1: 6, floor: "darkwood", paint: "#b4654a" },
    { id: "kitchen", label: "Kitchen", x0: -7.5, x1: -2.5, z0: -2, z1: 6, floor: "checker", paint: "#ecdca8" },
    { id: "bed-a", label: "Front bedroom", x0: -7.5, x1: -0.5, z0: -6, z1: -2, floor: "wood", paint: "#93abbd" },
    { id: "bath", label: "Bathroom", x0: -0.5, x1: 2.5, z0: -6, z1: -2, floor: "tile", paint: "#e9eef0" },
    { id: "bed-b", label: "Back bedroom", x0: 2.5, x1: 7.5, z0: -6, z1: -2, floor: "wood", paint: "#7d8b68" },
    { id: "landing", label: "Stair landing", x0: 3.6, x1: 7.5, z0: 6, z1: 9.2, floor: "checker", paint: "#cbb994" },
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
    { x0: -7.5, z0: 6, x1: 7.5, z1: 6, outer: true, openings: [{ at: -5, width: 1.4, kind: "window" }, { at: -0.6, width: 1.1, kind: "window", sill: 0.5, top: 2.5 }, { at: 0.75, width: 1.1, kind: "window", sill: 0.5, top: 2.5 }, { at: 2.1, width: 1.1, kind: "window", sill: 0.5, top: 2.5 }, { at: 6.4, width: 1.0, kind: "door", into: "living", front: { colour: "#3e2a1e", number: "3" } }] },
    // Out on the landing: the stairs, the neighbours' door, a window.
    { x0: 3.6, z0: 6, x1: 3.6, z1: 9.2, outer: true, openings: [{ at: 7.8, width: 1.0, kind: "window", sill: 1.0 }] },
    { x0: 3.6, z0: 9.2, x1: 7.5, z1: 9.2, outer: true, openings: [{ at: 4.6, width: 1.0, kind: "shut", front: { colour: "#5a2a22", number: "4" } }] },
    { x0: 7.5, z0: 6, x1: 7.5, z1: 9.2, outer: true },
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
    { x0: 6.1, x1: 7.5, z0: 7.0, z1: 9.2 }, // the stairs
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
/** Inside one of the rooms (not in a wall, not outside the building). */
export const inRoom = (rooms: PlanRoom[], spot: Spot) => rooms.some((r) => spot.x > r.x0 && spot.x < r.x1 && spot.z > r.z0 && spot.z < r.z1);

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

/**
 * A walk round the furniture and through the doors: the shortest way over a 25 cm
 * grid of the flat, then straightened wherever a straight line is clear. Null when there is
 * no way (the view then walks straight, as everywhere else).
 */
export function findPath(solids: Box[], bounds: { halfX: number; halfZ: number }, from: Spot, to: Spot, rooms?: PlanRoom[]): Spot[] | null {
  const cell = 0.25;
  const clear = 0.16;
  const cols = Math.floor((bounds.halfX * 2) / cell);
  const rows = Math.floor((bounds.halfZ * 2) / cell);
  const xAt = (c: number) => -bounds.halfX + (c + 0.5) * cell;
  const zAt = (r: number) => -bounds.halfZ + (r + 0.5) * cell;
  const blockedAt = (x: number, z: number, pad = clear) =>
    solids.some((b) => x > b.x0 - pad && x < b.x1 + pad && z > b.z0 - pad && z < b.z1 + pad) || (rooms ? !inRoom(rooms, { x, z }) : false);
  const blocked = new Uint8Array(cols * rows);
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) blocked[r * cols + c] = blockedAt(xAt(c), zAt(r)) ? 1 : 0;
  const cellOf = (p: Spot) => [Math.max(0, Math.min(cols - 1, Math.floor((p.x + bounds.halfX) / cell))), Math.max(0, Math.min(rows - 1, Math.floor((p.z + bounds.halfZ) / cell)))] as const;
  /** The nearest open cell to a spot (you may start on the couch, or aim at a chair). */
  const nearestOpen = (p: Spot) => {
    const [c0, r0] = cellOf(p);
    for (let reach = 0; reach < 12; reach++) {
      let best = -1;
      let bestDistance = Infinity;
      for (let r = r0 - reach; r <= r0 + reach; r++) {
        for (let c = c0 - reach; c <= c0 + reach; c++) {
          if (r < 0 || c < 0 || r >= rows || c >= cols || blocked[r * cols + c]) continue;
          const d = Math.hypot(xAt(c) - p.x, zAt(r) - p.z);
          if (d < bestDistance) { bestDistance = d; best = r * cols + c; }
        }
      }
      if (best >= 0) return best;
    }
    return -1;
  };
  const start = nearestOpen(from);
  if (start < 0) return null;
  const cost = new Float64Array(cols * rows).fill(Infinity);
  const came = new Int32Array(cols * rows).fill(-1);
  cost[start] = 0;
  // A small binary heap of [cost, cell].
  const heap: Array<[number, number]> = [[0, start]];
  const push = (item: [number, number]) => {
    heap.push(item);
    for (let i = heap.length - 1; i > 0;) {
      const parent = (i - 1) >> 1;
      if (heap[parent][0] <= heap[i][0]) break;
      [heap[parent], heap[i]] = [heap[i], heap[parent]];
      i = parent;
    }
  };
  const pop = () => {
    const top = heap[0];
    const last = heap.pop()!;
    if (heap.length) {
      heap[0] = last;
      for (let i = 0; ;) {
        const l = i * 2 + 1;
        const r = l + 1;
        let m = i;
        if (l < heap.length && heap[l][0] < heap[m][0]) m = l;
        if (r < heap.length && heap[r][0] < heap[m][0]) m = r;
        if (m === i) break;
        [heap[m], heap[i]] = [heap[i], heap[m]];
        i = m;
      }
    }
    return top;
  };
  const steps = [[1, 0, 1], [-1, 0, 1], [0, 1, 1], [0, -1, 1], [1, 1, Math.SQRT2], [1, -1, Math.SQRT2], [-1, 1, Math.SQRT2], [-1, -1, Math.SQRT2]] as const;
  // Every cell you can get to (the flat is small), then the one of those nearest where you are going:
  // a chair in a corner is reached from its open side, never through the bed.
  const done = new Uint8Array(cols * rows);
  while (heap.length) {
    const [, current] = pop();
    if (done[current]) continue;
    done[current] = 1;
    const cx = current % cols;
    const cz = Math.floor(current / cols);
    for (const [dx, dz, length] of steps) {
      const nx = cx + dx;
      const nz = cz + dz;
      if (nx < 0 || nz < 0 || nx >= cols || nz >= rows) continue;
      const next = nz * cols + nx;
      if (blocked[next]) continue;
      // No cutting a corner between two blocked cells.
      if (dx && dz && (blocked[cz * cols + nx] || blocked[nz * cols + cx])) continue;
      const through = cost[current] + length;
      if (through >= cost[next]) continue;
      cost[next] = through;
      came[next] = current;
      push([through, next]);
    }
  }
  let goal = -1;
  let goalDistance = Infinity;
  for (let at = 0; at < cols * rows; at++) {
    if (!done[at]) continue;
    const d = Math.hypot(xAt(at % cols) - to.x, zAt(Math.floor(at / cols)) - to.z);
    if (d < goalDistance - 1e-9) { goalDistance = d; goal = at; }
  }
  if (goal < 0) return null;
  const cells: Spot[] = [];
  for (let at = goal; at !== -1; at = came[at]) cells.unshift({ x: xAt(at % cols), z: zAt(Math.floor(at / cols)) });
  // Straighten: from each point, on to the farthest one in plain sight.
  const sight = (a: Spot, b: Spot) => {
    const n = Math.ceil(Math.hypot(b.x - a.x, b.z - a.z) / 0.08);
    for (let i = 1; i < n; i++) if (blockedAt(a.x + ((b.x - a.x) * i) / n, a.z + ((b.z - a.z) * i) / n, clear - 0.04)) return false;
    return true;
  };
  const path: Spot[] = [];
  let anchor = cells[0];
  let i = 0;
  while (i < cells.length - 1) {
    let j = cells.length - 1;
    while (j > i + 1 && !sight(anchor, cells[j])) j--;
    anchor = cells[j];
    path.push({ x: Math.round(anchor.x * 100) / 100, z: Math.round(anchor.z * 100) / 100 });
    i = j;
  }
  path.push(to);
  return path;
}
