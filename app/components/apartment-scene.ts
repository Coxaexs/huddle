/**
 * The apartments (app/lib/apartments.ts) in three.js: a whole flat a server
 * can have as its Living Room instead of the classic lounge. The floor plan
 * decides where the walls, doors and furniture are; this file decides how they
 * look. Everything is procedural, like the rest of the Living Room.
 *
 * Walls are cut at waist height: the lower part stays in the room, the part
 * above goes in the `ceiling` group, which the view hides from overhead. So
 * from above you look into every room like a doll's house, and through your
 * own eyes the walls go all the way up. Doors are shut until somebody walks
 * up to one; the city is a painted backdrop behind each window.
 */
import "../lib/canvas-polyfill";
import * as THREE from "three";
import type { LoungeLayout } from "@/lib/lounge-layouts";
import { APARTMENTS, PURPLE_SECOND_TV, WALL_THICK, type ApartmentPlan, type FloorKind, type Opening, type PlanRoom, type PlanWall } from "../lib/apartments";
import { box, canvasTexture, cushion, glowTexture, isNight, mat, plasterOver, seeded, skyColour, tagSeat, woodMaterial, type BuiltRoom } from "./living-room-scene";
import { contactShadows, mergeStatics, moteField, type Contact } from "./living-room-fx";
import { dress, fabric } from "./room-surfaces";
import { ThingKit } from "./room-things";
import { playCoffee, playFlush, playFoosball, playFridge, playHorn, playSwitch, playUmbrella } from "./living-room-sounds";

// Spots in the purple flat the furnishing works around (they match app/lib/apartments.ts).
const M_DINING = { x: 5.2, z: -2.8 };
const M_COFFEE = { x: 7.2, z: 0.95 };
const M_BALCONY_TABLE = { x: 11.4, z: -0.7 };
void PURPLE_SECOND_TV;

/** Where the walls are cut for the overhead view. */
const CUT = 1.1;
const DOOR_TOP = 2.1;

interface Palette {
  trim: string;
  ceiling: string;
  wood: string;
  darkwood: string;
  deck: string;
  tile: [string, string];
  checker: [string, string];
  outside: string;
  cabinets: string;
  counter: string;
  backsplash: [string, string];
  sofa: string;
  sofaCushion: string;
  pillows: string[];
  armchair: string;
  rug: [string, string, string];
  furniture: string;
  furnitureDark: string;
  bedding: Array<[string, string]>;
  doors: string;
  frontDoor: string;
  lamp: string;
  fairy: string[];
  dining: string[];
  fridge: string;
}

const PALETTES: Record<Exclude<LoungeLayout, "classic">, Palette> = {
  purple: {
    trim: "#f4efe4", ceiling: "#f1ece2", wood: "#b07a4a", darkwood: "#6b4428", deck: "#8d7a62",
    tile: ["#f4f6f4", "#cfe3dd"], checker: ["#f2f2ee", "#2c3e50"], outside: "#9c5b45",
    cabinets: "#4fa8a6", counter: "#f3f1ea", backsplash: ["#f2e7c9", "#5fb3b3"],
    sofa: "#e9dcc3", sofaCushion: "#f1e6cf", pillows: ["#c44a6a", "#f2c94c", "#5fb3b3", "#7a4fa0"], armchair: "#b5764a",
    rug: ["#7a4fa0", "#f2c94c", "#c44a6a"], furniture: "#a86f43", furnitureDark: "#5a3a22",
    bedding: [["#f6e8f2", "#a97cc9"], ["#fff4d6", "#e38b4f"]],
    doors: "#f1ece2", frontDoor: "#6b3fa0", lamp: "#ffd7a0", fairy: ["#ffd27a", "#fff0c2", "#ffb35c"],
    dining: ["#e05a47", "#f2c94c", "#4fa8a6", "#7a4fa0", "#f4efe4", "#5b8f4a"], fridge: "#e9eef0",
  },
  upperwest: {
    trim: "#f6f2ea", ceiling: "#efe9de", wood: "#a0703f", darkwood: "#4e3220", deck: "#7d6a55",
    tile: ["#f2f4f5", "#c9d3d8"], checker: ["#f4f1e6", "#3b3b3b"], outside: "#8c4a36",
    cabinets: "#f2ede0", counter: "#3d3a36", backsplash: ["#ffffff", "#bfd3db"],
    sofa: "#6a4630", sofaCushion: "#7a5238", pillows: ["#c9a45c", "#2f5fa8", "#b4654a", "#e8d8b0"], armchair: "#2f4f6f",
    rug: ["#7a2f2a", "#d8b46a", "#2f4f6f"], furniture: "#7a4f2e", furnitureDark: "#3e2818",
    bedding: [["#f4f0e6", "#2f5fa8"], ["#eef0ea", "#7a2f2a"]],
    doors: "#f6f2ea", frontDoor: "#3e2a1e", lamp: "#ffd59a", fairy: ["#ffd59a", "#ffe6b8", "#f3c27a"],
    dining: ["#7a4f2e", "#7a4f2e", "#7a4f2e", "#7a4f2e"], fridge: "#d8dcdf",
  },
};

/* ---------- textures ---------- */

function tileTexture([a, b]: [string, string], checker: boolean, tiles = 8) {
  return canvasTexture(256, 256, (ctx) => {
    const size = 256 / tiles;
    for (let i = 0; i < tiles; i++) {
      for (let j = 0; j < tiles; j++) {
        ctx.fillStyle = checker ? ((i + j) % 2 ? b : a) : a;
        ctx.fillRect(i * size, j * size, size, size);
      }
    }
    ctx.strokeStyle = checker ? "rgba(0,0,0,0.25)" : b;
    ctx.lineWidth = checker ? 1 : 2;
    for (let i = 0; i <= tiles; i++) {
      ctx.beginPath(); ctx.moveTo(i * size, 0); ctx.lineTo(i * size, 256); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(0, i * size); ctx.lineTo(256, i * size); ctx.stroke();
    }
  });
}

function brickTexture(colour: string) {
  const rand = seeded(5);
  return canvasTexture(256, 256, (ctx) => {
    ctx.fillStyle = "#cfc6b8";
    ctx.fillRect(0, 0, 256, 256);
    const base = new THREE.Color(colour);
    for (let row = 0; row < 16; row++) {
      for (let col = -1; col < 5; col++) {
        const shade = base.clone().offsetHSL(0, (rand() - 0.5) * 0.08, (rand() - 0.5) * 0.12);
        ctx.fillStyle = `#${shade.getHexString()}`;
        ctx.fillRect(col * 64 + (row % 2 ? 32 : 0) + 2, row * 16 + 2, 60, 12);
      }
    }
  });
}

/** Abstract paintings and posters, each its own. */
function artTexture(seed: number) {
  const rand = seeded(seed);
  const palettes = [["#f2c94c", "#e05a47", "#2f5fa8", "#f4efe4"], ["#5fb3b3", "#7a4fa0", "#f2e7c9", "#c44a6a"], ["#2a3b4c", "#d8b46a", "#b4654a", "#efe9de"], ["#3c6e47", "#e8d8b0", "#a0703f", "#1f2a33"]];
  const colours = palettes[seed % palettes.length];
  return canvasTexture(256, 320, (ctx) => {
    ctx.fillStyle = colours[3];
    ctx.fillRect(0, 0, 256, 320);
    for (let i = 0; i < 7; i++) {
      ctx.fillStyle = colours[Math.floor(rand() * 3)];
      ctx.globalAlpha = 0.65 + rand() * 0.35;
      if (rand() < 0.5) {
        ctx.beginPath();
        ctx.arc(rand() * 256, rand() * 320, 20 + rand() * 70, 0, Math.PI * 2);
        ctx.fill();
      } else ctx.fillRect(rand() * 200, rand() * 260, 30 + rand() * 120, 20 + rand() * 120);
    }
    ctx.globalAlpha = 1;
  });
}

/** The city outside the windows: a ring of buildings, lit at night. */
function skylineTexture(night: boolean) {
  const rand = seeded(23);
  return canvasTexture(2048, 512, (ctx) => {
    const sky = ctx.createLinearGradient(0, 0, 0, 512);
    if (night) { sky.addColorStop(0, "#0b1026"); sky.addColorStop(0.6, "#1d2448"); sky.addColorStop(1, "#3a2c4a"); }
    else {
      const top = skyColour();
      sky.addColorStop(0, `#${top.getHexString()}`); sky.addColorStop(0.7, "#cfe3f2"); sky.addColorStop(1, "#e8e2d4");
    }
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, 2048, 512);
    if (night) {
      ctx.fillStyle = "#ffffff";
      for (let i = 0; i < 120; i++) { ctx.globalAlpha = 0.3 + rand() * 0.5; ctx.fillRect(rand() * 2048, rand() * 200, 1.5, 1.5); }
      ctx.globalAlpha = 1;
    }
    // Three rows of buildings, the far ones paler.
    for (const [layer, shade, base] of [[0, night ? "#1a1f36" : "#9fb0bf", 330], [1, night ? "#121528" : "#7d8c99", 380], [2, night ? "#0b0d1a" : "#5c6670", 430]] as const) {
      let x = -20;
      while (x < 2048) {
        const w = 40 + rand() * 90;
        const h = 60 + rand() * (layer === 0 ? 200 : 150);
        const top = base - h;
        ctx.fillStyle = shade;
        ctx.fillRect(x, top, w, 512 - top);
        if (rand() < 0.25) { ctx.fillRect(x + w * 0.4, top - 18, 4, 18); } // a water tower's leg, an aerial
        if (rand() < 0.2) { ctx.beginPath(); ctx.ellipse(x + w / 2, top - 10, w * 0.18, 12, 0, 0, Math.PI * 2); ctx.fill(); }
        // Windows.
        for (let wy = top + 8; wy < 512; wy += 12) {
          for (let wx = x + 5; wx < x + w - 6; wx += 9) {
            const lit = night ? rand() < 0.35 : rand() < 0.08;
            if (!lit && rand() < 0.6) continue;
            ctx.fillStyle = lit ? (night ? (rand() < 0.8 ? "#ffd98a" : "#bfe0ff") : "#e8f2ff") : night ? "#20243a" : "rgba(40,50,60,0.35)";
            ctx.fillRect(wx, wy, 4, 6);
          }
        }
        x += w + rand() * 6;
      }
    }
  });
}

/** A brass door number. */
function numberTexture(number: string) {
  return canvasTexture(160, 112, (ctx) => {
    ctx.clearRect(0, 0, 160, 112);
    ctx.fillStyle = "#d9b44a";
    ctx.font = "bold 92px Georgia, serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(number, 80, 60);
  });
}

function rugTexture([a, b, c]: [string, string, string], seed: number) {
  const rand = seeded(seed);
  return canvasTexture(256, 256, (ctx) => {
    ctx.fillStyle = a;
    ctx.fillRect(0, 0, 256, 256);
    ctx.strokeStyle = b;
    ctx.lineWidth = 10;
    ctx.strokeRect(14, 14, 228, 228);
    ctx.lineWidth = 3;
    ctx.strokeStyle = c;
    ctx.strokeRect(32, 32, 192, 192);
    for (let i = 0; i < 9; i++) {
      ctx.fillStyle = rand() < 0.5 ? b : c;
      ctx.beginPath();
      const x = 60 + (i % 3) * 68;
      const y = 60 + Math.floor(i / 3) * 68;
      ctx.moveTo(x, y - 18); ctx.lineTo(x + 18, y); ctx.lineTo(x, y + 18); ctx.lineTo(x - 18, y);
      ctx.fill();
    }
  });
}

function bookColours(rand: () => number) {
  const colours = ["#7a2f2a", "#2f4f6f", "#3c6e47", "#d8b46a", "#5a3a5a", "#e8d8b0", "#b4654a", "#1f2a33"];
  return colours[Math.floor(rand() * colours.length)];
}

/* ---------- building ---------- */

export function buildApartment(layout: Exclude<LoungeLayout, "classic">): BuiltRoom {
  const plan: ApartmentPlan = APARTMENTS[layout];
  const pal = PALETTES[layout];
  const H = plan.height;
  const night = isNight();
  const root = new THREE.Group();
  const ceiling = new THREE.Group();
  root.add(ceiling);
  const kit = new ThingKit(root);
  const { tag, onSwitch } = kit;
  const glow = glowTexture();
  const animated: Array<(t: number, dt: number) => void> = [];
  const contacts: Contact[] = [];
  const disposables: Array<{ dispose: () => void }> = [glow];

  const addGlow = (colour: string, size: number, at: THREE.Vector3, opacity = 0.5, parent: THREE.Object3D = root) => {
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: glow, color: colour, transparent: true, opacity, blending: THREE.AdditiveBlending, depthWrite: false }));
    sprite.scale.setScalar(size);
    sprite.position.copy(at);
    sprite.raycast = () => undefined;
    parent.add(sprite);
    return sprite;
  };
  const addLight = (colour: string, intensity: number, distance: number, at: THREE.Vector3) => {
    const light = new THREE.PointLight(colour, intensity, distance, 1.8);
    light.position.copy(at);
    root.add(light);
    return light;
  };
  /** Something standing at (x, z), turned `ry`. */
  const place = <T extends THREE.Object3D>(object: T, x: number, z: number, ry = 0, y = 0, parent: THREE.Object3D = root): T => {
    object.position.set(x, y, z);
    object.rotation.y = ry;
    parent.add(object);
    return object;
  };
  /** Seat furniture turns to face the way its seat faces (it is built facing north). */
  const turnFor = (seatId: string) => -(plan.seats.find((s) => s.id === seatId)?.facing ?? 0);
  /** A box from y0 to y1, split at the cut so its top half hides from overhead. */
  const upright = (w: number, y0: number, y1: number, d: number, material: THREE.Material, x: number, z: number, ry = 0, shadow = true) => {
    const parts: THREE.Mesh[] = [];
    for (const [a, b, parent] of [[y0, Math.min(y1, CUT), root], [Math.max(y0, CUT), y1, ceiling]] as const) {
      if (b - a < 0.005) continue;
      const mesh = box(w, b - a, d, material, shadow);
      mesh.position.set(x, (a + b) / 2, z);
      mesh.rotation.y = ry;
      parent.add(mesh);
      parts.push(mesh);
    }
    return parts;
  };

  /** Doors that open as someone comes up to them. */
  const doors: Array<{ pivot: THREE.Group; leaf: THREE.Group; x: number; z: number; swing: number; open: number }> = [];
  let people: Array<{ x: number; z: number }> = [];
  let overhead = true;
  // The city: one painting, a different stretch of it behind each window.
  const city = skylineTexture(night);
  city.wrapS = THREE.RepeatWrapping;
  disposables.push(city);
  let backdrops = 0;
  /** A painted view a little way outside a window (or past a railing), facing in. Hidden from overhead with the walls' tops. */
  function backdrop(wall: PlanWall, o: { at: number; width: number; sill?: number; top?: number }, horizontal: boolean, outSide: -1 | 1, distance = 2.2) {
    const sill = o.sill ?? 0.9;
    const top = o.top ?? 2.2;
    // Closer in where a wide picture would poke into another room (a landing round the corner).
    const clearAt = (d: number) => {
      const half = (o.width + d * 2.2) / 2 + 0.2;
      for (let i = 0; i <= 12; i++) {
        const u = o.at - half + (i / 12) * half * 2;
        const room = horizontal ? roomAtSpot(u, wall.z0 + outSide * d) : roomAtSpot(wall.x0 + outSide * d, u);
        if (room && !room.open) return false;
      }
      return true;
    };
    while (distance > 0.25 && !clearAt(distance)) distance *= 0.6;
    const w = o.width + distance * 2.2;
    const h = top - sill + distance * 1.6;
    const map = city.clone();
    map.repeat.set(w / 14, 1);
    map.offset.x = (backdrops++ * 0.37) % 1;
    disposables.push(map);
    const plane = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ map, fog: false, toneMapped: false }));
    plane.position.set(horizontal ? o.at : wall.x0 + outSide * distance, (sill + top) / 2 + 0.3, horizontal ? wall.z0 + outSide * distance : o.at);
    // Facing back in, towards the wall.
    plane.rotation.y = horizontal ? (outSide > 0 ? Math.PI : 0) : (outSide > 0 ? -Math.PI / 2 : Math.PI / 2);
    plane.raycast = () => undefined;
    plane.userData.sky = true;
    ceiling.add(plane);
  }

  /* Materials. */
  const trim = mat(pal.trim, 0.5);
  const paint = new Map<string, THREE.MeshStandardMaterial>();
  const paintOf = (room: PlanRoom) => {
    let material = paint.get(room.id);
    if (!material) {
      material = room.floor === "tile" || room.floor === "checker"
        ? mat("#ffffff", 0.35, { map: tileTexture([room.paint, new THREE.Color(room.paint).offsetHSL(0, 0, -0.08).getStyle()], false, 6) })
        : plasterOver(mat(room.paint, 0.9));
      paint.set(room.id, material);
    }
    return material;
  };
  const outsideBrick = mat("#ffffff", 0.9, { map: brickTexture(pal.outside) });
  const glass = new THREE.MeshStandardMaterial({ color: "#cfe6ff", roughness: 0.05, metalness: 0.1, transparent: true, opacity: 0.18, depthWrite: false });
  const floorMaterials: Record<FloorKind, () => THREE.MeshStandardMaterial> = {
    wood: () => dress(mat(pal.wood, 0.7), "floor", { repeat: [3, 3], bump: 0.9 }),
    darkwood: () => dress(mat(pal.darkwood, 0.6), "floor", { repeat: [3, 3], bump: 0.9 }),
    deck: () => dress(mat(pal.deck, 0.8), "wood", { repeat: [2, 6], bump: 0.8 }),
    tile: () => mat("#ffffff", 0.3, { map: tileTexture(pal.tile, false) }),
    checker: () => mat("#ffffff", 0.35, { map: tileTexture(pal.checker, true) }),
  };
  const wood = woodMaterial(pal.furniture, 0.55);
  const woodDark = woodMaterial(pal.furnitureDark, 0.5);
  const white = mat("#f4f4f0", 0.25);
  const chrome = mat("#c8ccd0", 0.25, { metalness: 0.9 });
  const black = mat("#1a1a1c", 0.4);

  /* Floors and ceilings: each room its own. */
  for (const room of plan.rooms) {
    const w = room.x1 - room.x0;
    const d = room.z1 - room.z0;
    const material = floorMaterials[room.floor]();
    const texture = material.map;
    if (texture && (room.floor === "tile" || room.floor === "checker")) { texture.wrapS = texture.wrapT = THREE.RepeatWrapping; texture.repeat.set(w / 2.4, d / 2.4); }
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(w, d), material);
    floor.rotation.x = -Math.PI / 2;
    floor.position.set((room.x0 + room.x1) / 2, 0, (room.z0 + room.z1) / 2);
    floor.receiveShadow = true;
    floor.userData.floor = true;
    root.add(floor);
    if (!room.open) {
      const top = new THREE.Mesh(new THREE.PlaneGeometry(w, d), mat(pal.ceiling, 0.95));
      top.rotation.x = Math.PI / 2;
      top.position.set(floor.position.x, H, floor.position.z);
      ceiling.add(top);
    }
  }
  // Under the whole flat, so the floor never shows a crack between rooms.
  const under = new THREE.Mesh(new THREE.PlaneGeometry(plan.halfX * 2 + 0.4, plan.halfZ * 2 + 0.4), mat(night ? "#3a3d44" : "#9a968f", 1));
  under.rotation.x = -Math.PI / 2;
  under.position.y = -0.01;
  root.add(under);

  /* Walls. */
  const roomAtSpot = (x: number, z: number) => plan.rooms.find((r) => x >= r.x0 - 0.01 && x <= r.x1 + 0.01 && z >= r.z0 - 0.01 && z <= r.z1 + 0.01) ?? null;
  for (const wall of plan.walls) {
    if (wall.railing) { railing(wall); continue; }
    const horizontal = wall.z0 === wall.z1;
    const start = horizontal ? Math.min(wall.x0, wall.x1) : Math.min(wall.z0, wall.z1);
    const end = horizontal ? Math.max(wall.x0, wall.x1) : Math.max(wall.z0, wall.z1);
    // What is either side of the wall at a point along it: -1 is north (or west), +1 south (or east).
    const sidesAt = (u: number) => ([-1, 1] as const).map((side) => ({
      side,
      room: horizontal ? roomAtSpot(u, wall.z0 + side * 0.3) : roomAtSpot(wall.x0 + side * 0.3, u),
    }));
    const openings = [...(wall.openings ?? [])].sort((a, b) => a.at - b.at);
    const pieces: Array<{ from: number; to: number; y0: number; y1: number }> = [];
    let from = start;
    for (const o of openings) {
      const a = o.at - o.width / 2;
      const b = o.at + o.width / 2;
      if (a > from) pieces.push({ from, to: a, y0: 0, y1: H });
      const top = o.top ?? (o.kind === "window" || o.kind === "hatch" ? 2.2 : o.kind === "arch" ? 2.25 : DOOR_TOP);
      pieces.push({ from: a, to: b, y0: top, y1: H });
      if (o.kind === "window" || o.kind === "hatch") pieces.push({ from: a, to: b, y0: 0, y1: o.sill ?? 0.9 });
      from = Math.max(from, b);
    }
    if (from < end) pieces.push({ from, to: end, y0: 0, y1: H });
    // Where the rooms either side change along the wall, the paint changes too.
    const cuts = [...new Set(plan.rooms.flatMap((r) => (horizontal ? [r.x0, r.x1] : [r.z0, r.z1])))].filter((c) => c > start && c < end);
    const split = pieces.flatMap((p) => {
      const inside = cuts.filter((c) => c > p.from + 0.01 && c < p.to - 0.01).sort((a, b) => a - b);
      const edges = [p.from, ...inside, p.to];
      return edges.slice(1).map((to, i) => ({ ...p, from: edges[i], to }));
    });
    // Each face is half the wall, painted for its own room; the outside of the building is brick.
    for (const p of split) {
      if (p.y1 - p.y0 < 0.01) continue;
      const length = p.to - p.from;
      const mid = (p.from + p.to) / 2;
      for (const { side, room } of sidesAt(mid)) {
        const material = room && !room.open ? paintOf(room) : outsideBrick;
        const offset = side * WALL_THICK / 4;
        if (horizontal) upright(length, p.y0, p.y1, WALL_THICK / 2, material, mid, wall.z0 + offset);
        else upright(WALL_THICK / 2, p.y0, p.y1, length, material, wall.x0 + offset, mid);
        // A skirting board along the bottom of each painted face.
        if (p.y0 === 0 && room && !room.open) {
          const skirt = horizontal ? box(length, 0.1, 0.02, trim, false) : box(0.02, 0.1, length, trim, false);
          if (horizontal) skirt.position.set(mid, 0.05, wall.z0 + side * (WALL_THICK / 2 + 0.01));
          else skirt.position.set(wall.x0 + side * (WALL_THICK / 2 + 0.01), 0.05, mid);
          root.add(skirt);
        }
      }
    }
    for (const o of openings) {
      const sides = sidesAt(o.at);
      // Window sills and frames, door frames, on each face; then what fills the opening.
      for (const { side, room } of sides) dressOpening(wall, o, horizontal, side, room);
      fillOpening(wall, o, horizontal, sides);
      // The city outside, behind every window in the building's outside walls.
      const outside = sides.find((s) => !s.room);
      if (outside && o.kind === "window") backdrop(wall, o, horizontal, outside.side);
    }
  }

  /** Frames round an opening, on one face. */
  function dressOpening(wall: PlanWall, o: Opening, horizontal: boolean, side: -1 | 1, room: PlanRoom | null) {
    if (!room) return;
    const out = side * (WALL_THICK / 2 + 0.015);
    const at = (along: number, y0: number, y1: number, thick: number) => {
      if (horizontal) upright(thick, y0, y1, 0.04, trim, along, wall.z0 + out, 0, false);
      else upright(0.04, y0, y1, thick, trim, wall.x0 + out, along, 0, false);
    };
    const a = o.at - o.width / 2;
    const b = o.at + o.width / 2;
    if (o.kind === "window" || o.kind === "hatch") {
      const sill = o.sill ?? 0.9;
      const top = o.top ?? 2.2;
      const ledge = horizontal ? box(o.width + 0.16, 0.04, 0.16, trim, false) : box(0.16, 0.04, o.width + 0.16, trim, false);
      if (horizontal) ledge.position.set(o.at, sill, wall.z0 + side * 0.08);
      else ledge.position.set(wall.x0 + side * 0.08, sill, o.at);
      (sill > CUT ? ceiling : root).add(ledge);
      at(a - 0.03, sill, top, 0.06);
      at(b + 0.03, sill, top, 0.06);
      const head = horizontal ? box(o.width + 0.12, 0.06, 0.04, trim, false) : box(0.04, 0.06, o.width + 0.12, trim, false);
      if (horizontal) head.position.set(o.at, top + 0.03, wall.z0 + out);
      else head.position.set(wall.x0 + out, top + 0.03, o.at);
      ceiling.add(head);
    } else {
      const top = o.top ?? (o.kind === "arch" ? 2.25 : DOOR_TOP);
      at(a - 0.035, 0, top, 0.07);
      at(b + 0.035, 0, top, 0.07);
      const head = horizontal ? box(o.width + 0.14, 0.08, 0.04, trim, false) : box(0.04, 0.08, o.width + 0.14, trim, false);
      if (horizontal) head.position.set(o.at, top + 0.04, wall.z0 + out);
      else head.position.set(wall.x0 + out, top + 0.04, o.at);
      ceiling.add(head);
    }
  }

  /** What is in an opening: glass, a door standing open against the wall, the front door shut. */
  function fillOpening(wall: PlanWall, o: Opening, horizontal: boolean, sides: Array<{ side: -1 | 1; room: PlanRoom | null }>) {
    if (o.kind === "window") {
      const sill = o.sill ?? 0.9;
      const top = o.top ?? 2.2;
      const pane = new THREE.Mesh(new THREE.PlaneGeometry(o.width, top - sill), glass);
      pane.position.set(horizontal ? o.at : wall.x0, (sill + top) / 2, horizontal ? wall.z0 : o.at);
      pane.rotation.y = horizontal ? 0 : Math.PI / 2;
      pane.raycast = () => undefined;
      ceiling.add(pane);
      // Glazing bars.
      const bars = [o.at];
      for (const along of bars) {
        if (horizontal) upright(0.03, sill, top, 0.03, trim, along, wall.z0, 0, false);
        else upright(0.03, sill, top, 0.03, trim, wall.x0, along, 0, false);
      }
      const cross = horizontal ? box(o.width, 0.03, 0.03, trim, false) : box(0.03, 0.03, o.width, trim, false);
      cross.position.set(horizontal ? o.at : wall.x0, sill + (top - sill) * 0.62, horizontal ? wall.z0 : o.at);
      ceiling.add(cross);
      return;
    }
    if (o.kind === "door" || o.kind === "glass" || o.kind === "shut") {
      // Into the room it names, or the smaller one; a shut door never opens.
      const area = (r: PlanRoom | null) => (r ? (r.x1 - r.x0) * (r.z1 - r.z0) : Infinity);
      const into = sides.find((s) => s.room && s.room.id === o.into) ?? [...sides].sort((p, q) => area(p.room) - area(q.room))[0];
      const outward = sides.find((s) => s !== into) ?? into;
      const width = o.width - 0.02;
      const leafMaterial = o.kind === "glass" ? glass : mat(o.front?.colour ?? pal.doors, 0.45);
      // The leaf hangs from a hinge at one jamb; it is drawn along +x and the pivot turns it into place.
      const pivot = new THREE.Group();
      const leaf = new THREE.Group();
      const slab = box(width, DOOR_TOP - 0.02, 0.045, leafMaterial, false);
      slab.position.set(width / 2, (DOOR_TOP - 0.02) / 2, 0);
      leaf.add(slab);
      const frameMaterial = o.kind === "glass" ? trim : mat(new THREE.Color(o.front?.colour ?? pal.doors).offsetHSL(0, 0, -0.05).getStyle(), 0.5);
      if (o.kind === "glass") {
        for (const [y, h] of [[0.04, 0.08], [DOOR_TOP - 0.06, 0.08], [1.0, 0.05]] as const) {
          const rail = box(width, h, 0.06, trim, false);
          rail.position.set(width / 2, y, 0);
          leaf.add(rail);
        }
        for (const x of [0.03, width - 0.03]) {
          const stile = box(0.06, DOOR_TOP - 0.02, 0.06, trim, false);
          stile.position.set(x, (DOOR_TOP - 0.02) / 2, 0);
          leaf.add(stile);
        }
      } else {
        // Panels on both faces, a knob each side.
        for (const face of [-1, 1]) {
          for (const [y0, y1] of [[0.2, 0.95], [1.1, 1.9]] as const) {
            for (const x of [width * 0.28, width * 0.72]) {
              const panel = box(width * 0.34, y1 - y0, 0.012, frameMaterial, false);
              panel.position.set(x, (y0 + y1) / 2, face * 0.028);
              leaf.add(panel);
            }
          }
          const knob = new THREE.Mesh(new THREE.SphereGeometry(0.032, 10, 8), mat("#c9a45c", 0.3, { metalness: 0.85 }));
          knob.position.set(width - 0.08, 1.0, face * 0.05);
          leaf.add(knob);
        }
      }
      if (o.front) {
        // The number, and the peephole, on the side facing out.
        const s = outward.side * (horizontal ? 1 : -1);
        const plate = new THREE.Mesh(new THREE.PlaneGeometry(0.2, 0.14), new THREE.MeshStandardMaterial({ map: numberTexture(o.front.number), roughness: 0.3, metalness: 0.6, transparent: true }));
        plate.position.set(width / 2, 1.72, s * 0.036);
        plate.rotation.y = s > 0 ? 0 : Math.PI;
        const peep = new THREE.Mesh(new THREE.CylinderGeometry(0.012, 0.012, 0.06, 10), mat("#c9a45c", 0.3, { metalness: 0.85 }));
        peep.rotation.x = Math.PI / 2;
        peep.position.set(width / 2, 1.52, 0);
        leaf.add(plate, peep);
        if (o.front.peepFrame) {
          // A little gilt picture frame round the peephole, on the inside: somebody thought it was funny.
          const gold = mat("#d9b44a", 0.35, { metalness: 0.7 });
          for (const [w, h, x, y] of [[0.24, 0.03, 0, 0.13], [0.24, 0.03, 0, -0.13], [0.03, 0.26, 0.105, 0], [0.03, 0.26, -0.105, 0]] as const) {
            const bar = box(w, h, 0.015, gold, false);
            bar.position.set(width / 2 + x, 1.52 + y, -s * 0.034);
            leaf.add(bar);
          }
        }
      }
      pivot.add(leaf);
      const hinge = o.at - o.width / 2 + 0.01;
      if (horizontal) pivot.position.set(hinge, 0, wall.z0);
      else { pivot.position.set(wall.x0, 0, hinge); leaf.rotation.y = -Math.PI / 2; }
      pivot.userData.door = true;
      root.add(pivot);
      if (o.kind !== "shut") {
        // Swinging into `into`: about y, +x (or +z) turns towards the side it opens to.
        const swing = horizontal ? -into.side : into.side;
        doors.push({ pivot, leaf, x: horizontal ? o.at : wall.x0, z: horizontal ? wall.z0 : o.at, swing, open: 0 });
      }
      return;
    }
  }

  /** A balcony's edge: posts, balusters and a handrail. */
  function railing(wall: PlanWall) {
    const horizontal = wall.z0 === wall.z1;
    const start = horizontal ? Math.min(wall.x0, wall.x1) : Math.min(wall.z0, wall.z1);
    const end = horizontal ? Math.max(wall.x0, wall.x1) : Math.max(wall.z0, wall.z1);
    const iron = mat("#2b2b2e", 0.5, { metalness: 0.6 });
    const length = end - start;
    const rail = horizontal ? box(length, 0.05, 0.07, iron) : box(0.07, 0.05, length, iron);
    rail.position.set(horizontal ? (start + end) / 2 : wall.x0, 1.02, horizontal ? wall.z0 : (start + end) / 2);
    root.add(rail);
    const low = rail.clone();
    low.position.y = 0.1;
    root.add(low);
    for (let u = start + 0.06; u < end; u += 0.14) {
      const bar = box(0.02, 0.92, 0.02, iron, false);
      bar.position.set(horizontal ? u : wall.x0, 0.56, horizontal ? wall.z0 : u);
      root.add(bar);
    }
    // The view past it, on the side away from the balcony.
    const probe = (side: number) => (horizontal ? roomAtSpot((start + end) / 2, wall.z0 + side * 0.3) : roomAtSpot(wall.x0 + side * 0.3, (start + end) / 2));
    backdrop(wall, { at: (start + end) / 2, width: length, sill: -0.5, top: 2.6 }, horizontal, probe(1) ? -1 : 1, 3.5);
    // The building's face carries on below: a ledge under the balcony.
    const ledge = horizontal ? box(length, 0.18, 0.25, outsideBrick) : box(0.25, 0.18, length, outsideBrick);
    ledge.position.set(horizontal ? (start + end) / 2 : wall.x0, -0.09, horizontal ? wall.z0 : (start + end) / 2);
    root.add(ledge);
  }

  /* ---------- furniture ---------- */

  const sofa = (seats: number, body: THREE.Material, seat: THREE.Material) => {
    const group = new THREE.Group();
    const width = seats * 0.8 + 0.4;
    const base = cushion(width, 0.32, 0.9, body, 0.08);
    base.position.set(0, 0.24, 0.05);
    const back = cushion(width, 0.62, 0.24, body, 0.1);
    back.position.set(0, 0.62, 0.42);
    back.rotation.x = -0.12;
    const armL = cushion(0.24, 0.5, 0.9, body, 0.1);
    armL.position.set(-width / 2 + 0.12, 0.45, 0.05);
    const armR = armL.clone();
    armR.position.x = width / 2 - 0.12;
    group.add(base, back, armL, armR);
    for (let i = 0; i < seats; i++) {
      const x = (i - (seats - 1) / 2) * 0.8;
      const c = cushion(0.76, 0.14, 0.7, seat, 0.06);
      c.position.set(x, 0.46, -0.02);
      const b = cushion(0.74, 0.42, 0.16, seat, 0.07);
      b.position.set(x, 0.74, 0.26);
      b.rotation.x = -0.18;
      group.add(c, b);
    }
    return group;
  };
  const pillow = (colour: string) => {
    const mesh = cushion(0.4, 0.13, 0.4, fabric(colour, { sheen: 1 }), 0.07);
    mesh.rotation.x = Math.PI / 2 - 0.35;
    return mesh;
  };
  const armchair = (colour: string) => {
    const group = new THREE.Group();
    const body = fabric(colour, { sheen: 0.7 });
    const base = cushion(0.85, 0.36, 0.85, body, 0.08);
    base.position.y = 0.26;
    const back = cushion(0.85, 0.6, 0.2, body, 0.09);
    back.position.set(0, 0.66, 0.34);
    const armL = cushion(0.18, 0.32, 0.8, body, 0.08);
    armL.position.set(-0.36, 0.58, 0.02);
    const armR = armL.clone();
    armR.position.x = 0.36;
    const seat = cushion(0.52, 0.12, 0.6, fabric(new THREE.Color(colour).offsetHSL(0, 0, 0.06).getStyle()), 0.05);
    seat.position.set(0, 0.48, -0.02);
    group.add(base, back, armL, armR, seat);
    return group;
  };
  const table = (w: number, d: number, h: number, top: THREE.Material, legs: THREE.Material = top, round = false) => {
    const group = new THREE.Group();
    const surface = round
      ? new THREE.Mesh(new THREE.CylinderGeometry(w / 2, w / 2, 0.04, 32), top)
      : box(w, 0.04, d, top);
    surface.castShadow = true;
    surface.position.y = h;
    group.add(surface);
    if (round) {
      const stem = new THREE.Mesh(new THREE.CylinderGeometry(0.05, 0.07, h, 10), legs);
      stem.position.y = h / 2;
      const foot = new THREE.Mesh(new THREE.CylinderGeometry(0.25, 0.28, 0.04, 20), legs);
      foot.position.y = 0.02;
      group.add(stem, foot);
    } else {
      for (const [x, z] of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) {
        const leg = box(0.05, h, 0.05, legs);
        leg.position.set(x * (w / 2 - 0.06), h / 2, z * (d / 2 - 0.06));
        group.add(leg);
      }
    }
    return group;
  };
  const chair = (colour: string) => {
    const group = new THREE.Group();
    const material = mat(colour, 0.55);
    const seat = box(0.44, 0.04, 0.42, material);
    seat.position.y = 0.45;
    const back = box(0.44, 0.45, 0.03, material);
    back.position.set(0, 0.7, 0.2);
    group.add(seat, back);
    for (const [x, z] of [[-0.19, -0.18], [0.19, -0.18], [-0.19, 0.18], [0.19, 0.18]]) {
      const leg = box(0.03, 0.45, 0.03, material, false);
      leg.position.set(x, 0.225, z);
      group.add(leg);
    }
    return group;
  };
  const stool = (top: THREE.Material) => {
    const group = new THREE.Group();
    const seat = new THREE.Mesh(new THREE.CylinderGeometry(0.19, 0.19, 0.06, 20), top);
    seat.position.y = 0.72;
    seat.castShadow = true;
    const stem = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, 0.7, 8), chrome);
    stem.position.y = 0.36;
    const ring = new THREE.Mesh(new THREE.TorusGeometry(0.15, 0.012, 6, 20), chrome);
    ring.rotation.x = Math.PI / 2;
    ring.position.y = 0.3;
    const foot = new THREE.Mesh(new THREE.CylinderGeometry(0.2, 0.22, 0.03, 20), chrome);
    foot.position.y = 0.015;
    group.add(seat, stem, ring, foot);
    return group;
  };
  /** A run of kitchen units along a wall, `length` long, its back to the wall, facing `ry`. */
  const counters = (length: number, opts: { uppers?: boolean; sink?: number; hob?: number } = {}) => {
    const group = new THREE.Group();
    const doorMaterial = mat(pal.cabinets, 0.5);
    const carcass = box(length, 0.86, 0.6, doorMaterial);
    carcass.position.set(0, 0.43, 0);
    const top = box(length + 0.02, 0.04, 0.64, mat(pal.counter, 0.3));
    top.position.set(0, 0.88, -0.02);
    group.add(carcass, top);
    const units = Math.max(1, Math.round(length / 0.6));
    for (let i = 0; i < units; i++) {
      const x = -length / 2 + (i + 0.5) * (length / units);
      const handle = box(0.12, 0.015, 0.02, chrome, false);
      handle.position.set(x, 0.74, -0.31);
      const seam = box(0.006, 0.8, 0.005, mat("#000000", 1, { transparent: true, opacity: 0.25 }), false);
      seam.position.set(-length / 2 + i * (length / units), 0.43, -0.302);
      group.add(handle);
      if (i) group.add(seam);
    }
    // Tiles behind, and cupboards above (those hide from overhead).
    const splash = new THREE.Mesh(new THREE.PlaneGeometry(length, 0.55), mat("#ffffff", 0.3, { map: tileTexture(pal.backsplash, true, 6) }));
    splash.position.set(0, 1.18, 0.29);
    splash.rotation.y = Math.PI;
    group.add(splash);
    if (opts.uppers !== false) {
      const upper = box(length, 0.7, 0.35, doorMaterial);
      upper.position.set(0, 1.85, 0.12);
      upper.userData.upper = true;
      group.add(upper);
    }
    if (opts.sink !== undefined) {
      const basin = box(0.55, 0.02, 0.4, chrome, false);
      basin.position.set(opts.sink, 0.905, -0.04);
      const tap = new THREE.Mesh(new THREE.TorusGeometry(0.09, 0.012, 6, 14, Math.PI), chrome);
      tap.position.set(opts.sink, 0.99, 0.18);
      group.add(basin, tap);
    }
    if (opts.hob !== undefined) {
      const hob = box(0.6, 0.015, 0.5, black, false);
      hob.position.set(opts.hob, 0.905, -0.04);
      group.add(hob);
      for (const [dx, dz] of [[-0.14, -0.12], [0.14, -0.12], [-0.14, 0.1], [0.14, 0.1]]) {
        const ring = new THREE.Mesh(new THREE.TorusGeometry(0.07, 0.008, 6, 18), mat("#3a3a3a", 0.6));
        ring.rotation.x = Math.PI / 2;
        ring.position.set(opts.hob + dx, 0.915, -0.04 + dz);
        group.add(ring);
      }
      const oven = box(0.56, 0.5, 0.01, black, false);
      oven.position.set(opts.hob, 0.5, -0.305);
      const ovenGlass = box(0.4, 0.22, 0.012, mat("#22252a", 0.1), false);
      ovenGlass.position.set(opts.hob, 0.52, -0.31);
      group.add(oven, ovenGlass);
    }
    return group;
  };
  /** Hangs the upper cupboards of a counters group in the ceiling group, so overhead sees the worktop. */
  const hangUppers = (group: THREE.Group) => {
    group.updateMatrixWorld(true);
    for (const child of [...group.children]) {
      if (!child.userData.upper) continue;
      delete child.userData.upper;
      ceiling.attach(child);
    }
  };
  const fridges: Array<(open: number) => void> = [];
  const coffees: THREE.Vector3[] = [];
  const loos: Array<{ lever: THREE.Object3D; at: THREE.Vector3 }> = [];
  const fridge = (x: number, z: number, ry: number) => {
    const group = new THREE.Group();
    const material = mat(pal.fridge, 0.3, { metalness: 0.2 });
    const body = box(0.75, 1.85, 0.68, material);
    body.position.y = 0.925;
    group.add(body);
    // The door swings on its left hinge; the light inside comes on.
    const hinge = new THREE.Group();
    hinge.position.set(-0.375, 0, -0.35);
    const door = box(0.75, 1.15, 0.05, material);
    door.position.set(0.375, 0.6, 0);
    const handle = box(0.03, 0.4, 0.04, chrome, false);
    handle.position.set(0.68, 0.85, -0.04);
    const freezer = box(0.75, 0.64, 0.05, material);
    freezer.position.set(0.375, 1.53, 0);
    hinge.add(door, handle);
    group.add(hinge, freezer);
    // Magnets and a note or two.
    const rand = seeded(Math.floor(x * 10 + z));
    for (let i = 0; i < 6; i++) {
      const magnet = box(0.07, 0.07, 0.01, mat(["#e05a47", "#f2c94c", "#5fb3b3", "#7a4fa0", "#ffffff"][i % 5], 0.6), false);
      magnet.position.set(0.15 + rand() * 0.45, 0.6 + rand() * 0.5, -0.03);
      hinge.add(magnet);
    }
    const inside = box(0.66, 1.0, 0.02, mat("#fffaf0", 0.5, { emissive: "#fff4d8", emissiveIntensity: 0 }), false);
    inside.position.set(0, 0.62, -0.3);
    group.add(inside);
    place(group, x, z, ry);
    tag(group, "fridge");
    const insideMaterial = inside.material as THREE.MeshStandardMaterial;
    fridges.push((open) => {
      hinge.rotation.y = open * 1.7;
      insideMaterial.emissiveIntensity = open * 0.9;
    });
    return group;
  };
  const coffeeMachine = (x: number, z: number, ry: number) => {
    const group = new THREE.Group();
    const body = box(0.22, 0.32, 0.26, black);
    body.position.y = 0.16;
    const pot = new THREE.Mesh(new THREE.CylinderGeometry(0.07, 0.08, 0.13, 14), new THREE.MeshStandardMaterial({ color: "#5a3a22", roughness: 0.1, transparent: true, opacity: 0.8 }));
    pot.position.set(0, 0.08, -0.08);
    const light = new THREE.Mesh(new THREE.SphereGeometry(0.012, 8, 6), new THREE.MeshBasicMaterial({ color: "#ff4a3a" }));
    light.position.set(0.07, 0.25, -0.135);
    group.add(body, pot, light);
    place(group, x, z, ry, 0.9);
    tag(group, "coffee");
    coffees.push(new THREE.Vector3(x, 1.3, z));
  };
  const bed = (x: number, z: number, width: number, colours: [string, string], ry = 0) => {
    const group = new THREE.Group();
    const frame = box(width + 0.1, 0.3, 2.1, woodDark);
    frame.position.set(0, 0.18, 0);
    const head = box(width + 0.16, 1.05, 0.08, woodDark);
    head.position.set(0, 0.55, -1.06);
    const mattress = cushion(width, 0.22, 2.0, mat("#f6f3ec", 0.9), 0.06);
    mattress.position.set(0, 0.42, 0.02);
    const duvet = cushion(width + 0.04, 0.1, 1.45, fabric(colours[1], { sheen: 0.4 }), 0.05);
    duvet.position.set(0, 0.55, 0.32);
    const fold = cushion(width + 0.05, 0.08, 0.3, fabric(colours[0]), 0.04);
    fold.position.set(0, 0.58, -0.32);
    group.add(frame, head, mattress, duvet, fold);
    for (const dx of width > 1.2 ? [-width / 4, width / 4] : [0]) {
      const p = cushion(0.55, 0.14, 0.36, fabric(colours[0], { sheen: 0.5 }), 0.07);
      p.position.set(dx, 0.62, -0.78);
      p.rotation.x = 0.2;
      group.add(p);
    }
    // Head against the wall: north unless turned.
    return place(group, x, z, ry);
  };
  const nightstand = (x: number, z: number, lampSwitch: string) => {
    const stand = box(0.45, 0.5, 0.4, wood);
    place(stand, x, z, 0, 0.25);
    const lamp = new THREE.Group();
    const base = new THREE.Mesh(new THREE.CylinderGeometry(0.06, 0.08, 0.22, 12), mat("#e8d8b0", 0.5));
    base.position.y = 0.11;
    const shadeMaterial = mat("#fff2d8", 0.9, { emissive: pal.lamp, emissiveIntensity: 0.6, side: THREE.DoubleSide });
    const shade = new THREE.Mesh(new THREE.CylinderGeometry(0.1, 0.15, 0.18, 16, 1, true), shadeMaterial);
    shade.position.y = 0.3;
    lamp.add(base, shade);
    place(lamp, x, z, 0, 0.5);
    tag(lamp, lampSwitch);
    const light = addLight(pal.lamp, 1.4, 4.5, new THREE.Vector3(x, 0.95, z + 0.1));
    const halo = addGlow(pal.lamp, 0.7, new THREE.Vector3(x, 0.82, z), 0.45);
    onSwitch(lampSwitch, (k) => {
      light.intensity = 1.4 * k;
      shadeMaterial.emissiveIntensity = 0.05 + 0.55 * k;
      halo.material.opacity = 0.45 * k;
    });
  };
  const dresser = (x: number, z: number, ry: number, w = 1.3) => {
    const group = new THREE.Group();
    const body = box(w, 0.85, 0.5, wood);
    body.position.y = 0.425;
    group.add(body);
    for (let row = 0; row < 3; row++) {
      const handle = box(0.2, 0.02, 0.02, chrome, false);
      handle.position.set(0, 0.18 + row * 0.26, -0.26);
      group.add(handle);
    }
    const mirror = box(w * 0.7, 0.8, 0.03, mat("#dfe8ee", 0.05, { metalness: 0.9 }));
    mirror.position.set(0, 1.4, 0.22);
    mirror.userData.upper = true;
    group.add(mirror);
    place(group, x, z, ry);
    hangUppers(group);
    return group;
  };
  const bookcase = (x: number, z: number, ry: number, w: number, h: number, seed: number) => {
    const group = new THREE.Group();
    const back = box(w, h, 0.03, woodDark);
    back.position.set(0, h / 2, 0.16);
    group.add(back);
    for (const side of [-1, 1]) {
      const post = box(0.03, h, 0.34, woodDark);
      post.position.set(side * (w / 2 - 0.015), h / 2, 0);
      group.add(post);
    }
    const rand = seeded(seed);
    for (let y = 0.05; y < h; y += 0.38) {
      const shelf = box(w, 0.025, 0.34, woodDark);
      shelf.position.set(0, y, 0);
      group.add(shelf);
      if (y > h - 0.3) continue;
      let bx = -w / 2 + 0.05;
      while (bx < w / 2 - 0.08) {
        const bw = 0.025 + rand() * 0.035;
        const bh = 0.2 + rand() * 0.1;
        if (rand() < 0.08) { bx += 0.1; continue; }
        const book = box(bw, bh, 0.22, mat(bookColours(rand), 0.8), false);
        book.position.set(bx + bw / 2, y + 0.0125 + bh / 2, 0.02);
        if (y + bh > CUT) book.userData.upper = true;
        group.add(book);
        bx += bw + 0.004;
      }
    }
    // The case's upper half goes up with the walls.
    for (const child of group.children) if (child.position.y > CUT) child.userData.upper = true;
    place(group, x, z, ry);
    hangUppers(group);
    return group;
  };
  const rug = (x: number, z: number, w: number, d: number, seed: number, round = false) => {
    const material = dress(mat("#ffffff", 1, { map: rugTexture(pal.rug, seed) }), "carpet", { repeat: [w, d], detail: false, bump: 1.1 });
    const mesh = new THREE.Mesh(round ? new THREE.CircleGeometry(w / 2, 40) : new THREE.PlaneGeometry(w, d), material);
    mesh.rotation.x = -Math.PI / 2;
    mesh.position.set(x, 0.006, z);
    mesh.receiveShadow = true;
    mesh.userData.floor = true;
    root.add(mesh);
  };
  const plantPot = (x: number, z: number, scale = 1, y = 0) => {
    const group = new THREE.Group();
    const pot = new THREE.Mesh(new THREE.CylinderGeometry(0.17, 0.13, 0.3, 16), mat("#b8643f", 0.7));
    pot.position.y = 0.15;
    pot.castShadow = true;
    group.add(pot);
    const rand = seeded(Math.floor((x + 20) * 7 + z * 3));
    for (let i = 0; i < 10; i++) {
      const leaf = new THREE.Mesh(new THREE.SphereGeometry(0.15, 10, 8), mat(new THREE.Color("#4f8f4f").offsetHSL(0, 0, (rand() - 0.5) * 0.14).getStyle(), 0.9));
      leaf.scale.set(0.45, 1.5, 0.2);
      const a = (i / 10) * Math.PI * 2;
      leaf.position.set(Math.cos(a) * 0.13, 0.5 + rand() * 0.3, Math.sin(a) * 0.13);
      leaf.rotation.set(Math.sin(a) * 0.6, -a, Math.cos(a) * 0.6);
      leaf.castShadow = true;
      group.add(leaf);
    }
    group.scale.setScalar(scale);
    return place(group, x, z, 0, y);
  };
  /** A framed picture on a wall, facing `ry` (0 faces south). Above the cut, so it hides from overhead. */
  const picture = (x: number, y: number, z: number, ry: number, w: number, h: number, seed: number) => {
    const group = new THREE.Group();
    const frame = box(w + 0.06, h + 0.06, 0.03, mat(seed % 2 ? "#1f1a16" : "#d8c08a", 0.5), false);
    const art = new THREE.Mesh(new THREE.PlaneGeometry(w, h), mat("#ffffff", 0.9, { map: artTexture(seed) }));
    art.position.z = 0.017;
    group.add(frame, art);
    place(group, x, z, ry, y, y > CUT ? ceiling : root);
  };
  const floorLamp = (x: number, z: number) => {
    const group = new THREE.Group();
    const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.015, 0.015, 1.5, 8), chrome);
    pole.position.y = 0.75;
    const foot = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.18, 0.03, 18), chrome);
    foot.position.y = 0.015;
    const shadeMaterial = mat("#fff2d8", 0.9, { emissive: pal.lamp, emissiveIntensity: 0.6, side: THREE.DoubleSide });
    const shade = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.24, 0.3, 18, 1, true), shadeMaterial);
    shade.position.y = 1.55;
    group.add(pole, foot, shade);
    place(group, x, z);
    tag(group, "lamp-couch");
    const light = addLight(pal.lamp, 2.6, 6.5, new THREE.Vector3(x, 1.5, z));
    const halo = addGlow(pal.lamp, 1.1, new THREE.Vector3(x, 1.5, z), 0.4);
    onSwitch("lamp-couch", (k) => {
      light.intensity = 2.6 * k;
      shadeMaterial.emissiveIntensity = 0.05 + 0.55 * k;
      halo.material.opacity = 0.4 * k;
    });
  };
  /** Ceiling lights: shades in the ceiling group, their light in the room; one switch for them all. */
  const pendants: Array<{ light: THREE.PointLight; material: THREE.MeshStandardMaterial; base: number }> = [];
  const pendant = (x: number, z: number, colour = pal.lamp, intensity = 2.2, reach = 7) => {
    const cord = new THREE.Mesh(new THREE.CylinderGeometry(0.006, 0.006, 0.6, 4), black);
    cord.position.set(x, H - 0.3, z);
    const material = mat("#fff6e0", 0.6, { emissive: colour, emissiveIntensity: 0.6, side: THREE.DoubleSide });
    const shade = new THREE.Mesh(new THREE.SphereGeometry(0.2, 18, 10, 0, Math.PI * 2, 0, Math.PI / 2), material);
    shade.position.set(x, H - 0.62, z);
    shade.scale.y = 0.8;
    ceiling.add(cord, shade);
    const light = addLight(colour, intensity, reach, new THREE.Vector3(x, H - 0.75, z));
    pendants.push({ light, material, base: intensity });
  };
  /** A wall switch by a door, for the ceiling lights. */
  const wallSwitch = (x: number, z: number, ry: number) => {
    const plate = box(0.08, 0.12, 0.02, mat("#f4f4f0", 0.4));
    place(plate, x, z, ry, 1.25, ceiling);
    tag(plate, "pendant");
  };
  const tvUnit = (x: number, z: number, ry: number, width: number) => {
    const group = new THREE.Group();
    const unit = box(width, 0.5, 0.42, wood);
    unit.position.y = 0.25;
    group.add(unit);
    const frame = box(1.5, 0.88, 0.06, mat("#0b0b0e", 0.4, { metalness: 0.4 }));
    frame.position.set(0, 1.0, 0.08);
    group.add(frame);
    const screen = new THREE.Mesh(new THREE.PlaneGeometry(1.42, 0.8), screenMaterial);
    screen.position.set(0, 1.0, 0.112);
    screen.rotation.y = 0;
    group.add(screen);
    place(group, x, z, ry);
    return group;
  };

  /* The screen: dark glass with a hint until something is on it. */
  const idleScreen = canvasTexture(768, 432, (ctx) => {
    const g = ctx.createLinearGradient(0, 0, 0, 432);
    g.addColorStop(0, "#14100c"); g.addColorStop(1, layout === "purple" ? "#2c1f45" : "#3a1f16");
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 768, 432);
    ctx.globalAlpha = 0.75;
    ctx.fillStyle = "#ffcf8a";
    ctx.textAlign = "center"; ctx.textBaseline = "middle";
    ctx.font = "italic 34px Georgia, serif";
    ctx.fillText("Share a screen or play some music", 384, 200);
    ctx.globalAlpha = 0.4;
    ctx.font = "22px system-ui, sans-serif";
    ctx.fillText("it shows up here", 384, 250);
  });
  const screenMaterial = new THREE.MeshBasicMaterial({ map: idleScreen, toneMapped: false });

  /* Seats: an invisible box over each, for clicking. */
  for (const s of plan.seats) {
    const hit = box(0.6, 0.6, 0.6, new THREE.MeshBasicMaterial({ visible: false }), false);
    hit.position.set(s.x, s.height / 2 + 0.15, s.z);
    tagSeat(hit, s.id);
    root.add(hit);
  }
  for (const f of plan.furniture) contacts.push([(f.x0 + f.x1) / 2, (f.z0 + f.z1) / 2, f.x1 - f.x0 + 0.25, f.z1 - f.z0 + 0.25, 0, false]);

  if (layout === "purple") furnishPurple();
  else furnishUpperWest();

  /* ---------- the purple flat, the corridor, the flat across the hall ---------- */
  function furnishPurple() {
    // Kitchen along the north wall: the stove by the door, the sink under the window, the fridge in the corner.
    const runA = counters(2.7, { hob: 0.45 });
    place(runA, 3.85, -5.63, Math.PI);
    hangUppers(runA);
    const runB = counters(3.4, { sink: 1.0, uppers: false });
    place(runB, 6.9, -5.63, Math.PI);
    fridge(9.42, -5.62, Math.PI);
    coffeeMachine(8.2, -5.7, Math.PI);
    // Pots hanging over the stove, a cookie jar, a bowl of fruit.
    for (let i = 0; i < 4; i++) place(new THREE.Mesh(new THREE.CylinderGeometry(0.1 + i * 0.015, 0.1 + i * 0.015, 0.1, 14), chrome), 3.0 + i * 0.4, -5.85, 0, 2.05, ceiling);
    place(new THREE.Mesh(new THREE.CylinderGeometry(0.09, 0.1, 0.22, 14), mat("#f2c94c", 0.4)), 5.0, -5.75, 0, 1.01);
    pendant(4.5, -4.6, pal.lamp, 1.6, 5);

    // Dining: a white table with every chair a different colour.
    place(table(1.6, 0.95, 0.75, mat("#f4efe4", 0.4)), M_DINING.x, M_DINING.z);
    for (const [i, s] of plan.seats.filter((s) => s.id.startsWith("dine")).entries()) place(chair(pal.dining[i % pal.dining.length]), s.x, s.z, -s.facing);
    pendant(M_DINING.x, M_DINING.z, "#ffe0b0", 2.0, 6);
    const vase = new THREE.Mesh(new THREE.CylinderGeometry(0.05, 0.07, 0.22, 12), mat("#5fb3b3", 0.3));
    place(vase, M_DINING.x, M_DINING.z, 0, 0.88);
    for (let i = 0; i < 4; i++) place(new THREE.Mesh(new THREE.SphereGeometry(0.05, 8, 6), mat(["#e05a47", "#f2c94c", "#ffffff", "#c44a6a"][i], 0.8)), M_DINING.x + Math.sin(i * 1.6) * 0.05, M_DINING.z + Math.cos(i * 1.6) * 0.05, 0, 1.03 + (i % 2) * 0.04);

    // Living: the couch with its back to the table, the TV against the bedroom wall, an armchair each side.
    rug(7.2, 0.5, 3.4, 2.2, 3);
    const couch = sofa(3, fabric(pal.sofa, { sheen: 0.5 }), fabric(pal.sofaCushion, { sheen: 0.5 }));
    place(couch, 7.2, -0.1, Math.PI);
    for (const [i, colour] of pal.pillows.slice(0, 3).entries()) {
      const p = pillow(colour);
      p.position.set(6.15 + i * 1.05, 0.66, -0.36);
      p.rotation.y = Math.PI;
      root.add(p);
    }
    place(armchair(pal.armchair), 8.95, 0.7, turnFor("arm-1"));
    place(armchair("#7a4fa0"), 5.45, 0.7, turnFor("arm-2"));
    place(table(1.1, 0.6, 0.42, wood), M_COFFEE.x, M_COFFEE.z);
    place(new THREE.Mesh(new THREE.CylinderGeometry(0.04, 0.035, 0.09, 12), mat("#e05a47", 0.5)), 7.4, 0.9, 0, 0.485);
    place(box(0.22, 0.01, 0.3, mat("#f2c94c", 0.8), false), 7.0, 1.0, 0.3, 0.445);
    tvUnit(7.2, 1.78, Math.PI, 1.4);
    floorLamp(9.55, -0.5);
    pendant(7.2, 0.3, pal.lamp, 2.0, 6.5);
    plantPot(1.7, 1.5, 1.1);
    plantPot(9.55, 1.55, 0.9);
    // By the front door: coat hooks, a coat, the light switch.
    for (let i = 0; i < 3; i++) place(new THREE.Mesh(new THREE.SphereGeometry(0.03, 8, 6), chrome), 1.29, -4.4 - i * 0.25, 0, 1.7, ceiling);
    place(new THREE.Mesh(new THREE.CapsuleGeometry(0.16, 0.5, 4, 8), fabric("#c44a6a")), 1.42, -4.65, 0, 1.4, ceiling);
    wallSwitch(1.29, -2.7, Math.PI / 2);
    picture(1.29, 1.7, -0.6, Math.PI / 2, 0.8, 1.0, 1);
    picture(9.92, 1.75, -3.3, -Math.PI / 2, 0.5, 0.65, 5);
    picture(3.9, 1.75, 1.92, Math.PI, 0.6, 0.45, 6);

    // The big bedroom.
    bed(3.0, 4.93, 1.6, pal.bedding[0], Math.PI);
    nightstand(1.85, 5.6, "lamp-reading");
    nightstand(4.15, 5.6, "lamp-reading");
    dresser(1.47, 3.15, -Math.PI / 2);
    rug(3.0, 3.25, 2.2, 1.2, 7);
    picture(4.72, 1.7, 4.0, -Math.PI / 2, 0.7, 0.5, 8);
    pendant(3.0, 3.6, pal.lamp, 1.4, 5);

    bathroom(plan.rooms.find((r) => r.id === "bath")!, [5.7, 5.6, Math.PI], [6.28, 3.85, -Math.PI / 2], [5.1, 3.35, Math.PI / 2], "#c7b3dd", "#5fb3b3");

    // The second bedroom: a bed under the window, a desk, a bookcase.
    bed(8.3, 4.93, 1.6, pal.bedding[1], Math.PI);
    nightstand(7.15, 5.6, "lamp-reading");
    place(table(0.65, 1.2, 0.75, wood), 9.67, 2.9);
    place(chair("#5fb3b3"), 9.1, 2.9, -Math.PI / 2);
    bookcase(6.85, 3.2, -Math.PI / 2, 1.2, 1.9, 11);
    picture(9.92, 1.75, 4.9, -Math.PI / 2, 0.5, 0.65, 12);
    pendant(8.3, 3.6, pal.lamp, 1.4, 5);

    // The balcony: a little table, two chairs, plants and string lights.
    place(table(0.6, 0.6, 0.72, mat("#2b2b2e", 0.5, { metalness: 0.5 }), undefined, true), M_BALCONY_TABLE.x, M_BALCONY_TABLE.z);
    for (const s of plan.seats.filter((s) => s.id.startsWith("balc"))) place(chair("#2b2b2e"), s.x, s.z, -s.facing);
    plantPot(12.3, -2.7, 1.1);
    plantPot(12.3, 1.3, 1.3);
    plantPot(10.3, 1.3, 0.9);
    fairyLights([[10.1, 2.3, -2.9], [12.5, 2.2, -2.9], [12.5, 2.2, 1.5], [10.1, 2.3, 1.5]]);

    // The corridor: tiled, lamps on the walls, a mat at each door, the stairs at the end.
    for (const z of [-4.6, -0.5, 3.0]) { sconce(1.13, z, -1); sconce(-1.13, z, 1); }
    doorMat(0.72, -3.4, "#6b3fa0");
    doorMat(-0.72, -3.4, "#5a4a3a");
    stairs(-1.2, 1.2, 4.2, 6, "up");
    pendant(0, -2.0, "#ffe6b8", 1.2, 5);
    pendant(0, 2.0, "#ffe6b8", 1.2, 5);

    // Across the hall: kitchen along the north wall, the counter they eat at, two recliners and the TV, foosball.
    const runC = counters(4.5, { sink: -0.25, hob: 1.55, uppers: false });
    place(runC, -6.85, -5.63, Math.PI);
    fridge(-9.6, -5.62, Math.PI);
    const eat = box(2.0, 1.0, 0.6, mat("#e9e2cf", 0.5));
    place(eat, -5.6, -3.6, 0, 0.5);
    place(box(2.1, 0.05, 0.75, mat("#3d3a36", 0.3)), -5.6, -3.55, 0, 1.02);
    for (const s of plan.seats.filter((s) => s.id.startsWith("bar"))) place(stool(mat("#3b3b3b", 0.5)), s.x, s.z);
    // A pizza box and a carton of milk on the counter.
    place(box(0.4, 0.05, 0.4, mat("#e8d8b0", 0.9)), -5.0, -3.6, 0.2, 1.07);
    place(box(0.08, 0.2, 0.08, mat("#ffffff", 0.6)), -6.3, -3.6, 0, 1.15);
    place(recliner("#6a4630"), -6.9, 0.1, Math.PI);
    place(recliner("#5a3b28"), -5.5, 0.1, Math.PI);
    place(table(0.9, 0.45, 0.4, woodDark), -6.2, 1.18);
    for (let i = 0; i < 3; i++) place(box(0.38, 0.045, 0.38, mat(i % 2 ? "#f0e4c8" : "#e8d8b0", 0.9), false), -6.25 + i * 0.03, 1.18, i * 0.3, 0.42 + i * 0.045);
    tvUnit(-6.2, 1.78, Math.PI, 1.3);
    foosball(-3.0, -1.6);
    dogStatue(-9.35, 1.35);
    dartboard(-9.92, 1.75, -2.4);
    pendant(-6.0, -1.6, "#ffe6b8", 2.0, 6.5);
    pendant(-5.8, -4.6, pal.lamp, 1.5, 5);
    picture(-1.29, 1.7, -0.6, -Math.PI / 2, 0.7, 0.9, 13);
    wallSwitch(-1.29, -2.7, -Math.PI / 2);
    bed(-7.8, 4.93, 1.6, ["#e8e4da", "#2f4f6f"], Math.PI);
    nightstand(-8.95, 5.6, "lamp-reading");
    picture(-5.68, 1.7, 3.8, -Math.PI / 2, 0.6, 0.85, 14);
    pendant(-7.8, 3.6, pal.lamp, 1.3, 5);
    bathroom(plan.rooms.find((r) => r.id === "across-bath")!, [-4.7, 5.6, Math.PI], [-4.12, 3.85, -Math.PI / 2], [-5.3, 3.35, Math.PI / 2], "#bfd3db", "#7a2f2a");
    bed(-2.5, 4.93, 1.2, ["#f4f0e6", "#7a2f2a"], Math.PI);
    pendant(-2.5, 3.6, pal.lamp, 1.2, 4.5);
  }

  /* ---------- the uptown flat ---------- */
  function furnishUpperWest() {
    // Living: a leather couch facing the TV on the east wall.
    rug(4.6, 2.0, 2.6, 3.2, 4);
    const couch = sofa(3, dress(mat(pal.sofa, 0.45), "leather", { repeat: [2, 2], detail: false, bump: 0.7 }), dress(mat(pal.sofaCushion, 0.45), "leather", { repeat: [2, 2], detail: false, bump: 0.7 }));
    place(couch, 3.65, 2.0, -Math.PI / 2);
    for (const [i, colour] of pal.pillows.slice(0, 3).entries()) {
      const p = pillow(colour);
      p.position.set(3.4, 0.66, 0.95 + i * 1.05);
      p.rotation.y = -Math.PI / 2;
      root.add(p);
    }
    place(table(0.6, 1.2, 0.42, woodDark), 5.0, 2.0);
    place(armchair(pal.armchair), 5.3, 4.1, turnFor("arm-1"));
    tvUnit(7.25, 2.0, -Math.PI / 2, 1.8);
    floorLamp(3.4, 3.7);
    pendant(4.6, 2.0, pal.lamp, 2.0, 6.5);
    // A bay window seat with cushions, over the street.
    const bench = box(3.3, 0.45, 0.6, woodMaterial(pal.trim, 0.5));
    place(bench, 0.95, 5.68, 0, 0.225);
    const benchCushion = cushion(3.2, 0.1, 0.55, fabric("#2f5fa8", { sheen: 0.6 }), 0.04);
    place(benchCushion, 0.95, 5.66, 0, 0.5);
    for (const [i, colour] of ["#c9a45c", "#b4654a", "#e8d8b0"].entries()) {
      const p = pillow(colour);
      p.position.set(-0.2 + i * 1.15, 0.68, 5.85);
      root.add(p);
    }
    // A round dining table.
    place(table(1.0, 1.0, 0.75, wood, woodDark, true), 0.6, 1.2);
    for (const s of plan.seats.filter((s) => s.id.startsWith("dine"))) place(chair(pal.furniture), s.x, s.z, -s.facing);
    pendant(0.6, 1.2, "#ffe0b0", 1.8, 5.5);
    // A desk in the corner with a lamp and a computer; a bookcase full of architecture books.
    place(table(1.4, 0.6, 0.75, woodDark), 6.75, -1.7);
    place(chair("#1f2a33"), 6.75, -0.85, turnFor("desk"));
    const monitor = box(0.5, 0.32, 0.03, black);
    place(monitor, 6.75, -1.85, 0, 1.0);
    const deskLamp = new THREE.Mesh(new THREE.ConeGeometry(0.09, 0.14, 14, 1, true), mat("#2f5fa8", 0.4, { side: THREE.DoubleSide }));
    place(deskLamp, 7.3, -1.8, 0, 1.08);
    bookcase(5.1, -1.76, Math.PI, 1.6, 2.1, 21);
    // The blue horn on the living room wall by the kitchen arch: everyone wants to touch it.
    blueHorn(-2.4, 1.7, -1.0);
    // A yellow umbrella in the stand by the front door, a coat rack.
    umbrella(5.6, 5.6);
    const rack = new THREE.Mesh(new THREE.CylinderGeometry(0.02, 0.02, 1.8, 8), woodDark);
    place(rack, 7.1, 5.5, 0, 0.9);
    place(new THREE.Mesh(new THREE.CapsuleGeometry(0.16, 0.55, 4, 8), fabric("#3b3b3b")), 7.1, 5.38, 0, 1.3);
    plantPot(-2.0, 5.55, 1.2);
    plantPot(7.2, -0.6, 0.9);
    picture(2.1, 1.75, -1.92, 0, 0.6, 0.75, 4);
    picture(7.42, 1.9, 4.4, -Math.PI / 2, 0.5, 0.7, 9);
    wallSwitch(5.7, 5.93, Math.PI);

    // The kitchen: units round the west wall, the fridge by the door, a table for four, the hatch counter.
    const west = counters(4.4, { sink: 0.6, hob: -1.0 });
    place(west, -7.13, 0.9, -Math.PI / 2);
    hangUppers(west);
    const north = counters(2.2, {});
    place(north, -5.7, -1.63, Math.PI);
    hangUppers(north);
    fridge(-3.15, -1.6, Math.PI);
    coffeeMachine(-7.2, 2.7, -Math.PI / 2);
    const hatchCounter = box(0.6, 1.0, 1.6, mat(pal.cabinets, 0.5));
    place(hatchCounter, -2.8, 3.5, 0, 0.5);
    const hatchTop = box(0.95, 0.05, 1.7, mat(pal.counter, 0.3));
    place(hatchTop, -2.62, 3.5, 0, 1.02);
    for (const s of plan.seats.filter((s) => s.id.startsWith("hatch"))) place(stool(mat("#7a2f2a", 0.5)), s.x, s.z);
    place(table(1.0, 0.8, 0.75, mat("#f4f1e6", 0.5), woodDark), -4.8, 3.6);
    for (const s of plan.seats.filter((s) => s.id.startsWith("ktable"))) place(chair("#e8d8b0"), s.x, s.z, -s.facing);
    pendant(-4.8, 3.6, pal.lamp, 1.8, 5.5);
    pendant(-5.6, 0.4, pal.lamp, 1.4, 5);
    picture(-3.4, 1.7, 5.92, Math.PI, 0.6, 0.45, 10);
    plantPot(-7.2, 5.4, 0.8);

    // The front bedroom.
    bed(-4.0, -4.87, 1.6, pal.bedding[0]);
    nightstand(-5.15, -5.6, "lamp-reading");
    nightstand(-2.85, -5.6, "lamp-reading");
    dresser(-7.22, -3.7, -Math.PI / 2);
    rug(-4.0, -2.95, 2.2, 1.3, 13);
    picture(-6.3, 1.75, -2.08, Math.PI, 0.7, 0.5, 14);
    pendant(-4.0, -3.6, pal.lamp, 1.4, 5);

    // The bathroom.
    bathroom(plan.rooms.find((r) => r.id === "bath")!, [0.35, -5.6, 0], [1.95, -5.7, 0], [2.2, -2.95, -Math.PI / 2], "#bfd3db", "#7a2f2a");

    // Out on the landing: a lamp, a mat, the stairs, the neighbours' door.
    sconce(3.67, 7.0, 1);
    doorMat(6.4, 6.5, "#5a4a3a");
    stairs(6.1, 7.5, 7.0, 9.2, "up");
    pendant(5.5, 7.6, "#ffe6b8", 1.2, 4.5);

    // The back bedroom: a bed, a reading chair, a drafting table by the window.
    bed(5.0, -4.87, 1.6, pal.bedding[1]);
    nightstand(6.15, -5.6, "lamp-reading");
    place(armchair("#7a2f2a"), 7.0, -2.65, turnFor("bed-b-chair"));
    const drafting = table(1.0, 0.7, 0.9, woodDark);
    drafting.children[0].rotation.x = -0.25;
    place(drafting, 3.2, -5.4);
    picture(2.58, 1.7, -4.0, Math.PI / 2, 1.1, 0.55, 15);
    pendant(5.0, -3.6, pal.lamp, 1.4, 5);
  }

  /**
   * A bathroom: a bath with a curtain rail on its open side, a toilet, a basin with a mirror over it.
   * Each piece is [x, z, turn], built facing +z (the bath's open side, the toilet's seat, the basin's front).
   */
  function bathroom(room: PlanRoom, tubAt: [number, number, number], looAt: [number, number, number], basinAt: [number, number, number], curtainColour: string, towelColour: string) {
    const tub = new THREE.Group();
    const shell = cushion(1.7, 0.55, 0.78, white, 0.12);
    shell.position.y = 0.275;
    const water = new THREE.Mesh(new THREE.PlaneGeometry(1.5, 0.6), mat("#bfe3ff", 0.05, { transparent: true, opacity: 0.7 }));
    water.rotation.x = -Math.PI / 2;
    water.position.y = 0.5;
    const tap = new THREE.Mesh(new THREE.TorusGeometry(0.06, 0.012, 6, 12, Math.PI), chrome);
    tap.position.set(-0.75, 0.62, 0);
    tap.rotation.y = Math.PI / 2;
    tub.add(shell, water, tap);
    place(tub, tubAt[0], tubAt[1], tubAt[2]);
    // The rail and the curtain hang over the open side, so they go up with the walls.
    const hang = new THREE.Group();
    const rail = new THREE.Mesh(new THREE.CylinderGeometry(0.012, 0.012, 1.75, 6), chrome);
    rail.rotation.z = Math.PI / 2;
    rail.position.set(0, 2.0, 0.4);
    const curtain = box(0.9, 1.4, 0.02, fabric(curtainColour), false);
    curtain.position.set(0.4, 1.32, 0.4);
    hang.add(rail, curtain);
    place(hang, tubAt[0], tubAt[1], tubAt[2], 0, ceiling);
    const loo = new THREE.Group();
    const bowl = new THREE.Mesh(new THREE.CylinderGeometry(0.19, 0.14, 0.4, 18), white);
    bowl.position.y = 0.2;
    bowl.scale.z = 1.25;
    const seatRing = new THREE.Mesh(new THREE.TorusGeometry(0.16, 0.03, 8, 20), white);
    seatRing.rotation.x = Math.PI / 2;
    seatRing.position.set(0, 0.42, 0.02);
    seatRing.scale.y = 1.25;
    const tank = box(0.42, 0.42, 0.18, white);
    tank.position.set(0, 0.62, -0.2);
    const lever = box(0.08, 0.02, 0.02, chrome, false);
    lever.position.set(-0.15, 0.78, -0.1);
    loo.add(bowl, seatRing, tank, lever);
    place(loo, looAt[0], looAt[1], looAt[2]);
    tag(loo, "flush");
    loos.push({ lever, at: new THREE.Vector3(looAt[0], 0.6, looAt[1]) });
    const basin = new THREE.Group();
    const ped = new THREE.Mesh(new THREE.CylinderGeometry(0.09, 0.12, 0.8, 14), white);
    ped.position.y = 0.4;
    const sink = cushion(0.5, 0.15, 0.4, white, 0.08);
    sink.position.set(0, 0.85, 0.02);
    const faucet = new THREE.Mesh(new THREE.TorusGeometry(0.05, 0.01, 6, 12, Math.PI), chrome);
    faucet.position.set(0, 0.95, -0.15);
    basin.add(ped, sink, faucet);
    place(basin, basinAt[0], basinAt[1], basinAt[2]);
    const mirror = new THREE.Group();
    const glassPane = box(0.55, 0.7, 0.03, mat("#dfe8ee", 0.05, { metalness: 0.9 }), false);
    glassPane.position.set(0, 1.6, -0.2);
    const towel = box(0.35, 0.5, 0.04, fabric(towelColour), false);
    towel.position.set(0.55, 1.15, -0.2);
    mirror.add(glassPane, towel);
    place(mirror, basinAt[0], basinAt[1], basinAt[2], 0, ceiling);
    const bathMat = new THREE.Mesh(new THREE.PlaneGeometry(0.9, 0.5), fabric(curtainColour));
    bathMat.rotation.x = -Math.PI / 2;
    const matOut = new THREE.Vector3(0, 0, 0.75).applyAxisAngle(new THREE.Vector3(0, 1, 0), tubAt[2]);
    bathMat.position.set(tubAt[0] + matOut.x, 0.007, tubAt[1] + matOut.z);
    bathMat.rotation.z = tubAt[2];
    bathMat.userData.floor = true;
    root.add(bathMat);
    pendant((room.x0 + room.x1) / 2, (room.z0 + room.z1) / 2, "#f4f8ff", 1.3, 4.5);
  }

  /** A big padded recliner, footrest up, built facing -z like the armchair. */
  function recliner(colour: string) {
    const group = new THREE.Group();
    const leather = dress(mat(colour, 0.45), "leather", { repeat: [1.5, 1.5], detail: false, bump: 0.7 });
    const base = cushion(0.95, 0.42, 0.9, leather, 0.1);
    base.position.y = 0.3;
    const back = cushion(0.85, 0.8, 0.28, leather, 0.12);
    back.position.set(0, 0.8, 0.36);
    back.rotation.x = -0.25;
    const head = cushion(0.7, 0.22, 0.22, leather, 0.1);
    head.position.set(0, 1.18, 0.42);
    const armL = cushion(0.2, 0.36, 0.85, leather, 0.09);
    armL.position.set(-0.4, 0.62, 0.02);
    const armR = armL.clone();
    armR.position.x = 0.4;
    const footrest = cushion(0.6, 0.12, 0.5, leather, 0.06);
    footrest.position.set(0, 0.42, -0.62);
    footrest.rotation.x = 0.15;
    group.add(base, back, head, armL, armR, footrest);
    return group;
  }

  /** The foosball table: spin the rods. */
  function foosball(x: number, z: number) {
    const group = new THREE.Group();
    const body = box(1.3, 0.3, 0.75, woodDark);
    body.position.y = 0.8;
    const field = new THREE.Mesh(new THREE.PlaneGeometry(1.18, 0.64), mat("#2f7a3a", 0.8));
    field.rotation.x = -Math.PI / 2;
    field.position.y = 0.951;
    group.add(body, field);
    for (const [lx, lz] of [[-0.58, -0.3], [0.58, -0.3], [-0.58, 0.3], [0.58, 0.3]]) {
      const leg = box(0.08, 0.65, 0.08, woodDark);
      leg.position.set(lx, 0.33, lz);
      group.add(leg);
    }
    const rods: THREE.Group[] = [];
    for (let i = 0; i < 8; i++) {
      const rod = new THREE.Group();
      rod.position.set(-0.52 + i * 0.149, 1.0, 0);
      const bar = new THREE.Mesh(new THREE.CylinderGeometry(0.008, 0.008, 1.0, 6), chrome);
      bar.rotation.x = Math.PI / 2;
      const grip = new THREE.Mesh(new THREE.CylinderGeometry(0.02, 0.02, 0.1, 8), black);
      grip.rotation.x = Math.PI / 2;
      grip.position.z = i % 2 ? 0.52 : -0.52;
      rod.add(bar, grip);
      const team = i === 0 || i === 1 || i === 3 || i === 5 ? "#c0392b" : "#2f5fa8";
      const players = [1, 2, 5, 3, 5, 3, 2, 1][i];
      for (let p = 0; p < players; p++) {
        const man = box(0.025, 0.09, 0.03, mat(team, 0.5), false);
        man.position.set(0, -0.03, (p - (players - 1) / 2) * (0.56 / Math.max(players, 1)));
        rod.add(man);
      }
      rods.push(rod);
      group.add(rod);
    }
    const ball = new THREE.Mesh(new THREE.SphereGeometry(0.015, 10, 8), white);
    ball.position.set(0.05, 0.967, 0.04);
    group.add(ball);
    place(group, x, z);
    tag(group, "foosball");
    kit.things.foosball = (since) => {
      rods.forEach((rod, i) => { rod.rotation.z = Math.sin(since * (12 + i)) * 1.2 * Math.max(0, 1 - since / 1.6); });
      ball.position.x = 0.05 + Math.sin(since * 7) * 0.45 * Math.max(0, 1 - since / 1.6);
      return since < 1.7;
    };
  }

  /** A big white china dog sitting by the TV. */
  function dogStatue(x: number, z: number) {
    const china = mat("#f6f4ef", 0.15);
    const group = new THREE.Group();
    const haunch = new THREE.Mesh(new THREE.SphereGeometry(0.22, 18, 14), china);
    haunch.scale.set(0.9, 0.8, 1.1);
    haunch.position.set(0, 0.2, 0.08);
    const chest = new THREE.Mesh(new THREE.CapsuleGeometry(0.12, 0.35, 6, 12), china);
    chest.position.set(0, 0.48, -0.08);
    chest.rotation.x = 0.35;
    const head = new THREE.Mesh(new THREE.SphereGeometry(0.11, 16, 12), china);
    head.position.set(0, 0.85, -0.18);
    const snout = new THREE.Mesh(new THREE.CapsuleGeometry(0.045, 0.14, 4, 10), china);
    snout.rotation.x = Math.PI / 2;
    snout.position.set(0, 0.82, -0.32);
    const nose = new THREE.Mesh(new THREE.SphereGeometry(0.02, 8, 6), black);
    nose.position.set(0, 0.83, -0.41);
    group.add(haunch, chest, head, snout, nose);
    for (const side of [-1, 1]) {
      const ear = new THREE.Mesh(new THREE.ConeGeometry(0.04, 0.1, 8), china);
      ear.position.set(side * 0.07, 0.95, -0.15);
      const leg = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.035, 0.45, 8), china);
      leg.position.set(side * 0.08, 0.22, -0.18);
      const eye = new THREE.Mesh(new THREE.SphereGeometry(0.012, 6, 5), black);
      eye.position.set(side * 0.045, 0.88, -0.27);
      group.add(ear, leg, eye);
    }
    place(group, x, z, Math.PI * 0.75);
  }

  /** A dartboard on a wall facing east. */
  function dartboard(x: number, y: number, z: number) {
    const face = new THREE.Mesh(new THREE.CircleGeometry(0.22, 32), mat("#ffffff", 0.8, {
      map: canvasTexture(256, 256, (ctx) => {
        ctx.fillStyle = "#1a1a1a"; ctx.fillRect(0, 0, 256, 256);
        for (let i = 0; i < 20; i++) {
          ctx.fillStyle = i % 2 ? "#e8dcc0" : "#1a1a1a";
          ctx.beginPath(); ctx.moveTo(128, 128); ctx.arc(128, 128, 110, (i / 20) * Math.PI * 2, ((i + 1) / 20) * Math.PI * 2); ctx.fill();
        }
        for (const [r, c1, c2] of [[110, "#c0392b", "#2f7a3a"], [70, "#c0392b", "#2f7a3a"]] as const) {
          for (let i = 0; i < 20; i++) {
            ctx.strokeStyle = i % 2 ? c1 : c2; ctx.lineWidth = 10;
            ctx.beginPath(); ctx.arc(128, 128, r - 5, (i / 20) * Math.PI * 2, ((i + 1) / 20) * Math.PI * 2); ctx.stroke();
          }
        }
        ctx.fillStyle = "#2f7a3a"; ctx.beginPath(); ctx.arc(128, 128, 12, 0, Math.PI * 2); ctx.fill();
        ctx.fillStyle = "#c0392b"; ctx.beginPath(); ctx.arc(128, 128, 6, 0, Math.PI * 2); ctx.fill();
      }),
    }));
    place(face, x + 0.03, z, Math.PI / 2, y, ceiling);
  }

  /** A wall lamp in the corridor, on a wall facing +x (dir 1) or -x (dir -1). */
  function sconce(x: number, z: number, dir: 1 | -1) {
    const shadeMaterial = mat("#fff2d8", 0.6, { emissive: "#ffd59a", emissiveIntensity: 0.7 });
    const shade = new THREE.Mesh(new THREE.SphereGeometry(0.1, 14, 8, 0, Math.PI * 2, 0, Math.PI / 2), shadeMaterial);
    shade.rotation.x = Math.PI;
    place(shade, x + dir * 0.06, z, 0, 1.95, ceiling);
    addGlow("#ffd59a", 0.6, new THREE.Vector3(x + dir * 0.08, 1.9, z), 0.4);
  }

  function doorMat(x: number, z: number, colour: string) {
    const mesh = new THREE.Mesh(new THREE.PlaneGeometry(0.5, 0.8), dress(mat(colour, 1), "carpet", { repeat: [0.5, 0.8], detail: false }));
    mesh.rotation.x = -Math.PI / 2;
    mesh.position.set(x, 0.007, z);
    mesh.userData.floor = true;
    root.add(mesh);
  }

  /** A flight of stairs filling x0..x1, rising from z0 to z1 (or the other way), with a banister. */
  function stairs(x0: number, x1: number, z0: number, z1: number, _way: "up") {
    const steps = 9;
    const depth = (z1 - z0) / steps;
    const stepMaterial = woodMaterial(pal.darkwood, 0.6);
    for (let i = 0; i < steps; i++) {
      const rise = 0.18 * (i + 1);
      const step = box(x1 - x0 - 0.1, rise, depth, stepMaterial);
      step.position.set((x0 + x1) / 2, rise / 2, z0 + depth * (i + 0.5));
      (rise > CUT ? ceiling : root).add(step);
    }
    const rail = new THREE.Mesh(new THREE.CylinderGeometry(0.025, 0.025, Math.hypot(z1 - z0, 0.18 * steps) + 0.2, 8), woodDark);
    rail.rotation.x = Math.atan2(z1 - z0, 0.18 * steps) - Math.PI;
    rail.position.set(x1 - 0.12, 0.9 + 0.09 * steps, (z0 + z1) / 2);
    ceiling.add(rail);
  }

  /** Fairy lights strung in scallops between corners: one instanced mesh of bulbs, a few glows. */
  function fairyLights(corners: Array<[number, number, number]>) {
    const bulbs: THREE.Vector3[] = [];
    for (let i = 0; i < corners.length; i++) {
      const [ax, ay, az] = corners[i];
      const [bx, by, bz] = corners[(i + 1) % corners.length];
      const length = Math.hypot(bx - ax, bz - az);
      const count = Math.round(length / 0.3);
      for (let j = 0; j < count; j++) {
        const k = j / count;
        bulbs.push(new THREE.Vector3(ax + (bx - ax) * k, ay + (by - ay) * k - Math.sin(k * Math.PI) * 0.35, az + (bz - az) * k));
      }
    }
    const material = new THREE.MeshBasicMaterial({ color: "#ffffff", toneMapped: false });
    const mesh = new THREE.InstancedMesh(new THREE.SphereGeometry(0.03, 8, 6), material, bulbs.length);
    const matrix = new THREE.Matrix4();
    const colours = bulbs.map((_, i) => new THREE.Color(pal.fairy[i % pal.fairy.length]));
    bulbs.forEach((at, i) => { matrix.setPosition(at); mesh.setMatrixAt(i, matrix); mesh.setColorAt(i, colours[i]); });
    mesh.userData.fairy = true;
    root.add(tag(mesh, "fairy"));
    const glows = bulbs.filter((_, i) => i % 4 === 0).map((at, i) => addGlow(pal.fairy[i % pal.fairy.length], 0.35, at, 0.55));
    const light = addLight(pal.fairy[0], 1.2, 5, new THREE.Vector3(6.5, 1.9, 2.3));
    const dim = new THREE.Color("#3a3020");
    let level = 1;
    onSwitch("fairy", (k) => {
      level = k;
      light.intensity = 1.2 * k;
      bulbs.forEach((_, i) => mesh.setColorAt(i, dim.clone().lerp(colours[i], k)));
      if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
    });
    animated.push((t) => {
      glows.forEach((g, i) => { g.material.opacity = level * (0.4 + 0.2 * Math.sin(t * 2 + i * 1.7)); });
    });
  }

  function blueHorn(x: number, y: number, z: number) {
    const group = new THREE.Group();
    const brass = mat("#2f5fa8", 0.25, { metalness: 0.6 });
    const coil = new THREE.Mesh(new THREE.TorusGeometry(0.16, 0.02, 8, 28), brass);
    const bell = new THREE.Mesh(new THREE.LatheGeometry([[0.02, 0], [0.04, 0.12], [0.08, 0.22], [0.15, 0.28]].map(([a, b]) => new THREE.Vector2(a, b)), 20), Object.assign(brass.clone(), { side: THREE.DoubleSide }));
    bell.rotation.z = -Math.PI / 2;
    bell.position.set(0.16, 0.05, 0);
    const mouth = new THREE.Mesh(new THREE.CylinderGeometry(0.012, 0.008, 0.18, 6), mat("#c9a45c", 0.3, { metalness: 0.8 }));
    mouth.rotation.z = Math.PI / 2;
    mouth.position.set(-0.22, -0.08, 0);
    group.add(coil, bell, mouth);
    // On the west face of... the wall behind the couch: hung facing east.
    group.rotation.y = Math.PI / 2;
    group.position.set(x, y, z);
    ceiling.add(group);
    tag(group, "horn");
    kit.things.horn = (since) => {
      group.rotation.x = Math.sin(since * 10) * 0.08 * Math.max(0, 1 - since / 2);
      if (since === 0) kit.floatUp("note", new THREE.Vector3(x + 0.2, y + 0.2, z), 4, "#7fb0ff");
      return since < 2.1;
    };
  }

  function umbrella(x: number, z: number) {
    const stand = new THREE.Mesh(new THREE.CylinderGeometry(0.13, 0.11, 0.5, 14, 1, true), mat("#3e2818", 0.6, { side: THREE.DoubleSide }));
    place(stand, x, z, 0, 0.25);
    const group = new THREE.Group();
    const shaft = new THREE.Mesh(new THREE.CylinderGeometry(0.012, 0.012, 0.95, 6), black);
    shaft.position.y = 0.48;
    const crook = new THREE.Mesh(new THREE.TorusGeometry(0.05, 0.012, 6, 12, Math.PI), black);
    crook.position.set(0.05, 0.0, 0);
    crook.rotation.z = Math.PI;
    const canopy = new THREE.Mesh(new THREE.ConeGeometry(0.5, 0.3, 8, 1, true), mat("#f2d024", 0.6, { side: THREE.DoubleSide }));
    canopy.position.y = 0.85;
    group.add(shaft, crook, canopy);
    group.position.set(x, 0.12, z);
    group.rotation.z = 0.12;
    root.add(group);
    tag(group, "umbrella");
    const furled = 0.16;
    canopy.scale.set(furled, 1.6, furled);
    kit.things.umbrella = (since) => {
      const open = since < 0.25 ? since / 0.25 : since < 1.8 ? 1 : Math.max(0, 1 - (since - 1.8) / 0.4);
      const s = furled + (1 - furled) * open;
      canopy.scale.set(s, 1.6 - 0.6 * open, s);
      group.position.y = 0.12 + open * 0.6;
      group.rotation.z = 0.12 * (1 - open);
      return since < 2.25;
    };
  }

  /* ---------- light, sky, the city ---------- */

  const hemi = new THREE.HemisphereLight(night ? "#8fa0d8" : "#fff1dc", "#3a2a20", night ? 0.45 : 0.85);
  root.add(hemi);
  const sun = new THREE.DirectionalLight(night ? "#8fa0ff" : "#fff1d6", night ? 0.35 : 1.4);
  sun.position.set(plan.halfX + 6, 7, plan.halfZ + 4);
  sun.target.position.set(0, 0, 0);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.bias = 0.0005;
  sun.shadow.normalBias = 0.02;
  Object.assign(sun.shadow.camera, { left: -11, right: 11, top: 10, bottom: -10, far: 40 });
  root.add(sun, sun.target);
  // The ceiling lights: one switch for them all, the wall switches flip it.
  onSwitch("pendant", (k) => {
    for (const p of pendants) {
      p.light.intensity = p.base * k;
      p.material.emissiveIntensity = 0.05 + 0.55 * k;
    }
  });

  root.add(contactShadows(contacts, 0.011, 0.45));
  const motes = moteField([
    { min: [-1, 0.4, 0], max: [4.5, 2.2, 5], count: 60 },
  ], "#ffe2b0", 17);
  motes.material.uniforms.uOpacity.value = 0.3;
  root.add(motes.points);

  kit.things.fridge = (since) => {
    const open = since < 0.4 ? since / 0.4 : since < 1.6 ? 1 : Math.max(0, 1 - (since - 1.6) / 0.25);
    for (const f of fridges) f(open);
    return since < 1.9;
  };
  kit.things.coffee = (since) => {
    if (since === 0) for (const at of coffees) kit.floatUp("spark", at, 5, "#f4f4f4");
    return since < 2.6;
  };
  kit.things.flush = (since) => {
    for (const loo of loos) loo.lever.rotation.z = since < 0.3 ? -0.5 : 0;
    if (since === 0) for (const loo of loos) kit.floatUp("spark", loo.at, 6, "#9fd8ff");
    return since < 1.2;
  };

  const update = (t: number, dt: number) => {
    kit.update(t, dt);
    // Doors swing open as anyone comes up to them, and shut behind.
    for (const door of doors) {
      const want = people.some((p) => Math.hypot(p.x - door.x, p.z - door.z) < 1.35) ? 1 : 0;
      if (door.open !== want) {
        door.open = want > door.open ? Math.min(1, door.open + dt * 3) : Math.max(0, door.open - dt * 1.6);
        door.pivot.rotation.y = door.swing * door.open * 1.55;
      }
      // From overhead the doors are cut down with the walls.
      door.leaf.scale.y = overhead ? CUT / DOOR_TOP : 1;
    }
    for (const step of animated) step(t, dt);
    motes.update(t);
  };

  kit.settle();
  mergeStatics(root, [ceiling]);

  const things = kit.api({
    label: (id) => {
      const on = kit.wanted(id);
      switch (id) {
        case "pendant": return on ? "Switch off the ceiling lights" : "Switch on the ceiling lights";
        case "lamp-couch": return on ? "Switch off the floor lamp" : "Switch on the floor lamp";
        case "lamp-reading": return on ? "Switch off the bedside lamps" : "Switch on the bedside lamps";
        case "fairy": return on ? "Switch off the string lights" : "Switch on the string lights";
        case "fridge": return "Raid the fridge";
        case "coffee": return "Make some coffee";
        case "flush": return "Flush";
        case "horn": return "Play the blue horn";
        case "umbrella": return "Open the yellow umbrella";
        case "foosball": return "Play foosball";
        default: return null;
      }
    },
    sounds: { fridge: playFridge, coffee: playCoffee, flush: playFlush, horn: playHorn, umbrella: playUmbrella, foosball: playFoosball },
    switched: (_id, on) => playSwitch(on),
  });

  return {
    root,
    ceiling,
    screenMaterial,
    idleScreen,
    things,
    background: new THREE.Color(night ? "#0b1026" : "#cfe3f2"),
    fog: new THREE.Fog(night ? "#0b1026" : "#cfe3f2", 30, 80),
    exposure: night ? 1.1 : 1.0,
    update,
    viewer: (_x, _z, view) => { overhead = view !== "eyes"; },
    people: (spots) => { people = spots; },
    dispose: () => {
      for (const d of disposables) d.dispose();
      kit.dispose();
    },
  };
}
