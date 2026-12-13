import { describe, expect, it } from "vitest";
import { APARTMENTS, planDoors, roomAt, routeThrough, wallSolids } from "./apartments";
import { clampPose, defaultPoses, hearFrom, routeTo, stepTo, venueById } from "./living-room";

const inside = (p: { x: number; z: number }, b: { x0: number; x1: number; z0: number; z1: number }) => p.x > b.x0 && p.x < b.x1 && p.z > b.z0 && p.z < b.z1;

describe.each(Object.values(APARTMENTS))("$label", (plan) => {
  const venue = venueById("lounge", plan.layout);

  it("is the living room when the server picks it, and the classic room otherwise", () => {
    expect(venue.plan).toBe(plan);
    expect(venueById("lounge").plan).toBeUndefined();
    expect(venueById("cinema", plan.layout).id).toBe("cinema");
  });

  it("joins every room to the rest through doors", () => {
    const doors = planDoors(plan);
    const reached = new Set([plan.rooms[0].id]);
    for (let changed = true; changed;) {
      changed = false;
      for (const d of doors) {
        if (reached.has(d.a) !== reached.has(d.b)) { reached.add(d.a); reached.add(d.b); changed = true; }
      }
    }
    expect([...reached].sort()).toEqual(plan.rooms.map((r) => r.id).sort());
  });

  it("puts no seat, spawn or crowd spot inside a wall", () => {
    const walls = wallSolids(plan);
    for (const spot of [...plan.seats, plan.spawn, ...venue.crowd]) {
      expect(walls.some((w) => inside(spot, w)), JSON.stringify(spot)).toBe(false);
      expect(Math.abs(spot.x)).toBeLessThan(plan.halfX);
      expect(Math.abs(spot.z)).toBeLessThan(plan.halfZ);
    }
    expect(new Set(plan.seats.map((s) => s.id)).size).toBe(plan.seats.length);
  });

  it("walks from the front door to every seat without walking through a wall", () => {
    const walls = wallSolids(plan);
    for (const seat of plan.seats) {
      let pose = { x: plan.spawn.x, z: plan.spawn.z, facing: 0, seat: null as string | null };
      for (const goal of routeTo(venue, pose, seat)) {
        // Step along like the view does; a wall stops you.
        for (let i = 0; i < 400 && Math.hypot(goal.x - pose.x, goal.z - pose.z) > 0.05; i++) {
          const d = Math.hypot(goal.x - pose.x, goal.z - pose.z);
          const step = Math.min(d, 0.04);
          const next = stepTo(pose, { x: pose.x + ((goal.x - pose.x) / d) * step, z: pose.z + ((goal.z - pose.z) / d) * step }, venue);
          expect(walls.some((w) => inside(next, w) && !inside(pose, w)), `${seat.id} via ${JSON.stringify(goal)}`).toBe(false);
          if (next.x === pose.x && next.z === pose.z) break;
          pose = next;
        }
      }
      // Furniture may stop you short of the seat (you sit by clicking it), but you end up in its room.
      expect(roomAt(plan.rooms, pose).id, seat.id).toBe(roomAt(plan.rooms, seat).id);
    }
  });

  it("muffles a voice from another room, not one in the same room", () => {
    const [a, b] = plan.rooms;
    const centre = (r: typeof a) => ({ x: (r.x0 + r.x1) / 2, z: (r.z0 + r.z1) / 2, facing: 0, seat: null });
    const same = hearFrom(centre(a), { ...centre(a), x: centre(a).x + 1 }, undefined, venue);
    const through = hearFrom(centre(a), centre(b), undefined, venue);
    expect(same.cutoff).toBeGreaterThan(1400);
    expect(through.cutoff).toBeLessThanOrEqual(1400);
    expect(through.privacy).toBeLessThan(same.privacy);
  });

  it("seats people on the couch first", () => {
    const poses = defaultPoses(["a", "b"], new Map(), venue);
    expect(poses.get("a")?.seat).toBe(plan.seats[0].id);
    expect(clampPose({ x: 99, z: -99, facing: 0 }, venue)).toMatchObject({ x: plan.halfX - 0.35, z: -plan.halfZ + 0.35 });
  });
});

describe("routeThrough", () => {
  it("goes straight within a room and door by door between rooms", () => {
    const plan = APARTMENTS.purple;
    const doors = planDoors(plan);
    expect(routeThrough(plan.rooms, doors, { x: 3, z: -4 }, { x: 7, z: 0 })).toEqual([{ x: 7, z: 0 }]);
    // From the big bedroom to the balcony: out of the bedroom, across the big room, through the glass door.
    const path = routeThrough(plan.rooms, doors, { x: 3, z: 4 }, { x: 11.5, z: 0 });
    expect(path).toHaveLength(5);
    expect(roomAt(plan.rooms, path[1]).id).toBe("main");
    expect(roomAt(plan.rooms, path[3]).id).toBe("balcony");
    // Across the hall: out of the front door, over the corridor, in at the one opposite.
    const across = routeThrough(plan.rooms, doors, { x: 7, z: 0 }, { x: -6, z: 0 });
    expect(across.map((spot) => roomAt(plan.rooms, spot).id)).toEqual(["main", "hall", "hall", "across", "across"]);
  });
});
