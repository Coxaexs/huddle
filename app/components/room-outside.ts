/**
 * The city outside a home's windows, shared by the living room and the
 * apartments: a street four floors down, a row of old buildings across it on
 * every side, the skyline and the sky. Drawn on canvases, no downloads.
 */
import * as THREE from "three";
import { canvasTexture, glowTexture, mat, seeded, skyColour } from "./living-room-scene";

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
        if (rand() < 0.2) { ctx.fillRect(x + w * 0.3, top - 9, w * 0.16, 9); ctx.beginPath(); ctx.moveTo(x + w * 0.28, top - 9); ctx.lineTo(x + w * 0.38, top - 15); ctx.lineTo(x + w * 0.48, top - 9); ctx.fill(); } // a water tower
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

/* ---------- the city outside ---------- */

/** Building fronts: four bays by four storeys (12 m square) of windows, with their lit windows on a second map for the night. */
function facadeTextures(seed: number, wall: string, trim: string, night: boolean, fireEscape: boolean) {
  const rand = seeded(seed);
  const lit: Array<[number, number, string]> = [];
  const map = canvasTexture(512, 512, (ctx) => {
    ctx.fillStyle = wall;
    ctx.fillRect(0, 0, 512, 512);
    // Brick and weathering: small darker and lighter flecks.
    for (let i = 0; i < 900; i++) {
      ctx.fillStyle = rand() < 0.5 ? "rgba(0,0,0,0.07)" : "rgba(255,255,255,0.05)";
      ctx.fillRect(rand() * 512, rand() * 512, 6 + rand() * 8, 3);
    }
    for (let floor = 0; floor < 4; floor++) {
      for (let bay = 0; bay < 4; bay++) {
        const x = bay * 128 + 34;
        const y = floor * 128 + 22;
        ctx.fillStyle = trim;
        ctx.fillRect(x - 6, y - 10, 72, 10); // lintel
        ctx.fillRect(x - 4, y + 80, 68, 7); // sill
        const on = night ? rand() < 0.45 : false;
        if (on) {
          const colour = rand() < 0.15 ? "#6f8fc4" : rand() < 0.5 ? "#e0a14a" : "#d9b77a";
          ctx.fillStyle = colour;
          lit.push([x, y, colour]);
        } else {
          const glass = ctx.createLinearGradient(x, y, x + 60, y + 80);
          glass.addColorStop(0, night ? "#151a2a" : "#6f8597");
          glass.addColorStop(1, night ? "#0d1120" : "#a9bccb");
          ctx.fillStyle = glass;
        }
        ctx.fillRect(x, y, 60, 80);
        // Blinds half down, curtains, a plant on the sill.
        const r = rand();
        if (r < 0.3) { ctx.fillStyle = on ? "rgba(255,240,210,0.6)" : "#d9d2c3"; ctx.fillRect(x, y, 60, 18 + rand() * 40); }
        else if (r < 0.5) { ctx.fillStyle = on ? "rgba(160,60,40,0.55)" : "#8a4a3a"; ctx.fillRect(x, y, 14, 80); ctx.fillRect(x + 46, y, 14, 80); }
        if (rand() < 0.15) { ctx.fillStyle = "#3f7a3a"; ctx.beginPath(); ctx.arc(x + 30, y + 74, 9, 0, Math.PI * 2); ctx.fill(); }
        // Sash bars.
        ctx.fillStyle = trim;
        ctx.fillRect(x + 28, y, 4, 80);
        ctx.fillRect(x, y + 38, 60, 4);
      }
    }
    // The cornice line between every fourth storey and a fire escape down the middle bays.
    if (fireEscape) {
      ctx.strokeStyle = "#16171a";
      ctx.fillStyle = "#16171a";
      ctx.lineWidth = 3;
      for (let floor = 0; floor < 4; floor++) {
        const y = floor * 128 + 108;
        ctx.fillRect(140, y, 232, 7);
        for (let x = 140; x <= 372; x += 12) ctx.fillRect(x, y - 30, 2, 30);
        ctx.fillRect(140, y - 32, 232, 3);
        ctx.beginPath();
        ctx.moveTo(floor % 2 ? 160 : 352, y);
        ctx.lineTo(floor % 2 ? 352 : 160, y + 128);
        ctx.stroke();
      }
    }
  });
  map.wrapS = map.wrapT = THREE.RepeatWrapping;
  const glow = canvasTexture(512, 512, (ctx) => {
    ctx.fillStyle = "#000000";
    ctx.fillRect(0, 0, 512, 512);
    for (const [x, y, colour] of lit) { ctx.fillStyle = colour; ctx.fillRect(x, y, 60, 80); }
  });
  glow.wrapS = glow.wrapT = THREE.RepeatWrapping;
  return { map, glow };
}

/** A row of shopfronts: awnings, big windows, a door, lit at night. */
function shopTexture(seed: number, night: boolean) {
  const rand = seeded(seed);
  const draw = (glowOnly: boolean) => (ctx: CanvasRenderingContext2D) => {
    ctx.fillStyle = glowOnly ? "#000000" : "#2a2522";
    ctx.fillRect(0, 0, 512, 128);
    for (let shop = 0; shop < 2; shop++) {
      const x = shop * 256;
      const awning = ["#2f6b3a", "#9b2a2a", "#1f3f6b", "#c9a227", "#5a2a5a"][Math.floor(rand() * 5)];
      if (!glowOnly) {
        for (let s = 0; s < 8; s++) { ctx.fillStyle = s % 2 ? awning : "#efe6d2"; ctx.fillRect(x + 8 + s * 30, 18, 30, 26); }
        ctx.fillStyle = "#e9e0c8";
        ctx.font = "bold 14px Georgia, serif";
        ctx.fillText(["DELI", "CAFE", "BOOKS", "LAUNDRY", "PIZZA", "FLOWERS", "BAGELS"][Math.floor(rand() * 7)], x + 20, 13);
      }
      ctx.fillStyle = glowOnly ? (night ? "#c98a3e" : "#000000") : night ? "#c98a3e" : "#4c5a66";
      ctx.fillRect(x + 14, 50, 150, 70);
      ctx.fillRect(x + 180, 50, 56, 78);
      if (!glowOnly) {
        ctx.fillStyle = "rgba(0,0,0,0.35)";
        for (let i = 0; i < 4; i++) ctx.fillRect(x + 24 + i * 36, 95, 24, 25);
      }
    }
  };
  const map = canvasTexture(512, 128, draw(false));
  const glow = canvasTexture(512, 128, draw(true));
  for (const t of [map, glow]) t.wrapS = THREE.RepeatWrapping;
  return { map, glow };
}

/** A sky: a soft gradient from the horizon up, stars at night. */
function skyTexture(night: boolean, top: string) {
  const rand = seeded(31);
  return canvasTexture(16, 256, (ctx) => {
    const sky = ctx.createLinearGradient(0, 0, 0, 256);
    if (night) { sky.addColorStop(0, top); sky.addColorStop(0.45, "#141a3a"); sky.addColorStop(0.5, "#2a2540"); sky.addColorStop(1, "#2a2540"); }
    else { sky.addColorStop(0, top); sky.addColorStop(0.42, "#bcd8ef"); sky.addColorStop(0.5, "#eae4d6"); sky.addColorStop(1, "#eae4d6"); }
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, 16, 256);
    if (night) for (let i = 0; i < 20; i++) { ctx.fillStyle = "rgba(255,255,255,0.6)"; ctx.fillRect(rand() * 16, rand() * 110, 1, 1); }
  });
}

/** Spread a box's texture in metres: `tile` metres to one repeat on every face. */
function worldUV(geometry: THREE.BoxGeometry, w: number, h: number, d: number, tile: number) {
  const uv = geometry.attributes.uv as THREE.BufferAttribute;
  // Faces in order +x, -x, +y, -y, +z, -z, four corners each.
  const sizes: Array<[number, number]> = [[d, h], [d, h], [w, d], [w, d], [w, h], [w, h]];
  for (let face = 0; face < 6; face++) {
    for (let i = 0; i < 4; i++) {
      const k = face * 4 + i;
      uv.setXY(k, uv.getX(k) * (sizes[face][0] / tile), uv.getY(k) * (sizes[face][1] / tile));
    }
  }
  uv.needsUpdate = true;
}


export interface OutsideOptions {
  /** The rooms of the home, on its floor: the building is their footprint. */
  rooms: Array<{ x0: number; x1: number; z0: number; z1: number; open?: boolean }>;
  /** Floor to ceiling. */
  height: number;
  night: boolean;
  /** Which street: the same seed, the same buildings every time. */
  seed: number;
  /** The home's own brick. */
  brick: string;
}

/**
 * Outside a home four floors up: below, the street with its pavements, cars,
 * trees and lamps; across it a row of old buildings on every side; past those
 * the skyline and the sky. The caller hangs it with the walls' tops, so it is
 * only there at eye level and the overhead view stays a doll's house.
 */
export function buildOutside(opts: OutsideOptions): { group: THREE.Group; dispose: () => void } {
  const { rooms, height: H, night, seed, brick } = opts;
  const STREET = -13;
  const rand = seeded(seed);
  const outside = new THREE.Group();
  const disposables: Array<{ dispose: () => void }> = [];
  const glow = glowTexture();
  disposables.push(glow);
  const addGlow = (colour: string, size: number, at: THREE.Vector3, opacity: number, parent: THREE.Object3D) => {
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: glow, color: colour, transparent: true, opacity, blending: THREE.AdditiveBlending, depthWrite: false }));
    disposables.push(sprite.material);
    sprite.scale.setScalar(size);
    sprite.position.copy(at);
    sprite.raycast = () => undefined;
    parent.add(sprite);
  };
  const add = (mesh: THREE.Mesh) => {
    mesh.castShadow = false;
    mesh.receiveShadow = false;
    mesh.raycast = () => undefined;
    outside.add(mesh);
    return mesh;
  };
  const keep = <T extends { dispose: () => void }>(thing: T) => { disposables.push(thing); return thing; };
  const minX = Math.min(...rooms.map((r) => r.x0));
  const maxX = Math.max(...rooms.map((r) => r.x1));
  const minZ = Math.min(...rooms.map((r) => r.z0));
  const maxZ = Math.max(...rooms.map((r) => r.z1));
  const cx = (minX + maxX) / 2;
  const cz = (minZ + maxZ) / 2;

  // Building fronts: a few kinds of old brick and stone, shared.
  const kinds = [
    ["#8a3b2e", "#d9cbb0", true], ["#6b4a3a", "#cdbb9a", false], ["#cdbb9a", "#f1e9d8", false],
    ["#8d8f93", "#e0ddd6", true], ["#a0623f", "#e8dcc4", true], ["#b89a63", "#f3ead6", false],
  ] as const;
  const fronts = kinds.map(([wall, trim, escape], i) => {
    const { map, glow } = facadeTextures(100 + i * 7 + seed, wall, trim, night, escape);
    keep(map);
    keep(glow);
    return keep(new THREE.MeshStandardMaterial({ map, emissiveMap: glow, emissive: night ? "#ffffff" : "#000000", emissiveIntensity: 0.7, roughness: 0.9 }));
  });
  const shops = shopTexture(seed % 13, night);
  keep(shops.map);
  keep(shops.glow);
  const roof = keep(mat(night ? "#202124" : "#55524d", 1));
  const cornice = keep(mat("#d8cfbd", 0.7));
  const tankWood = keep(mat("#6b4a32", 0.9));
  const iron = keep(mat("#1e1f22", 0.6));

  // Our own building, under the flat and over it.
  const own = facadeTextures(77, brick, "#e8dcc4", night, false);
  keep(own.map);
  keep(own.glow);
  const ownFront = keep(new THREE.MeshStandardMaterial({ map: own.map, emissiveMap: own.glow, emissive: night ? "#ffffff" : "#000000", emissiveIntensity: 0.6, roughness: 0.9 }));
  const block = (x0: number, x1: number, z0: number, z1: number, y0: number, y1: number, material: THREE.Material | THREE.Material[], tile = 12) => {
    const geometry = new THREE.BoxGeometry(x1 - x0, y1 - y0, z1 - z0);
    worldUV(geometry, x1 - x0, y1 - y0, z1 - z0, tile);
    keep(geometry);
    const mesh = new THREE.Mesh(geometry, material);
    mesh.position.set((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2);
    return add(mesh);
  };
  for (const r of rooms) {
    if (r.open) { block(r.x0, r.x1, r.z0, r.z1, -0.3, -0.02, roof); continue; }
    block(r.x0 - 0.07, r.x1 + 0.07, r.z0 - 0.07, r.z1 + 0.07, STREET, -0.02, ownFront);
    block(r.x0 - 0.07, r.x1 + 0.07, r.z0 - 0.07, r.z1 + 0.07, H + 0.02, H + 9, [ownFront, ownFront, roof, roof, ownFront, ownFront]);
  }

  // The street: asphalt, a pavement round our block, a line down the middle of each road.
  const ground = add(new THREE.Mesh(keep(new THREE.PlaneGeometry(260, 260)), keep(mat(night ? "#2a2c33" : "#46474b", 1))));
  ground.rotation.x = -Math.PI / 2;
  ground.position.set(cx, STREET, cz);
  const pavement = keep(mat(night ? "#3a3936" : "#a39e94", 0.95));
  block(minX - 3, maxX + 3, minZ - 3, maxZ + 3, STREET, STREET + 0.15, pavement);
  const line = keep(mat(night ? "#8a7a3a" : "#e6c84a", 0.6));
  const leaves = keep(mat("#3f6e35", 0.9));
  const bark = keep(mat("#4a3a2c", 0.9));
  const carColours = ["#f2c230", "#f2c230", "#f2c230", "#1d1f24", "#8a1f1f", "#d8d8d2", "#2f4f7a", "#5b6066"];
  // Each side: the road's width, then the far pavement and the row of buildings across it.
  const sides = [
    { axis: "x" as const, sign: 1, edge: maxX, road: 16, from: minZ, to: maxZ },
    { axis: "x" as const, sign: -1, edge: minX, road: 14, from: minZ, to: maxZ },
    { axis: "z" as const, sign: 1, edge: maxZ, road: 9, from: minX, to: maxX },
    { axis: "z" as const, sign: -1, edge: minZ, road: 9, from: minX, to: maxX },
  ];
  for (const side of sides) {
    const at = (across: number, along: number) => (side.axis === "x" ? { x: across, z: along } : { x: along, z: across });
    const near = side.edge + side.sign * 3; // our kerb
    const far = near + side.sign * side.road; // their kerb
    const front = far + side.sign * 3; // their front walls
    const start = side.from - 45;
    const end = side.to + 45;
    // Their pavement and the middle line.
    const a = at(far, start);
    const b = at(front, end);
    block(Math.min(a.x, b.x), Math.max(a.x, b.x), Math.min(a.z, b.z), Math.max(a.z, b.z), STREET, STREET + 0.15, pavement);
    for (let u = start; u < end; u += 6) {
      const p = at((near + far) / 2, u + 1.5);
      const dash = add(new THREE.Mesh(keep(new THREE.PlaneGeometry(side.axis === "x" ? 0.15 : 3, side.axis === "x" ? 3 : 0.15)), line));
      dash.rotation.x = -Math.PI / 2;
      dash.position.set(p.x, STREET + 0.01, p.z);
    }
    // Cars, mostly yellow cabs, in both lanes.
    for (let u = start + rand() * 8; u < end; u += 7 + rand() * 14) {
      const lane = (near + far) / 2 + side.sign * (rand() < 0.5 ? -1.8 : 1.8);
      const p = at(lane, u);
      const body = keep(mat(carColours[Math.floor(rand() * carColours.length)], 0.4, { metalness: 0.3 }));
      const long = side.axis === "x";
      block(p.x - (long ? 0.9 : 2.1), p.x + (long ? 0.9 : 2.1), p.z - (long ? 2.1 : 0.9), p.z + (long ? 2.1 : 0.9), STREET + 0.25, STREET + 0.95, body);
      block(p.x - (long ? 0.8 : 1.1), p.x + (long ? 0.8 : 1.1), p.z - (long ? 1.1 : 0.8), p.z + (long ? 1.1 : 0.8), STREET + 0.95, STREET + 1.5, keep(mat(night ? "#0c0e14" : "#26313b", 0.2)));
    }
    // Street lamps along our kerb and theirs, a warm pool of light each at night.
    const lampHead = keep(mat("#f6e7c4", 0.4, { emissive: night ? "#ffcf80" : "#000000", emissiveIntensity: 1 }));
    for (const kerb of [near - side.sign * 0.5, far + side.sign * 0.5]) {
      for (let u = start + 8; u < end; u += 16) {
        const p = at(kerb, u);
        const pole = add(new THREE.Mesh(keep(new THREE.CylinderGeometry(0.07, 0.09, 5, 6)), iron));
        pole.position.set(p.x, STREET + 2.5, p.z);
        const head = add(new THREE.Mesh(keep(new THREE.SphereGeometry(0.28, 10, 8)), lampHead));
        head.position.set(p.x, STREET + 5.1, p.z);
        if (night) {
          addGlow("#ffcf80", 2.2, new THREE.Vector3(p.x, STREET + 5.1, p.z), 0.55, outside);
          const pool = add(new THREE.Mesh(keep(new THREE.CircleGeometry(4, 20)), keep(new THREE.MeshBasicMaterial({ color: "#ffcf80", transparent: true, opacity: 0.16, depthWrite: false }))));
          pool.rotation.x = -Math.PI / 2;
          pool.position.set(p.x, STREET + 0.17, p.z);
        }
      }
    }
    // Trees along both pavements.
    for (const kerb of [near - side.sign * 1.2, far + side.sign * 1.2]) {
      for (let u = start + 4; u < end; u += 9 + rand() * 6) {
        const p = at(kerb, u);
        const trunk = add(new THREE.Mesh(keep(new THREE.CylinderGeometry(0.15, 0.2, 3.2, 6)), bark));
        trunk.position.set(p.x, STREET + 1.6, p.z);
        for (let k = 0; k < 3; k++) {
          const crown = add(new THREE.Mesh(keep(new THREE.IcosahedronGeometry(1.3 + rand() * 0.6, 1)), leaves));
          crown.position.set(p.x + (rand() - 0.5) * 1.2, STREET + 4 + rand() * 1.3, p.z + (rand() - 0.5) * 1.2);
        }
      }
    }
    // The row of buildings across the street: old walk-ups, a few taller, water towers on the roofs.
    for (let u = start; u < end;) {
      const width = 7 + rand() * 8;
      // Mostly five or six storeys, so the skyline shows over them; now and then a tall one.
      const roll = rand();
      const top = roll < 0.35 ? -4 + rand() * 4 : roll < 0.85 ? 1 + rand() * 6 : 10 + rand() * 18;
      const depth = 14;
      const p0 = at(front, u);
      const p1 = at(front + side.sign * depth, u + width);
      const x0 = Math.min(p0.x, p1.x);
      const x1 = Math.max(p0.x, p1.x);
      const z0 = Math.min(p0.z, p1.z);
      const z1 = Math.max(p0.z, p1.z);
      const face = fronts[Math.floor(rand() * fronts.length)];
      block(x0, x1, z0, z1, STREET, top, [face, face, roof, roof, face, face]);
      // A cornice along the top of the front.
      const c0 = at(front - side.sign * 0.3, u - 0.15);
      const c1 = at(front + side.sign * 0.4, u + width + 0.15);
      block(Math.min(c0.x, c1.x), Math.max(c0.x, c1.x), Math.min(c0.z, c1.z), Math.max(c0.z, c1.z), top - 0.5, top + 0.1, cornice);
      // Shops along the street.
      const shop = keep(new THREE.MeshStandardMaterial({ map: shops.map.clone(), emissiveMap: shops.glow.clone(), emissive: night ? "#ffffff" : "#000000", emissiveIntensity: 0.6, roughness: 0.8 }));
      keep(shop.map!);
      keep(shop.emissiveMap!);
      shop.map!.repeat.set(width / 12, 1);
      shop.map!.offset.x = rand();
      shop.emissiveMap!.repeat.copy(shop.map!.repeat);
      shop.emissiveMap!.offset.copy(shop.map!.offset);
      const sign = add(new THREE.Mesh(keep(new THREE.PlaneGeometry(width, 4)), shop));
      const mid = at(front - side.sign * 0.05, u + width / 2);
      sign.position.set(mid.x, STREET + 2, mid.z);
      sign.rotation.y = side.axis === "x" ? (side.sign > 0 ? -Math.PI / 2 : Math.PI / 2) : side.sign > 0 ? Math.PI : 0;
      // A wooden water tank on its legs.
      if (rand() < 0.45) {
        const t = at(front + side.sign * (4 + rand() * 6), u + 2 + rand() * (width - 4));
        const tank = add(new THREE.Mesh(keep(new THREE.CylinderGeometry(1.3, 1.3, 2.4, 14)), tankWood));
        tank.position.set(t.x, top + 2.9, t.z);
        const hat = add(new THREE.Mesh(keep(new THREE.ConeGeometry(1.45, 1.0, 14)), tankWood));
        hat.position.set(t.x, top + 4.6, t.z);
        for (const [dx, dz] of [[-0.9, -0.9], [0.9, -0.9], [-0.9, 0.9], [0.9, 0.9]]) {
          const leg = add(new THREE.Mesh(keep(new THREE.CylinderGeometry(0.06, 0.06, 1.7, 5)), iron));
          leg.position.set(t.x + dx, top + 0.85, t.z + dz);
        }
      }
      u += width;
    }
  }

  // Past it all, the skyline, then the sky.
  const skyline = keep(skylineTexture(night));
  skyline.wrapS = THREE.RepeatWrapping;
  skyline.repeat.set(5, 1);
  const ring = add(new THREE.Mesh(keep(new THREE.CylinderGeometry(110, 110, 90, 48, 1, true)), keep(new THREE.MeshBasicMaterial({ map: skyline, side: THREE.BackSide, fog: false, toneMapped: false }))));
  ring.position.set(cx, STREET + 45 - 8, cz);
  const top = night ? "#0b1026" : `#${skyColour().getHexString()}`;
  const dome = add(new THREE.Mesh(keep(new THREE.SphereGeometry(140, 24, 16)), keep(new THREE.MeshBasicMaterial({ map: keep(skyTexture(night, top)), side: THREE.BackSide, fog: false, toneMapped: false, depthWrite: false }))));
  dome.position.set(cx, 0, cz);
  dome.renderOrder = -1;
  return { group: outside, dispose: () => { for (const d of disposables) d.dispose(); } };
}

