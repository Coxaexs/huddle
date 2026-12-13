/**
 * Builds the Living Room's furniture and atmosphere in three.js.
 *
 * The floor plan (seats, solids) comes from lib/living-room and is the same for
 * everyone; this file decides how it looks. Each Hoffle theme with a strong
 * mood gets its own room: a warm cabin by default, a candlelit gothic parlour
 * for Vampire, a green-lit hacker den for Matrix, a neon flat for Cyberpunk,
 * a block-built cabin for Minecraft, a year-2000 bedroom for the MSN,
 * TeamSpeak and Winamp themes and a starship's lounge for Star Wars.
 * Everything is procedural (canvas textures, primitives) so nothing is fetched.
 */
import * as THREE from "three";
import type { RoomTheme } from "../hooks/use-living-room";
import { addProps } from "./living-room-props";
import { buildOutside } from "./room-outside";
import { dress, fabric } from "./room-surfaces";
import { ThingKit, type RoomThings } from "./room-things";
import { contactShadows, lightShaft, mergeStatics, moteField, type Contact } from "./living-room-fx";
import { playArcade, playBeeps, playBloop, playBoo, playChime, playCoffee, playCurtains, playData, playDouse, playFridge, playGroan, playHiss, playHoloChess, playIgnite, playNudge, playPops, playPurr, playRecord, playSaber, playSip, playSqueak, playStrum, playSwitch, playWhirr } from "./living-room-sounds";
import { CIRCLES, LOUNGE_BAR, LOUNGE_RECORDS, LOUNGE_SEATS, LOUNGE_WINDOW_Z, NOOK, ROOM_HALF_X, ROOM_HALF_Z, ROOM_HEIGHT, fromOldLounge, seatById } from "../lib/living-room";

export interface Look {
  floor: [string, string]; // plank, grain
  wall: [string, string]; // base, pattern
  wallPattern: "stripes" | "damask" | "code" | "panels" | "blocks" | "y2k" | "grime" | "hull";
  wainscot: string;
  trim: string;
  ceiling: string;
  beam: string;
  rug: [string, string, string];
  sofa: string;
  sofaCushion: string;
  pillows: string[];
  blanket: [string, string];
  wood: string;
  woodDark: string;
  fire: [string, string];
  fireLight: string;
  lamp: string;
  hemi: [string, string, number];
  fog: string;
  background: string;
  fairy: string[];
  motes: string;
  exposure: number;
  sky: "time" | "moon" | "code" | "city" | "overcast" | "outbreak" | "space";
  shark: string;
}

export const LOOKS: Record<RoomTheme, Look> = {
  cozy: {
    floor: ["#8a5d3b", "#6b4429"], wall: ["#e8d5b9", "#dcc4a2"], wallPattern: "stripes",
    wainscot: "#7b5236", trim: "#f3e6d0", ceiling: "#d8c3a3", beam: "#5e3c26",
    rug: ["#9c3f3a", "#e6b86a", "#3e5a6b"], sofa: "#6c7f5a", sofaCushion: "#7d916a",
    pillows: ["#e3a857", "#c86b4c", "#f0dcb8", "#8a5a83"], blanket: ["#c4683f", "#efd9b4"],
    wood: "#7a4f31", woodDark: "#4f321f", fire: ["#ffd27a", "#ff6a1f"], fireLight: "#ff9a4a", lamp: "#ffcf8a",
    hemi: ["#ffe2bd", "#3a2416", 0.42], fog: "#24160f", background: "#1a110c",
    fairy: ["#ffd27a", "#ffb35c", "#fff0c2"], motes: "#ffd9a0", exposure: 1.05, sky: "time", shark: "#5a8fb8",
  },
  vampire: {
    floor: ["#2a1416", "#1a0b0d"], wall: ["#2b0d14", "#47121f"], wallPattern: "damask",
    wainscot: "#160709", trim: "#6b4a2a", ceiling: "#1a0a0d", beam: "#120506",
    rug: ["#5e0b16", "#b08a3e", "#14060a"], sofa: "#6d0f1d", sofaCushion: "#86182a",
    pillows: ["#b08a3e", "#2d0a10", "#9c1328", "#3b1f3d"], blanket: ["#3b1f3d", "#9c1328"],
    wood: "#2a1612", woodDark: "#150a08", fire: ["#ff5a4a", "#9c0f1f"], fireLight: "#ff3b3b", lamp: "#ff8a5a",
    hemi: ["#7a4a8a", "#200508", 0.32], fog: "#14050a", background: "#0b0306",
    fairy: ["#ff3b4f", "#b08a3e", "#ff7a6a"], motes: "#ff6a6a", exposure: 1.1, sky: "moon", shark: "#2d2d38",
  },
  matrix: {
    floor: ["#0e1410", "#071009"], wall: ["#020803", "#00ff66"], wallPattern: "code",
    wainscot: "#050a06", trim: "#0f2a16", ceiling: "#020503", beam: "#06120a",
    rug: ["#06160b", "#00c853", "#0a2a14"], sofa: "#141a16", sofaCushion: "#1d2620",
    pillows: ["#00c853", "#0a3d1c", "#1d2620", "#6dff9e"], blanket: ["#0a3d1c", "#00e676"],
    wood: "#18201a", woodDark: "#0b100c", fire: ["#b9ffcf", "#00e676"], fireLight: "#22ff77", lamp: "#7dffaa",
    hemi: ["#3dff8a", "#010402", 0.28], fog: "#010803", background: "#000400",
    fairy: ["#00ff66", "#6dff9e", "#00c853"], motes: "#4dff88", exposure: 1.15, sky: "code", shark: "#1f3a27",
  },
  academia: {
    floor: ["#3a2416", "#22140b"], wall: ["#1f3326", "#1b2c21"], wallPattern: "stripes",
    wainscot: "#3b2416", trim: "#c9a45c", ceiling: "#241a12", beam: "#24170e",
    rug: ["#5e1a1a", "#c9a45c", "#1a2b20"], sofa: "#1f4a33", sofaCushion: "#24563c",
    pillows: ["#6b1f1f", "#c9a45c", "#ebdfc4", "#3b2416"], blanket: ["#2b3a2e", "#9b3030"],
    wood: "#4a2c1a", woodDark: "#2a170c", fire: ["#ffcf80", "#ff7a2a"], fireLight: "#ff9a50", lamp: "#ffd59a",
    hemi: ["#c9b48a", "#1a120b", 0.45], fog: "#0e0b08", background: "#0b0906",
    fairy: ["#ffd59a", "#ffe6b8", "#f3c27a"], motes: "#ffe2b0", exposure: 1.2, sky: "overcast", shark: "#5a8fb8",
  },
  cyberpunk: {
    floor: ["#1a1430", "#100c22"], wall: ["#1b1235", "#2a1a50"], wallPattern: "panels",
    wainscot: "#120c26", trim: "#ff2fb4", ceiling: "#0e0a20", beam: "#1a1238",
    rug: ["#2a1a50", "#00f0ff", "#ff2fb4"], sofa: "#2b2250", sofaCushion: "#3a2e6a",
    pillows: ["#ff2fb4", "#00f0ff", "#ffe94a", "#9b5cff"], blanket: ["#9b5cff", "#00f0ff"],
    wood: "#2a2340", woodDark: "#17122a", fire: ["#9ff8ff", "#ff2fb4"], fireLight: "#ff4fd0", lamp: "#00f0ff",
    hemi: ["#7a5cff", "#0a0418", 0.38], fog: "#0b0620", background: "#06030f",
    fairy: ["#ff2fb4", "#00f0ff", "#ffe94a"], motes: "#9ff8ff", exposure: 1.1, sky: "city", shark: "#ff7ad1",
  },
  minecraft: {
    floor: ["#b8945f", "#7a5a32"], wall: ["#8f8f8f", "#6b6b6b"], wallPattern: "blocks",
    wainscot: "#6b5130", trim: "#5a4126", ceiling: "#a07f4f", beam: "#5a4126",
    rug: ["#a83232", "#e8e8e8", "#3c44aa"], sofa: "#3c8527", sofaCushion: "#5aa83a",
    pillows: ["#f9801d", "#e8e8e8", "#c74ebd", "#3ab3da"], blanket: ["#a83232", "#f9d749"],
    wood: "#a07f4f", woodDark: "#6b5130", fire: ["#ffd84a", "#ff7a1a"], fireLight: "#ffa94a", lamp: "#ffd88a",
    hemi: ["#d8e8ff", "#3a2a18", 0.5], fog: "#1c160e", background: "#7fa8ff",
    fairy: ["#ffd84a", "#55ff55", "#ffffff"], motes: "#ffe9a0", exposure: 1.1, sky: "time", shark: "#5a8fb8",
  },
  zombie: {
    floor: ["#74624a", "#3e3222"], wall: ["#68725a", "#56604a"], wallPattern: "grime",
    wainscot: "#2e2a20", trim: "#3a3a2e", ceiling: "#2a2c24", beam: "#2a2418",
    rug: ["#3a3424", "#8e1b12", "#2a3018"], sofa: "#4a4a34", sofaCushion: "#58583e",
    pillows: ["#6b5a3a", "#3a4a2a", "#7a2a20", "#5a5a48"], blanket: ["#3a4a2a", "#6b5a3a"],
    wood: "#5a4026", woodDark: "#2e2014", fire: ["#ffcf6a", "#ff5a1a"], fireLight: "#ff8a3a", lamp: "#e8d890",
    hemi: ["#b8cca0", "#2a2c20", 0.62], fog: "#0a0d08", background: "#050704",
    fairy: ["#9ad53b", "#e8d890", "#ff8a3a"], motes: "#c4d8a0", exposure: 1.3, sky: "outbreak", shark: "#5a7a6a",
  },
  galaxy: {
    floor: ["#4b4f58", "#2a2d34"], wall: ["#3c414c", "#262a32"], wallPattern: "hull",
    wainscot: "#2a2e36", trim: "#8f98a8", ceiling: "#22252c", beam: "#30343c",
    rug: ["#14171d", "#ffe81f", "#2a3140"], sofa: "#c9bfa8", sofaCushion: "#d8cfb8",
    pillows: ["#d8742c", "#5b6b80", "#b9a98a", "#3a4a66"], blanket: ["#8a7a5a", "#d8cfb8"],
    wood: "#5d6470", woodDark: "#30343c", fire: ["#d6f0ff", "#39a7ff"], fireLight: "#5ab8ff", lamp: "#cfe6ff",
    hemi: ["#9fbcff", "#0c0e14", 0.5], fog: "#05070c", background: "#020309",
    fairy: ["#39a7ff", "#ffe81f", "#ff3b30"], motes: "#bfe0ff", exposure: 1.2, sky: "space", shark: "#5a8fb8",
  },
  y2k: {
    floor: ["#c9a77c", "#9c7a52"], wall: ["#b9d4ff", "#e3c6ff"], wallPattern: "y2k",
    wainscot: "#7a8fd8", trim: "#f5f7ff", ceiling: "#eef0ff", beam: "#c9d2f5",
    rug: ["#4fc3ff", "#ff7ad9", "#c8ff5a"], sofa: "#4d5bd8", sofaCushion: "#6b78f0",
    pillows: ["#ff7ad9", "#c8ff5a", "#ffb347", "#d8dde8"], blanket: ["#ff7ad9", "#ffffff"],
    wood: "#d8b98c", woodDark: "#9c7a52", fire: ["#ffd27a", "#ff6a1f"], fireLight: "#ff9a6a", lamp: "#ff9ae6",
    hemi: ["#e8e0ff", "#2a2450", 0.5], fog: "#1a1630", background: "#141028",
    fairy: ["#ff7ad9", "#4fc3ff", "#c8ff5a"], motes: "#ffd9f5", exposure: 1.1, sky: "time", shark: "#5a8fb8",
  },
};

/* ---------- procedural textures ---------- */

export function canvasTexture(width: number, height: number, draw: (ctx: CanvasRenderingContext2D) => void, repeat?: [number, number]) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  draw(canvas.getContext("2d")!);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  if (repeat) {
    texture.wrapS = texture.wrapT = THREE.RepeatWrapping;
    texture.repeat.set(repeat[0], repeat[1]);
  }
  return texture;
}

/** A seeded random so the room is the same every time it is built. */
export function seeded(seed: number) {
  let s = seed;
  return () => ((s = (s * 16807) % 2147483647) - 1) / 2147483646;
}

export function floorTexture(look: Look) {
  const rand = seeded(7);
  return canvasTexture(512, 512, (ctx) => {
    const base = new THREE.Color(look.floor[0]);
    const rows = 8;
    const h = 512 / rows;
    for (let r = 0; r < rows; r++) {
      let x = -rand() * 200;
      while (x < 512) {
        const w = 160 + rand() * 180;
        const shade = base.clone().offsetHSL(0, (rand() - 0.5) * 0.06, (rand() - 0.5) * 0.08);
        ctx.fillStyle = `#${shade.getHexString()}`;
        ctx.fillRect(x, r * h, w, h);
        ctx.strokeStyle = look.floor[1];
        ctx.globalAlpha = 0.35;
        for (let g = 0; g < 5; g++) {
          ctx.beginPath();
          const y = r * h + 4 + rand() * (h - 8);
          ctx.moveTo(x, y);
          ctx.bezierCurveTo(x + w * 0.3, y + (rand() - 0.5) * 6, x + w * 0.6, y + (rand() - 0.5) * 6, x + w, y);
          ctx.lineWidth = 0.6 + rand();
          ctx.stroke();
        }
        ctx.globalAlpha = 0.9;
        ctx.fillStyle = look.floor[1];
        ctx.fillRect(x, r * h, 2, h);
        ctx.globalAlpha = 1;
        x += w;
      }
      ctx.fillStyle = look.floor[1];
      ctx.fillRect(0, r * h, 512, 2);
    }
  }, [ROOM_HALF_X / 1.5, ROOM_HALF_Z / 1.5]);
}

/** A real plank floor in the room's own wood colour: `w` by `d` metres. */
export function floorMaterial(look: Look, w: number, d: number) {
  const tint = new THREE.Color(look.floor[0]).multiplyScalar(1.12);
  return dress(mat(`#${tint.getHexString()}`, 0.7), "floor", { repeat: [w / 2.2, d / 2.2], bump: 0.9 });
}

/** Wallpaper with plaster under it: the paper's pattern, the wall's bumps. */
export function plasterOver(material: THREE.MeshStandardMaterial, repeat: [number, number] = [5, 1.5]) {
  return dress(material, "plaster", { repeat, detail: false, bump: 0.5, rough: false });
}

/** Wood with real grain: furniture, panelling, beams. */
export const woodMaterial = (colour: string, rough = 0.6, repeat: [number, number] = [1.4, 1.4]) => dress(mat(colour, rough), "wood", { repeat, bump: 0.6 });

export function wallTexture(look: Look) {
  const [base, accent] = look.wall;
  const texture = canvasTexture(256, 256, (ctx) => {
    ctx.fillStyle = base;
    ctx.fillRect(0, 0, 256, 256);
    if (look.wallPattern === "stripes") {
      ctx.fillStyle = accent;
      for (let x = 0; x < 256; x += 64) ctx.fillRect(x, 0, 22, 256);
      ctx.globalAlpha = 0.25;
      ctx.fillStyle = "#ffffff";
      for (let x = 30; x < 256; x += 64) ctx.fillRect(x, 0, 3, 256);
    } else if (look.wallPattern === "damask") {
      ctx.strokeStyle = accent;
      ctx.fillStyle = accent;
      ctx.lineWidth = 3;
      for (const [cx, cy] of [[64, 64], [192, 192], [192, 64 - 128 + 128], [64, 192]] as const) {
        if ((cx === 192 && cy === 64) || (cx === 64 && cy === 192)) {
          ctx.beginPath(); ctx.arc(cx, cy, 6, 0, Math.PI * 2); ctx.fill();
          continue;
        }
        ctx.beginPath();
        ctx.moveTo(cx, cy - 46);
        ctx.bezierCurveTo(cx + 34, cy - 20, cx + 30, cy + 22, cx, cy + 46);
        ctx.bezierCurveTo(cx - 30, cy + 22, cx - 34, cy - 20, cx, cy - 46);
        ctx.stroke();
        ctx.beginPath(); ctx.arc(cx, cy, 10, 0, Math.PI * 2); ctx.fill();
        for (const s of [-1, 1]) {
          ctx.beginPath();
          ctx.arc(cx + s * 24, cy - 6, 9, 0, Math.PI * 2);
          ctx.stroke();
        }
      }
    } else if (look.wallPattern === "blocks") {
      // Stone bricks: 16 px blocks, four bricks each, with dark mortar.
      const rand = seeded(11);
      for (let by = 0; by < 256; by += 16) {
        for (let bx = 0; bx < 256; bx += 16) {
          for (let y = 0; y < 16; y++) {
            for (let x = 0; x < 16; x++) {
              const offset = (y >= 8 ? 4 : 0);
              const mortar = y % 8 === 7 || (x + offset) % 8 === 7;
              const v = mortar ? 82 + rand() * 18 : 128 + rand() * 30 + ((x + y) % 7 === 0 ? -12 : 0);
              ctx.fillStyle = `rgb(${v},${v},${v})`;
              ctx.fillRect(bx + x, by + y, 1, 1);
            }
          }
          if (rand() < 0.12) {
            // A mossy or cracked brick here and there.
            ctx.fillStyle = rand() < 0.5 ? "rgba(70,110,50,0.55)" : "rgba(40,40,40,0.5)";
            for (let i = 0; i < 6; i++) ctx.fillRect(bx + Math.floor(rand() * 15), by + Math.floor(rand() * 15), 2, 1);
          }
        }
      }
    } else if (look.wallPattern === "grime") {
      // Old wallpaper gone bad: faded stripes, water stains, peeled patches and scratches.
      const rand = seeded(28);
      ctx.fillStyle = accent;
      for (let x = 0; x < 256; x += 32) ctx.fillRect(x, 0, 10, 256);
      for (let i = 0; i < 7; i++) {
        const x = rand() * 256, y = rand() * 256, r = 18 + rand() * 40;
        const g = ctx.createRadialGradient(x, y, 0, x, y, r);
        g.addColorStop(0, "rgba(60,48,20,0.45)"); g.addColorStop(0.8, "rgba(80,64,30,0.25)"); g.addColorStop(1, "rgba(80,64,30,0)");
        ctx.fillStyle = g; ctx.fillRect(x - r, y - r, r * 2, r * 2);
      }
      for (let i = 0; i < 4; i++) {
        // Peeled: the plaster underneath, with a curled edge.
        const x = rand() * 220, y = rand() * 220, w = 20 + rand() * 30, h = 14 + rand() * 30;
        ctx.fillStyle = "#8a8670"; ctx.beginPath();
        ctx.moveTo(x, y); ctx.lineTo(x + w, y + rand() * 6); ctx.lineTo(x + w * 0.8, y + h); ctx.lineTo(x + rand() * 6, y + h * 0.8); ctx.fill();
        ctx.strokeStyle = "rgba(20,20,10,0.5)"; ctx.lineWidth = 1.5; ctx.stroke();
      }
      ctx.strokeStyle = "rgba(15,12,8,0.55)"; ctx.lineWidth = 2;
      for (let i = 0; i < 3; i++) {
        // Four-finger scratch marks.
        const x = rand() * 220, y = rand() * 180;
        for (let k = 0; k < 4; k++) { ctx.beginPath(); ctx.moveTo(x + k * 6, y); ctx.lineTo(x + k * 6 + 10, y + 50 + rand() * 20); ctx.stroke(); }
      }
      // Grime collecting low down.
      const low = ctx.createLinearGradient(0, 160, 0, 256);
      low.addColorStop(0, "rgba(20,18,10,0)"); low.addColorStop(1, "rgba(20,18,10,0.5)");
      ctx.fillStyle = low; ctx.fillRect(0, 160, 256, 96);
    } else if (look.wallPattern === "y2k") {
      // Millennium wallpaper: soft blue with lilac swooshes, bubbles and twinkly stars.
      const rand = seeded(2000);
      const g = ctx.createLinearGradient(0, 0, 0, 256);
      g.addColorStop(0, base); g.addColorStop(1, accent);
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, 256, 256);
      ctx.strokeStyle = "rgba(255,255,255,0.55)";
      ctx.lineWidth = 6;
      for (let i = 0; i < 3; i++) {
        ctx.beginPath();
        const y = 40 + i * 80;
        ctx.moveTo(-10, y);
        ctx.bezierCurveTo(70, y - 40, 170, y + 40, 266, y);
        ctx.stroke();
      }
      for (let i = 0; i < 14; i++) {
        const x = rand() * 256, y = rand() * 256, r = 5 + rand() * 14;
        ctx.strokeStyle = "rgba(255,255,255,0.7)";
        ctx.lineWidth = 2;
        ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); ctx.stroke();
        ctx.fillStyle = "rgba(255,255,255,0.8)";
        ctx.beginPath(); ctx.arc(x - r * 0.35, y - r * 0.35, r * 0.2, 0, Math.PI * 2); ctx.fill();
      }
      for (let i = 0; i < 10; i++) {
        const x = rand() * 256, y = rand() * 256, r = 4 + rand() * 6;
        ctx.fillStyle = ["#ff7ad9", "#ffffff", "#c8ff5a", "#ffd84a"][i % 4];
        ctx.beginPath();
        for (let k = 0; k < 8; k++) {
          const a = (k / 8) * Math.PI * 2;
          const d = k % 2 ? r * 0.3 : r;
          ctx.lineTo(x + Math.cos(a) * d, y + Math.sin(a) * d);
        }
        ctx.fill();
      }
    } else if (look.wallPattern === "hull") {
      // Starship plating: two bevelled panels across, rivets in their corners, a vent grille
      // in the band above them and a lit strip just over the wainscot.
      const rand = seeded(1977);
      ctx.fillStyle = accent;
      ctx.fillRect(0, 0, 256, 256);
      for (const x0 of [0, 128]) {
        ctx.fillStyle = `#${new THREE.Color(base).offsetHSL(0, 0, (rand() - 0.5) * 0.05).getHexString()}`;
        ctx.fillRect(x0 + 4, 30, 120, 130);
        ctx.fillStyle = "rgba(255,255,255,0.10)";
        ctx.fillRect(x0 + 4, 30, 120, 3);
        ctx.fillRect(x0 + 4, 30, 3, 130);
        ctx.fillStyle = "rgba(0,0,0,0.35)";
        ctx.fillRect(x0 + 4, 157, 120, 3);
        ctx.fillRect(x0 + 121, 30, 3, 130);
        ctx.strokeStyle = accent;
        ctx.lineWidth = 2;
        ctx.strokeRect(x0 + 16 + rand() * 20, 48 + rand() * 16, 40 + rand() * 34, 34 + rand() * 30);
        ctx.fillStyle = "rgba(200,210,225,0.45)";
        for (const [rx, ry] of [[10, 36], [118, 36], [10, 154], [118, 154]]) { ctx.beginPath(); ctx.arc(x0 + rx, ry, 2, 0, Math.PI * 2); ctx.fill(); }
        ctx.fillStyle = "rgba(0,0,0,0.5)";
        for (let k = 0; k < 8; k++) ctx.fillRect(x0 + 20 + k * 11, 8, 6, 14);
      }
      ctx.fillStyle = "#7fc8ff";
      ctx.fillRect(0, 168, 256, 3);
    } else if (look.wallPattern === "panels") {
      ctx.strokeStyle = accent;
      ctx.lineWidth = 4;
      for (let x = 0; x < 256; x += 128) for (let y = 0; y < 256; y += 128) ctx.strokeRect(x + 6, y + 6, 116, 116);
      ctx.fillStyle = "rgba(0,240,255,0.08)";
      ctx.fillRect(0, 120, 256, 6);
    }
  }, look.wallPattern === "code" ? undefined : look.wallPattern === "blocks" ? [ROOM_HALF_X / 4, ROOM_HEIGHT / 8] : [ROOM_HALF_X / 1.2, 1]);
  if (look.wallPattern === "blocks") {
    texture.magFilter = THREE.NearestFilter;
    texture.minFilter = THREE.NearestMipmapLinearFilter;
  }
  return texture;
}

const GLYPHS = "ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓ0123456789:=+<>";

/** The Matrix walls: falling green glyphs, redrawn a few times a second. */
export function codeRain(width: number, height: number, columns: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d")!;
  const cell = width / columns;
  const drops = Array.from({ length: columns }, () => Math.random() * (height / cell));
  ctx.fillStyle = "#010603";
  ctx.fillRect(0, 0, width, height);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  const step = () => {
    ctx.fillStyle = "rgba(1, 6, 3, 0.18)";
    ctx.fillRect(0, 0, width, height);
    ctx.font = `${cell}px monospace`;
    for (let i = 0; i < columns; i++) {
      const y = drops[i] * cell;
      ctx.fillStyle = Math.random() < 0.1 ? "#d8ffe4" : "#00e060";
      ctx.fillText(GLYPHS[Math.floor(Math.random() * GLYPHS.length)], i * cell, y);
      drops[i] = y > height && Math.random() > 0.96 ? 0 : drops[i] + 1;
    }
    texture.needsUpdate = true;
  };
  return { texture, step };
}

/**
 * A starship's viewport: stars drifting by, and every minute or so the jump to
 * lightspeed, dropping out of it over a different planet. `step` redraws it.
 */
export function spaceView(width: number, height: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d")!;
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  const cx = width / 2;
  const cy = height / 2;
  const scale = width * 0.55;
  const place = (star: { x: number; y: number; z: number }, far: boolean) => {
    star.z = far ? 0.8 + Math.random() * 0.2 : 0.05 + Math.random() * 0.95;
    star.x = (Math.random() * 2 - 1) * (cx / scale) * star.z;
    star.y = (Math.random() * 2 - 1) * (cy / scale) * star.z;
    return star;
  };
  const stars = Array.from({ length: 220 }, () => place({ x: 0, y: 0, z: 0 }, false));
  // Lit side, night side, atmosphere: desert, ocean, ice, lava, forest.
  const PLANETS: Array<[string, string, string]> = [
    ["#e0b070", "#3a2008", "224,176,112"], ["#7ab0e8", "#0a1a40", "150,200,255"], ["#e8f0f4", "#3a4a5a", "230,240,255"],
    ["#d07040", "#2a0a04", "255,140,80"], ["#6ab87a", "#0a2a14", "160,255,190"],
  ];
  let planet = Math.floor(Math.random() * PLANETS.length);
  let jumpAt = 25 + Math.random() * 25;
  let swapped = false;
  let last = 0;
  const step = (t: number) => {
    const dt = Math.min(0.1, Math.max(0, t - last));
    last = t;
    const k = (t - jumpAt) / 2.6;
    const streak = k < 0 || k >= 1 ? 0 : k < 0.3 ? (k / 0.3) ** 2 : k < 0.7 ? 1 : ((1 - k) / 0.3) ** 1.5;
    if (k >= 0.5 && !swapped) {
      planet = (planet + 1 + Math.floor(Math.random() * (PLANETS.length - 1))) % PLANETS.length;
      swapped = true;
    }
    if (k >= 1) {
      jumpAt = t + 45 + Math.random() * 45;
      swapped = false;
    }
    const speed = 0.015 + streak * 2.2;
    ctx.fillStyle = "#010208";
    ctx.fillRect(0, 0, width, height);
    if (streak > 0) {
      const glow = ctx.createRadialGradient(cx, cy, 0, cx, cy, width * 0.6);
      glow.addColorStop(0, `rgba(190,220,255,${0.35 * streak})`);
      glow.addColorStop(1, "rgba(190,220,255,0)");
      ctx.fillStyle = glow;
      ctx.fillRect(0, 0, width, height);
    }
    ctx.lineCap = "round";
    for (const star of stars) {
      star.z -= speed * dt;
      if (star.z <= 0.03) place(star, true);
      const sx = cx + (star.x / star.z) * scale;
      const sy = cy + (star.y / star.z) * scale;
      if (sx < -20 || sx > width + 20 || sy < -20 || sy > height + 20) {
        place(star, true);
        continue;
      }
      const near = 1 - star.z;
      if (streak > 0.05) {
        const tz = Math.min(1.2, star.z + speed * 0.08);
        ctx.strokeStyle = `rgba(215,232,255,${Math.min(1, 0.3 + near)})`;
        ctx.lineWidth = 0.6 + near * 1.6;
        ctx.beginPath();
        ctx.moveTo(cx + (star.x / tz) * scale, cy + (star.y / tz) * scale);
        ctx.lineTo(sx, sy);
        ctx.stroke();
      } else {
        const size = 0.8 + near * near * 1.8;
        ctx.fillStyle = `rgba(255,255,255,${Math.min(1, 0.35 + near * 0.8)})`;
        ctx.fillRect(sx - size / 2, sy - size / 2, size, size);
      }
    }
    // The planet, rising out of the bottom corner; gone while the stars streak.
    const show = 1 - streak;
    if (show > 0) {
      const [lit, night, air] = PLANETS[planet];
      const px = width * 0.8;
      const py = height * 1.02;
      const r = height * 0.55;
      ctx.globalAlpha = show;
      const halo = ctx.createRadialGradient(px, py, r * 0.96, px, py, r * 1.18);
      halo.addColorStop(0, `rgba(${air},0.55)`);
      halo.addColorStop(1, `rgba(${air},0)`);
      ctx.fillStyle = halo;
      ctx.fillRect(px - r * 1.2, py - r * 1.2, r * 2.4, r * 2.4);
      const body = ctx.createRadialGradient(px - r * 0.5, py - r * 0.55, r * 0.1, px - r * 0.1, py - r * 0.1, r * 1.05);
      body.addColorStop(0, lit);
      body.addColorStop(1, night);
      ctx.fillStyle = body;
      ctx.beginPath();
      ctx.arc(px, py, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.globalAlpha = 1;
    }
    texture.needsUpdate = true;
  };
  step(0);
  return { texture, step };
}

export function rugTexture(look: Look) {
  const [a, b, c] = look.rug;
  return canvasTexture(512, 512, (ctx) => {
    ctx.fillStyle = a;
    ctx.fillRect(0, 0, 512, 512);
    ctx.strokeStyle = b;
    ctx.lineWidth = 14;
    ctx.strokeRect(20, 20, 472, 472);
    ctx.lineWidth = 4;
    ctx.strokeRect(48, 48, 416, 416);
    ctx.fillStyle = c;
    for (let i = 0; i < 12; i++) {
      for (const [x, y] of [[60 + i * 36, 34], [60 + i * 36, 478], [34, 60 + i * 36], [478, 60 + i * 36]]) {
        ctx.beginPath();
        ctx.moveTo(x, y - 8); ctx.lineTo(x + 8, y); ctx.lineTo(x, y + 8); ctx.lineTo(x - 8, y);
        ctx.fill();
      }
    }
    // Central medallion.
    ctx.save();
    ctx.translate(256, 256);
    for (let r = 150; r > 20; r -= 26) {
      ctx.fillStyle = (r / 26) % 2 < 1 ? b : c;
      ctx.beginPath();
      ctx.moveTo(0, -r); ctx.lineTo(r * 0.8, 0); ctx.lineTo(0, r); ctx.lineTo(-r * 0.8, 0);
      ctx.fill();
    }
    ctx.restore();
    // Wool: fine noise.
    const image = ctx.getImageData(0, 0, 512, 512);
    const rand = seeded(3);
    for (let i = 0; i < image.data.length; i += 4) {
      const n = (rand() - 0.5) * 22;
      image.data[i] += n; image.data[i + 1] += n; image.data[i + 2] += n;
    }
    ctx.putImageData(image, 0, 0);
  });
}

function knitTexture([a, b]: [string, string]) {
  return canvasTexture(128, 128, (ctx) => {
    ctx.fillStyle = a;
    ctx.fillRect(0, 0, 128, 128);
    ctx.strokeStyle = b;
    ctx.lineWidth = 5;
    for (let y = 8; y < 128; y += 32) {
      ctx.beginPath();
      for (let x = 0; x <= 128; x += 16) ctx.lineTo(x, y + ((x / 16) % 2 ? 10 : 0));
      ctx.stroke();
    }
  }, [2, 2]);
}

/**
 * A soft round glow for additive sprites. Opaque grey on black, not white fading through alpha: WebKit dithers
 * canvas gradients, and un-premultiplying those near-transparent pixels turns the dither into coloured speckle.
 */
export function glowTexture() {
  const texture = canvasTexture(256, 256, (ctx) => {
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, 256, 256);
    const g = ctx.createRadialGradient(128, 128, 0, 128, 128, 128);
    for (const [at, level] of [[0, 0.9], [0.15, 0.6], [0.4, 0.2], [0.7, 0.05], [1, 0]]) {
      const v = Math.round(level * 255);
      g.addColorStop(at, `rgb(${v},${v},${v})`);
    }
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 256, 256);
  });
  texture.colorSpace = THREE.NoColorSpace; // the grey is a strength, not a colour
  return texture;
}

/**
 * A flame's shape: a teardrop, brightest at the root. Grey on black for
 * additive sprites (like the glow texture); layered, so the edge is soft.
 */
export function flameTexture() {
  const texture = canvasTexture(128, 256, (ctx) => {
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, 128, 256);
    for (let i = 0; i < 16; i++) {
      const s = 1 - i / 24;
      ctx.save();
      ctx.translate(64, 240);
      ctx.scale(s, s * (0.9 + i * 0.006));
      ctx.fillStyle = "rgba(255,255,255,0.17)";
      ctx.beginPath();
      ctx.moveTo(0, -232);
      ctx.bezierCurveTo(22, -160, 58, -110, 52, -54);
      ctx.bezierCurveTo(46, 0, -46, 0, -52, -54);
      ctx.bezierCurveTo(-58, -110, -22, -160, 0, -232);
      ctx.fill();
      ctx.restore();
    }
  });
  texture.colorSpace = THREE.NoColorSpace;
  return texture;
}

/** Warm by evening, blue at night, bright by day: the cosy window follows the viewer's own clock. */
export function skyColour(date = new Date()): THREE.Color {
  const h = date.getHours() + date.getMinutes() / 60;
  const stops: Array<[number, string]> = [
    [0, "#0b1030"], [5, "#1b1f4a"], [6.5, "#f3a37a"], [8, "#9fd3ff"], [17, "#8cc8ff"],
    [19, "#f08a5d"], [20.5, "#3a2a5e"], [22, "#0e1238"], [24, "#0b1030"],
  ];
  for (let i = 1; i < stops.length; i++) {
    const [h1, c1] = stops[i];
    const [h0, c0] = stops[i - 1];
    if (h <= h1) return new THREE.Color(c0).lerp(new THREE.Color(c1), (h - h0) / (h1 - h0));
  }
  return new THREE.Color(stops[0][1]);
}
export const isNight = (date = new Date()) => date.getHours() >= 20 || date.getHours() < 6;

function skyTexture(look: Look) {
  const night = isNight();
  return canvasTexture(512, 400, (ctx) => {
    const rand = seeded(11);
    if (look.sky === "time") {
      const top = skyColour();
      const g = ctx.createLinearGradient(0, 0, 0, 400);
      g.addColorStop(0, `#${top.clone().multiplyScalar(0.8).getHexString()}`);
      g.addColorStop(1, `#${top.clone().lerp(new THREE.Color("#ffd8a8"), night ? 0.05 : 0.35).getHexString()}`);
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, 512, 400);
      if (look.wallPattern === "blocks") {
        // The overworld: a square sun or moon, flat block clouds, grass and dirt hills, an oak.
        if (night) {
          ctx.fillStyle = "#fffbe0";
          for (let i = 0; i < 60; i++) ctx.fillRect(Math.floor(rand() * 128) * 4, Math.floor(rand() * 60) * 4, 4, 4);
          ctx.fillStyle = "#e8eef8"; ctx.fillRect(352, 60, 52, 52);
          ctx.fillStyle = "#b8c2d4"; ctx.fillRect(364, 72, 12, 12); ctx.fillRect(384, 88, 8, 8);
        } else {
          ctx.fillStyle = "#fff8a0"; ctx.fillRect(360, 50, 56, 56);
          ctx.fillStyle = "#fffbe0"; ctx.fillRect(372, 62, 32, 32);
          ctx.fillStyle = "rgba(255,255,255,0.92)";
          for (let i = 0; i < 5; i++) {
            const x = Math.floor(rand() * 112) * 4, y = 40 + Math.floor(rand() * 30) * 4;
            ctx.fillRect(x, y, 96 + Math.floor(rand() * 8) * 8, 20);
            ctx.fillRect(x + 16, y - 12, 48, 12);
          }
        }
        const cell = 16;
        for (let x = 0; x < 512; x += cell) {
          const top = 400 - cell * (5 + Math.round(Math.sin(x / 70) * 2 + Math.sin(x / 23) * 1.2));
          for (let y = top; y < 400; y += cell) {
            ctx.fillStyle = y === top ? (night ? "#1d3a1a" : "#5fa83a") : night ? "#241a12" : "#866043";
            ctx.fillRect(x, y, cell, cell);
            ctx.fillStyle = "rgba(0,0,0,0.12)";
            ctx.fillRect(x + (y / cell % 3) * 4, y + 6, 4, 4);
          }
        }
        ctx.fillStyle = night ? "#1a120a" : "#6b5130"; ctx.fillRect(112, 240, 16, 64);
        ctx.fillStyle = night ? "#10260f" : "#3f7a28"; ctx.fillRect(80, 192, 80, 56); ctx.fillRect(96, 176, 48, 16);
        return;
      }
      if (night) {
        ctx.fillStyle = "#fffbe0";
        for (let i = 0; i < 70; i++) ctx.fillRect(rand() * 512, rand() * 260, 1.5, 1.5);
        ctx.beginPath(); ctx.arc(380, 90, 26, 0, Math.PI * 2); ctx.fill();
      } else {
        ctx.fillStyle = "rgba(255,255,255,0.8)";
        for (let i = 0; i < 4; i++) {
          const x = rand() * 512; const y = 40 + rand() * 140;
          for (let j = 0; j < 5; j++) { ctx.beginPath(); ctx.arc(x + j * 18, y + (j % 2) * 6, 18, 0, Math.PI * 2); ctx.fill(); }
        }
      }
      // Pine hills.
      ctx.fillStyle = night ? "#0a1410" : "#2f5a3a";
      for (let x = -20; x < 540; x += 26) {
        const h = 60 + rand() * 70;
        ctx.beginPath(); ctx.moveTo(x, 400); ctx.lineTo(x + 18, 400 - h); ctx.lineTo(x + 36, 400); ctx.fill();
      }
    } else if (look.sky === "moon") {
      const g = ctx.createLinearGradient(0, 0, 0, 400);
      g.addColorStop(0, "#08020a"); g.addColorStop(1, "#3a0a1a");
      ctx.fillStyle = g; ctx.fillRect(0, 0, 512, 400);
      ctx.fillStyle = "#ffe9e0";
      for (let i = 0; i < 50; i++) ctx.fillRect(rand() * 512, rand() * 300, 1.2, 1.2);
      const moon = ctx.createRadialGradient(300, 130, 10, 300, 130, 110);
      moon.addColorStop(0, "rgba(255,230,220,1)"); moon.addColorStop(0.45, "rgba(255,200,190,0.95)"); moon.addColorStop(0.5, "rgba(200,40,60,0.25)"); moon.addColorStop(1, "rgba(120,0,20,0)");
      ctx.fillStyle = moon; ctx.beginPath(); ctx.arc(300, 130, 110, 0, Math.PI * 2); ctx.fill();
      // A ruined castle on the hill.
      ctx.fillStyle = "#050103";
      ctx.beginPath(); ctx.moveTo(0, 400); ctx.quadraticCurveTo(256, 280, 512, 360); ctx.lineTo(512, 400); ctx.fill();
      for (const [x, w, h] of [[120, 30, 120], [160, 60, 80], [230, 22, 150], [260, 50, 70]]) {
        ctx.fillRect(x, 330 - h, w, h + 60);
        for (let k = 0; k < w; k += 10) ctx.fillRect(x + k, 322 - h, 6, 8);
      }
    } else if (look.sky === "overcast") {
      // A grey, rain-heavy afternoon (or a black wet night) over college spires.
      const g = ctx.createLinearGradient(0, 0, 0, 400);
      g.addColorStop(0, night ? "#0d1115" : "#5d666b");
      g.addColorStop(1, night ? "#1c2228" : "#8d9590");
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, 512, 400);
      ctx.fillStyle = night ? "rgba(255,255,255,0.04)" : "rgba(255,255,255,0.12)";
      for (let i = 0; i < 6; i++) {
        const x = rand() * 512; const y = 30 + rand() * 120;
        for (let j = 0; j < 6; j++) { ctx.beginPath(); ctx.arc(x + j * 24, y + (j % 2) * 8, 26, 0, Math.PI * 2); ctx.fill(); }
      }
      ctx.fillStyle = night ? "#06080a" : "#2c3330";
      ctx.fillRect(0, 330, 512, 70);
      for (const [x, w, h] of [[30, 60, 120], [110, 30, 200], [150, 80, 110], [260, 26, 230], [300, 90, 130], [420, 50, 160]]) {
        ctx.fillRect(x, 400 - h, w, h);
        ctx.beginPath(); ctx.moveTo(x - 4, 400 - h); ctx.lineTo(x + w / 2, 400 - h - w * 0.9); ctx.lineTo(x + w + 4, 400 - h); ctx.fill();
        // Lit windows in the old halls.
        for (let wy = 400 - h + 14; wy < 390; wy += 22) for (let wx = x + 6; wx < x + w - 8; wx += 14) {
          if (rand() < (night ? 0.4 : 0.15)) { ctx.fillStyle = "#e8b860"; ctx.fillRect(wx, wy, 5, 9); ctx.fillStyle = night ? "#06080a" : "#2c3330"; }
        }
      }
    } else if (look.sky === "outbreak") {
      // A dead city at night: green haze, a sick moon, fires burning between the towers.
      const g = ctx.createLinearGradient(0, 0, 0, 400);
      g.addColorStop(0, "#050805"); g.addColorStop(0.65, "#18240f"); g.addColorStop(1, "#3a2a10");
      ctx.fillStyle = g; ctx.fillRect(0, 0, 512, 400);
      const moon = ctx.createRadialGradient(110, 90, 6, 110, 90, 80);
      moon.addColorStop(0, "rgba(220,240,180,0.95)"); moon.addColorStop(0.35, "rgba(190,220,140,0.7)"); moon.addColorStop(0.4, "rgba(154,213,59,0.18)"); moon.addColorStop(1, "rgba(154,213,59,0)");
      ctx.fillStyle = moon; ctx.beginPath(); ctx.arc(110, 90, 80, 0, Math.PI * 2); ctx.fill();
      let x = -10;
      while (x < 520) {
        const w = 26 + rand() * 46, h = 90 + rand() * 170;
        ctx.fillStyle = "#070905"; ctx.fillRect(x, 400 - h, w, h);
        // Broken tops and a few windows still lit.
        ctx.beginPath(); ctx.moveTo(x, 400 - h); ctx.lineTo(x + w * 0.4, 400 - h - 10 - rand() * 14); ctx.lineTo(x + w * 0.6, 400 - h + 6); ctx.lineTo(x + w, 400 - h - rand() * 8); ctx.lineTo(x + w, 400 - h + 2); ctx.fill();
        for (let wy = 400 - h + 10; wy < 380; wy += 14) for (let wx = x + 4; wx < x + w - 5; wx += 9) if (rand() < 0.06) { ctx.fillStyle = "#d8c070"; ctx.fillRect(wx, wy, 3, 5); }
        x += w + 2;
      }
      for (const fx of [70, 250, 400]) {
        const fire = ctx.createRadialGradient(fx, 395, 4, fx, 380, 70);
        fire.addColorStop(0, "rgba(255,190,80,0.9)"); fire.addColorStop(0.4, "rgba(255,90,20,0.45)"); fire.addColorStop(1, "rgba(255,60,0,0)");
        ctx.fillStyle = fire; ctx.fillRect(fx - 80, 300, 160, 100);
        ctx.fillStyle = "rgba(40,40,30,0.35)";
        for (let k = 0; k < 6; k++) { ctx.beginPath(); ctx.arc(fx + (rand() - 0.5) * 30 + k * 6, 320 - k * 30, 18 + k * 6, 0, Math.PI * 2); ctx.fill(); }
      }
      ctx.fillStyle = "rgba(154,213,59,0.07)"; ctx.fillRect(0, 250, 512, 150);
    } else if (look.sky === "code" || look.sky === "space") {
      ctx.fillStyle = "#000"; ctx.fillRect(0, 0, 512, 400);
    } else {
      const g = ctx.createLinearGradient(0, 0, 0, 400);
      g.addColorStop(0, "#090322"); g.addColorStop(0.7, "#3a0f5a"); g.addColorStop(1, "#ff2fb4");
      ctx.fillStyle = g; ctx.fillRect(0, 0, 512, 400);
      // Skyline in three layers, lit windows and a couple of neon signs.
      for (const [layer, colour] of [[0, "#1c1040"], [1, "#120a2c"], [2, "#07031a"]] as const) {
        let x = -10;
        while (x < 520) {
          const w = 30 + rand() * 50; const h = 120 + rand() * 180 - layer * 40;
          ctx.fillStyle = colour; ctx.fillRect(x, 400 - h, w, h);
          for (let wy = 400 - h + 8; wy < 395; wy += 12) for (let wx = x + 4; wx < x + w - 4; wx += 8) {
            if (rand() < 0.35) { ctx.fillStyle = rand() < 0.5 ? "#ffd86a" : rand() < 0.5 ? "#00f0ff" : "#ff7ad1"; ctx.fillRect(wx, wy, 3, 5); }
          }
          x += w + 4;
        }
      }
      ctx.font = "bold 26px sans-serif"; ctx.shadowBlur = 14;
      ctx.shadowColor = ctx.fillStyle = "#ff2fb4"; ctx.fillText("ラーメン", 40, 200);
      ctx.shadowColor = ctx.fillStyle = "#00f0ff"; ctx.fillText("HOFFLE", 340, 170);
    }
  });
}

/* ---------- geometry helpers ---------- */

export const mat = (colour: string, rough = 0.85, extra: THREE.MeshStandardMaterialParameters = {}) =>
  new THREE.MeshStandardMaterial({ color: colour, roughness: rough, ...extra });

export function box(w: number, h: number, d: number, material: THREE.Material, shadow = true) {
  const mesh = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), material);
  mesh.castShadow = shadow;
  mesh.receiveShadow = true;
  return mesh;
}

/** A soft box: the rounded edges are most of what makes upholstery read as cosy. */
export function cushion(w: number, h: number, d: number, material: THREE.Material, radius = 0.06) {
  const shape = new THREE.Shape();
  const r = Math.min(radius, w / 2, d / 2);
  shape.moveTo(-w / 2 + r, -d / 2);
  shape.lineTo(w / 2 - r, -d / 2);
  shape.quadraticCurveTo(w / 2, -d / 2, w / 2, -d / 2 + r);
  shape.lineTo(w / 2, d / 2 - r);
  shape.quadraticCurveTo(w / 2, d / 2, w / 2 - r, d / 2);
  shape.lineTo(-w / 2 + r, d / 2);
  shape.quadraticCurveTo(-w / 2, d / 2, -w / 2, d / 2 - r);
  shape.lineTo(-w / 2, -d / 2 + r);
  shape.quadraticCurveTo(-w / 2, -d / 2, -w / 2 + r, -d / 2);
  const bevel = Math.min(radius, h / 2.2);
  const geometry = new THREE.ExtrudeGeometry(shape, { depth: Math.max(0.001, h - bevel * 2), bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel * 0.8, bevelSegments: 4, curveSegments: 6 });
  geometry.rotateX(-Math.PI / 2);
  geometry.translate(0, -h / 2 + bevel, 0);
  const mesh = new THREE.Mesh(geometry, material);
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  return mesh;
}

export function tagSeat(object: THREE.Object3D, seat: string) {
  object.traverse((part) => { part.userData.seat = seat; });
  return object;
}

/** A sofa of `seats` places, centred on its own origin, facing -Z. */
function sofa(look: Look, seats: number, sofaMaterial: THREE.Material, cushionMaterial: THREE.Material) {
  const group = new THREE.Group();
  const width = seats * 0.8 + 0.4;
  const base = cushion(width, 0.32, 0.9, sofaMaterial, 0.08);
  base.position.set(0, 0.24, 0.05);
  const back = cushion(width, 0.62, 0.24, sofaMaterial, 0.1);
  back.position.set(0, 0.62, 0.42);
  back.rotation.x = -0.12;
  const armL = cushion(0.24, 0.5, 0.9, sofaMaterial, 0.1);
  armL.position.set(-width / 2 + 0.12, 0.45, 0.05);
  const armR = armL.clone();
  armR.position.x = width / 2 - 0.12;
  group.add(base, back, armL, armR);
  for (let i = 0; i < seats; i++) {
    const x = (i - (seats - 1) / 2) * 0.8;
    const seatCushion = cushion(0.76, 0.14, 0.7, cushionMaterial, 0.06);
    seatCushion.position.set(x, 0.46, -0.02);
    const backCushion = cushion(0.74, 0.42, 0.16, cushionMaterial, 0.07);
    backCushion.position.set(x, 0.74, 0.26);
    backCushion.rotation.x = -0.18;
    group.add(seatCushion, backCushion);
  }
  for (const [x, z] of [[-width / 2 + 0.12, -0.32], [width / 2 - 0.12, -0.32], [-width / 2 + 0.12, 0.42], [width / 2 - 0.12, 0.42]]) {
    const leg = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.025, 0.1, 8), mat(look.woodDark, 0.5));
    leg.position.set(x, 0.05, z);
    group.add(leg);
  }
  return group;
}

function pillow(colour: string) {
  const mesh = cushion(0.42, 0.14, 0.42, fabric(colour, { sheen: 1 }), 0.07);
  mesh.rotation.x = Math.PI / 2 - 0.35;
  return mesh;
}

export function candle(height = 0.16, colour = "#fff4dc") {
  const group = new THREE.Group();
  const body = new THREE.Mesh(new THREE.CylinderGeometry(0.028, 0.03, height, 12), mat(colour, 0.6));
  body.position.y = height / 2;
  const flame = new THREE.Mesh(new THREE.SphereGeometry(0.016, 8, 6), new THREE.MeshBasicMaterial({ color: "#ffcf70" }));
  flame.scale.y = 1.8;
  flame.position.y = height + 0.03;
  flame.userData.flicker = Math.random() * 10;
  group.add(body, flame);
  group.userData.flame = flame;
  return group;
}

export function plant(look: Look, scale = 1, leafy = "#4f8f4f") {
  const group = new THREE.Group();
  const pot = new THREE.Mesh(new THREE.CylinderGeometry(0.18, 0.13, 0.32, 18), mat(look.wallPattern === "panels" ? "#2a2340" : "#b8643f", 0.7));
  pot.position.y = 0.16;
  pot.castShadow = true;
  group.add(pot);
  const rand = seeded(Math.floor(scale * 100));
  for (let i = 0; i < 9; i++) {
    const leaf = new THREE.Mesh(new THREE.SphereGeometry(0.15, 10, 8), mat(new THREE.Color(leafy).offsetHSL(0, 0, (rand() - 0.5) * 0.12).getStyle(), 0.9));
    leaf.scale.set(0.45, 1.5, 0.2);
    const a = (i / 9) * Math.PI * 2;
    leaf.position.set(Math.cos(a) * 0.13, 0.5 + rand() * 0.25, Math.sin(a) * 0.13);
    leaf.rotation.set(Math.sin(a) * 0.6, -a, Math.cos(a) * 0.6);
    leaf.castShadow = true;
    group.add(leaf);
  }
  group.scale.setScalar(scale);
  return group;
}

const CIRCLE_PILLOWS = [0, 1, 2, 3, 4];

export type { RoomThings } from "./room-things";

export interface BuiltRoom {
  root: THREE.Group;
  /** Things above head height, hidden in the overhead view so they never block it. */
  ceiling: THREE.Group;
  screenMaterial: THREE.MeshBasicMaterial;
  /** What the screen shows when nothing is on it (null: dark glass). */
  idleScreen?: THREE.Texture | null;
  /** The tabletop's battle map: an uploaded image in place of the drawn one (null: back to it). */
  setTableMap?: (image: HTMLImageElement | null, turns?: number, zoom?: number) => void;
  /** The tabletop's map colour (sRGB 0-255) under a point, for the pawns standing on it; null off the map. */
  mapColourAt?: (x: number, z: number) => [number, number, number] | null;
  /** The meadow cabin's Blåhaj (the living room's is one of its things). */
  shark?: THREE.Group;
  /** The things you can touch, in the living room. */
  things?: RoomThings;
  background: THREE.Color;
  fog: THREE.Fog;
  exposure: number;
  update: (t: number, dt: number) => void;
  /** Where I am and how I look at the room, for scenery that changes with it (the meadow cabin's roof). */
  viewer?: (x: number, z: number, view: string) => void;
  /** Where everyone is, each frame, for scenery that answers them (the apartments' doors). */
  people?: (spots: Array<{ x: number; z: number }>) => void;
  dispose: () => void;
}

export function buildRoom(theme: RoomTheme): BuiltRoom {
  const look = LOOKS[theme];
  const root = new THREE.Group();
  const ceiling = new THREE.Group();
  root.add(ceiling);
  const W = ROOM_HALF_X * 2;
  const D = ROOM_HALF_Z * 2;
  const H = ROOM_HEIGHT;
  const flickers: Array<{ mesh: THREE.Object3D; phase: number; base: number }> = [];
  const lights: Array<{ light: THREE.PointLight; base: number; phase: number; amount: number; switch?: string }> = [];
  const animated: Array<(t: number, dt: number) => void> = [];
  // The things you can touch: switches (lamps, the fire, the curtains) and moments (the cat, the guitar).
  const kit = new ThingKit(root);
  const { tag, onSwitch, level, things, playing } = kit;
  let hacking = 0;
  /** Where the cat's hearts float up from. */
  const hearts: THREE.Vector3[] = [];
  const glow = glowTexture();
  const addGlow = (colour: string, size: number, at: THREE.Vector3, opacity = 0.55, parent: THREE.Object3D = root) => {
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: glow, color: colour, transparent: true, opacity, blending: THREE.AdditiveBlending, depthWrite: false }));
    sprite.scale.setScalar(size);
    sprite.position.copy(at);
    // A glow is light, not a thing: pointing through it reaches what is behind.
    sprite.raycast = () => undefined;
    parent.add(sprite);
    return sprite;
  };
  const addLight = (colour: string, intensity: number, distance: number, at: THREE.Vector3, shadow = false, flicker = 0) => {
    const light = new THREE.PointLight(colour, intensity, distance, 1.8);
    light.position.copy(at);
    if (shadow) {
      light.castShadow = true;
      // A cube of six: 1024 each is plenty for soft firelight, and a quarter of the fill of 2048.
      light.shadow.mapSize.set(1024, 1024);
      light.shadow.bias = 0.0005;
      light.shadow.normalBias = 0.03;
      light.shadow.radius = 1;
    }
    root.add(light);
    if (flicker) lights.push({ light, base: intensity, phase: Math.random() * 10, amount: flicker });
    return light;
  };

  // Floor, rug.
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(W, D), floorMaterial(look, W, D));
  floor.rotation.x = -Math.PI / 2;
  floor.receiveShadow = true;
  floor.userData.floor = true;
  root.add(floor);
  const rug = new THREE.Mesh(new THREE.PlaneGeometry(4.6, 3.4), dress(mat("#ffffff", 1, { map: rugTexture(look) }), "carpet", { repeat: [4.6, 3.4], detail: false, bump: 1.2 }));
  rug.rotation.x = -Math.PI / 2;
  rug.position.set(0, 0.006, -2.8);
  rug.receiveShadow = true;
  rug.userData.floor = true;
  root.add(rug);
  // A round rug in the reading corner.
  const roundRug = new THREE.Mesh(new THREE.CircleGeometry(1.0, 40), dress(mat(look.rug[2], 1), "carpet", { repeat: [2, 2] }));
  roundRug.rotation.x = -Math.PI / 2;
  roundRug.position.set(-6.35, 0.006, 0.45);
  roundRug.receiveShadow = true;
  roundRug.userData.floor = true;
  root.add(roundRug);

  // Walls: four inward planes, so whichever is between the overhead camera and the room is culled.
  const code = look.wallPattern === "code" ? codeRain(512, 256, 40) : null;
  const wallMaterial = mat("#ffffff", 0.95, { map: code ? code.texture : wallTexture(look), ...(code ? { emissive: "#ffffff", emissiveMap: code.texture, emissiveIntensity: 0.55 } : {}) });
  if (look.wallPattern === "hull") Object.assign(wallMaterial, { metalness: 0.35, roughness: 0.55 });
  else if (!code) plasterOver(wallMaterial);
  const wainscotMaterial = woodMaterial(look.wainscot, 0.6, [6, 0.5]);
  const trimMaterial = mat(look.trim, 0.5, theme === "cyberpunk" ? { emissive: look.trim, emissiveIntensity: 1.6 } : {});
  const walls: Array<[number, number, number, number]> = [
    [W, 0, -ROOM_HALF_Z, 0], [W, 0, ROOM_HALF_Z, Math.PI], [D, -ROOM_HALF_X, 0, Math.PI / 2], [D, ROOM_HALF_X, 0, -Math.PI / 2],
  ];
  // The window in the east wall is a real one where the theme lives in an ordinary city: a hole, and the street beyond.
  const realView = (look.sky === "time" && theme !== "minecraft") || look.sky === "overcast";
  const holed = (width: number) => {
    const shape = new THREE.Shape();
    shape.moveTo(-width / 2, -H / 2);
    shape.lineTo(width / 2, -H / 2);
    shape.lineTo(width / 2, H / 2);
    shape.lineTo(-width / 2, H / 2);
    shape.closePath();
    // Along the east wall its own x runs north to south, with the room's z.
    const hole = new THREE.Path();
    hole.moveTo(LOUNGE_WINDOW_Z - 1.1, 0.98 - H / 2);
    hole.lineTo(LOUNGE_WINDOW_Z + 1.1, 0.98 - H / 2);
    hole.lineTo(LOUNGE_WINDOW_Z + 1.1, 2.6 - H / 2);
    hole.lineTo(LOUNGE_WINDOW_Z - 1.1, 2.6 - H / 2);
    hole.closePath();
    shape.holes.push(hole);
    const geometry = new THREE.ShapeGeometry(shape);
    // Plane-style texture coordinates: 0 to 1 across the whole wall.
    const pos = geometry.attributes.position;
    const uv = geometry.attributes.uv;
    for (let i = 0; i < pos.count; i++) uv.setXY(i, (pos.getX(i) + width / 2) / width, (pos.getY(i) + H / 2) / H);
    uv.needsUpdate = true;
    return geometry;
  };
  for (const [width, x, z, ry] of walls) {
    const wall = new THREE.Mesh(realView && x === ROOM_HALF_X ? holed(width) : new THREE.PlaneGeometry(width, H), wallMaterial);
    wall.position.set(x, H / 2, z);
    wall.rotation.y = ry;
    wall.receiveShadow = true;
    root.add(wall);
    const inward = new THREE.Vector3(Math.sin(ry), 0, Math.cos(ry));
    const lower = new THREE.Mesh(new THREE.PlaneGeometry(width, 0.95), wainscotMaterial);
    lower.position.set(x + inward.x * 0.012, 0.475, z + inward.z * 0.012);
    lower.rotation.y = ry;
    lower.receiveShadow = true;
    root.add(lower);
    for (const [y, h] of [[0.96, 0.05], [0.06, 0.12]] as const) {
      const rail = box(width, h, 0.04, trimMaterial, false);
      rail.position.set(x + inward.x * 0.03, y, z + inward.z * 0.03);
      rail.rotation.y = ry;
      root.add(rail);
    }
    const crown = box(width, 0.1, 0.06, trimMaterial, false);
    crown.position.set(x + inward.x * 0.03, H - 0.05, z + inward.z * 0.03);
    crown.rotation.y = ry;
    ceiling.add(crown);
  }
  const ceilingPlane = new THREE.Mesh(new THREE.PlaneGeometry(W, D), dress(mat(look.ceiling, 1), "plaster", { repeat: [6, 4.5], bump: 0.4, rough: false, detail: false }));
  ceilingPlane.rotation.x = Math.PI / 2;
  ceilingPlane.position.y = H;
  ceiling.add(ceilingPlane);
  for (let x = -ROOM_HALF_X + 1.2; x < ROOM_HALF_X; x += 2.4) {
    const beam = box(0.22, 0.24, D, woodMaterial(look.beam, 0.75, [0.4, 4]), false);
    beam.position.set(x, H - 0.12, 0);
    ceiling.add(beam);
  }

  // Hearth: stone (or gothic marble, or a server rack, or a holo-fireplace) on the north wall.
  const hearthZ = -ROOM_HALF_Z;
  const stoneColour = theme === "galaxy" ? "#3c414b" : theme === "minecraft" ? "#9a9a9a" : theme === "y2k" ? "#d9d4e8" : theme === "zombie" ? "#4a4c44" : theme === "cozy" ? "#9c8f80" : theme === "vampire" ? "#2a2226" : theme === "matrix" ? "#0b120d" : "#1d1838";
  const stone = mat(stoneColour, 0.95, theme === "cyberpunk" ? { metalness: 0.6, roughness: 0.3 } : {});
  // Real stonework for the stone hearths; the hacker's rack and the holo-fireplace stay smooth.
  if (theme !== "cyberpunk" && theme !== "matrix") dress(stone, "stone", { repeat: [1.6, 1], bump: 1.1 });
  const surround = box(2.6, 1.3, 0.6, stone);
  surround.position.set(0, 0.65, hearthZ + 0.3);
  const chimney = box(1.9, H - 1.3, 0.4, stone);
  chimney.position.set(0, 1.3 + (H - 1.3) / 2, hearthZ + 0.2);
  const mantel = box(2.9, 0.1, 0.72, woodMaterial(look.wood, 0.6));
  mantel.position.set(0, 1.34, hearthZ + 0.36);
  const firebox = box(1.2, 0.8, 0.36, mat("#0d0806", 1), false);
  firebox.position.set(0, 0.42, hearthZ + 0.45);
  // Its face is 3cm proud of the stone behind it, closer than the fire light's shadow map can resolve: it would speckle.
  firebox.receiveShadow = false;
  const hearthStep = box(2.9, 0.08, 0.5, stone);
  hearthStep.position.set(0, 0.04, hearthZ + 0.82);
  root.add(surround, chimney, mantel, firebox, hearthStep);
  const fireGroup = new THREE.Group();
  fireGroup.position.set(0, 0, hearthZ + 0.62);
  root.add(fireGroup);
  if (theme !== "cyberpunk") {
    for (let i = 0; i < 3; i++) {
      const log = new THREE.Mesh(new THREE.CylinderGeometry(0.06, 0.07, 0.75, 10), theme === "galaxy" ? mat("#3a3e47", 0.4, { metalness: 0.7 }) : mat(theme === "matrix" ? "#0e1a12" : "#4a2e1c", 1));
      log.rotation.z = Math.PI / 2;
      log.rotation.y = (i - 1) * 0.4;
      log.position.set(0, 0.1 + (i === 1 ? 0.09 : 0), 0);
      fireGroup.add(log);
    }
  }
  if (theme === "cyberpunk") {
    // The holo-fireplace: wireframe cones.
    const flameMaterial = (colour: string, opacity: number) => new THREE.MeshBasicMaterial({ color: colour, transparent: true, opacity, blending: THREE.AdditiveBlending, depthWrite: false, wireframe: true });
    for (let i = 0; i < 9; i++) {
      const outer = i % 3 !== 0;
      const opacity = outer ? 0.55 : 0.9;
      const flame = new THREE.Mesh(new THREE.ConeGeometry(outer ? 0.1 : 0.06, outer ? 0.45 : 0.3, 10, 1, true), flameMaterial(outer ? look.fire[1] : look.fire[0], opacity));
      flame.position.set(-0.36 + (i % 7) * 0.12, outer ? 0.36 : 0.3, (i % 2) * 0.06 - 0.03);
      flickers.push({ mesh: flame, phase: i * 1.7, base: 1 });
      fireGroup.add(flame);
      onSwitch("fire", (k) => { flame.material.opacity = opacity * k; flame.visible = k > 0.01; });
    }
  } else {
    // Tongues of flame along the logs: a solid outer flame shaped by the texture, a brighter core added over it.
    const flame = flameTexture();
    const tongues: Array<{ sprite: THREE.Sprite; w: number; h: number; phase: number; base: number }> = [];
    for (const [i, x] of [-0.26, -0.09, 0.08, 0.25].entries()) {
      const tall = i === 1 || i === 2 ? 0.66 : 0.5;
      for (const core of [false, true]) {
        const sprite = new THREE.Sprite(new THREE.SpriteMaterial(core
          ? { map: flame, color: look.fire[0], transparent: true, opacity: 0.85, blending: THREE.AdditiveBlending, depthWrite: false }
          : { alphaMap: flame, color: look.fire[1], transparent: true, opacity: 0.8, depthWrite: false }));
        sprite.center.set(0.5, 0.04);
        sprite.raycast = () => undefined;
        // Rooted on the back log, just in front of it so the front log does not hide them.
        sprite.position.set(x, 0.16, 0.08);
        sprite.renderOrder = 2;
        tongues.push({ sprite, w: core ? 0.16 : 0.26, h: core ? tall * 0.6 : tall, phase: i * 1.9 + (core ? 0.7 : 0), base: core ? 0.85 : 0.8 });
        fireGroup.add(sprite);
      }
    }
    animated.push((t) => {
      const k = level("fire");
      // Dying down, the flames shrink before they go; catching, they leap up.
      const height = k < 1 ? 0.25 + 0.75 * k + Math.sin(k * Math.PI) * 0.35 : 1;
      for (const tongue of tongues) {
        tongue.sprite.visible = k > 0.01;
        tongue.sprite.scale.set(tongue.w * (0.92 + Math.sin(t * 6.3 + tongue.phase) * 0.08), height * tongue.h * (0.84 + Math.sin(t * 9 + tongue.phase) * 0.12 + Math.sin(t * 17 + tongue.phase * 2) * 0.06), 1);
        tongue.sprite.material.opacity = k * tongue.base * (0.88 + Math.sin(t * 13 + tongue.phase) * 0.12);
      }
    });
    // A bed of glowing coals under the logs, breathing; grey ash once the fire is out.
    const coals = canvasTexture(256, 64, (ctx) => {
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 256, 64);
      const r = seeded(21);
      for (let i = 0; i < 140; i++) {
        const x = r() * 256; const y = 8 + r() * 48; const size = 4 + r() * 10;
        const g = ctx.createRadialGradient(x, y, 0, x, y, size);
        g.addColorStop(0, r() < 0.3 ? look.fire[0] : look.fire[1]);
        g.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = g;
        ctx.beginPath(); ctx.arc(x, y, size, 0, Math.PI * 2); ctx.fill();
      }
    });
    const bed = new THREE.Mesh(new THREE.PlaneGeometry(0.78, 0.22), new THREE.MeshBasicMaterial({ map: coals, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false, toneMapped: false }));
    bed.rotation.x = -Math.PI / 2;
    bed.position.set(0, 0.035, 0.0);
    fireGroup.add(bed);
    const ash = new THREE.Mesh(new THREE.PlaneGeometry(0.8, 0.24), mat("#2a2420", 1));
    ash.rotation.x = -Math.PI / 2;
    ash.position.set(0, 0.03, 0.0);
    fireGroup.add(ash);
    animated.push((t) => {
      const k = level("fire");
      bed.material.color.setScalar(Math.max(0, k * (0.75 + Math.sin(t * 1.3) * 0.15 + Math.sin(t * 3.7) * 0.08) + (1 - k) * 0.06));
    });
  }
  for (const [colour, size, y, z, opacity] of [[look.fire[1], 2.2, 0.45, 0.1, 0.6], [look.fire[0], 0.9, 0.3, 0.12, 0.7]] as const) {
    const fireGlow = addGlow(colour, size, new THREE.Vector3(0, y, z), opacity, fireGroup);
    onSwitch("fire", (k) => { fireGlow.material.opacity = opacity * k; fireGlow.visible = k > 0.01; });
  }
  addLight(look.fireLight, 6, 11, new THREE.Vector3(0, 0.6, hearthZ + 1.1), true, 0.18);
  lights[lights.length - 1].switch = "fire";
  // The fire's own hit box: the logs and flames are small, the hearth's mouth is what you reach for.
  const fireHit = box(1.15, 0.8, 0.3, new THREE.MeshBasicMaterial({ visible: false }), false);
  fireHit.position.set(0, 0.42, 0.0);
  fireGroup.add(fireHit);
  // Embers drifting up out of the fire.
  const emberCount = 40;
  const embers = new THREE.BufferGeometry();
  const emberPos = new Float32Array(emberCount * 3);
  const emberLife = new Float32Array(emberCount).map(() => Math.random());
  embers.setAttribute("position", new THREE.BufferAttribute(emberPos, 3));
  const emberPoints = new THREE.Points(embers, new THREE.PointsMaterial({ color: look.fire[0], size: 0.035, transparent: true, opacity: 0.9, blending: THREE.AdditiveBlending, depthWrite: false }));
  emberPoints.raycast = () => undefined;
  fireGroup.add(emberPoints);
  /** A shower of sparks when the fire is lit, fading back to the usual drift. */
  let sparks = 0;
  onSwitch("fire", (k) => { emberPoints.material.opacity = 0.9 * k; emberPoints.visible = k > 0.01; });
  animated.push((_, dt) => {
    sparks = Math.max(0, sparks - dt * 0.7);
    for (let i = 0; i < emberCount; i++) {
      emberLife[i] += dt * (0.25 + (i % 5) * 0.05) * (1 + sparks * 3);
      if (emberLife[i] > 1) emberLife[i] = 0;
      const l = emberLife[i];
      emberPos[i * 3] = Math.sin(i * 12.9 + l * 6) * 0.3 * (1 - l * 0.5) * (1 + sparks * 1.5);
      emberPos[i * 3 + 1] = 0.2 + l * 0.85 * (1 + sparks);
      emberPos[i * 3 + 2] = Math.cos(i * 4.1) * 0.08;
    }
    embers.attributes.position.needsUpdate = true;
  });

  tag(fireGroup, "fire");

  // TV / screen over the mantel. In Matrix it is a big CRT-green monitor wall.
  const tvFrame = box(2.0, 1.16, 0.07, mat("#0b0b0e", 0.4, { metalness: 0.4 }));
  tvFrame.position.set(0, 2.15, hearthZ + 0.44);
  // Until a share or the music is on it: a dim picture of the room's own sky, so it is not a black hole over the fire.
  const idleScreen = canvasTexture(768, 432, (ctx) => {
    const g = ctx.createLinearGradient(0, 0, 0, 432);
    const [top, bottom, ink] = theme === "vampire" ? ["#1a0509", "#3a0b16", "#b08a3e"] : theme === "matrix" ? ["#010603", "#03140a", "#00c853"]
      : theme === "galaxy" ? ["#02030a", "#0a1430", "#ffe81f"]
      : theme === "cyberpunk" ? ["#0b0620", "#2a0f45", "#00f0ff"] : theme === "academia" ? ["#0d1210", "#2a2016", "#c9a45c"] : ["#14100c", "#3a2416", "#ffcf8a"];
    g.addColorStop(0, top); g.addColorStop(1, bottom);
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 768, 432);
    ctx.globalAlpha = 0.5;
    ctx.fillStyle = ink;
    for (let i = 0; i < 40; i++) { const x = (i * 197) % 768; const y = (i * 89) % 300; ctx.fillRect(x, y, 2, 2); }
    ctx.globalAlpha = 0.75;
    ctx.textAlign = "center"; ctx.textBaseline = "middle";
    ctx.font = "italic 34px Georgia, serif";
    ctx.fillText("Share a screen or play some music", 384, 300);
    ctx.globalAlpha = 0.4;
    ctx.font = "22px system-ui, sans-serif";
    ctx.fillText("it shows up here", 384, 344);
  });
  const screenMaterial = new THREE.MeshBasicMaterial({ map: idleScreen, toneMapped: false });
  const screen = new THREE.Mesh(new THREE.PlaneGeometry(1.9, 1.07), screenMaterial);
  screen.position.set(0, 2.15, hearthZ + 0.48);
  root.add(tvFrame, screen);

  // Mantel things.
  const mantelTop = 1.39;
  const mantelZ = hearthZ + 0.4;
  const candleSpots = theme === "vampire" ? [-1.25, -1.15, -1.05, 1.05, 1.15, 1.25] : [-1.2, -1.08, 1.15];
  for (const [i, x] of candleSpots.entries()) {
    const c = candle(0.12 + (i % 3) * 0.06, theme === "vampire" ? "#efe4d0" : theme === "matrix" ? "#cfe" : "#fff4dc");
    c.position.set(x, mantelTop, mantelZ);
    root.add(c);
    flickers.push({ mesh: c.userData.flame, phase: i * 2.3, base: 1 });
    addGlow(theme === "matrix" ? "#7dffaa" : "#ffb35c", 0.35, new THREE.Vector3(x, mantelTop + c.userData.flame.position.y, mantelZ), 0.6);
  }
  const mantelPlant = plant(look, 0.55, theme === "vampire" ? "#2a3a26" : "#4f8f4f");
  mantelPlant.position.set(0.8, mantelTop, mantelZ);
  root.add(mantelPlant);
  // Photo frames on the mantel.
  for (const [x, colour] of [[-0.75, "#c9a27a"], [-0.55, "#7aa6c9"]] as const) {
    const frame = box(0.16, 0.2, 0.02, mat(look.trim, 0.5));
    frame.position.set(x, mantelTop + 0.1, mantelZ - 0.1);
    frame.rotation.x = -0.12;
    const photo = new THREE.Mesh(new THREE.PlaneGeometry(0.12, 0.15), mat(colour, 1));
    photo.position.set(x, mantelTop + 0.1, mantelZ - 0.088);
    photo.rotation.x = -0.12;
    root.add(frame, photo);
  }

  // Seating.
  // Velvet for the vampire, a leather Chesterfield in the library, wool everywhere else.
  const sofaMaterial = theme === "academia" ? dress(mat(look.sofa, 0.45), "leather", { repeat: [2, 2], detail: false, bump: 0.7 }) : fabric(look.sofa, { sheen: theme === "vampire" ? 1 : 0.7 });
  const cushionMaterial = theme === "academia" ? dress(mat(look.sofaCushion, 0.45), "leather", { repeat: [2, 2], detail: false, bump: 0.7 }) : fabric(look.sofaCushion, { sheen: theme === "vampire" ? 1 : 0.7 });
  const couch = sofa(look, 3, sofaMaterial, cushionMaterial);
  couch.position.set(0, 0, -0.75);
  root.add(couch);
  for (const seat of LOUNGE_SEATS.filter((s) => s.id.startsWith("couch"))) {
    const hit = box(0.78, 0.5, 0.9, new THREE.MeshBasicMaterial({ visible: false }), false);
    hit.position.set(seat.x, 0.4, seat.z + 0.15);
    tagSeat(hit, seat.id);
    root.add(hit);
  }
  for (const [i, colour] of look.pillows.slice(0, 3).entries()) {
    const p = pillow(colour);
    p.position.set(-1.05 + i * 1.05 + (i === 1 ? 0.1 : 0), 0.66, -0.58);
    p.rotation.z = (i - 1) * 0.25;
    root.add(p);
  }
  const blanket = cushion(0.55, 0.05, 1.0, mat("#ffffff", 1, { map: knitTexture(look.blanket) }), 0.02);
  blanket.position.set(1.32, 0.72, -0.72);
  blanket.rotation.z = -0.25;
  root.add(blanket);

  const loveseat = sofa(look, 2, sofaMaterial, cushionMaterial);
  loveseat.rotation.y = -Math.PI / 2;
  loveseat.position.set(-2.95, 0, -2.97);
  root.add(loveseat);
  for (const id of ["love-1", "love-2"]) {
    const seat = seatById(id)!;
    const hit = box(0.9, 0.5, 0.8, new THREE.MeshBasicMaterial({ visible: false }), false);
    hit.position.set(seat.x - 0.15, 0.4, seat.z);
    tagSeat(hit, id);
    root.add(hit);
  }
  const lovePillow = pillow(look.pillows[3]);
  lovePillow.rotation.y = -Math.PI / 2;
  lovePillow.position.set(-3.08, 0.66, -3.6);
  root.add(lovePillow);

  const armchair = (seatId: string, rotation: number) => {
    const seat = seatById(seatId)!;
    const chair = new THREE.Group();
    const material = theme === "cozy" || theme === "academia" ? dress(mat(theme === "cozy" ? "#8e5a3c" : look.sofa, 0.5), "leather", { repeat: [2, 2], detail: false, bump: 0.8 }) : fabric(look.sofa);
    const base = cushion(0.86, 0.36, 0.86, material, 0.08);
    base.position.y = 0.26;
    const back = cushion(0.86, 0.72, 0.2, material, 0.1);
    back.position.set(0, 0.7, 0.36);
    back.rotation.x = -0.15;
    const wingL = cushion(0.18, 0.55, 0.8, material, 0.08);
    wingL.position.set(-0.38, 0.55, 0.02);
    const wingR = wingL.clone();
    wingR.position.x = 0.38;
    const seatCushion = cushion(0.56, 0.12, 0.6, fabric(look.sofaCushion), 0.05);
    seatCushion.position.set(0, 0.48, -0.04);
    chair.add(base, back, wingL, wingR, seatCushion);
    chair.position.set(seat.x, 0, seat.z);
    chair.rotation.y = rotation;
    tagSeat(chair, seatId);
    root.add(chair);
    return chair;
  };
  armchair("arm-e", -seatById("arm-e")!.facing);
  armchair("read-1", -seatById("read-1")!.facing);
  // A side table and lamp by the reading chair, a stack of books on the floor.
  const sideTable = new THREE.Mesh(new THREE.CylinderGeometry(0.28, 0.28, 0.04, 24), woodMaterial(look.wood, 0.5));
  sideTable.position.set(-7.15, 0.55, -0.25);
  const sideLeg = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.05, 0.55, 10), woodMaterial(look.woodDark, 0.5));
  sideLeg.position.set(-7.15, 0.275, -0.25);
  root.add(sideTable, sideLeg);
  /** A sip sends up a big puff of steam, easing back to a wisp. */
  let steam = 0;
  const mug = (x: number, y: number, z: number, colour: string) => {
    const cup = new THREE.Mesh(new THREE.CylinderGeometry(0.045, 0.04, 0.1, 16), mat(colour, 0.4));
    cup.position.set(x, y + 0.05, z);
    const handle = new THREE.Mesh(new THREE.TorusGeometry(0.025, 0.008, 6, 12, Math.PI), mat(colour, 0.4));
    handle.rotation.z = -Math.PI / 2;
    handle.position.set(0.045, 0, 0);
    cup.add(handle);
    root.add(tag(cup, "mug"));
    // Steam: a few soft sprites drifting up and fading.
    for (let i = 0; i < 3; i++) {
      // The glow is grey on black for adding light; as steam it is an alpha mask, or it draws its whole square.
      const puff = addGlow("#ffffff", 0.08, new THREE.Vector3(x, y + 0.12, z), 0);
      puff.material.blending = THREE.NormalBlending;
      puff.material.alphaMap = glow;
      puff.material.map = null;
      animated.push((t) => {
        const l = (t * 0.35 + i / 3) % 1;
        puff.position.set(x + Math.sin(t * 2 + i) * 0.02, y + 0.12 + l * 0.3 * (1 + steam), z);
        puff.scale.setScalar((0.06 + l * 0.12) * (1 + steam * 1.5));
        puff.material.opacity = 0.22 * Math.sin(l * Math.PI) * (1 + steam * 1.6);
      });
    }
  };
  mug(-7.07, 0.57, -0.3, theme === "vampire" ? "#5e0b16" : "#f5efe4");
  for (let i = 0; i < 4; i++) {
    const book = box(0.3 - i * 0.02, 0.05, 0.22, mat(["#9c3f3a", "#3e5a6b", "#e6b86a", "#5a7d4f"][i], 0.8));
    book.position.set(-7.25, 0.025 + i * 0.05, 1.3);
    book.rotation.y = i * 0.3;
    root.add(book);
  }

  // Fireside floor cushions and beanbags.
  for (const id of ["cushion-1", "cushion-2"]) {
    const seat = seatById(id)!;
    const pouf = cushion(0.65, 0.16, 0.65, fabric(id === "cushion-1" ? look.pillows[0] : look.pillows[1]), 0.08);
    pouf.position.set(seat.x, 0.09, seat.z);
    pouf.rotation.y = 0.3;
    tagSeat(pouf, id);
    root.add(pouf);
  }
  for (const id of ["bean-1", "bean-2"]) {
    const seat = seatById(id)!;
    const bean = new THREE.Mesh(new THREE.SphereGeometry(0.48, 28, 18), fabric(id === "bean-1" ? look.pillows[3] : look.pillows[2], { repeat: [4, 2] }));
    bean.scale.set(1, 0.55, 1);
    bean.position.set(seat.x, 0.22, seat.z);
    bean.castShadow = true;
    tagSeat(bean, id);
    root.add(bean);
  }

  // Two cushion circles on the south floor: a rug, a low table with a lantern, and five poufs each.
  CIRCLES.forEach((circle, n) => {
    // A round rug with a thin lighter border; quiet enough that the poufs on it stand out.
    const ring = new THREE.Mesh(new THREE.CircleGeometry(1.4, 56), dress(mat(look.rug[2], 1), "carpet", { repeat: [2.5, 2.5] }));
    ring.rotation.x = -Math.PI / 2;
    ring.position.set(circle.x, 0.007, circle.z);
    ring.receiveShadow = true;
    ring.userData.floor = true;
    const inner = new THREE.Mesh(new THREE.RingGeometry(1.2, 1.28, 56), mat(look.rug[1], 1));
    inner.rotation.x = -Math.PI / 2;
    inner.position.set(circle.x, 0.009, circle.z);
    inner.userData.floor = true;
    root.add(ring, inner);
    const top = new THREE.Mesh(new THREE.CylinderGeometry(0.34, 0.34, 0.05, 28), woodMaterial(look.wood, 0.45));
    top.position.set(circle.x, 0.3, circle.z);
    top.castShadow = true;
    const stem = new THREE.Mesh(new THREE.CylinderGeometry(0.06, 0.1, 0.28, 12), woodMaterial(look.woodDark, 0.6));
    stem.position.set(circle.x, 0.14, circle.z);
    root.add(top, stem);
    const lantern = candle(0.1, theme === "vampire" ? "#2a0a10" : "#f5e6c8");
    lantern.position.set(circle.x, 0.325, circle.z);
    root.add(lantern);
    flickers.push({ mesh: lantern.userData.flame, phase: 1.7 + n * 2.3, base: 1 });
    addGlow(look.lamp, 0.7, new THREE.Vector3(circle.x, 0.45, circle.z), 0.28);
    // A paper lantern hung low over the circle, so it reads as its own warm corner.
    const shade = new THREE.Mesh(new THREE.SphereGeometry(0.17, 18, 12), new THREE.MeshBasicMaterial({ color: look.lamp, toneMapped: false }));
    shade.position.set(circle.x, H - 0.85, circle.z);
    const cord = box(0.01, 0.85, 0.01, woodMaterial(look.woodDark, 0.8), false);
    cord.position.set(circle.x, H - 0.425, circle.z);
    ceiling.add(shade, cord);
    addGlow(look.lamp, 0.8, new THREE.Vector3(circle.x, H - 0.85, circle.z), 0.3);
    CIRCLE_PILLOWS.forEach((_, i) => {
      const seat = seatById(`${circle.id}-${i}`)!;
      const colour = look.pillows[(i + n) % look.pillows.length];
      // The dark themes light their cushions faintly, or they vanish into the floor.
      const dark = theme === "vampire" || theme === "matrix" || theme === "cyberpunk" || theme === "zombie" || theme === "galaxy";
      const pouf = new THREE.Mesh(new THREE.CylinderGeometry(0.29, 0.32, 0.16, 28), fabric(colour, { repeat: [3, 1] }));
      if (dark) Object.assign(pouf.material, { emissive: new THREE.Color(colour), emissiveIntensity: 0.3 });
      pouf.position.set(seat.x, 0.09, seat.z);
      pouf.castShadow = true;
      pouf.receiveShadow = true;
      tagSeat(pouf, seat.id);
      root.add(pouf);
    });
  });

  // Coffee table with snacks, a board game and candles.
  const tableTop = cushion(1.3, 0.07, 0.62, woodMaterial(look.wood, 0.45), 0.03);
  tableTop.position.set(0, 0.42, -2.7);
  root.add(tableTop);
  for (const [x, z] of [[-0.58, -2.95], [0.58, -2.95], [-0.58, -2.45], [0.58, -2.45]]) {
    const leg = box(0.05, 0.4, 0.05, woodMaterial(look.woodDark, 0.6));
    leg.position.set(x, 0.2, z);
    root.add(leg);
  }
  const popcorn = new THREE.Mesh(new THREE.CylinderGeometry(0.12, 0.09, 0.16, 18), mat("#d9443a", 0.7));
  popcorn.position.set(-0.35, 0.54, -2.75);
  const kernels = new THREE.Mesh(new THREE.SphereGeometry(0.12, 14, 8, 0, Math.PI * 2, 0, Math.PI / 2), mat("#fff3c4", 1));
  kernels.position.set(-0.35, 0.61, -2.75);
  tag(popcorn, "popcorn");
  tag(kernels, "popcorn");
  const board = box(0.4, 0.02, 0.4, mat(theme === "matrix" ? "#0a3d1c" : "#e8d5a8", 0.8));
  board.position.set(0.25, 0.47, -2.7);
  board.rotation.y = 0.4;
  root.add(popcorn, kernels, board);
  mug(0.0, 0.46, -2.5, theme === "cyberpunk" ? "#00f0ff" : "#c9e0f0");
  const tableCandle = candle(0.1, theme === "vampire" ? "#2a0a10" : "#f5e6c8");
  tableCandle.position.set(0.5, 0.46, -2.88);
  root.add(tableCandle);
  flickers.push({ mesh: tableCandle.userData.flame, phase: 4.2, base: 1 });
  addGlow("#ffb35c", 0.4, new THREE.Vector3(0.5, 0.6, -2.88), 0.5);
  addLight("#ffb35c", 0.6, 2.5, new THREE.Vector3(0.5, 0.75, -2.88), false, 0.25);
  // Popcorn: a handful jumps out of the bucket, bounces on the table and is gone.
  const KERNELS = 14;
  const flying = new THREE.InstancedMesh(new THREE.IcosahedronGeometry(0.018, 0), mat("#fff3c4", 1), KERNELS);
  flying.count = 0;
  flying.frustumCulled = false;
  root.add(flying);
  const kernelState = Array.from({ length: KERNELS }, () => ({ p: new THREE.Vector3(), v: new THREE.Vector3(), spin: 0 }));
  const kernelMatrix = new THREE.Matrix4();
  const kernelTurn = new THREE.Quaternion();
  const up = new THREE.Vector3(0.3, 1, 0.2).normalize();
  let kernelAt = 0;
  things.popcorn = (since) => {
    if (since === 0) {
      kernelAt = 0;
      const r = seeded(Math.floor(Math.random() * 1e6) + 1);
      for (const kernel of kernelState) {
        kernel.p.set(-0.35 + (r() - 0.5) * 0.1, 0.66, -2.75 + (r() - 0.5) * 0.1);
        const a = r() * Math.PI * 2;
        const out = 0.25 + r() * 0.5;
        kernel.v.set(Math.cos(a) * out, 1.2 + r() * 1.0, Math.sin(a) * out);
        kernel.spin = (r() - 0.5) * 20;
      }
    }
    const dt = Math.min(0.05, since - kernelAt);
    kernelAt = since;
    flying.count = since < 2.2 ? KERNELS : 0;
    kernelState.forEach((kernel, i) => {
      kernel.v.y -= 9.8 * dt;
      kernel.p.addScaledVector(kernel.v, dt);
      // The table top, or the floor past its edge.
      const onTable = Math.abs(kernel.p.x) < 0.65 && Math.abs(kernel.p.z + 2.7) < 0.31;
      const floorY = onTable ? 0.475 : 0.018;
      if (kernel.p.y < floorY) { kernel.p.y = floorY; kernel.v.y *= -0.35; kernel.v.x *= 0.6; kernel.v.z *= 0.6; kernel.spin *= 0.5; }
      kernelTurn.setFromAxisAngle(up, since * kernel.spin);
      const shrink = since > 1.7 ? Math.max(0.001, (2.2 - since) / 0.5) : 1;
      kernelMatrix.compose(kernel.p, kernelTurn, new THREE.Vector3(shrink, shrink, shrink));
      flying.setMatrixAt(i, kernelMatrix);
    });
    flying.instanceMatrix.needsUpdate = true;
    return since < 2.2;
  };
  things.mug = (since) => {
    steam = Math.max(0, Math.sin(Math.min(1, since / 2.4) * Math.PI));
    return since < 2.4;
  };

  // Bookshelves along the west wall (and, in the library, along more walls).
  const rand = seeded(5);
  const bookshelf = (zCentre: number) => {
    const shelf = new THREE.Group();
    const frame = woodMaterial(look.woodDark, 0.7);
    const back = box(0.05, 2.2, 1.5, frame);
    back.position.set(-ROOM_HALF_X + 0.03, 1.1, zCentre);
    shelf.add(back);
    for (let row = 0; row <= 5; row++) {
      const board = box(0.38, 0.04, 1.5, frame);
      board.position.set(-ROOM_HALF_X + 0.2, row * 0.43 + 0.02, zCentre);
      shelf.add(board);
    }
    for (const side of [-1, 1]) {
      const end = box(0.38, 2.2, 0.04, frame);
      end.position.set(-ROOM_HALF_X + 0.2, 1.1, zCentre + side * 0.75);
      shelf.add(end);
    }
    const bookColours = theme === "academia" ? ["#5e1a1a", "#1f3326", "#3b2416", "#2a2a3a", "#6b4a2a", "#7a1f1f", "#2b3a2e"]
      : theme === "vampire" ? ["#5e0b16", "#2d0a10", "#b08a3e", "#3b1f3d", "#14060a"]
      : theme === "matrix" ? ["#0a3d1c", "#14261a", "#00c853", "#1d2620"]
      : theme === "cyberpunk" ? ["#ff2fb4", "#00f0ff", "#9b5cff", "#ffe94a", "#2b2250"]
      : theme === "galaxy" ? ["#5d6470", "#39a7ff", "#ffe81f", "#2a2e36", "#d8742c", "#8f98a8"]
      : ["#9c3f3a", "#3e5a6b", "#e6b86a", "#5a7d4f", "#8a5a83", "#d98a4a", "#2f4858"];
    for (let row = 0; row < 5; row++) {
      let z = zCentre - 0.7;
      while (z < zCentre + 0.68) {
        if (rand() < 0.08) { z += 0.12; continue; }
        const w = 0.035 + rand() * 0.05;
        const h = 0.24 + rand() * 0.13;
        const book = box(0.26, h, w, mat(bookColours[Math.floor(rand() * bookColours.length)], 0.8, theme === "cyberpunk" ? { emissive: bookColours[0], emissiveIntensity: 0.05 } : {}), false);
        const lean = rand() < 0.06 ? 0.25 : 0;
        book.position.set(-ROOM_HALF_X + 0.22, row * 0.43 + 0.04 + h / 2, z + w / 2);
        book.rotation.x = lean;
        shelf.add(book);
        z += w + 0.004;
      }
    }
    return shelf;
  };
  for (const zCentre of [-4.7, -0.9]) root.add(bookshelf(zCentre));
  /** A shelf against any wall: `rotation` turns it from facing east (the west wall's) to face the room. */
  const shelfAt = (x: number, z: number, rotation: number) => {
    const holder = new THREE.Group();
    const shelf = bookshelf(0);
    shelf.position.x = ROOM_HALF_X;
    holder.add(shelf);
    holder.position.set(x, 0, z);
    holder.rotation.y = rotation;
    root.add(holder);
  };

  // Window with the outside world, curtains and a cushioned bench in the nook.
  const windowZ = LOUNGE_WINDOW_Z;
  // A painted view on the glass, or (with a real window) an unseen pane to reach for the curtains through.
  const sky = new THREE.Mesh(new THREE.PlaneGeometry(2.2, 1.7), realView ? new THREE.MeshBasicMaterial({ visible: false }) : new THREE.MeshBasicMaterial({ map: skyTexture(look), toneMapped: false }));
  sky.position.set(ROOM_HALF_X - 0.01, 1.75, windowZ);
  sky.rotation.y = -Math.PI / 2;
  root.add(tag(sky, "curtains"));
  let windowCode: ReturnType<typeof codeRain> | null = null;
  if (look.sky === "code") {
    windowCode = codeRain(256, 200, 22);
    (sky.material as THREE.MeshBasicMaterial).map = windowCode.texture;
  }
  const windowSpace = look.sky === "space" ? spaceView(384, 300) : null;
  if (windowSpace) (sky.material as THREE.MeshBasicMaterial).map = windowSpace.texture;
  const frameMaterial = mat(look.trim, 0.5, theme === "cyberpunk" ? { emissive: look.trim, emissiveIntensity: 1.4 } : {});
  for (const [h, w, y, z] of [[0.08, 2.4, 2.64, windowZ], [0.1, 2.5, 0.88, windowZ], [1.8, 0.08, 1.75, windowZ - 1.15], [1.8, 0.08, 1.75, windowZ + 1.15], [1.7, 0.04, 1.75, windowZ], [0.04, 2.2, 1.75, windowZ]] as const) {
    const bar = box(0.08, h, w, frameMaterial, false);
    bar.position.set(ROOM_HALF_X - 0.04, y, z);
    root.add(bar);
  }
  const sill = box(0.3, 0.05, 2.5, frameMaterial);
  sill.position.set(ROOM_HALF_X - 0.15, 0.86, windowZ);
  root.add(sill);
  // Curtains: wavy planes either side, tied back.
  const curtainColour = theme === "galaxy" ? "#4a4f5a" : theme === "zombie" ? "#3a3a2a" : theme === "vampire" ? "#4a0a14" : theme === "matrix" ? "#0b1a10" : theme === "cyberpunk" ? "#3a1a6a" : "#b9583f";
  for (const side of [-1, 1]) {
    const geometry = new THREE.PlaneGeometry(0.6, 2.5, 12, 1);
    const pos = geometry.attributes.position;
    for (let i = 0; i < pos.count; i++) pos.setZ(i, Math.sin(pos.getX(i) * 22) * 0.04);
    geometry.computeVertexNormals();
    const curtain = new THREE.Mesh(geometry, Object.assign(fabric(curtainColour, { repeat: [0.8, 2.5], sheen: 1 }), { side: THREE.DoubleSide }));
    curtain.position.set(ROOM_HALF_X - 0.12, 1.55, windowZ + side * 1.45);
    curtain.rotation.y = -Math.PI / 2;
    curtain.castShadow = true;
    root.add(tag(curtain, "curtains"));
    // Drawn, each curtain spreads over its half of the window.
    onSwitch("curtains", (k) => {
      const eased = k * k * (3 - 2 * k);
      curtain.position.z = windowZ + side * (1.45 - eased * 0.85);
      curtain.scale.x = 1 + eased * 1.15;
    });
  }
  // The window's light falling into the room: warm by day, faint and blue by night, the theme's colour elsewhere.
  const night = isNight();
  // Out of the real window: a street four floors down, the buildings across it, the skyline. Evening always in the library.
  const outside = realView ? buildOutside({ rooms: [{ x0: -ROOM_HALF_X, x1: ROOM_HALF_X, z0: -ROOM_HALF_Z, z1: ROOM_HALF_Z }], height: H, night: theme === "academia" || night, seed: 23, brick: "#8a4a3a" }) : null;
  if (outside) ceiling.add(outside.group);
  const [shaftColour, shaftStrength] = look.sky === "time" ? (night ? ["#8fa0ff", 0.05] : ["#ffe2b0", 0.2])
    : look.sky === "moon" ? ["#ff9aa8", 0.07] : look.sky === "overcast" ? (night ? ["#9fb0c8", 0.04] : ["#d6e0e6", 0.12])
      : look.sky === "city" ? ["#ff7ad1", 0.09] : look.sky === "space" ? ["#9fc4ff", 0.06] : ["#3dff8a", 0.07];
  const glass = [
    new THREE.Vector3(ROOM_HALF_X - 0.03, 2.58, windowZ - 1.1), new THREE.Vector3(ROOM_HALF_X - 0.03, 2.58, windowZ + 1.1),
    new THREE.Vector3(ROOM_HALF_X - 0.03, 0.92, windowZ + 1.1), new THREE.Vector3(ROOM_HALF_X - 0.03, 0.92, windowZ - 1.1),
  ];
  const sun = new THREE.Vector3(0, 0, windowZ - 1.6).sub(new THREE.Vector3(ROOM_HALF_X + 4, 3.5, windowZ)).normalize();
  const shaft = lightShaft(glass, sun, 5.2, shaftColour as string, shaftStrength as number);
  root.add(shaft.mesh);
  animated.push((t) => { shaft.material.uniforms.uTime.value = t; });
  onSwitch("curtains", (k) => {
    shaft.material.uniforms.uOpacity.value = (shaftStrength as number) * (1 - k);
    shaft.mesh.visible = k < 0.99;
  });
  const rod = new THREE.Mesh(new THREE.CylinderGeometry(0.015, 0.015, 3.6, 8), mat("#c9a25a", 0.3, { metalness: 0.8 }));
  rod.rotation.x = Math.PI / 2;
  rod.position.set(ROOM_HALF_X - 0.12, 2.82, windowZ);
  root.add(rod);
  // Rain on the glass at night (always, in the city).
  if ((look.sky === "time" && isNight()) || look.sky === "city" || look.sky === "overcast") {
    const drops = 60;
    const rain = new THREE.BufferGeometry();
    const rainPos = new Float32Array(drops * 6);
    rain.setAttribute("position", new THREE.BufferAttribute(rainPos, 3));
    const lines = new THREE.LineSegments(rain, new THREE.LineBasicMaterial({ color: look.sky === "city" ? "#9ff8ff" : "#a8c4ff", transparent: true, opacity: 0.35 }));
    root.add(lines);
    const seeds = Array.from({ length: drops }, () => [Math.random(), Math.random(), 0.6 + Math.random() * 0.6]);
    animated.push((t) => {
      for (let i = 0; i < drops; i++) {
        const [sz, sy, speed] = seeds[i];
        const y = 2.6 - ((sy + t * speed) % 1) * 1.7;
        const z = windowZ - 1.05 + sz * 2.1;
        rainPos.set([ROOM_HALF_X - 0.02, y, z, ROOM_HALF_X - 0.02, y - 0.08, z - 0.01], i * 6);
      }
      rain.attributes.position.needsUpdate = true;
    });
  }
  // Bats crossing the moon.
  if (look.sky === "moon") {
    for (let i = 0; i < 3; i++) {
      const bat = new THREE.Mesh(new THREE.ShapeGeometry(new THREE.Shape([
        new THREE.Vector2(0, 0), new THREE.Vector2(0.06, 0.03), new THREE.Vector2(0.1, -0.01), new THREE.Vector2(0.03, 0.005),
        new THREE.Vector2(0, -0.02), new THREE.Vector2(-0.03, 0.005), new THREE.Vector2(-0.1, -0.01), new THREE.Vector2(-0.06, 0.03),
      ])), new THREE.MeshBasicMaterial({ color: "#050103", side: THREE.DoubleSide }));
      bat.rotation.y = -Math.PI / 2;
      root.add(bat);
      animated.push((t) => {
        const l = ((t * 0.07 + i * 0.33) % 1);
        bat.position.set(ROOM_HALF_X - 0.015, 2.2 + Math.sin(t * 2 + i) * 0.15, windowZ - 1.05 + l * 2.1);
        bat.scale.y = 0.6 + Math.abs(Math.sin(t * 14 + i)) * 0.6;
      });
    }
  }
  const bench = cushion(0.75, 0.42, 2.4, woodMaterial(look.wood, 0.7), 0.04);
  bench.position.set(ROOM_HALF_X - 0.38, 0.23, windowZ);
  const benchCushion = cushion(0.7, 0.12, 2.3, fabric(theme === "cozy" ? "#93b7a0" : look.sofaCushion), 0.05);
  benchCushion.position.set(ROOM_HALF_X - 0.38, 0.5, windowZ);
  tagSeat(bench, "nook-1");
  tagSeat(benchCushion, "nook-1");
  root.add(bench, benchCushion);
  for (const [i, colour] of [look.pillows[0], look.pillows[3]].entries()) {
    const p = pillow(colour);
    p.rotation.set(0, -Math.PI / 2, 0);
    p.rotateX(Math.PI / 2 - 0.35);
    p.position.set(ROOM_HALF_X - 0.15, 0.72, windowZ - 0.9 + i * 0.25);
    root.add(p);
  }
  const nookSeat = seatById("nook-2")!;
  const pouf = new THREE.Mesh(new THREE.CylinderGeometry(0.32, 0.32, 0.4, 24), fabric(theme === "cozy" ? "#d1a35c" : look.pillows[1], { repeat: [3, 1] }));
  pouf.position.set(nookSeat.x, 0.2, nookSeat.z);
  pouf.castShadow = true;
  tagSeat(pouf, "nook-2");
  root.add(pouf);
  const nookMark = new THREE.Mesh(new THREE.RingGeometry(NOOK.radius - 0.03, NOOK.radius, 64), new THREE.MeshBasicMaterial({ color: look.fairy[0], transparent: true, opacity: 0.18 }));
  nookMark.rotation.x = -Math.PI / 2;
  nookMark.position.set(NOOK.x, 0.008, NOOK.z);
  root.add(nookMark);

  // Lamps: a floor lamp by the couch, a reading lamp, a pendant over the table.
  const floorLamp = (x: number, z: number, id: string) => {
    const lamp = new THREE.Group();
    const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.018, 0.018, 1.55, 8), mat("#2b2b2b", 0.4, { metalness: 0.6 }));
    pole.position.set(x, 0.78, z);
    const foot = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.18, 0.03, 20), mat("#2b2b2b", 0.4, { metalness: 0.6 }));
    foot.position.set(x, 0.015, z);
    const shadeMaterial = mat(theme === "vampire" ? "#3a0a12" : "#fbe7c2", 1, { emissive: look.lamp, emissiveIntensity: 0.9, side: THREE.DoubleSide, transparent: true, opacity: 0.95 });
    const shade = new THREE.Mesh(new THREE.CylinderGeometry(0.17, 0.27, 0.32, 24, 1, true), shadeMaterial);
    shade.position.set(x, 1.6, z);
    // A pull chain under the shade, and a fatter hit box than a pole you could miss.
    const chain = new THREE.Mesh(new THREE.CylinderGeometry(0.003, 0.003, 0.16, 4), mat("#c9a25a", 0.3, { metalness: 0.8 }));
    chain.position.set(x + 0.1, 1.38, z);
    const knob = new THREE.Mesh(new THREE.SphereGeometry(0.012, 8, 6), mat("#c9a25a", 0.3, { metalness: 0.8 }));
    knob.position.set(x + 0.1, 1.3, z);
    const hit = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.16, 1.75, 8), new THREE.MeshBasicMaterial({ visible: false }));
    hit.position.set(x, 0.88, z);
    lamp.add(pole, foot, shade, chain, knob, hit);
    root.add(tag(lamp, id));
    const glowSprite = addGlow(look.lamp, 1.6, new THREE.Vector3(x, 1.55, z), 0.35);
    const light = addLight(look.lamp, 3.2, 7, new THREE.Vector3(x, 1.45, z));
    onSwitch(id, (k) => {
      shadeMaterial.emissiveIntensity = 0.04 + 0.86 * k;
      glowSprite.material.opacity = 0.35 * k;
      glowSprite.visible = k > 0.01;
      light.intensity = 3.2 * k;
    });
  };
  floorLamp(-1.75, -0.05, "lamp-couch");
  floorLamp(-7.35, 1.35, "lamp-reading");
  const pendantCord = new THREE.Mesh(new THREE.CylinderGeometry(0.006, 0.006, 0.9, 6), mat("#111"));
  pendantCord.position.set(0, H - 0.45, -2.7);
  const pendantMaterial = mat(look.trim, 0.5, { side: THREE.DoubleSide, emissive: look.lamp, emissiveIntensity: 0.3 });
  const pendant = new THREE.Mesh(new THREE.SphereGeometry(0.18, 20, 12, 0, Math.PI * 2, 0, Math.PI / 2), pendantMaterial);
  pendant.position.set(0, H - 0.9, -2.7);
  const bulb = new THREE.Mesh(new THREE.SphereGeometry(0.05, 12, 8), new THREE.MeshBasicMaterial({ color: look.lamp, toneMapped: false }));
  bulb.position.set(0, H - 0.95, -2.7);
  ceiling.add(pendantCord, tag(pendant, "pendant"), tag(bulb, "pendant"));
  const pendantGlow = addGlow(look.lamp, 0.9, new THREE.Vector3(0, H - 0.98, -2.7), 0.45, ceiling);
  const pendantLight = addLight(look.lamp, 1.6, 5, new THREE.Vector3(0, H - 1.05, -2.7));
  const bulbColour = new THREE.Color(look.lamp);
  const bulbOff = new THREE.Color("#3a3530");
  onSwitch("pendant", (k) => {
    pendantMaterial.emissiveIntensity = 0.02 + 0.28 * k;
    pendantGlow.material.opacity = 0.45 * k;
    pendantGlow.visible = k > 0.01;
    pendantLight.intensity = 1.6 * k;
    bulb.material.color.lerpColors(bulbOff, bulbColour, k);
  });

  // String lights in scallops along the top of three walls: one instanced mesh of bulbs, one cloud of glows.
  const bulbSpots: Array<{ at: THREE.Vector3; colour: THREE.Color; phase: number }> = [];
  const fairy = new THREE.Group();
  const string = (from: THREE.Vector3, to: THREE.Vector3, count: number) => {
    for (let i = 0; i < count; i++) {
      const t = i / (count - 1);
      const p = from.clone().lerp(to, t);
      p.y -= Math.sin(t * Math.PI * 5) ** 2 * 0.16;
      bulbSpots.push({ at: p, colour: new THREE.Color(look.fairy[i % look.fairy.length]), phase: i * 0.7 });
    }
    // Reaching for a bulb 3 cm across is fiddly: the whole string is the switch.
    const length = from.distanceTo(to);
    const hit = new THREE.Mesh(new THREE.BoxGeometry(0.2, 0.3, length), new THREE.MeshBasicMaterial({ visible: false }));
    hit.position.copy(from).lerp(to, 0.5).setY(H - 0.32);
    hit.lookAt(to.x, H - 0.32, to.z);
    fairy.add(hit);
  };
  string(new THREE.Vector3(-ROOM_HALF_X + 0.3, H - 0.25, -ROOM_HALF_Z + 0.05), new THREE.Vector3(ROOM_HALF_X - 0.3, H - 0.25, -ROOM_HALF_Z + 0.05), 46);
  string(new THREE.Vector3(-ROOM_HALF_X + 0.05, H - 0.25, -ROOM_HALF_Z + 0.4), new THREE.Vector3(-ROOM_HALF_X + 0.05, H - 0.25, ROOM_HALF_Z - 0.4), 34);
  string(new THREE.Vector3(ROOM_HALF_X - 0.05, H - 0.25, -ROOM_HALF_Z + 0.4), new THREE.Vector3(ROOM_HALF_X - 0.05, H - 0.25, ROOM_HALF_Z - 0.4), 34);
  const bulbMaterial = new THREE.MeshBasicMaterial({ color: "#ffffff", toneMapped: false });
  const bulbs = new THREE.InstancedMesh(new THREE.SphereGeometry(0.03, 8, 6), bulbMaterial, bulbSpots.length);
  const glowPositions = new Float32Array(Math.ceil(bulbSpots.length / 2) * 3);
  const glowColours = new Float32Array(glowPositions.length);
  let glowCount = 0;
  bulbSpots.forEach((spot, i) => {
    bulbs.setColorAt(i, spot.colour);
    bulbs.setMatrixAt(i, new THREE.Matrix4().setPosition(spot.at));
    if (i % 2) return;
    spot.at.toArray(glowPositions, glowCount * 3);
    spot.colour.toArray(glowColours, glowCount * 3);
    glowCount++;
  });
  const glowGeometry = new THREE.BufferGeometry();
  glowGeometry.setAttribute("position", new THREE.BufferAttribute(glowPositions.subarray(0, glowCount * 3), 3));
  glowGeometry.setAttribute("color", new THREE.BufferAttribute(glowColours.subarray(0, glowCount * 3), 3));
  const glowMaterial = new THREE.PointsMaterial({ map: glow, size: 0.32, sizeAttenuation: true, vertexColors: true, transparent: true, opacity: 0.5, blending: THREE.AdditiveBlending, depthWrite: false });
  const fairyGlow = new THREE.Points(glowGeometry, glowMaterial);
  fairyGlow.raycast = () => undefined;
  fairy.add(bulbs, fairyGlow);
  root.add(tag(fairy, "fairy"));
  const bulbMatrix = new THREE.Matrix4();
  animated.push((t) => {
    const k = level("fairy");
    if (k < 0.01 && bulbMaterial.color.r <= 0.06) return;
    for (let i = 0; i < bulbSpots.length; i++) {
      const spot = bulbSpots[i];
      const twinkle = 0.75 + Math.sin(t * 1.4 + spot.phase) * 0.25 * k;
      bulbMatrix.makeScale(twinkle, twinkle, twinkle).setPosition(spot.at);
      bulbs.setMatrixAt(i, bulbMatrix);
    }
    bulbs.instanceMatrix.needsUpdate = true;
  });
  onSwitch("fairy", (k) => {
    bulbMaterial.color.setScalar(0.05 + 0.95 * k);
    glowMaterial.opacity = 0.5 * k;
    fairyGlow.visible = k > 0.01;
  });

  // Plants.
  for (const [x, z, s] of [[ROOM_HALF_X - 0.5, -ROOM_HALF_Z + 0.5, 1.6], [-2.9, ROOM_HALF_Z - 0.45, 1.3], [1.75, -ROOM_HALF_Z + 0.4, 1.0], [ROOM_HALF_X - 0.45, ROOM_HALF_Z - 0.45, 1.2], [3.7, -1.7, 0.9], [-ROOM_HALF_X + 0.45, 2.1, 1.1], [3.2, 1.2, 0.8]] as const) {
    const p = plant(look, s, theme === "vampire" ? "#2f3d2a" : theme === "matrix" ? "#1d6b35" : theme === "cyberpunk" ? "#2fbf8f" : "#4f8f4f");
    p.position.set(x, 0, z);
    root.add(p);
  }
  // Pictures on the walls.
  const picture = (x: number, y: number, z: number, ry: number, w: number, h: number, colours: string[]) => {
    const gilt = theme === "vampire" || theme === "academia";
    const frame = box(w + 0.08, h + 0.08, 0.04, mat(gilt ? (theme === "academia" ? "#c9a45c" : "#b08a3e") : look.woodDark, 0.4, gilt ? { metalness: 0.7 } : {}), false);
    frame.position.set(x, y, z);
    frame.rotation.y = ry;
    const art = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshStandardMaterial({ roughness: 0.9, map: canvasTexture(128, Math.round(128 * h / w), (ctx) => {
      const g = ctx.createLinearGradient(0, 0, 0, 128 * h / w);
      colours.forEach((c, i) => g.addColorStop(i / (colours.length - 1), c));
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, 128, 128 * h / w);
      ctx.fillStyle = "rgba(0,0,0,0.25)";
      ctx.beginPath(); ctx.moveTo(0, 128 * h / w); ctx.lineTo(50, 60); ctx.lineTo(80, 85); ctx.lineTo(128, 40); ctx.lineTo(128, 128 * h / w); ctx.fill();
    }) }));
    const out = new THREE.Vector3(Math.sin(ry), 0, Math.cos(ry)).multiplyScalar(0.025);
    art.position.set(x + out.x, y, z + out.z);
    art.rotation.y = ry;
    root.add(frame, art);
  };
  const paint = theme === "academia" ? ["#1d2a1e", "#6b1f1f", "#c9a45c"] : theme === "vampire" ? ["#1a0508", "#5e0b16", "#b08a3e"] : theme === "matrix" ? ["#000", "#0a3d1c", "#00e676"] : theme === "cyberpunk" ? ["#090322", "#ff2fb4", "#00f0ff"] : theme === "minecraft" ? ["#6aa84f", "#e8c27a", "#4a7fc1"] : theme === "y2k" ? ["#4fc3ff", "#ff7ad9", "#c8ff5a"] : theme === "zombie" ? ["#1c2614", "#8e1b12", "#9ad53b"] : theme === "galaxy" ? ["#020309", "#ffe81f", "#39a7ff"] : ["#f3a37a", "#e6b86a", "#3e5a6b"];
  picture(-1.9, 1.85, ROOM_HALF_Z - 0.03, Math.PI, 1.0, 0.7, paint);
  picture(-0.6, 1.75, ROOM_HALF_Z - 0.03, Math.PI, 0.5, 0.6, [...paint].reverse());
  picture(1.0, 1.85, ROOM_HALF_Z - 0.03, Math.PI, 0.8, 0.6, paint);
  picture(-ROOM_HALF_X + 0.03, 1.85, 2.0, Math.PI / 2, 0.6, 0.8, [...paint].reverse());
  picture(2.5, 1.85, -ROOM_HALF_Z + 0.03, 0, 0.8, 0.6, paint);
  picture(-2.6, 1.85, -ROOM_HALF_Z + 0.03, 0, 0.6, 0.8, [...paint].reverse());

  // The open kitchen in the south-west corner: units along two walls, the fridge, a bar with stools.
  const darkRoom = theme === "vampire" || theme === "matrix" || theme === "cyberpunk" || theme === "zombie" || theme === "galaxy";
  const cabinetColour = theme === "academia" ? "#3b2a1f" : theme === "vampire" ? "#2a1418" : darkRoom ? "#26282e" : theme === "y2k" ? "#cfd8ff" : "#9fb59c";
  const cabinets = woodMaterial(cabinetColour, 0.55, [1, 1]);
  const worktop = mat(darkRoom || theme === "academia" ? "#2c2a2a" : "#e2ddd2", 0.35);
  const chromeKitchen = mat("#d8dde2", 0.25, { metalness: 0.85 });
  // Tiles under the kitchen.
  const kitchenTiles = canvasTexture(256, 256, (ctx) => {
    const [a, b] = darkRoom ? ["#33343a", "#25262b"] : ["#ebe6dc", "#cdc4b6"];
    for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) { ctx.fillStyle = (x + y) % 2 ? a : b; ctx.fillRect(x * 32, y * 32, 32, 32); }
  }, [4.7 / 1.6, 2.7 / 1.6]);
  const tileFloor = new THREE.Mesh(new THREE.PlaneGeometry(4.7, 2.7), mat("#ffffff", 0.6, { map: kitchenTiles }));
  tileFloor.rotation.x = -Math.PI / 2;
  tileFloor.position.set(-ROOM_HALF_X + 2.35, 0.004, ROOM_HALF_Z - 1.35);
  tileFloor.receiveShadow = true;
  tileFloor.userData.floor = true;
  root.add(tileFloor);
  /** A run of base units, `length` long, its back against a wall: built along x facing -z, then turned. */
  const units = (length: number, x: number, z: number, ry: number) => {
    const run = new THREE.Group();
    const body = box(length, 0.86, 0.58, cabinets);
    body.position.y = 0.45;
    const top = box(length + 0.02, 0.05, 0.64, worktop);
    top.position.set(0, 0.905, -0.02);
    const kick = box(length, 0.08, 0.5, mat("#1c1c1f", 0.8), false);
    kick.position.set(0, 0.04, 0.02);
    run.add(body, top, kick);
    for (let u = -length / 2 + 0.3; u < length / 2 - 0.1; u += 0.6) {
      const handle = box(0.16, 0.02, 0.02, chromeKitchen, false);
      handle.position.set(u, 0.78, -0.3);
      const seam = box(0.01, 0.8, 0.005, mat("#000000", 1, { transparent: true, opacity: 0.25 }), false);
      seam.position.set(u + 0.3, 0.46, -0.292);
      run.add(handle, seam);
    }
    run.position.set(x, 0, z);
    run.rotation.y = ry;
    root.add(run);
    return run;
  };
  const south = units(3.8, -ROOM_HALF_X + 1.9, ROOM_HALF_Z - 0.3, Math.PI);
  units(2.0, -ROOM_HALF_X + 0.3, ROOM_HALF_Z - 1.6, Math.PI / 2);
  // The sink under a shelf of jars, the hob, a kettle and a bowl of lemons.
  const sink = box(0.62, 0.04, 0.42, mat("#9aa3aa", 0.2, { metalness: 0.7 }), false);
  sink.position.set(-0.6, 0.915, 0);
  const tap = new THREE.Mesh(new THREE.TorusGeometry(0.1, 0.012, 6, 14, Math.PI), chromeKitchen);
  tap.position.set(-0.6, 0.95, 0.2);
  const hob = box(0.62, 0.015, 0.5, mat("#111214", 0.2), false);
  hob.position.set(0.9, 0.935, 0);
  south.add(sink, tap, hob);
  for (const [dx, dz] of [[-0.15, -0.12], [0.15, -0.12], [-0.15, 0.12], [0.15, 0.12]]) {
    const ring = new THREE.Mesh(new THREE.TorusGeometry(0.08, 0.008, 6, 20), mat("#3a3a3e", 0.4));
    ring.rotation.x = Math.PI / 2;
    ring.position.set(0.9 + dx, 0.945, dz);
    south.add(ring);
  }
  const kettle = new THREE.Mesh(new THREE.CylinderGeometry(0.08, 0.1, 0.2, 16), mat(look.pillows[0], 0.4));
  kettle.position.set(0.9 - 0.15, 1.04, -0.12);
  south.add(kettle);
  // Upper cupboards along the south wall, open shelves of jars and plates on the west.
  const uppers = new THREE.Group();
  for (let u = -1.6; u <= 1.61; u += 0.8) {
    const door = box(0.78, 0.7, 0.34, cabinets);
    door.position.set(-ROOM_HALF_X + 1.9 + u, 1.85, ROOM_HALF_Z - 0.17);
    uppers.add(door);
  }
  const shelfBoard = woodMaterial(look.wood, 0.6);
  for (const y of [1.55, 1.95]) {
    const board = box(0.26, 0.04, 1.6, shelfBoard, false);
    board.position.set(-ROOM_HALF_X + 0.13, y, ROOM_HALF_Z - 1.6);
    uppers.add(board);
    for (let i = 0; i < 6; i++) {
      const jar = new THREE.Mesh(new THREE.CylinderGeometry(0.05, 0.05, 0.14, 12), mat(["#e6b86a", "#c44a3a", "#f3e7c9", "#5a7d4f"][i % 4], 0.4, { transparent: true, opacity: 0.85 }));
      jar.position.set(-ROOM_HALF_X + 0.13, y + 0.09, ROOM_HALF_Z - 2.3 + i * 0.27);
      uppers.add(jar);
    }
  }
  ceiling.add(uppers);
  // The fridge at the end of the run: open it.
  const fridgeBody = new THREE.Group();
  const fridgeWhite = mat(darkRoom ? "#55585e" : "#eef0ee", 0.3);
  const fridgeBox = box(0.8, 1.9, 0.68, fridgeWhite);
  fridgeBox.position.y = 0.95;
  const inside = box(0.72, 1.8, 0.02, mat("#fffbe8", 1, { emissive: "#fff6d8", emissiveIntensity: 0 }), false);
  inside.position.set(0, 0.95, -0.33);
  const hinge = new THREE.Group();
  hinge.position.set(0.4, 0, -0.35);
  const door = box(0.8, 1.86, 0.05, fridgeWhite);
  door.position.set(-0.4, 0.95, -0.025);
  const pull = box(0.03, 0.5, 0.04, chromeKitchen, false);
  pull.position.set(-0.72, 1.15, -0.07);
  hinge.add(door, pull);
  for (let i = 0; i < 5; i++) {
    const magnet = box(0.07, 0.07, 0.01, mat(look.fairy[i % look.fairy.length], 0.5), false);
    magnet.position.set(-0.6 + (i % 3) * 0.17, 1.35 + Math.floor(i / 3) * 0.16, -0.055);
    hinge.add(magnet);
  }
  fridgeBody.add(fridgeBox, inside, hinge);
  fridgeBody.position.set(-3.78, 0, ROOM_HALF_Z - 0.36);
  root.add(tag(fridgeBody, "fridge"));
  const fridgeLight = addLight("#fff6d8", 0, 2.5, new THREE.Vector3(-3.78, 1.1, ROOM_HALF_Z - 0.9));
  things.fridge = (since) => {
    const open = since < 0.4 ? since / 0.4 : since < 1.8 ? 1 : Math.max(0, 1 - (since - 1.8) / 0.3);
    hinge.rotation.y = -open * 1.6;
    (inside.material as THREE.MeshStandardMaterial).emissiveIntensity = open * 0.9;
    fridgeLight.intensity = open * 1.2;
    return since < 2.1;
  };
  // A coffee machine on the counter: make a cup.
  const machine = new THREE.Group();
  const machineBody = box(0.26, 0.36, 0.3, mat(darkRoom ? "#1a1a1d" : "#2d2d30", 0.35));
  machineBody.position.y = 0.18;
  const carafe = new THREE.Mesh(new THREE.CylinderGeometry(0.07, 0.08, 0.14, 14), mat("#4a2c1a", 0.1, { transparent: true, opacity: 0.75 }));
  carafe.position.set(0, 0.08, -0.12);
  const brewLight = new THREE.Mesh(new THREE.SphereGeometry(0.012, 8, 6), new THREE.MeshBasicMaterial({ color: "#ff5a3a", toneMapped: false }));
  brewLight.position.set(0.08, 0.3, -0.155);
  machine.add(machineBody, carafe, brewLight);
  machine.position.set(-4.65, 0.93, ROOM_HALF_Z - 0.32);
  machine.rotation.y = Math.PI;
  root.add(tag(machine, "coffee"));
  const coffeeSteam: THREE.Sprite[] = [];
  for (let i = 0; i < 4; i++) {
    const puff = addGlow("#ffffff", 0.1, new THREE.Vector3(-4.65, 1.4, ROOM_HALF_Z - 0.32), 0);
    puff.material.blending = THREE.NormalBlending;
    puff.material.alphaMap = glow;
    puff.material.map = null;
    coffeeSteam.push(puff);
  }
  things.coffee = (since) => {
    brewLight.material.color.set(since < 2.4 ? (Math.sin(since * 12) > 0 ? "#ff5a3a" : "#5a1a10") : "#ff5a3a");
    coffeeSteam.forEach((puff, i) => {
      const l = (since * 0.6 + i / 4) % 1;
      puff.position.set(-4.65 + Math.sin(since * 2 + i) * 0.03, 1.32 + l * 0.45, ROOM_HALF_Z - 0.38);
      puff.scale.setScalar(0.06 + l * 0.16);
      puff.material.opacity = since < 2.6 ? 0.3 * Math.sin(l * Math.PI) : 0;
    });
    return since < 2.7;
  };
  // The bar: a counter to lean on, stools along the room side, a bowl of fruit and glasses.
  const bar = new THREE.Group();
  const barBody = box(2.8, 0.98, 0.6, cabinets);
  barBody.position.y = 0.49;
  const barTop = box(2.95, 0.06, 0.88, woodMaterial(look.wood, 0.4, [2, 0.6]));
  barTop.position.set(0, 1.01, -0.12);
  bar.add(barBody, barTop);
  const bowl = new THREE.Mesh(new THREE.SphereGeometry(0.16, 18, 10, 0, Math.PI * 2, Math.PI / 2, Math.PI / 2), mat(look.pillows[1], 0.5, { side: THREE.DoubleSide }));
  bowl.position.set(-0.7, 1.19, -0.1);
  bar.add(bowl);
  for (let i = 0; i < 5; i++) {
    const fruit = new THREE.Mesh(new THREE.SphereGeometry(0.055, 10, 8), mat(["#f2c94c", "#e05a47", "#7bb04a"][i % 3], 0.7));
    fruit.position.set(-0.7 + Math.sin(i * 1.3) * 0.07, 1.1 + (i > 2 ? 0.06 : 0), -0.1 + Math.cos(i * 1.3) * 0.07);
    bar.add(fruit);
  }
  for (const [x, colour] of [[0.4, "#bfe3ff"], [0.6, "#e6b86a"], [0.9, "#bfe3ff"]] as const) {
    const glassCup = new THREE.Mesh(new THREE.CylinderGeometry(0.035, 0.03, 0.12, 12), mat(colour, 0.1, { transparent: true, opacity: 0.55 }));
    glassCup.position.set(x, 1.1, -0.25);
    bar.add(glassCup);
  }
  bar.position.set(LOUNGE_BAR.x, 0, LOUNGE_BAR.z);
  root.add(bar);
  const stoolTop = fabric(look.pillows[2], { sheen: 0.6 });
  for (const seat of LOUNGE_SEATS.filter((s) => s.id.startsWith("bar-"))) {
    const stool = new THREE.Group();
    const top = cushion(0.4, 0.08, 0.4, stoolTop, 0.04);
    top.position.y = 0.72;
    const post = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, 0.68, 8), chromeKitchen);
    post.position.y = 0.36;
    const ring = new THREE.Mesh(new THREE.TorusGeometry(0.16, 0.012, 6, 20), chromeKitchen);
    ring.rotation.x = Math.PI / 2;
    ring.position.y = 0.3;
    const foot = new THREE.Mesh(new THREE.CylinderGeometry(0.2, 0.22, 0.03, 18), chromeKitchen);
    foot.position.y = 0.015;
    stool.add(top, post, ring, foot);
    stool.position.set(seat.x, 0, seat.z);
    tagSeat(stool, seat.id);
    root.add(stool);
  }
  // Three little pendants over the bar, on the ceiling light's switch.
  for (const x of [-1, 0, 1]) {
    const px = LOUNGE_BAR.x + x * 0.95;
    const cord = box(0.008, 0.95, 0.008, mat("#111"), false);
    cord.position.set(px, H - 0.475, LOUNGE_BAR.z - 0.1);
    const shadeMaterial = mat(look.trim, 0.5, { side: THREE.DoubleSide, emissive: look.lamp, emissiveIntensity: 0.3 });
    const shade = new THREE.Mesh(new THREE.ConeGeometry(0.13, 0.18, 18, 1, true), shadeMaterial);
    shade.position.set(px, H - 1.0, LOUNGE_BAR.z - 0.1);
    ceiling.add(cord, tag(shade, "pendant"));
    const barGlow = addGlow(look.lamp, 0.7, new THREE.Vector3(px, H - 1.08, LOUNGE_BAR.z - 0.1), 0.4, ceiling);
    onSwitch("pendant", (k) => { shadeMaterial.emissiveIntensity = 0.02 + 0.28 * k; barGlow.material.opacity = 0.4 * k; barGlow.visible = k > 0.01; });
  }
  const barLight = addLight(look.lamp, 1.4, 4.5, new THREE.Vector3(LOUNGE_BAR.x, H - 1.2, LOUNGE_BAR.z));
  onSwitch("pendant", (k) => { barLight.intensity = 1.4 * k; });

  // The music corner in the south-east: a record player on its cabinet, speakers, crates of records, a little dance floor.
  const records = new THREE.Group();
  const cabinet = box(1.6, 0.6, 0.52, woodMaterial(look.woodDark, 0.55));
  cabinet.position.y = 0.3;
  records.add(cabinet);
  for (const dx of [-0.4, 0.4]) {
    const front = box(0.74, 0.5, 0.01, woodMaterial(look.wood, 0.6), false);
    front.position.set(dx, 0.3, -0.265);
    records.add(front);
  }
  const plinth = box(0.46, 0.08, 0.36, woodMaterial(look.wood, 0.45));
  plinth.position.set(-0.3, 0.64, 0);
  const platter = new THREE.Group();
  platter.position.set(-0.33, 0.69, 0);
  const vinyl = new THREE.Mesh(new THREE.CylinderGeometry(0.15, 0.15, 0.008, 32), mat("#0d0d0f", 0.25));
  const label = new THREE.Mesh(new THREE.CircleGeometry(0.05, 20), mat("#ffffff", 0.8, {
    map: canvasTexture(64, 64, (ctx) => { ctx.fillStyle = look.pillows[0]; ctx.fillRect(0, 0, 64, 64); ctx.fillStyle = "#ffffff"; ctx.fillRect(10, 28, 44, 4); ctx.fillStyle = "#111"; ctx.beginPath(); ctx.arc(32, 32, 3, 0, Math.PI * 2); ctx.fill(); }),
  }));
  label.rotation.x = -Math.PI / 2;
  label.position.y = 0.005;
  platter.add(vinyl, label);
  const arm = box(0.02, 0.02, 0.22, chromeKitchen, false);
  arm.position.set(-0.13, 0.72, 0.03);
  arm.rotation.y = 0.35;
  const receiver = box(0.5, 0.14, 0.34, mat("#1d1d20", 0.4));
  receiver.position.set(0.38, 0.67, 0);
  const dial = new THREE.Mesh(new THREE.PlaneGeometry(0.26, 0.05), new THREE.MeshBasicMaterial({ color: "#ffb35c", toneMapped: false }));
  dial.position.set(0.38, 0.68, -0.171);
  dial.rotation.y = Math.PI;
  records.add(plinth, platter, arm, receiver, dial);
  records.position.set(LOUNGE_RECORDS.x, 0, LOUNGE_RECORDS.z);
  records.rotation.y = Math.PI;
  root.add(tag(records, "record"));
  let spinning = 0;
  animated.push((_, dt) => { platter.rotation.y += dt * (0.4 + spinning * 3.1); });
  things.record = (since) => {
    spinning = since < 5 ? Math.min(1, since * 2) : Math.max(0, 1 - (since - 5) * 2);
    return since < 5.5;
  };
  // Speakers either side, woofers to the room.
  for (const dx of [-1.17, 1.18]) {
    const speaker = new THREE.Group();
    const cab = box(0.42, 1.0, 0.4, woodMaterial(look.woodDark, 0.6));
    cab.position.y = 0.5;
    speaker.add(cab);
    for (const [y, r] of [[0.72, 0.07], [0.38, 0.14]] as const) {
      const cone = new THREE.Mesh(new THREE.CircleGeometry(r, 24), mat("#151517", 0.6));
      cone.position.set(0, y, -0.205);
      cone.rotation.y = Math.PI;
      speaker.add(cone);
    }
    speaker.position.set(LOUNGE_RECORDS.x + dx, 0, LOUNGE_RECORDS.z + 0.02);
    speaker.rotation.y = Math.PI;
    root.add(speaker);
  }
  // Crates of records by the wall.
  const crate = new THREE.Group();
  const crateWood = woodMaterial(look.wood, 0.7);
  const crateBottom = box(0.5, 0.04, 0.5, crateWood);
  crateBottom.position.y = 0.02;
  crate.add(crateBottom);
  for (const [w, d, x, z] of [[0.5, 0.03, 0, -0.24], [0.5, 0.03, 0, 0.24], [0.03, 0.5, -0.24, 0], [0.03, 0.5, 0.24, 0]] as const) {
    const side = box(w, 0.32, d, crateWood);
    side.position.set(x, 0.16, z);
    crate.add(side);
  }
  for (let i = 0; i < 12; i++) {
    const sleeve = box(0.31, 0.31, 0.008, mat([...look.fairy, ...look.pillows][i % 7], 0.7), false);
    sleeve.position.set(0, 0.2, -0.2 + i * 0.035);
    sleeve.rotation.x = -0.15 + (i % 3) * 0.05;
    crate.add(sleeve);
  }
  crate.position.set(6.88, 0, 5.58);
  crate.rotation.y = 0.2;
  root.add(crate);
  // Sleeves framed on the wall over the player.
  const sleeveArt = (seed: number) => canvasTexture(96, 96, (ctx) => {
    const r = seeded(seed);
    const palette = [...look.fairy, ...look.pillows];
    ctx.fillStyle = palette[Math.floor(r() * palette.length)];
    ctx.fillRect(0, 0, 96, 96);
    for (let i = 0; i < 4; i++) {
      ctx.fillStyle = palette[Math.floor(r() * palette.length)];
      if (r() < 0.5) { ctx.beginPath(); ctx.arc(r() * 96, r() * 96, 10 + r() * 30, 0, Math.PI * 2); ctx.fill(); } else ctx.fillRect(r() * 80, r() * 80, 10 + r() * 40, 6 + r() * 30);
    }
  });
  for (const [i, dx] of [-0.75, -0.25, 0.25, 0.75].entries()) {
    const art = new THREE.Mesh(new THREE.PlaneGeometry(0.31, 0.31), mat("#ffffff", 0.8, { map: sleeveArt(40 + i * 3) }));
    art.position.set(LOUNGE_RECORDS.x + dx, 1.65 + (i % 2) * 0.12, ROOM_HALF_Z - 0.02);
    art.rotation.y = Math.PI;
    root.add(art);
  }
  // The dance floor: a round rug in rings of the fairy lights' colours.
  const danceRug = new THREE.Mesh(new THREE.CircleGeometry(0.95, 48), mat("#ffffff", 1, {
    map: canvasTexture(256, 256, (ctx) => {
      const colours = [...look.fairy, look.rug[0]];
      for (let ring = 0; ring < 6; ring++) {
        ctx.fillStyle = colours[ring % colours.length];
        ctx.beginPath(); ctx.arc(128, 128, 128 - ring * 20, 0, Math.PI * 2); ctx.fill();
      }
    }),
  }));
  danceRug.rotation.x = -Math.PI / 2;
  danceRug.position.set(LOUNGE_RECORDS.x, 0.007, 4.3);
  danceRug.receiveShadow = true;
  danceRug.userData.floor = true;
  root.add(danceRug);
  armchair("listen-1", -seatById("listen-1")!.facing);
  armchair("listen-2", -seatById("listen-2")!.facing);
  // A lamp by the speakers, on the reading lamp's switch, and the receiver's dial glowing.
  floorLamp(3.15, 5.55, "lamp-reading");
  addGlow("#ffb35c", 0.5, new THREE.Vector3(LOUNGE_RECORDS.x - 0.38, 0.7, LOUNGE_RECORDS.z - 0.2), 0.35);

  // Themed extras. They were laid out for the old 12 by 9 room: they are built
  // in its measurements, then each piece moves to the same spot in this room
  // (fromOldLounge: by the fire, by a wall, in the corners).
  const themedFrom = { root: root.children.length, ceiling: ceiling.children.length, hearts: hearts.length };
  {
    const ROOM_HALF_X = 6;
    const ROOM_HALF_Z = 4.5;
    const hearthZ = -4.5;
    const mantelZ = hearthZ + 0.4;
    // The window, in the old room's measurements, so it lands on the real one.
    const windowZ = 1 + (LOUNGE_WINDOW_Z + 0.5) / 2.5;
    // Themed extras.
    if (theme === "vampire") {
      // Candelabras on the floor, a coffin bookcase vibe, roses on the table.
      for (const [x, z] of [[-1.7, -3.9], [1.7, -3.9], [4.2, 4.0]]) {
        const stand = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.12, 1.2, 10), mat("#b08a3e", 0.3, { metalness: 0.85 }));
        stand.position.set(x, 0.6, z);
        root.add(stand);
        for (const dx of [-0.18, 0, 0.18]) {
          const c = candle(0.18, "#efe4d0");
          c.position.set(x + dx, 1.2 + (dx === 0 ? 0.08 : 0), z);
          root.add(c);
          flickers.push({ mesh: c.userData.flame, phase: x + dx * 10, base: 1 });
          addGlow("#ff7a4a", 0.4, c.position.clone().setY(c.position.y + 0.21), 0.6);
        }
        addLight("#ff5a3a", 1.3, 4, new THREE.Vector3(x, 1.5, z), false, 0.25);
      }
      for (let i = 0; i < 5; i++) {
        const rose = new THREE.Mesh(new THREE.SphereGeometry(0.035, 10, 8), mat("#9c1328", 0.6));
        rose.position.set(0.42 + (i % 3) * 0.04, 0.68 + (i % 2) * 0.04, -1.05 + Math.floor(i / 3) * 0.05);
        root.add(rose);
      }
      const vase = new THREE.Mesh(new THREE.CylinderGeometry(0.05, 0.07, 0.2, 14), mat("#14060a", 0.2, { metalness: 0.4 }));
      vase.position.set(0.46, 0.55, -1.03);
      root.add(vase);
      const skull = new THREE.Group();
      const cranium = new THREE.Mesh(new THREE.SphereGeometry(0.08, 14, 10), mat("#efe4d0", 0.6));
      cranium.scale.set(1, 0.95, 1.15);
      const jaw = new THREE.Mesh(new THREE.BoxGeometry(0.09, 0.03, 0.07), mat("#e6d8c0", 0.7));
      jaw.position.set(0, -0.07, 0.04);
      // Its eyes light up when it is poked.
      const eyeMaterial = new THREE.MeshBasicMaterial({ color: "#ff2a2a", toneMapped: false, transparent: true, opacity: 0 });
      for (const dx of [-0.028, 0.028]) {
        const eye = new THREE.Mesh(new THREE.SphereGeometry(0.016, 8, 6), eyeMaterial);
        eye.position.set(dx, 0.005, 0.078);
        skull.add(eye);
      }
      skull.add(cranium, jaw);
      skull.position.set(-0.3, mantelTop + 0.08, mantelZ);
      root.add(tag(skull, "skull"));
      things.skull = (since) => {
        const k = Math.min(1, since / 1.6);
        skull.rotation.z = Math.sin(since * 18) * 0.12 * (1 - k);
        skull.rotation.y = Math.sin(since * 4) * 0.4 * (1 - k);
        jaw.position.y = -0.07 - Math.abs(Math.sin(since * 22)) * 0.02 * (1 - k);
        eyeMaterial.opacity = Math.sin(Math.min(1, since / 1.6) * Math.PI);
        return since < 1.6;
      };
    } else if (theme === "academia") {
      // More shelves: the south wall and the east wall beside the fireplace.
      shelfAt(-0.2, ROOM_HALF_Z, Math.PI / 2);
      shelfAt(1.4, ROOM_HALF_Z, Math.PI / 2);
      shelfAt(ROOM_HALF_X, -2.4, Math.PI);
      const gilt = mat("#c9a45c", 0.3, { metalness: 0.85 });
      // Chesterfield tufting on the couch back.
      for (let row = 0; row < 2; row++) for (let i = 0; i < 9; i++) {
        const button = new THREE.Mesh(new THREE.SphereGeometry(0.018, 8, 6), mat("#163826", 0.5));
        button.position.set(-1.2 + i * 0.3 + (row % 2) * 0.15, 0.78 + row * 0.14, 1.16 - row * 0.03);
        root.add(button);
      }
      // A writing desk by the hearth: green banker's lamp, an open book, ink and a quill.
      const desk = cushion(1.5, 0.06, 0.72, woodMaterial(look.wood, 0.4), 0.02);
      desk.position.set(3.6, 0.76, -4.0);
      root.add(desk);
      for (const [x, z] of [[2.92, -4.3], [4.28, -4.3], [2.92, -3.7], [4.28, -3.7]]) {
        const leg = box(0.06, 0.74, 0.06, woodMaterial(look.woodDark, 0.5));
        leg.position.set(x, 0.37, z);
        root.add(leg);
      }
      const lampBase = new THREE.Mesh(new THREE.CylinderGeometry(0.09, 0.1, 0.03, 20), gilt);
      lampBase.position.set(3.15, 0.805, -4.15);
      const lampStem = new THREE.Mesh(new THREE.CylinderGeometry(0.012, 0.012, 0.3, 8), gilt);
      lampStem.position.set(3.15, 0.95, -4.15);
      const shade = new THREE.Mesh(new THREE.CylinderGeometry(0.1, 0.1, 0.36, 20, 1, false, 0, Math.PI), mat("#1f6b3a", 0.2, { emissive: "#2f8a4a", emissiveIntensity: 0.5, side: THREE.DoubleSide, transparent: true, opacity: 0.9 }));
      shade.rotation.z = Math.PI / 2;
      shade.rotation.y = Math.PI / 2;
      shade.position.set(3.15, 1.1, -4.12);
      root.add(lampBase, lampStem, shade);
      addGlow("#ffd59a", 0.9, new THREE.Vector3(3.15, 1.0, -4.05), 0.45);
      addLight("#ffd59a", 1.6, 4, new THREE.Vector3(3.15, 1.0, -3.95));
      const book = cushion(0.42, 0.04, 0.3, mat("#ebdfc4", 0.9), 0.01);
      book.position.set(3.7, 0.81, -3.92);
      book.rotation.y = 0.15;
      const spine = box(0.02, 0.05, 0.3, mat("#5e1a1a", 0.7));
      spine.position.set(3.7, 0.81, -3.92);
      spine.rotation.y = 0.15;
      const ink = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.035, 0.06, 12), mat("#0a0a12", 0.1, { metalness: 0.3 }));
      ink.position.set(4.1, 0.82, -4.15);
      const quill = new THREE.Mesh(new THREE.ConeGeometry(0.015, 0.32, 6), mat("#efe6d4", 0.9));
      quill.position.set(4.12, 0.95, -4.12);
      quill.rotation.z = -0.35;
      root.add(book, spine, ink, quill);
      const chair = new THREE.Group();
      const seat = cushion(0.48, 0.08, 0.48, mat("#5e1a1a", 0.6), 0.03);
      seat.position.y = 0.48;
      const back = box(0.48, 0.5, 0.05, woodMaterial(look.wood, 0.5));
      back.position.set(0, 0.75, 0.23);
      chair.add(seat, back);
      for (const [x, z] of [[-0.2, -0.2], [0.2, -0.2], [-0.2, 0.2], [0.2, 0.2]]) {
        const leg = box(0.04, 0.46, 0.04, woodMaterial(look.woodDark, 0.5));
        leg.position.set(x, 0.23, z);
        chair.add(leg);
      }
      chair.position.set(3.6, 0, -3.35);
      chair.rotation.y = Math.PI;
      root.add(chair);
      // A globe on a stand.
      const globe = new THREE.Mesh(new THREE.SphereGeometry(0.22, 32, 20), mat("#ffffff", 0.6, { map: canvasTexture(256, 128, (ctx) => {
        ctx.fillStyle = "#8a7a52"; ctx.fillRect(0, 0, 256, 128);
        ctx.fillStyle = "#c9b27a";
        const rr = seeded(9);
        for (let i = 0; i < 14; i++) { ctx.beginPath(); ctx.ellipse(rr() * 256, 20 + rr() * 88, 10 + rr() * 26, 6 + rr() * 16, rr() * 3, 0, Math.PI * 2); ctx.fill(); }
        ctx.strokeStyle = "rgba(60,40,20,0.35)"; for (let x = 0; x < 256; x += 32) { ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, 128); ctx.stroke(); }
      }) }));
      globe.position.set(4.9, 1.0, -2.9);
      globe.rotation.z = 0.41;
      const meridian = new THREE.Mesh(new THREE.TorusGeometry(0.25, 0.01, 6, 32), gilt);
      meridian.position.copy(globe.position);
      meridian.rotation.y = Math.PI / 2;
      const stand = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.18, 0.75, 12), woodMaterial(look.woodDark, 0.5));
      stand.position.set(4.9, 0.38, -2.9);
      const globeStand = new THREE.Group();
      globeStand.add(globe, meridian, stand);
      root.add(tag(globeStand, "globe"));
      let spin = 0;
      animated.push((_, dt) => { spin *= Math.exp(-dt * 0.6); globe.rotation.y += dt * (0.08 + spin); });
      things.globe = (since) => {
        if (since === 0) spin = Math.min(spin + 9, 14);
        return spin > 0.3;
      };
      // The grandfather clock between the west shelves, its pendulum swinging.
      const clock = new THREE.Group();
      const caseBody = box(0.55, 2.1, 0.38, woodMaterial(look.woodDark, 0.45));
      caseBody.position.y = 1.05;
      const hood = box(0.65, 0.12, 0.44, woodMaterial(look.wood, 0.45));
      hood.position.y = 2.16;
      const face = new THREE.Mesh(new THREE.CircleGeometry(0.2, 32), mat("#efe2c0", 0.6));
      face.position.set(0.195, 1.8, 0);
      face.rotation.y = Math.PI / 2;
      const ring = new THREE.Mesh(new THREE.TorusGeometry(0.205, 0.015, 8, 32), gilt);
      ring.position.copy(face.position);
      ring.rotation.y = Math.PI / 2;
      const now = new Date();
      const hand = (length: number, angle: number) => {
        const handMesh = box(0.004, length, 0.012, mat("#1a1a1a", 0.5), false);
        handMesh.geometry.translate(0, length / 2, 0);
        handMesh.position.set(0.2, 1.8, 0);
        handMesh.rotation.x = -angle;
        return handMesh;
      };
      const minuteHand = hand(0.16, (now.getMinutes() / 60) * Math.PI * 2);
      const hourHand = hand(0.11, ((now.getHours() % 12 + now.getMinutes() / 60) / 12) * Math.PI * 2);
      const glassPane = box(0.02, 0.9, 0.24, mat("#0c0806", 0.2, { transparent: true, opacity: 0.6 }), false);
      glassPane.position.set(0.19, 0.95, 0);
      const pendulum = new THREE.Group();
      const rod = box(0.008, 0.6, 0.008, gilt, false);
      rod.position.y = -0.3;
      const bob = new THREE.Mesh(new THREE.CylinderGeometry(0.07, 0.07, 0.012, 24), gilt);
      bob.rotation.z = Math.PI / 2;
      bob.position.y = -0.62;
      pendulum.add(rod, bob);
      pendulum.position.set(0.15, 1.35, 0);
      clock.add(caseBody, hood, face, ring, minuteHand, hourHand, glassPane, pendulum);
      clock.position.set(-ROOM_HALF_X + 0.22, 0, -1.4);
      root.add(tag(clock, "clock"));
      let swing = 0.18;
      things.clock = (since) => {
        if (since === 0) swing = 0.34;
        return since < 2.6;
      };
      animated.push((t, dt) => {
        swing += (0.18 - swing) * Math.min(1, dt * 0.5);
        pendulum.rotation.x = Math.sin(t * Math.PI) * swing;
        const date = new Date();
        minuteHand.rotation.x = -(date.getMinutes() / 60) * Math.PI * 2;
        hourHand.rotation.x = -((date.getHours() % 12 + date.getMinutes() / 60) / 12) * Math.PI * 2;
      });
      // Book stacks and candle stubs around the room.
      const stack = (x: number, z: number, count: number, y = 0) => {
        for (let i = 0; i < count; i++) {
          const b = box(0.3 - (i % 3) * 0.03, 0.06, 0.22, mat(["#5e1a1a", "#1f3326", "#3b2416", "#6b4a2a"][i % 4], 0.8));
          b.position.set(x, y + 0.03 + i * 0.06, z);
          b.rotation.y = (i * 0.37) % 0.8 - 0.4;
          root.add(b);
        }
      };
      stack(-0.45, -1.05, 3, 0.45);
      stack(1.9, 1.3, 5);
      stack(-3.6, 3.9, 4);
      stack(5.4, -1.0, 6);
      for (const [x, z] of [[-0.1, -1.4], [5.45, -0.6], [-3.4, 3.95]] as const) {
        const holder = new THREE.Mesh(new THREE.CylinderGeometry(0.05, 0.06, 0.02, 14), gilt);
        const baseY = x === -0.1 ? 0.46 : 0;
        holder.position.set(x, baseY + 0.01, z);
        const c = candle(0.07, "#efe2c0");
        c.position.set(x, baseY + 0.02, z);
        root.add(holder, c);
        flickers.push({ mesh: c.userData.flame, phase: x * 3 + z, base: 1 });
        addGlow("#ffcf80", 0.35, new THREE.Vector3(x, baseY + 0.13, z), 0.55);
      }
    } else if (theme === "matrix") {
      // A desk of glowing CRTs against the east wall.
      const desk = box(0.7, 0.05, 2.0, mat("#141a16", 0.5));
      desk.position.set(ROOM_HALF_X - 0.4, 0.75, -2.6);
      root.add(desk);
      for (let i = 0; i < 3; i++) {
        const crt = box(0.42, 0.38, 0.45, mat("#1a1f1b", 0.6));
        crt.position.set(ROOM_HALF_X - 0.45, 0.97, -3.25 + i * 0.65);
        const rain = codeRain(128, 96, 12);
        const face = new THREE.Mesh(new THREE.PlaneGeometry(0.34, 0.28), new THREE.MeshBasicMaterial({ map: rain.texture, toneMapped: false }));
        face.position.set(ROOM_HALF_X - 0.67, 0.98, -3.25 + i * 0.65);
        face.rotation.y = -Math.PI / 2;
        root.add(tag(crt, "crt"), tag(face, "crt"));
        let next = 0;
        animated.push((t) => { if (t > next) { next = t + (hacking > 0 ? 0.03 : 0.09); rain.step(); } });
        animated.push(() => { face.material.color.setScalar(1 + hacking * 1.4); });
        addGlow("#22ff77", 0.7, face.position.clone().setX(ROOM_HALF_X - 0.75), 0.35);
      }
      const crtLight = addLight("#22ff77", 2.2, 5, new THREE.Vector3(ROOM_HALF_X - 1.1, 1.1, -2.6));
      animated.push((t) => { crtLight.intensity = 2.2 * (1 + hacking * (1.2 + Math.sin(t * 40) * 0.4)); });
      things.crt = (since) => {
        hacking = Math.max(0, 1 - since / 1.8);
        return since < 1.8;
      };
      // A red and a blue pill on the coffee table.
      for (const [x, colour] of [[-0.1, "#ff2a2a"], [0.05, "#2a6bff"]] as const) {
        const pill = new THREE.Mesh(new THREE.CapsuleGeometry(0.012, 0.03, 4, 8), mat(colour, 0.2, { emissive: colour, emissiveIntensity: 0.6 }));
        pill.rotation.z = Math.PI / 2;
        pill.position.set(x, 0.47, -1.45);
        root.add(pill);
      }
    } else if (theme === "cyberpunk") {
      // Neon tubes along the floor and the ceiling edges, a neon sign and an arcade cabinet.
      const neon = (colour: string, from: THREE.Vector3, to: THREE.Vector3, parent: THREE.Object3D = root) => {
        const length = from.distanceTo(to);
        const tube = new THREE.Mesh(new THREE.CylinderGeometry(0.018, 0.018, length, 8), new THREE.MeshBasicMaterial({ color: colour, toneMapped: false }));
        tube.position.copy(from).lerp(to, 0.5);
        tube.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), to.clone().sub(from).normalize());
        parent.add(tube);
        for (let t = 0.1; t < 1; t += 0.2) addGlow(colour, 0.6, from.clone().lerp(to, t), 0.35, parent);
      };
      neon("#ff2fb4", new THREE.Vector3(-ROOM_HALF_X + 0.05, 0.14, -ROOM_HALF_Z + 0.05), new THREE.Vector3(ROOM_HALF_X - 0.05, 0.14, -ROOM_HALF_Z + 0.05));
      neon("#00f0ff", new THREE.Vector3(-ROOM_HALF_X + 0.05, 0.14, -ROOM_HALF_Z + 0.05), new THREE.Vector3(-ROOM_HALF_X + 0.05, 0.14, ROOM_HALF_Z - 0.05));
      neon("#00f0ff", new THREE.Vector3(ROOM_HALF_X - 0.05, 0.14, -ROOM_HALF_Z + 0.05), new THREE.Vector3(ROOM_HALF_X - 0.05, 0.14, ROOM_HALF_Z - 0.05));
      neon("#9b5cff", new THREE.Vector3(-ROOM_HALF_X + 0.1, H - 0.05, -ROOM_HALF_Z + 0.1), new THREE.Vector3(ROOM_HALF_X - 0.1, H - 0.05, -ROOM_HALF_Z + 0.1), ceiling);
      addLight("#ff2fb4", 2.4, 7, new THREE.Vector3(-3, 0.5, -ROOM_HALF_Z + 0.4));
      addLight("#00f0ff", 2.4, 7, new THREE.Vector3(-ROOM_HALF_X + 0.4, 0.5, 1.5));
      const sign = new THREE.Mesh(new THREE.PlaneGeometry(1.6, 0.5), new THREE.MeshBasicMaterial({ transparent: true, toneMapped: false, map: canvasTexture(512, 160, (ctx) => {
        ctx.font = "italic bold 92px sans-serif"; ctx.textAlign = "center"; ctx.textBaseline = "middle";
        ctx.shadowBlur = 24; ctx.shadowColor = "#ff2fb4"; ctx.strokeStyle = "#ffd1f0"; ctx.lineWidth = 6;
        ctx.strokeText("chill", 256, 84); ctx.shadowBlur = 40; ctx.strokeText("chill", 256, 84);
      }) }));
      sign.position.set(-2.4, 2.1, ROOM_HALF_Z - 0.04);
      sign.rotation.y = Math.PI;
      root.add(sign);
      animated.push((t) => { sign.material.opacity = Math.random() < 0.01 ? 0.3 : 0.9 + Math.sin(t * 3) * 0.1; });
      const cabinet = new THREE.Group();
      const body = box(0.7, 1.8, 0.7, mat("#1a1238", 0.4, { metalness: 0.3 }));
      body.position.y = 0.9;
      const arcadeScreen = new THREE.Mesh(new THREE.PlaneGeometry(0.5, 0.4), new THREE.MeshBasicMaterial({ toneMapped: false, map: canvasTexture(128, 100, (ctx) => {
        ctx.fillStyle = "#05010f"; ctx.fillRect(0, 0, 128, 100);
        ctx.fillStyle = "#ffe94a"; ctx.beginPath(); ctx.arc(40, 50, 14, 0.6, Math.PI * 2 - 0.6); ctx.lineTo(40, 50); ctx.fill();
        ctx.fillStyle = "#fff"; for (let x = 66; x < 120; x += 14) ctx.fillRect(x, 48, 4, 4);
        ctx.fillStyle = "#ff2fb4"; ctx.fillRect(100, 34, 16, 18);
      }) }));
      arcadeScreen.position.set(0, 1.35, -0.36);
      cabinet.add(body, arcadeScreen);
      cabinet.position.set(4.6, 0, -3.9);
      cabinet.rotation.y = -0.3;
      root.add(tag(cabinet, "arcade"));
      const arcadeGlow = addGlow("#ffe94a", 0.9, new THREE.Vector3(4.5, 1.35, -4.25), 0.3);
      // Touched, it plays a round: the muncher chases dots across the screen.
      const idleArcade = arcadeScreen.material.map;
      const playCanvas = document.createElement("canvas");
      playCanvas.width = 128; playCanvas.height = 100;
      const playing = new THREE.CanvasTexture(playCanvas);
      playing.colorSpace = THREE.SRGBColorSpace;
      things.arcade = (since) => {
        const done = since > 3;
        arcadeScreen.material.map = done ? idleArcade : playing;
        arcadeGlow.material.opacity = done ? 0.3 : 0.45 + Math.sin(since * 20) * 0.1;
        if (!done) {
          const ctx = playCanvas.getContext("2d")!;
          ctx.fillStyle = "#05010f"; ctx.fillRect(0, 0, 128, 100);
          const x = (since / 3) * 150 - 10;
          ctx.fillStyle = "#fff";
          for (let dot = 10; dot < 128; dot += 14) if (dot > x) ctx.fillRect(dot, 48, 4, 4);
          const mouth = Math.abs(Math.sin(since * 14)) * 0.7;
          ctx.fillStyle = "#ffe94a"; ctx.beginPath(); ctx.arc(x, 50, 12, mouth, Math.PI * 2 - mouth); ctx.lineTo(x, 50); ctx.fill();
          ctx.fillStyle = "#ff2fb4"; ctx.fillRect(x - 40, 38, 16, 18);
          ctx.fillStyle = "#00f0ff"; ctx.font = "bold 12px monospace"; ctx.fillText(`${Math.floor(since * 330)}`, 6, 14);
          playing.needsUpdate = true;
        }
        arcadeScreen.material.needsUpdate = true;
        return !done;
      };
    } else {
      // A cat curled up on the rug by the fire, breathing.
      const cat = new THREE.Group();
      const fur = mat("#e08a3e", 1);
      const body = new THREE.Mesh(new THREE.SphereGeometry(0.2, 18, 12), fur);
      body.scale.set(1.25, 0.5, 1);
      body.position.y = 0.1;
      const head = new THREE.Mesh(new THREE.SphereGeometry(0.09, 14, 10), fur);
      head.position.set(0.2, 0.1, 0.12);
      const earL = new THREE.Mesh(new THREE.ConeGeometry(0.035, 0.07, 6), fur);
      earL.position.set(0.22, 0.19, 0.08);
      const earR = earL.clone();
      earR.position.set(0.17, 0.18, 0.17);
      const tail = new THREE.Mesh(new THREE.TorusGeometry(0.2, 0.03, 8, 20, Math.PI), fur);
      tail.rotation.x = Math.PI / 2;
      tail.position.set(0, 0.04, 0);
      cat.add(body, head, earL, earR, tail);
      cat.position.set(0.3, 0, -2.6);
      cat.rotation.y = 0.6;
      cat.traverse((part) => { part.castShadow = true; part.userData.cat = true; });
      root.add(tag(cat, "cat"));
      let purring = 0;
      animated.push((t) => { body.scale.y = 0.5 + Math.sin(t * (1.6 + purring * 4)) * (0.025 + purring * 0.01); });
      // Petted, it lifts its head into your hand and its tail curls; little hearts float up.
      const headRest = head.position.clone();
      things.cat = (since) => {
        const k = Math.min(1, since / 2.6);
        const up = Math.sin(k * Math.PI);
        purring = up;
        head.position.set(headRest.x + up * 0.03, headRest.y + up * 0.07, headRest.z);
        head.rotation.z = up * 0.35 + Math.sin(since * 5) * 0.08 * up;
        earL.position.y = 0.19 + up * 0.07; earR.position.y = 0.18 + up * 0.07;
        earL.position.x = 0.22 + up * 0.03; earR.position.x = 0.17 + up * 0.03;
        tail.rotation.z = Math.sin(since * 6) * 0.35 * up;
        return since < 2.6;
      };
      hearts.push(new THREE.Vector3(0.45, 0.35, -2.5));
      // A basket of firewood and a guitar against the wall.
      const basket = new THREE.Mesh(new THREE.CylinderGeometry(0.28, 0.24, 0.35, 18, 1, true), mat("#a8794a", 1, { side: THREE.DoubleSide }));
      basket.position.set(-1.8, 0.175, -4.0);
      root.add(basket);
      for (let i = 0; i < 4; i++) {
        const log = new THREE.Mesh(new THREE.CylinderGeometry(0.05, 0.05, 0.5, 8), mat("#5a3a22", 1));
        log.rotation.z = Math.PI / 2;
        log.rotation.y = i * 0.5;
        log.position.set(-1.8, 0.3 + (i % 2) * 0.06, -4.0);
        root.add(log);
      }
      const guitar = new THREE.Group();
      const guitarBody = new THREE.Mesh(new THREE.SphereGeometry(0.2, 18, 12), mat("#b5713a", 0.4));
      guitarBody.scale.set(1, 1.25, 0.3);
      const neck = box(0.06, 0.65, 0.03, mat("#3a2414", 0.5));
      neck.position.y = 0.5;
      guitar.add(guitarBody, neck);
      const hole = new THREE.Mesh(new THREE.CircleGeometry(0.05, 16), mat("#1a0f08", 1));
      hole.position.set(0, 0.03, 0.061);
      const strings = new THREE.Mesh(new THREE.PlaneGeometry(0.035, 0.85), new THREE.MeshBasicMaterial({ color: "#d9d2c0", transparent: true, opacity: 0.25 }));
      strings.position.set(0, 0.33, 0.066);
      guitar.add(hole, strings);
      guitar.position.set(ROOM_HALF_X - 0.22, 0.32, -0.9);
      guitar.rotation.set(0, -Math.PI / 2, 0.12);
      root.add(tag(guitar, "guitar"));
      things.guitar = (since) => {
        const k = Math.min(1, since / 1.8);
        guitar.rotation.z = 0.12 + Math.sin(since * 26) * 0.025 * (1 - k);
        strings.material.opacity = 0.25 + Math.abs(Math.sin(since * 60)) * 0.4 * (1 - k);
        return since < 1.8;
      };
    }

    // Blåhaj on the couch. Clicking it squeaks.
    const shark = new THREE.Group();
    const sharkSkin = mat(look.shark, 1);
    const sharkBody = new THREE.Mesh(new THREE.SphereGeometry(0.16, 16, 12), sharkSkin);
    sharkBody.scale.set(2.2, 0.9, 0.9);
    const belly = new THREE.Mesh(new THREE.SphereGeometry(0.15, 16, 12), mat("#f3f1ec", 1));
    belly.scale.set(2.0, 0.6, 0.8);
    belly.position.y = -0.05;
    const fin = new THREE.Mesh(new THREE.ConeGeometry(0.07, 0.16, 8), sharkSkin);
    fin.position.set(0, 0.17, 0);
    const tailFin = new THREE.Mesh(new THREE.ConeGeometry(0.08, 0.2, 8), sharkSkin);
    tailFin.rotation.z = Math.PI / 2;
    tailFin.position.set(0.38, 0.02, 0);
    shark.add(sharkBody, belly, fin, tailFin);
    shark.position.set(1.05, 0.68, 0.85);
    shark.rotation.y = 0.4;
    shark.traverse((part) => { part.castShadow = true; });
    root.add(tag(shark, "shark"));
    animated.push((t) => { if (!playing.has("shark")) shark.rotation.z = Math.sin(t * 0.8) * 0.03; });
    // Squeezed, it hops and does a little barrel roll.
    things.shark = (since) => {
      const k = Math.min(1, since / 0.7);
      shark.position.y = 0.68 + Math.sin(k * Math.PI) * 0.22;
      shark.rotation.x = k * Math.PI * 2;
      if (k >= 1) shark.rotation.x = 0;
      return k < 1;
    };


    // Minecraft: torches, a crafting corner and a creeper; the year-2000 bedroom: a CRT with Messenger on it, a lava lamp, posters.
    if (theme === "minecraft") {
      const px = (draw: (ctx: CanvasRenderingContext2D, r: () => number) => void, seed = 1) => {
        const texture = canvasTexture(16, 16, (ctx) => draw(ctx, seeded(seed)));
        texture.magFilter = THREE.NearestFilter;
        texture.minFilter = THREE.NearestFilter;
        return texture;
      };
      const speckle = (ctx: CanvasRenderingContext2D, r: () => number, colours: string[], x0 = 0, y0 = 0, w = 16, h = 16) => {
        for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) { ctx.fillStyle = colours[Math.floor(r() * colours.length)]; ctx.fillRect(x, y, 1, 1); }
      };
      const PLANK = ["#a07f4f", "#9a7a4a", "#ab8a57", "#8f6f42"];
      const COBBLE = ["#7f7f7f", "#8f8f8f", "#6e6e6e", "#5d5d5d", "#a0a0a0"];
      const planks = (ctx: CanvasRenderingContext2D, r: () => number) => {
        speckle(ctx, r, PLANK);
        ctx.fillStyle = "#6b5130";
        for (const y of [3, 7, 11, 15]) ctx.fillRect(0, y, 16, 1);
        for (const [x, y] of [[5, 0], [12, 4], [3, 8], [10, 12]]) ctx.fillRect(x, y, 1, 3);
      };
      const tex = {
        planks: px(planks, 2),
        cobble: px((ctx, r) => { speckle(ctx, r, COBBLE); ctx.fillStyle = "#4a4a4a"; for (let i = 0; i < 22; i++) ctx.fillRect(Math.floor(r() * 16), Math.floor(r() * 16), 2, 1); }, 3),
        craftTop: px((ctx, r) => { speckle(ctx, r, PLANK); ctx.fillStyle = "#5a4126"; ctx.fillRect(0, 0, 16, 1); ctx.fillRect(0, 15, 16, 1); ctx.fillRect(0, 0, 1, 16); ctx.fillRect(15, 0, 1, 16); ctx.fillRect(5, 1, 1, 14); ctx.fillRect(10, 1, 1, 14); ctx.fillRect(1, 5, 14, 1); ctx.fillRect(1, 10, 14, 1); }, 4),
        craftSide: px((ctx, r) => { planks(ctx, r); ctx.fillStyle = "#5a4126"; ctx.fillRect(0, 0, 16, 3); ctx.fillStyle = "#c6c6c6"; ctx.fillRect(3, 5, 4, 2); ctx.fillRect(4, 7, 2, 5); ctx.fillStyle = "#7a5a32"; ctx.fillRect(10, 5, 1, 8); ctx.fillStyle = "#9a9a9a"; ctx.fillRect(9, 4, 4, 2); }, 5),
        furnaceSide: px((ctx, r) => speckle(ctx, r, COBBLE), 6),
        furnaceTop: px((ctx, r) => { speckle(ctx, r, ["#a0a0a0", "#9a9a9a", "#a8a8a8"]); }, 7),
        furnaceFront: px((ctx, r) => { speckle(ctx, r, COBBLE); ctx.fillStyle = "#1c1c1c"; ctx.fillRect(4, 8, 8, 5); ctx.fillStyle = "#ff9a1a"; ctx.fillRect(5, 10, 6, 3); ctx.fillStyle = "#ffe14a"; ctx.fillRect(6, 11, 4, 2); ctx.fillStyle = "#3a3a3a"; ctx.fillRect(3, 3, 10, 2); }, 8),
        chestFront: px((ctx, r) => { speckle(ctx, r, ["#a2732d", "#9a6b28", "#ab7c34"]); ctx.fillStyle = "#3a2814"; ctx.fillRect(0, 0, 16, 1); ctx.fillRect(0, 15, 16, 1); ctx.fillRect(0, 0, 1, 16); ctx.fillRect(15, 0, 1, 16); ctx.fillRect(1, 5, 14, 1); ctx.fillStyle = "#d8d8d8"; ctx.fillRect(7, 4, 2, 4); ctx.fillStyle = "#3a3a3a"; ctx.fillRect(7, 6, 2, 1); }, 9),
        chestSide: px((ctx, r) => { speckle(ctx, r, ["#a2732d", "#9a6b28", "#ab7c34"]); ctx.fillStyle = "#3a2814"; ctx.fillRect(0, 0, 16, 1); ctx.fillRect(0, 15, 16, 1); ctx.fillRect(0, 0, 1, 16); ctx.fillRect(15, 0, 1, 16); ctx.fillRect(1, 5, 14, 1); }, 10),
        tntSide: px((ctx, r) => { speckle(ctx, r, ["#db441a", "#c93a14", "#e45024"]); ctx.fillStyle = "#e8e8e8"; ctx.fillRect(0, 5, 16, 6); ctx.fillStyle = "#1a1a1a"; for (const [x, w] of [[2, 3], [7, 2], [11, 3]]) ctx.fillRect(x, 6, w, 1); ctx.fillRect(3, 6, 1, 4); ctx.fillRect(7, 6, 1, 4); ctx.fillRect(8, 7, 1, 1); ctx.fillRect(9, 6, 1, 4); ctx.fillRect(12, 6, 1, 4); }, 11),
        tntTop: px((ctx, r) => { speckle(ctx, r, ["#db441a", "#c93a14"]); ctx.fillStyle = "#9a9a9a"; ctx.fillRect(4, 4, 8, 8); ctx.fillStyle = "#3a3a3a"; ctx.fillRect(7, 7, 2, 2); }, 12),
        pumpkinFace: px((ctx, r) => { speckle(ctx, r, ["#e3901d", "#d9821a", "#eb9a26"]); ctx.fillStyle = "#ffe14a"; ctx.fillRect(3, 4, 3, 3); ctx.fillRect(10, 4, 3, 3); ctx.fillRect(3, 10, 10, 2); ctx.fillRect(5, 12, 2, 1); ctx.fillRect(9, 12, 2, 1); }, 13),
        pumpkinSide: px((ctx, r) => { speckle(ctx, r, ["#e3901d", "#d9821a", "#eb9a26"]); ctx.fillStyle = "#b0650f"; for (const x of [3, 8, 13]) ctx.fillRect(x, 0, 1, 16); }, 14),
        pumpkinTop: px((ctx, r) => { speckle(ctx, r, ["#e3901d", "#d9821a"]); ctx.fillStyle = "#4a7a28"; ctx.fillRect(7, 7, 2, 2); }, 15),
      };
      const faceMaterial = (texture: THREE.Texture, glow = 0) => new THREE.MeshStandardMaterial({ map: texture, roughness: 0.95, ...(glow ? { emissive: "#ffffff", emissiveMap: texture, emissiveIntensity: glow } : {}) });
      /** A block: faces in three.js box order (+x, -x, top, bottom, front +z, back -z); `ry` turns its front. */
      const block = (size: number, faces: THREE.Texture[], x: number, y: number, z: number, ry = 0, glowFront = 0) => {
        const materials = faces.map((texture, i) => faceMaterial(texture, i === 4 ? glowFront : 0));
        const mesh = new THREE.Mesh(new THREE.BoxGeometry(size, size, size), materials);
        mesh.position.set(x, y + size / 2, z);
        mesh.rotation.y = ry;
        mesh.castShadow = true;
        mesh.receiveShadow = true;
        root.add(mesh);
        return mesh;
      };
      const t = tex;
      const toRoom = -Math.PI / 2; // front faces west, off the east wall
      block(0.62, [t.craftSide, t.craftSide, t.craftTop, t.planks, t.craftSide, t.craftSide], ROOM_HALF_X - 0.36, 0, -3.75, toRoom);
      block(0.62, [t.furnaceSide, t.furnaceSide, t.furnaceTop, t.furnaceTop, t.furnaceFront, t.furnaceSide], ROOM_HALF_X - 0.36, 0, -3.05, toRoom, 0.35);
      addGlow("#ff9a3a", 0.6, new THREE.Vector3(ROOM_HALF_X - 0.7, 0.25, -3.05), 0.45);
      addLight("#ff9a3a", 0.9, 2.5, new THREE.Vector3(ROOM_HALF_X - 0.9, 0.3, -3.05), false, 0.3);
      block(0.56, [t.chestSide, t.chestSide, t.chestSide, t.chestSide, t.chestFront, t.chestSide], ROOM_HALF_X - 0.36, 0, -2.35, toRoom);
      // TNT stacked by the north-west corner (it never goes off).
      const tntFaces = [t.tntSide, t.tntSide, t.tntTop, t.tntTop, t.tntSide, t.tntSide];
      block(0.5, tntFaces, -3.85, 0, -4.1, 0.1);
      block(0.5, tntFaces, -3.3, 0, -4.15, -0.05);
      block(0.5, tntFaces, -3.6, 0.5, -4.1, 0.25);
      // A jack o'lantern on the mantel.
      block(0.24, [t.pumpkinSide, t.pumpkinSide, t.pumpkinTop, t.pumpkinTop, t.pumpkinFace, t.pumpkinSide], 0.75, mantelTop, mantelZ, 0, 0.8);
      addGlow("#ffb347", 0.35, new THREE.Vector3(0.75, mantelTop + 0.12, mantelZ + 0.14), 0.4);

      // Torches: a stick leaning off the wall with a flame cube on top.
      const stick = mat("#6b5130", 0.9);
      const torchAt = (x: number, z: number, ry: number) => {
        const inward = new THREE.Vector3(Math.sin(ry), 0, Math.cos(ry));
        const torch = new THREE.Group();
        const handle = box(0.05, 0.32, 0.05, stick, false);
        handle.position.y = 0.16;
        const flame = new THREE.Mesh(new THREE.BoxGeometry(0.07, 0.08, 0.07), new THREE.MeshBasicMaterial({ color: "#ffd84a", toneMapped: false }));
        flame.position.y = 0.36;
        flame.userData.flicker = true;
        torch.add(handle, flame);
        torch.position.set(x + inward.x * 0.1, 1.55, z + inward.z * 0.1);
        torch.rotation.set(0, ry, 0);
        torch.rotateX(0.35);
        torch.userData.torch = true;
        root.add(torch);
        flickers.push({ mesh: flame, phase: x * 2 + z, base: 1 });
        const at = new THREE.Vector3(x + inward.x * 0.22, 1.95, z + inward.z * 0.22);
        addGlow("#ffc35a", 0.7, at, 0.55);
        addLight("#ffb347", 1.1, 4.5, at, false, 0.18);
      };
      torchAt(-2.2, -ROOM_HALF_Z, 0);
      torchAt(2.2, -ROOM_HALF_Z, 0);
      torchAt(-2.6, ROOM_HALF_Z, Math.PI);
      torchAt(2.6, ROOM_HALF_Z, Math.PI);
      torchAt(-ROOM_HALF_X, -1.3, Math.PI / 2);
      torchAt(ROOM_HALF_X, -1.0, -Math.PI / 2);

      // A poppy in a flower pot on the coffee table.
      const pot = box(0.1, 0.09, 0.1, mat("#8a4a2f", 0.9), false);
      pot.position.set(-0.4, 0.5, -1.05);
      const stem = box(0.015, 0.12, 0.015, mat("#3f7a28", 0.8), false);
      stem.position.set(-0.4, 0.6, -1.05);
      const petals = box(0.06, 0.05, 0.06, mat("#d21f1f", 0.7), false);
      petals.position.set(-0.4, 0.68, -1.05);
      root.add(pot, stem, petals);

      // The creeper in the corner: poke it and it hisses and flashes... then thinks better of it.
      const greens = ["#0da70b", "#5bd35a", "#3e9a3c", "#18b818", "#4fb84c"];
      const skin = px((ctx, r) => speckle(ctx, r, greens), 21);
      const face = px((ctx, r) => {
        speckle(ctx, r, greens);
        ctx.fillStyle = "#0a0a0a";
        for (const [x, y, w, h] of [[2, 4, 4, 4], [10, 4, 4, 4], [6, 8, 4, 4], [4, 10, 2, 4], [10, 10, 2, 4]]) ctx.fillRect(x, y, w, h);
      }, 22);
      const creeperMaterials: THREE.MeshStandardMaterial[] = [];
      const part = (w: number, h: number, d: number, front: THREE.Texture, y: number, x = 0, z = 0) => {
        const faces = [skin, skin, skin, skin, front, skin].map((texture) => {
          const m = faceMaterial(texture);
          m.emissive = new THREE.Color("#ffffff");
          m.emissiveIntensity = 0;
          creeperMaterials.push(m);
          return m;
        });
        const mesh = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), faces);
        mesh.position.set(x, y, z);
        mesh.castShadow = true;
        mesh.userData.creeper = true;
        return mesh;
      };
      const creeper = new THREE.Group();
      const head = part(0.46, 0.46, 0.46, face, 1.32);
      const body = part(0.46, 0.7, 0.24, skin, 0.74);
      for (const [x, z] of [[-0.12, 0.2], [0.12, 0.2], [-0.12, -0.2], [0.12, -0.2]]) creeper.add(part(0.22, 0.4, 0.22, skin, 0.2, x, z));
      creeper.add(head, body);
      creeper.position.set(-4.75, 0, -3.75);
      creeper.rotation.y = 0.55;
      root.add(tag(creeper, "creeper"));
      things.creeper = (since) => {
        const k = Math.min(1, since / 1.5);
        const flash = Math.sin(since * (8 + k * 30)) > 0.2 ? 0.9 * Math.sin(k * Math.PI) + 0.1 : 0;
        for (const m of creeperMaterials) m.emissiveIntensity = since < 1.5 ? flash : 0;
        const swell = since < 1.5 ? 1 + Math.sin(k * Math.PI) * 0.12 : 1;
        creeper.scale.set(swell, 1 + (swell - 1) * 0.5, swell);
        return since < 1.5;
      };
    } else if (theme === "y2k") {
      // The computer desk in the north-east corner: a beige CRT with Messenger open.
      const beige = mat("#e6dfc8", 0.55);
      const deskTop = box(0.75, 0.05, 1.7, woodMaterial("#d8b98c", 0.6));
      deskTop.position.set(ROOM_HALF_X - 0.42, 0.74, -2.85);
      root.add(deskTop);
      for (const [dx, dz] of [[-0.3, -0.78], [0.3, -0.78], [-0.3, 0.78], [0.3, 0.78]]) {
        const leg = box(0.04, 0.72, 0.04, mat("#9aa3b5", 0.4, { metalness: 0.6 }), false);
        leg.position.set(ROOM_HALF_X - 0.42 + dx, 0.36, -2.85 + dz);
        root.add(leg);
      }
      const crt = box(0.48, 0.42, 0.48, beige);
      crt.position.set(ROOM_HALF_X - 0.36, 0.98, -3.15);
      const crtBack = box(0.3, 0.3, 0.2, beige);
      crtBack.position.set(ROOM_HALF_X - 0.12, 0.96, -3.15);
      const tower = box(0.2, 0.46, 0.46, beige);
      tower.position.set(ROOM_HALF_X - 0.3, 0.23, -2.35);
      const keyboard = box(0.18, 0.025, 0.46, beige);
      keyboard.position.set(ROOM_HALF_X - 0.72, 0.78, -3.1);
      root.add(crt, crtBack, tower, keyboard);
      const msn = (nudge: number) => (ctx: CanvasRenderingContext2D) => {
        const dx = nudge ? Math.round((Math.random() - 0.5) * 10) : 0;
        ctx.fillStyle = "#3a6ea5"; ctx.fillRect(0, 0, 256, 200);
        ctx.save();
        ctx.translate(dx, 0);
        ctx.fillStyle = "#ffffff"; ctx.fillRect(40, 14, 176, 176);
        const bar = ctx.createLinearGradient(0, 14, 0, 30);
        bar.addColorStop(0, "#0997ff"); bar.addColorStop(1, "#0053ee");
        ctx.fillStyle = bar; ctx.fillRect(40, 14, 176, 16);
        ctx.fillStyle = "#fff"; ctx.font = "bold 10px Tahoma, Verdana, sans-serif"; ctx.fillText("Y2K Chat", 46, 26);
        ctx.fillStyle = "#dbe8fb"; ctx.fillRect(40, 30, 176, 26);
        ctx.fillStyle = "#000"; ctx.font = "bold 10px Tahoma, Verdana, sans-serif"; ctx.fillText(nudge ? "You have just sent a nudge!" : "~*~ me ~*~ (Online)", 46, 46);
        ctx.fillStyle = "#1f4fa8"; ctx.fillText("Online (4)", 46, 72);
        const people = ["xX_sk8er_Xx", "~*princess*~", "brb dinner", "DJ Mike 2001"];
        people.forEach((name, i) => {
          const y = 88 + i * 18;
          ctx.fillStyle = i === 2 ? "#f2a31b" : "#2fa82f";
          ctx.beginPath(); ctx.arc(52, y - 4, 4, 0, Math.PI * 2); ctx.fill();
          ctx.fillRect(48, y, 8, 5);
          ctx.fillStyle = "#000"; ctx.font = "10px Tahoma, Verdana, sans-serif"; ctx.fillText(name, 62, y + 2);
        });
        ctx.fillStyle = "#1f4fa8"; ctx.fillText("Offline (12)", 46, 172);
        ctx.restore();
        ctx.fillStyle = "#245edb"; ctx.fillRect(0, 186, 256, 14);
        ctx.fillStyle = "#3c9a3c"; ctx.fillRect(0, 186, 44, 14);
        ctx.fillStyle = "#fff"; ctx.font = "bold italic 10px Tahoma, sans-serif"; ctx.fillText("start", 8, 197);
      };
      const screenCanvas = document.createElement("canvas");
      screenCanvas.width = 256; screenCanvas.height = 200;
      msn(0)(screenCanvas.getContext("2d")!);
      const screenTexture = new THREE.CanvasTexture(screenCanvas);
      screenTexture.colorSpace = THREE.SRGBColorSpace;
      const crtFace = new THREE.Mesh(new THREE.PlaneGeometry(0.4, 0.31), new THREE.MeshBasicMaterial({ map: screenTexture, toneMapped: false }));
      crtFace.position.set(ROOM_HALF_X - 0.605, 0.99, -3.15);
      crtFace.rotation.y = -Math.PI / 2;
      root.add(tag(crtFace, "computer"));
      addGlow("#7fb2ff", 0.8, new THREE.Vector3(ROOM_HALF_X - 0.75, 0.99, -3.15), 0.3);
      addLight("#8fb8ff", 0.9, 3, new THREE.Vector3(ROOM_HALF_X - 1.0, 1.0, -3.15));
      things.computer = (since) => {
        const busy = since < 1.2;
        msn(busy ? 1 : 0)(screenCanvas.getContext("2d")!);
        screenTexture.needsUpdate = true;
        crt.position.z = -3.15 + (busy ? Math.sin(since * 60) * 0.01 : 0);
        crtFace.position.z = crt.position.z;
        return busy;
      };

      // A lava lamp at the other end of the desk, blobs drifting up and down.
      const lamp = new THREE.Group();
      const lampBase = new THREE.Mesh(new THREE.CylinderGeometry(0.06, 0.09, 0.12, 16), mat("#b8bfd0", 0.25, { metalness: 0.8 }));
      lampBase.position.y = 0.06;
      const glass = new THREE.Mesh(new THREE.CylinderGeometry(0.035, 0.06, 0.3, 16), new THREE.MeshStandardMaterial({ color: "#ff5ab8", emissive: "#ff3aa0", emissiveIntensity: 0.6, transparent: true, opacity: 0.55, roughness: 0.1 }));
      glass.position.y = 0.27;
      const cap = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.035, 0.06, 16), mat("#b8bfd0", 0.25, { metalness: 0.8 }));
      cap.position.y = 0.45;
      lamp.add(lampBase, glass, cap);
      const blobs = Array.from({ length: 4 }, (_, i) => {
        const blob = new THREE.Mesh(new THREE.SphereGeometry(0.022 + (i % 2) * 0.008, 12, 10), new THREE.MeshBasicMaterial({ color: "#ffd23a", toneMapped: false }));
        blob.userData.blob = true;
        lamp.add(blob);
        return blob;
      });
      lamp.position.set(ROOM_HALF_X - 0.4, 0.765, -2.2);
      lamp.traverse((p) => { p.userData.lava = true; });
      root.add(tag(lamp, "lava"));
      addGlow("#ff6ac8", 0.9, new THREE.Vector3(ROOM_HALF_X - 0.4, 1.05, -2.2), 0.45);
      addLight("#ff6ac8", 1.0, 3.5, new THREE.Vector3(ROOM_HALF_X - 0.5, 1.15, -2.2));
      let lavaSpeed = 1;
      let lavaClock = 0;
      animated.push((_t, dt) => {
        lavaClock += dt * lavaSpeed;
        blobs.forEach((blob, i) => {
          const k = (Math.sin(lavaClock * (0.35 + i * 0.11) + i * 1.7) + 1) / 2;
          blob.position.set(Math.sin(lavaClock * 0.5 + i) * 0.012, 0.15 + k * 0.24, Math.cos(lavaClock * 0.4 + i) * 0.012);
          blob.scale.set(1, 1.1 + Math.sin(lavaClock + i) * 0.25, 1);
        });
      });
      things.lava = (since) => {
        lavaSpeed = since < 3 ? 1 + (1 - since / 3) * 5 : 1;
        return since < 3;
      };

      // An inflatable chair by the west wall.
      const vinyl = new THREE.MeshPhysicalMaterial({ color: "#b06aff", transparent: true, opacity: 0.72, roughness: 0.15, clearcoat: 1, clearcoatRoughness: 0.1 });
      const blow = new THREE.Group();
      const seatRing = new THREE.Mesh(new THREE.TorusGeometry(0.3, 0.14, 14, 28), vinyl);
      seatRing.rotation.x = Math.PI / 2;
      seatRing.position.y = 0.16;
      const seatPad = new THREE.Mesh(new THREE.CylinderGeometry(0.3, 0.3, 0.1, 24), vinyl);
      seatPad.position.y = 0.12;
      const backRing = new THREE.Mesh(new THREE.TorusGeometry(0.3, 0.13, 14, 28), vinyl);
      backRing.position.set(0, 0.5, -0.24);
      backRing.rotation.x = -0.25;
      for (const s of [-1, 1]) {
        const arm = new THREE.Mesh(new THREE.TorusGeometry(0.17, 0.1, 12, 20), vinyl);
        arm.position.set(s * 0.36, 0.3, 0);
        arm.rotation.y = Math.PI / 2;
        blow.add(arm);
      }
      blow.add(seatRing, seatPad, backRing);
      blow.position.set(-ROOM_HALF_X + 0.7, 0, -1.25);
      blow.rotation.y = Math.PI / 2;
      blow.userData.decor = true;
      root.add(blow);

      // A CD tower against the south wall.
      const tower2 = new THREE.Group();
      const spine = box(0.26, 1.25, 0.18, mat("#2a2d3a", 0.4, { metalness: 0.4 }));
      spine.position.y = 0.625;
      tower2.add(spine);
      const cdColours = ["#ff7ad9", "#4fc3ff", "#c8ff5a", "#ffd84a", "#ffffff", "#9b5cff", "#ff9a3a"];
      for (let i = 0; i < 26; i++) {
        const cd = box(0.2, 0.035, 0.14, mat(cdColours[(i * 3) % cdColours.length], 0.4), false);
        cd.position.set(0, 0.08 + i * 0.044, 0.03);
        tower2.add(cd);
      }
      tower2.position.set(3.7, 0, ROOM_HALF_Z - 0.12);
      tower2.userData.decor = true;
      root.add(tower2);

      // Posters, a little curled at the corners.
      const poster = (x: number, y: number, z: number, ry: number, w: number, h: number, draw: (ctx: CanvasRenderingContext2D) => void) => {
        const sheet = new THREE.Mesh(new THREE.PlaneGeometry(w, h), mat("#ffffff", 0.6, { map: canvasTexture(256, Math.round((256 * h) / w), draw) }));
        sheet.position.set(x, y, z);
        sheet.rotation.y = ry;
        root.add(sheet);
      };
      poster(0.9, 1.85, ROOM_HALF_Z - 0.02, Math.PI, 0.7, 0.95, (ctx) => {
        const g = ctx.createLinearGradient(0, 0, 0, 347);
        g.addColorStop(0, "#ff7a3a"); g.addColorStop(0.5, "#ff4fa8"); g.addColorStop(1, "#2a3aa8");
        ctx.fillStyle = g; ctx.fillRect(0, 0, 256, 347);
        ctx.fillStyle = "#ffe14a"; ctx.beginPath(); ctx.arc(128, 150, 50, 0, Math.PI * 2); ctx.fill();
        ctx.fillStyle = "#1a2a6a"; ctx.fillRect(0, 200, 256, 147);
        ctx.fillStyle = "#3fb8ff";
        ctx.beginPath(); ctx.moveTo(60, 230); ctx.quadraticCurveTo(120, 150, 200, 210); ctx.quadraticCurveTo(140, 200, 100, 240); ctx.fill();
        ctx.fillStyle = "#fff"; ctx.font = "italic bold 44px Georgia, serif"; ctx.textAlign = "center"; ctx.fillText("DREAM", 128, 310);
      });
      poster(3.0, 1.85, ROOM_HALF_Z - 0.02, Math.PI, 0.8, 0.8, (ctx) => {
        ctx.fillStyle = "#14102a"; ctx.fillRect(0, 0, 256, 256);
        for (let i = 0; i < 16; i++) { ctx.strokeStyle = i % 2 ? "#ff7ad9" : "#4fc3ff"; ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(128, 128); ctx.lineTo(128 + Math.cos(i / 16 * Math.PI * 2) * 200, 128 + Math.sin(i / 16 * Math.PI * 2) * 200); ctx.stroke(); }
        ctx.font = "bold 92px Arial Black, Arial, sans-serif"; ctx.textAlign = "center"; ctx.textBaseline = "middle";
        const chrome = ctx.createLinearGradient(0, 90, 0, 170);
        chrome.addColorStop(0, "#ffffff"); chrome.addColorStop(0.5, "#8fa3c8"); chrome.addColorStop(0.55, "#2a3550"); chrome.addColorStop(1, "#d8e4ff");
        ctx.fillStyle = chrome; ctx.strokeStyle = "#ff4fa8"; ctx.lineWidth = 4;
        ctx.strokeText("Y2K", 128, 130); ctx.fillText("Y2K", 128, 130);
      });
      poster(ROOM_HALF_X - 0.02, 1.85, 0.1, -Math.PI / 2, 0.6, 0.85, (ctx) => {
        ctx.fillStyle = "#06140c"; ctx.fillRect(0, 0, 256, 363);
        ctx.fillStyle = "#7dff6a"; ctx.beginPath(); ctx.ellipse(128, 150, 70, 92, 0, 0, Math.PI * 2); ctx.fill();
        ctx.fillStyle = "#000";
        for (const s of [-1, 1]) { ctx.beginPath(); ctx.ellipse(128 + s * 32, 150, 22, 36, s * 0.5, 0, Math.PI * 2); ctx.fill(); }
        ctx.fillStyle = "#7dff6a"; ctx.font = "bold 26px Courier New, monospace"; ctx.textAlign = "center"; ctx.fillText("THEY ARE", 128, 290); ctx.fillText("OUT THERE", 128, 322);
      });

      // Glow-in-the-dark stars on the ceiling.
      const starTexture = canvasTexture(64, 64, (ctx) => {
        ctx.fillStyle = "#000"; ctx.fillRect(0, 0, 64, 64);
        ctx.fillStyle = "#cfffd8"; ctx.beginPath();
        for (let k = 0; k < 10; k++) { const a = (k / 10) * Math.PI * 2 - Math.PI / 2; const d = k % 2 ? 11 : 28; ctx.lineTo(32 + Math.cos(a) * d, 32 + Math.sin(a) * d); }
        ctx.fill();
      });
      const starRand = seeded(77);
      for (let i = 0; i < 30; i++) {
        const star = new THREE.Mesh(new THREE.PlaneGeometry(0.16, 0.16), new THREE.MeshBasicMaterial({ map: starTexture, color: "#b8ffcc", transparent: true, opacity: 0.85, blending: THREE.AdditiveBlending, depthWrite: false }));
        star.rotation.x = Math.PI / 2;
        star.rotation.z = starRand() * Math.PI;
        star.position.set((starRand() - 0.5) * (ROOM_HALF_X * 2 - 1), H - 0.02, (starRand() - 0.5) * (ROOM_HALF_Z * 2 - 1));
        star.userData.star = true;
        ceiling.add(star);
      }
    }

    // Zombie: a boarded-up hideout. Planks over the window (something knocks on them), toxic barrels, supplies, a dying bulb.
    if (theme === "zombie") {
      const plank = woodMaterial("#6b5638", 0.85, [0.4, 2]);
      const nail = mat("#8a8a80", 0.4, { metalness: 0.8 });
      const boards = new THREE.Group();
      for (const [y, tilt, length] of [[2.15, 0.12, 2.5], [1.6, -0.08, 2.45], [1.15, 0.18, 2.5]] as const) {
        const board = box(0.04, 0.2, length, plank);
        board.position.set(0, y, 0);
        board.rotation.x = tilt;
        board.userData.board = true;
        boards.add(board);
        for (const end of [-1, 1]) {
          const head = box(0.012, 0.025, 0.025, nail, false);
          head.position.set(-0.025, y + end * Math.sin(tilt) * (length / 2 - 0.12), end * Math.cos(tilt) * (length / 2 - 0.12));
          head.userData.board = true;
          boards.add(head);
        }
      }
      boards.position.set(ROOM_HALF_X - 0.12, 0, windowZ);
      root.add(tag(boards, "boards"));

      // Shapes shambling past down in the street.
      const silhouette = canvasTexture(64, 128, (ctx) => {
        ctx.fillStyle = "#020302";
        ctx.beginPath(); ctx.arc(30, 18, 11, 0, Math.PI * 2); ctx.fill();
        ctx.fillRect(20, 28, 20, 50);
        ctx.save(); ctx.translate(36, 36); ctx.rotate(-1.2); ctx.fillRect(0, -4, 32, 8); ctx.restore();
        ctx.save(); ctx.translate(24, 40); ctx.rotate(-1.35); ctx.fillRect(0, -4, 30, 8); ctx.restore();
        ctx.fillRect(21, 76, 8, 50); ctx.save(); ctx.translate(34, 76); ctx.rotate(0.2); ctx.fillRect(0, 0, 8, 50); ctx.restore();
      });
      for (let i = 0; i < 3; i++) {
        const walker = new THREE.Mesh(new THREE.PlaneGeometry(0.16, 0.32), new THREE.MeshBasicMaterial({ map: silhouette, transparent: true, depthWrite: false }));
        walker.rotation.y = -Math.PI / 2;
        walker.userData.walker = true;
        root.add(walker);
        const speed = 0.018 + i * 0.006;
        animated.push((t) => {
          const l = (t * speed + i * 0.37) % 1;
          walker.position.set(ROOM_HALF_X - 0.014, 1.12 + Math.abs(Math.sin(t * 2.2 + i)) * 0.015 + i * 0.05, windowZ + 1.05 - l * 2.1);
          walker.rotation.z = Math.sin(t * 2.2 + i) * 0.08;
          walker.material.opacity = Math.min(1, l * 8, (1 - l) * 8) * 0.9;
        });
      }

      // Knock on the boards and something answers: a face at the glass, hands slapping, the planks rattling.
      const face = new THREE.Mesh(new THREE.PlaneGeometry(0.55, 0.62), new THREE.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false, map: canvasTexture(128, 144, (ctx) => {
        const skin = ctx.createRadialGradient(64, 66, 10, 64, 70, 64);
        skin.addColorStop(0, "#8fa070"); skin.addColorStop(1, "#4a5a3a");
        ctx.fillStyle = skin; ctx.beginPath(); ctx.ellipse(64, 72, 50, 64, 0, 0, Math.PI * 2); ctx.fill();
        ctx.fillStyle = "#1a1a10";
        for (const ex of [42, 86]) { ctx.beginPath(); ctx.ellipse(ex, 60, 13, 10, 0, 0, Math.PI * 2); ctx.fill(); }
        ctx.fillStyle = "#e8e070";
        for (const ex of [44, 84]) { ctx.beginPath(); ctx.arc(ex, 61, 3, 0, Math.PI * 2); ctx.fill(); }
        ctx.fillStyle = "#200a06"; ctx.beginPath(); ctx.ellipse(64, 108, 20, 14, 0, 0, Math.PI * 2); ctx.fill();
        ctx.fillStyle = "#c8c0a0"; for (let k = 0; k < 5; k++) ctx.fillRect(50 + k * 6, 96, 4, 6);
        ctx.fillStyle = "rgba(40,50,20,0.5)"; ctx.beginPath(); ctx.arc(92, 88, 9, 0, Math.PI * 2); ctx.fill();
      }) }));
      face.rotation.y = -Math.PI / 2;
      face.position.set(ROOM_HALF_X - 0.016, 1.55, windowZ - 0.3);
      face.userData.face = true;
      root.add(face);
      const handTexture = canvasTexture(96, 128, (ctx) => {
        ctx.fillStyle = "#6f8256";
        ctx.beginPath(); ctx.roundRect(24, 50, 48, 56, 14); ctx.fill();
        for (let k = 0; k < 4; k++) { ctx.beginPath(); ctx.roundRect(24 + k * 12.5, 6 + Math.abs(k - 1.5) * 6, 10, 52, 5); ctx.fill(); }
        ctx.beginPath(); ctx.roundRect(4, 60, 26, 10, 5); ctx.fill();
        ctx.fillStyle = "#2a2a1a"; for (let k = 0; k < 4; k++) ctx.fillRect(26 + k * 12.5, 8 + Math.abs(k - 1.5) * 6, 6, 5);
        ctx.fillRect(24, 100, 48, 28);
      });
      const hands = [-1, 1].map((side) => {
        const hand = new THREE.Mesh(new THREE.PlaneGeometry(0.26, 0.34), new THREE.MeshBasicMaterial({ map: handTexture, transparent: true, opacity: 0, depthWrite: false }));
        hand.rotation.y = -Math.PI / 2;
        hand.position.set(ROOM_HALF_X - 0.017, 1.75, windowZ - 0.3 + side * 0.45);
        hand.userData.hand = true;
        root.add(hand);
        return hand;
      });
      const boardRest = boards.children.map((child) => child.rotation.x);
      things.boards = (since) => {
        const k = since / 2.6;
        const show = since < 2.6 ? Math.min(1, since / 0.25, (2.6 - since) / 0.5) : 0;
        face.material.opacity = show;
        face.position.y = 1.5 + Math.sin(since * 3) * 0.04;
        hands.forEach((hand, i) => {
          const slap = Math.max(0, Math.sin(since * 9 + i * Math.PI));
          hand.material.opacity = show;
          hand.position.y = 1.7 + slap * 0.12;
        });
        boards.children.forEach((child, i) => { child.rotation.x = boardRest[i] + (since < 2.2 ? Math.sin(since * 40 + i) * 0.02 * (1 - k) : 0); });
        return since < 2.6;
      };

      // Toxic barrels in the north-east corner, one tipped over and leaking.
      const drum = mat("#d8b020", 0.55, { metalness: 0.35 });
      const ooze = new THREE.MeshStandardMaterial({ color: "#9ad53b", emissive: "#9ad53b", emissiveIntensity: 0.9, roughness: 0.2 });
      const barrel = (x: number, z: number, tipped = false) => {
        const group = new THREE.Group();
        const body = new THREE.Mesh(new THREE.CylinderGeometry(0.28, 0.28, 0.85, 20), drum);
        body.castShadow = true;
        const lid = new THREE.Mesh(new THREE.CircleGeometry(0.27, 20), ooze);
        lid.rotation.x = -Math.PI / 2;
        lid.position.y = 0.43;
        group.add(body, lid);
        for (const y of [-0.25, 0.25]) {
          const hoop = new THREE.Mesh(new THREE.TorusGeometry(0.285, 0.015, 6, 24), mat("#2a2a20", 0.5, { metalness: 0.6 }));
          hoop.rotation.x = Math.PI / 2;
          hoop.position.y = y;
          group.add(hoop);
        }
        group.position.set(x, tipped ? 0.28 : 0.425, z);
        if (tipped) group.rotation.z = Math.PI / 2;
        group.userData.barrel = true;
        root.add(group);
      };
      barrel(5.35, -3.75);
      barrel(4.75, -3.95);
      barrel(4.55, -3.1, true);
      const puddle = new THREE.Mesh(new THREE.CircleGeometry(0.55, 24), ooze);
      puddle.rotation.x = -Math.PI / 2;
      puddle.scale.set(1.3, 0.8, 1);
      puddle.position.set(4.0, 0.008, -3.0);
      puddle.userData.puddle = true;
      root.add(puddle);
      addGlow("#9ad53b", 1.4, new THREE.Vector3(4.6, 0.4, -3.4), 0.4);
      const toxicLight = addLight("#9ad53b", 1.4, 4, new THREE.Vector3(4.4, 0.6, -3.2));
      animated.push((t) => { toxicLight.intensity = 1.2 + Math.sin(t * 1.3) * 0.25; ooze.emissiveIntensity = 0.75 + Math.sin(t * 1.3) * 0.2; });

      // Supply crates and tinned food by the hearth.
      const stencil = canvasTexture(128, 128, (ctx) => {
        ctx.fillStyle = "#7a6440"; ctx.fillRect(0, 0, 128, 128);
        ctx.fillStyle = "#5e4c30"; for (const y of [0, 42, 85]) ctx.fillRect(0, y, 128, 3);
        ctx.strokeStyle = "#4a3a24"; ctx.lineWidth = 6; ctx.strokeRect(3, 3, 122, 122);
        ctx.fillStyle = "rgba(20,20,10,0.75)"; ctx.font = "bold 20px 'Courier New', monospace"; ctx.textAlign = "center";
        ctx.fillText("SUPPLIES", 64, 60); ctx.font = "bold 14px 'Courier New', monospace"; ctx.fillText("DO NOT OPEN", 64, 82);
      });
      const crateMaterial = mat("#ffffff", 0.9, { map: stencil });
      for (const [x, y, z, ry, s] of [[-3.7, 0, -4.05, 0.1, 0.6], [-3.05, 0, -4.1, -0.15, 0.55], [-3.45, 0.6, -4.05, 0.3, 0.5]] as const) {
        const crate = box(s, s, s, crateMaterial);
        crate.position.set(x, y + s / 2, z);
        crate.rotation.y = ry;
        root.add(crate);
      }
      const tin = mat("#b8b8a8", 0.35, { metalness: 0.7 });
      const label = mat("#8e3a1a", 0.8);
      for (let i = 0; i < 5; i++) {
        const can = new THREE.Mesh(new THREE.CylinderGeometry(0.045, 0.045, 0.11, 12), i % 2 ? label : tin);
        can.position.set(-3.6 + (i % 3) * 0.1, 1.155 + (i > 2 ? 0.11 : 0), -4.05 + (i > 2 ? 0.05 : 0));
        root.add(can);
      }

      // The count of days and a warning, sprayed on the south wall.
      const spray = new THREE.Mesh(new THREE.PlaneGeometry(1.6, 0.8), new THREE.MeshBasicMaterial({ transparent: true, map: canvasTexture(320, 160, (ctx) => {
        ctx.strokeStyle = "rgba(160,30,20,0.9)"; ctx.fillStyle = "rgba(160,30,20,0.9)"; ctx.lineWidth = 5; ctx.lineCap = "round";
        ctx.font = "bold 44px 'Special Elite', 'Courier New', monospace"; ctx.fillText("STAY QUIET", 12, 52);
        for (let g = 0; g < 4; g++) {
          for (let k = 0; k < 4; k++) { ctx.beginPath(); ctx.moveTo(20 + g * 70 + k * 11, 80); ctx.lineTo(18 + g * 70 + k * 11, 140); ctx.stroke(); }
          ctx.beginPath(); ctx.moveTo(12 + g * 70, 130); ctx.lineTo(66 + g * 70, 88); ctx.stroke();
        }
      }) }));
      spray.position.set(1.4, 1.7, ROOM_HALF_Z - 0.02);
      spray.rotation.y = Math.PI;
      root.add(spray);

      // A bare bulb on its wire that can't decide whether to stay on.
      const wire = box(0.01, 0.55, 0.01, mat("#111", 0.8), false);
      wire.position.set(2.4, H - 0.275, -0.3);
      const bulb = new THREE.Mesh(new THREE.SphereGeometry(0.06, 12, 10), new THREE.MeshBasicMaterial({ color: "#f2e6a0", toneMapped: false }));
      bulb.position.set(2.4, H - 0.6, -0.3);
      bulb.userData.bulb = true;
      ceiling.add(wire, bulb);
      const bulbLight = addLight("#e8d890", 2.0, 7, new THREE.Vector3(2.4, H - 0.7, -0.3));
      let off = 0;
      animated.push((_t, dt) => {
        off = Math.max(0, off - dt);
        if (off === 0 && Math.random() < dt * 0.6) off = 0.05 + Math.random() * 0.25;
        const on = off > 0 ? (Math.random() < 0.3 ? 0.4 : 0) : 1;
        bulbLight.intensity = 2.0 * on;
        bulb.material.color.setScalar(0.25 + on * 0.75);
      });
    }

    // Star Wars: a starship's lounge. Holochess in one corner, an astromech that talks back in the other,
    // two sabers on the wall, cargo, a console and light strips along the deck.
    if (theme === "galaxy") {
      const metal = (colour: string, rough = 0.45) => mat(colour, rough, { metalness: 0.6 });
      const lit = (colour: string) => new THREE.MeshBasicMaterial({ color: colour, toneMapped: false });

      // Light strips low along the walls and two down the ceiling.
      for (const [width, x, z, ry] of walls) {
        const inward = new THREE.Vector3(Math.sin(ry), 0, Math.cos(ry));
        const strip = box(width - 0.4, 0.02, 0.015, lit("#7fc8ff"), false);
        strip.position.set(x + inward.x * 0.05, 0.16, z + inward.z * 0.05);
        strip.rotation.y = ry;
        root.add(strip);
      }
      for (const z of [-2.2, 1.7]) {
        const strip = box(W - 1.4, 0.02, 0.06, lit("#cfe6ff"), false);
        strip.position.set(0, H - 0.26, z);
        ceiling.add(strip);
      }

      // Holochess in the north-east corner: a round board on a pedestal, four little holograms on it.
      const chessAt = new THREE.Vector3(4.75, 0, -2.75);
      const chess = new THREE.Group();
      chess.position.copy(chessAt);
      const pedestal = new THREE.Mesh(new THREE.CylinderGeometry(0.2, 0.32, 0.5, 24), metal("#4a4f5a"));
      pedestal.position.y = 0.25;
      const rim = new THREE.Mesh(new THREE.CylinderGeometry(0.54, 0.5, 0.07, 40), metal("#5d6470", 0.35));
      rim.position.y = 0.535;
      pedestal.castShadow = rim.castShadow = true;
      const boardFace = new THREE.Mesh(new THREE.CircleGeometry(0.48, 48), new THREE.MeshBasicMaterial({ toneMapped: false, color: "#9a9a9a", map: canvasTexture(256, 256, (ctx) => {
        ctx.fillStyle = "#0d1014";
        ctx.fillRect(0, 0, 256, 256);
        ctx.translate(128, 128);
        for (const [r0, r1, n] of [[38, 80, 8], [80, 124, 12]] as const) {
          for (let i = 0; i < n; i++) {
            ctx.fillStyle = i % 2 ? "#c9b25a" : "#2f7a52";
            ctx.beginPath();
            ctx.arc(0, 0, r1, (i / n) * Math.PI * 2, ((i + 1) / n) * Math.PI * 2);
            ctx.arc(0, 0, r0, ((i + 1) / n) * Math.PI * 2, (i / n) * Math.PI * 2, true);
            ctx.fill();
          }
        }
        ctx.fillStyle = "#c9b25a";
        ctx.beginPath(); ctx.arc(0, 0, 38, 0, Math.PI * 2); ctx.fill();
        ctx.strokeStyle = "rgba(0,0,0,0.7)";
        ctx.lineWidth = 3;
        for (const r of [38, 80, 124]) { ctx.beginPath(); ctx.arc(0, 0, r, 0, Math.PI * 2); ctx.stroke(); }
      }) }));
      boardFace.rotation.x = -Math.PI / 2;
      boardFace.position.y = 0.572;
      chess.add(pedestal, rim, boardFace);
      const holo = (colour: string) => new THREE.MeshBasicMaterial({ color: colour, transparent: true, opacity: 0.6, blending: THREE.AdditiveBlending, depthWrite: false });
      /** A piece: a four-legged beast (0), a horned biped (1), a squat brute (2) or a long-necked grazer (3). */
      const creature = (colour: string, kind: number) => {
        const group = new THREE.Group();
        const skin = holo(colour);
        const part = (geometry: THREE.BufferGeometry, x: number, y: number, z: number, rz = 0) => {
          const mesh = new THREE.Mesh(geometry, skin);
          mesh.position.set(x, y, z);
          mesh.rotation.z = rz;
          group.add(mesh);
        };
        const leg = new THREE.CylinderGeometry(0.009, 0.007, 0.06, 5);
        if (kind === 0 || kind === 3) {
          part(new THREE.CapsuleGeometry(0.032, 0.07, 4, 8), 0, 0.085, 0, Math.PI / 2);
          part(new THREE.SphereGeometry(0.028, 10, 8), kind === 3 ? 0.09 : 0.075, kind === 3 ? 0.16 : 0.1, 0);
          if (kind === 3) part(new THREE.CylinderGeometry(0.012, 0.016, 0.08, 6), 0.07, 0.12, 0, -0.6);
          for (const [lx, lz] of [[-0.035, 0.018], [0.035, 0.018], [-0.035, -0.018], [0.035, -0.018]]) part(leg, lx, 0.03, lz);
        } else {
          part(new THREE.CapsuleGeometry(kind === 2 ? 0.045 : 0.03, kind === 2 ? 0.04 : 0.08, 4, 8), 0, 0.11, 0);
          part(new THREE.SphereGeometry(kind === 2 ? 0.03 : 0.024, 10, 8), 0, kind === 2 ? 0.18 : 0.19, 0);
          for (const side of [-1, 1]) {
            part(leg, side * 0.02, 0.03, 0);
            part(new THREE.CylinderGeometry(0.008, 0.006, 0.07, 5), side * (kind === 2 ? 0.06 : 0.045), 0.12, 0, side * 0.5);
            if (kind === 1) part(new THREE.ConeGeometry(0.008, 0.035, 5), side * 0.016, 0.22, 0, -side * 0.4);
          }
        }
        return { group, skin };
      };
      const pieces = [["#7fe0ff", 0, 0.3], ["#ff9a6a", 1, 0.62], ["#9affb0", 2, 0.3], ["#ffd56a", 3, 0.62]].map(([colour, kind, r], i) => {
        const piece = creature(colour as string, kind as number);
        const radius = (r as number) * 0.48 + 0.06;
        chess.add(piece.group);
        return { ...piece, radius, angle: i * (Math.PI / 2) + 0.4, from: 0, to: 0 };
      });
      const placePiece = (piece: (typeof pieces)[number], angle: number, lift = 0) => {
        piece.group.position.set(Math.cos(angle) * piece.radius, 0.575 + lift, Math.sin(angle) * piece.radius);
        // Each piece faces the middle of the board.
        piece.group.rotation.y = -angle + Math.PI;
      };
      pieces.forEach((piece) => placePiece(piece, piece.angle));
      root.add(tag(chess, "holochess"));
      addGlow("#5fd0ff", 1.1, new THREE.Vector3(chessAt.x, 0.7, chessAt.z), 0.35);
      addLight("#5fd0ff", 0.8, 3, new THREE.Vector3(chessAt.x, 1.0, chessAt.z), false, 0.05);
      animated.push((t) => {
        pieces.forEach((piece, i) => {
          if (!playing.has("holochess")) placePiece(piece, piece.angle, Math.abs(Math.sin(t * 1.4 + i)) * 0.006);
          piece.skin.opacity = 0.5 + Math.sin(t * 9 + i * 2) * 0.06 + (Math.random() < 0.02 ? -0.3 : 0);
        });
      });
      // A move: every piece hops to a new square, then one lunges at another and the loser flickers out and back.
      things.holochess = (since) => {
        if (since === 0) pieces.forEach((piece) => { piece.from = piece.angle; piece.to = piece.angle + (Math.random() < 0.5 ? -1 : 1) * (Math.PI / 4 + Math.random() * 0.5); });
        const hop = Math.min(1, since / 0.9);
        pieces.forEach((piece, i) => {
          const angle = piece.from + (piece.to - piece.from) * (hop * hop * (3 - 2 * hop));
          let lift = Math.sin(hop * Math.PI) * 0.08;
          if (i === 0 && since > 1.0 && since < 1.5) lift += Math.sin(((since - 1.0) / 0.5) * Math.PI) * 0.05;
          placePiece(piece, angle, lift);
          if (i === 0 && since > 1.0 && since < 1.5) {
            const lunge = Math.sin(((since - 1.0) / 0.5) * Math.PI) * 0.12;
            piece.group.position.x -= Math.cos(angle) * lunge;
            piece.group.position.z -= Math.sin(angle) * lunge;
          }
          if (i === 1) piece.group.scale.setScalar(since > 1.3 && since < 2.2 ? 0.3 + Math.abs(Math.sin(since * 30)) * 0.5 : 1);
        });
        if (since >= 2.4) pieces.forEach((piece) => { piece.angle = piece.to; piece.group.scale.setScalar(1); });
        return since < 2.4;
      };

      // The astromech in the north-west corner: white and blue, a silver dome that looks about.
      const droid = new THREE.Group();
      const white = mat("#e8eaee", 0.4, { metalness: 0.15 });
      const blue = mat("#2a5bd7", 0.4, { metalness: 0.15 });
      const silver = metal("#c4cad4", 0.28);
      const body = new THREE.Mesh(new THREE.CylinderGeometry(0.2, 0.2, 0.48, 28), white);
      body.position.y = 0.43;
      body.castShadow = true;
      droid.add(body);
      for (const [y, w, h] of [[0.5, 0.14, 0.14], [0.33, 0.1, 0.07]] as const) {
        const panel = box(w, h, 0.03, blue, false);
        panel.position.set(0, y, 0.19);
        droid.add(panel);
      }
      const vent = box(0.16, 0.025, 0.03, silver, false);
      vent.position.set(0, 0.24, 0.19);
      droid.add(vent);
      const dome = new THREE.Group();
      dome.position.y = 0.67;
      const cap = new THREE.Mesh(new THREE.SphereGeometry(0.2, 28, 12, 0, Math.PI * 2, 0, Math.PI / 2), silver);
      cap.castShadow = true;
      dome.add(cap);
      for (const a of [-0.9, 0.9, Math.PI]) {
        const tile = box(0.06, 0.05, 0.02, blue, false);
        tile.position.set(Math.sin(a) * 0.185, 0.06, Math.cos(a) * 0.185);
        tile.rotation.y = a;
        dome.add(tile);
      }
      const eye = new THREE.Mesh(new THREE.SphereGeometry(0.03, 12, 10), mat("#111216", 0.2, { metalness: 0.5 }));
      eye.position.set(0, 0.1, 0.165);
      const eyeLight = new THREE.Mesh(new THREE.SphereGeometry(0.012, 8, 6), new THREE.MeshBasicMaterial({ color: "#ff3a2a", toneMapped: false }));
      eyeLight.position.set(0.07, 0.07, 0.175);
      const projector = new THREE.Mesh(new THREE.CylinderGeometry(0.016, 0.016, 0.03, 10), silver);
      projector.rotation.x = Math.PI / 2;
      projector.position.set(-0.07, 0.12, 0.17);
      dome.add(eye, eyeLight, projector);
      droid.add(dome);
      for (const side of [-1, 1]) {
        const leg = box(0.06, 0.5, 0.1, white);
        leg.position.set(side * 0.235, 0.32, 0);
        leg.rotation.x = 0.12;
        const shoulder = new THREE.Mesh(new THREE.CylinderGeometry(0.055, 0.055, 0.04, 16), blue);
        shoulder.rotation.z = Math.PI / 2;
        shoulder.position.set(side * 0.22, 0.56, 0);
        const foot = box(0.1, 0.06, 0.2, silver);
        foot.position.set(side * 0.235, 0.03, 0.03);
        droid.add(leg, shoulder, foot);
      }
      const middleLeg = box(0.07, 0.16, 0.07, white);
      middleLeg.position.set(0, 0.11, 0);
      const middleFoot = box(0.1, 0.05, 0.14, silver);
      middleFoot.position.set(0, 0.025, 0);
      droid.add(middleLeg, middleFoot);
      droid.position.set(-4.5, 0, -3.0);
      droid.rotation.y = Math.atan2(4.5, 3.0);
      root.add(tag(droid, "droid"));
      let blink = 0;
      animated.push((t, dt) => {
        if (!playing.has("droid")) dome.rotation.y = Math.sin(t * 0.35) * 0.7 + Math.sin(t * 0.9) * 0.15;
        blink = Math.max(0, blink - dt);
        if (blink === 0 && Math.random() < dt * 0.5) blink = 0.15;
        eyeLight.material.color.set(blink > 0 ? "#3a8aff" : "#ff3a2a");
      });
      // Poked: the dome spins round, the body rocks on its legs, the light flickers.
      things.droid = (since) => {
        const k = Math.min(1, since / 1.8);
        dome.rotation.y = k * Math.PI * 2 * (k < 1 ? 1 : 0);
        droid.rotation.z = Math.sin(since * 16) * 0.07 * (1 - k);
        droid.position.y = Math.abs(Math.sin(since * 8)) * 0.02 * (1 - k);
        eyeLight.material.color.set(Math.sin(since * 40) > 0 ? "#ff3a2a" : "#ffffff");
        if (k >= 1) { droid.rotation.z = 0; droid.position.y = 0; }
        return k < 1;
      };

      // Two sabers mounted on the west wall: they light when touched, hum a while and go out.
      const plaque = box(0.04, 0.5, 1.0, metal("#1c1f25", 0.5));
      plaque.position.set(-ROOM_HALF_X + 0.03, 1.75, -1.3);
      root.add(plaque);
      const sabers = new THREE.Group();
      const blades = ([["#39a7ff", 1.86], ["#ff2b2b", 1.62]] as const).map(([colour, y], i) => {
        const hilt = new THREE.Group();
        const grip = new THREE.Mesh(new THREE.CylinderGeometry(0.018, 0.018, 0.25, 12), silver);
        grip.rotation.x = Math.PI / 2;
        hilt.add(grip);
        for (let r = 0; r < 4; r++) {
          const ridge = new THREE.Mesh(new THREE.TorusGeometry(0.019, 0.004, 6, 12), mat("#111216", 0.6));
          ridge.position.z = -0.08 + r * 0.03;
          hilt.add(ridge);
        }
        const emitter = new THREE.Mesh(new THREE.CylinderGeometry(0.025, 0.02, 0.05, 12), silver);
        emitter.rotation.x = Math.PI / 2;
        emitter.position.z = 0.15;
        hilt.add(emitter);
        const blade = new THREE.Group();
        blade.position.z = 0.17;
        const core = new THREE.Mesh(new THREE.CylinderGeometry(0.011, 0.011, 1, 10).translate(0, 0.5, 0), new THREE.MeshBasicMaterial({ color: "#ffffff", toneMapped: false }));
        const aura = new THREE.Mesh(new THREE.CylinderGeometry(0.032, 0.032, 1, 12).translate(0, 0.5, 0), new THREE.MeshBasicMaterial({ color: colour, transparent: true, opacity: 0.55, blending: THREE.AdditiveBlending, depthWrite: false, toneMapped: false }));
        blade.add(core, aura);
        blade.rotation.x = Math.PI / 2;
        blade.scale.set(1, 0.001, 1);
        blade.visible = false;
        hilt.add(blade);
        // Hilts lie along the wall, one above the other, the red one pointing the other way.
        hilt.position.set(-ROOM_HALF_X + 0.08, y, -1.3 + (i ? 0.38 : -0.38));
        hilt.rotation.y = i ? Math.PI : 0;
        sabers.add(hilt);
        const light = addLight(colour, 0, 3, new THREE.Vector3(-ROOM_HALF_X + 0.4, y, -1.3));
        return { blade, aura, light, delay: i * 0.25 };
      });
      root.add(tag(sabers, "saber"));
      things.saber = (since) => {
        for (const { blade, aura, light, delay } of blades) {
          const s = since - delay;
          const out = s < 0 ? 0 : s < 0.18 ? s / 0.18 : s < 2.5 ? 1 : s < 2.9 ? 1 - (s - 2.5) / 0.4 : 0;
          blade.visible = out > 0.001;
          blade.scale.y = Math.max(0.001, out * 0.85);
          aura.material.opacity = 0.5 + Math.sin(since * 60 + delay * 10) * 0.08;
          light.intensity = out * 1.6;
        }
        return since < 3.2;
      };

      // Cargo stacked in the corner behind the droid.
      const cargo = canvasTexture(128, 128, (ctx) => {
        ctx.fillStyle = "#6a707b"; ctx.fillRect(0, 0, 128, 128);
        ctx.fillStyle = "#4a4f58"; ctx.fillRect(0, 0, 128, 10); ctx.fillRect(0, 118, 128, 10);
        for (let x = -20; x < 140; x += 18) { ctx.fillStyle = "#e8c21c"; ctx.beginPath(); ctx.moveTo(x, 118); ctx.lineTo(x + 9, 118); ctx.lineTo(x + 19, 108); ctx.lineTo(x + 10, 108); ctx.fill(); }
        ctx.fillStyle = "#1a1c20"; ctx.fillRect(0, 106, 128, 2);
        ctx.fillStyle = "rgba(20,20,24,0.8)"; ctx.font = "bold 18px 'Share Tech Mono', monospace"; ctx.textAlign = "center";
        ctx.fillText("CARGO 7-B", 64, 52);
        ctx.font = "bold 11px 'Share Tech Mono', monospace"; ctx.fillText("HYPERDRIVE PARTS", 64, 72);
      });
      const crateMaterial = mat("#ffffff", 0.5, { map: cargo, metalness: 0.4 });
      for (const [x, y, z, ry, s] of [[-5.3, 0, -3.95, 0.05, 0.7], [-4.55, 0, -4.05, -0.12, 0.55], [-5.25, 0.7, -3.95, 0.2, 0.5]] as const) {
        const crate = box(s, s, s, crateMaterial);
        crate.position.set(x, y + s / 2, z);
        crate.rotation.y = ry;
        root.add(crate);
      }

      // A console against the north wall: a slanted desk of screens and buttons that blink.
      const desk = box(1.4, 0.8, 0.45, metal("#3a3e47"));
      desk.position.set(4.6, 0.4, -ROOM_HALF_Z + 0.25);
      const slope = new THREE.Mesh(new THREE.PlaneGeometry(1.36, 0.42), new THREE.MeshBasicMaterial({ toneMapped: false, map: canvasTexture(272, 84, (ctx) => {
        ctx.fillStyle = "#14171d"; ctx.fillRect(0, 0, 272, 84);
        for (const [x, w] of [[10, 70], [96, 80], [192, 70]]) {
          ctx.fillStyle = "#06223a"; ctx.fillRect(x, 10, w, 44);
          ctx.strokeStyle = "#39a7ff"; ctx.lineWidth = 1.5;
          ctx.beginPath();
          for (let k = 0; k <= w; k += 4) ctx.lineTo(x + k, 32 + Math.sin(k * 0.21 + x) * 12);
          ctx.stroke();
        }
        ctx.fillStyle = "#ffe81f"; ctx.font = "9px 'Share Tech Mono', monospace"; ctx.fillText("NAV  ·  SHIELDS  ·  COMMS", 60, 72);
      }) }));
      slope.rotation.x = -Math.PI / 2 + 0.6;
      slope.position.set(4.6, 0.86, -ROOM_HALF_Z + 0.3);
      slope.userData.console = true;
      root.add(desk, slope);
      const buttons = Array.from({ length: 10 }, (_, i) => {
        const button = box(0.05, 0.02, 0.04, new THREE.MeshBasicMaterial({ color: ["#ff3b30", "#39ff6a", "#ffe81f", "#39a7ff"][i % 4], toneMapped: false }), false);
        button.position.set(4.0 + i * 0.13, 0.81, -ROOM_HALF_Z + 0.42);
        button.userData.button = true;
        root.add(button);
        return button;
      });
      animated.push((t) => {
        buttons.forEach((button, i) => { button.visible = Math.sin(t * (1.3 + i * 0.37) + i * 2.1) > -0.4; });
      });
    }

  }
  for (const [parent, from] of [[root, themedFrom.root], [ceiling, themedFrom.ceiling]] as const) {
    for (const child of parent.children.slice(from)) {
      const at = fromOldLounge(child.position.x, child.position.z);
      const dx = at.x - child.position.x;
      const dz = at.z - child.position.z;
      if (Math.abs(dx) < 1e-4 && Math.abs(dz) < 1e-4) continue;
      // A holder carries it over, so whatever moves it later (in the old room's terms) still works.
      const holder = new THREE.Group();
      holder.position.set(dx, 0, dz);
      parent.remove(child);
      holder.add(child);
      parent.add(holder);
    }
  }
  for (const heart of hearts.slice(themedFrom.hearts)) {
    const at = fromOldLounge(heart.x, heart.z);
    heart.set(at.x, heart.y, at.z);
  }

  // The room's daylight and sky glow, dimmed when the curtains are drawn.
  const [hemi, daylight, daylightTarget] = roomAmbience(theme) as [THREE.HemisphereLight, THREE.DirectionalLight, THREE.Object3D];
  root.add(hemi, daylight, daylightTarget);
  const daylightBase = daylight.intensity;
  onSwitch("curtains", (k) => { daylight.intensity = daylightBase * (1 - 0.8 * k); });

  // Soft contact shadows where the furniture meets the floor.
  const contacts: Contact[] = [
    [0, -0.7, 3.0, 1.15, 0, false], [-2.9, -2.97, 2.2, 1.1, Math.PI / 2, false], [0, -2.7, 1.45, 0.8, 0, false],
    [ROOM_HALF_X - 0.38, windowZ, 0.95, 2.6, 0, false], [0, hearthZ + 0.85, 3.1, 0.6, 0, false],
    [-ROOM_HALF_X + 0.22, -4.7, 0.55, 1.7, 0, false], [-ROOM_HALF_X + 0.22, -0.9, 0.55, 1.7, 0, false],
    [-7.15, -0.25, 0.75, 0.75, 0, true], [-1.75, -0.05, 0.5, 0.5, 0, true], [-7.35, 1.35, 0.5, 0.5, 0, true],
    [LOUNGE_BAR.x, LOUNGE_BAR.z, 3.0, 0.95, 0, false], [-6.1, 5.7, 4.0, 0.8, 0, false], [-7.7, 4.4, 0.8, 2.2, 0, false],
    [LOUNGE_RECORDS.x, 5.72, 2.9, 0.75, 0, false],
  ];
  for (const id of ["arm-e", "read-1"]) { const seat = seatById(id)!; contacts.push([seat.x, seat.z, 1.1, 1.1, -seat.facing, false]); }
  for (const id of ["bean-1", "bean-2"]) { const seat = seatById(id)!; contacts.push([seat.x, seat.z, 1.2, 1.2, 0, true]); }
  for (const id of ["cushion-1", "cushion-2"]) { const seat = seatById(id)!; contacts.push([seat.x, seat.z, 0.85, 0.85, 0.3, false]); }
  const nookPouf = seatById("nook-2")!;
  contacts.push([nookPouf.x, nookPouf.z, 0.9, 0.9, 0, true]);
  for (const circle of CIRCLES) {
    contacts.push([circle.x, circle.z, 0.95, 0.95, 0, true]);
    for (const i of CIRCLE_PILLOWS) { const seat = seatById(`${circle.id}-${i}`)!; contacts.push([seat.x, seat.z, 0.8, 0.8, 0, true]); }
  }
  const dark = theme === "vampire" || theme === "matrix" || theme === "cyberpunk" || theme === "zombie" || theme === "galaxy";
  root.add(contactShadows(contacts, 0.011, dark ? 0.6 : 0.5));

  // Dust turning in the light: before the fire, in the window's light and under the lamps.
  const motes = moteField([
    { min: [-1.2, 0.3, -5.5], max: [1.2, 1.8, -3.9], count: 60 },
    { min: [4.4, 0.4, -0.2], max: [7.7, 2.4, 2.8], count: 80 },
    { min: [-2.3, 0.8, -0.6], max: [-1.2, 2.0, 0.5], count: 28 },
    { min: [-7.8, 0.6, 0.6], max: [-6.6, 2.0, 1.8], count: 24 },
    { min: [-6.6, 1.2, 2.3], max: [-3.8, 2.4, 3.4], count: 24 },
  ], look.motes, 13);
  motes.material.uniforms.uOpacity.value = 0.4;
  root.add(motes.points);

  const roomThings = kit.api({
    label: (id) => {
      const on = kit.wanted(id);
      switch (id) {
        case "lamp-couch": case "lamp-reading": return on ? "Switch off the lamp" : "Switch on the lamp";
        case "pendant": return on ? "Switch off the ceiling light" : "Switch on the ceiling light";
        case "fairy": return on ? "Switch off the fairy lights" : "Switch on the fairy lights";
        case "fire": return theme === "cyberpunk" ? (on ? "Switch off the holo-fire" : "Switch on the holo-fire")
          : theme === "galaxy" ? (on ? "Shut off the plasma fire" : "Light the plasma fire") : on ? "Put the fire out" : "Light the fire";
        case "curtains": return theme === "galaxy" ? (on ? "Open the blast shield" : "Close the blast shield") : on ? "Open the curtains" : "Draw the curtains";
        case "cat": return "Pet the cat";
        case "shark": return "Squeeze Blåhaj";
        case "guitar": return "Strum the guitar";
        case "popcorn": return "Grab some popcorn";
        case "globe": return "Spin the globe";
        case "clock": return "Ring the clock";
        case "skull": return "Poke the skull";
        case "arcade": return "Play a round";
        case "crt": return "Hack the mainframe";
        case "mug": return "Take a sip";
        case "creeper": return "Poke the creeper";
        case "computer": return "Nudge your contacts";
        case "lava": return "Stir the lava lamp";
        case "boards": return "Check the boards";
        case "holochess": return "Play holochess";
        case "droid": return "Poke the droid";
        case "saber": return "Light the sabers";
        case "fridge": return "Open the fridge";
        case "coffee": return "Make a coffee";
        case "record": return "Put a record on";
        default: return null;
      }
    },
    sounds: {
      cat: playPurr, shark: playSqueak, guitar: playStrum, popcorn: () => playPops(), globe: playWhirr, clock: playChime,
      skull: playBoo, arcade: playArcade, crt: playData, mug: playSip, creeper: playHiss, computer: playNudge, lava: playBloop, boards: playGroan,
      holochess: playHoloChess, droid: playBeeps, saber: playSaber, fridge: playFridge, coffee: playCoffee, record: playRecord,
    },
    switched: (id, on) => {
      if (id === "fire") {
        if (on) { playIgnite(); sparks = 1; } else playDouse();
      } else if (id === "curtains") playCurtains();
      else playSwitch(on);
    },
    played: (thing) => {
      if (thing === "cat") for (const at of hearts) kit.floatUp("heart", at, 3);
      if (thing === "guitar") { const at = fromOldLounge(5.5, -0.9); kit.floatUp("note", new THREE.Vector3(at.x, 1.0, at.z), 3, look.fairy[0]); }
      if (thing === "droid") { const at = fromOldLounge(-4.5, -3.0); kit.floatUp("note", new THREE.Vector3(at.x, 0.95, at.z), 3, "#7fc8ff"); }
    },
  });

  let codeNext = 0;
  let spaceNext = 0;
  const update = (t: number, dt: number) => {
    kit.update(t, dt);
    for (const { mesh, phase } of flickers) {
      mesh.scale.y = 0.85 + Math.sin(t * 9 + phase) * 0.14 + Math.sin(t * 23 + phase * 2) * 0.07;
      mesh.scale.x = 0.92 + Math.sin(t * 7 + phase) * 0.08;
    }
    for (const entry of lights) {
      const on = entry.switch ? level(entry.switch) : 1;
      entry.light.intensity = on * entry.base * (1 + (Math.sin(t * 11 + entry.phase) * 0.6 + Math.sin(t * 27 + entry.phase) * 0.4) * entry.amount);
    }
    if (t > codeNext) {
      codeNext = t + 0.08;
      code?.step();
      windowCode?.step();
    }
    if (windowSpace && t > spaceNext) {
      spaceNext = t + 1 / 30;
      windowSpace.step(t);
    }
    for (const step of animated) step(t, dt);
    motes.update(t);
  };

  // Everything settled: show the switches as they start, then bake what never moves into a few meshes.
  kit.settle();
  mergeStatics(root, [ceiling]);

  const stopProps = addProps(root, theme, addGlow);
  const background = new THREE.Color(look.background);
  return {
    root,
    ceiling,
    screenMaterial,
    idleScreen,
    things: roomThings,
    background,
    fog: realView ? new THREE.Fog(look.fog, 26, 120) : new THREE.Fog(look.fog, 16, 34),
    exposure: look.exposure,
    update,
    dispose: () => {
      stopProps();
      outside?.dispose();
      glow.dispose();
      kit.dispose();
    },
  };
}

/** Ambient light for the room: low, so lamps and fire do the work. */
export function roomAmbience(theme: RoomTheme): THREE.Object3D[] {
  const look = LOOKS[theme];
  const hemi = new THREE.HemisphereLight(look.hemi[0], look.hemi[1], look.hemi[2]);
  // Soft moon/daylight through the window.
  const night = (theme !== "cozy" && theme !== "minecraft" && theme !== "y2k") || isNight();
  const daylight = new THREE.DirectionalLight(night ? (theme === "cyberpunk" ? "#ff7ad1" : theme === "matrix" || theme === "zombie" ? "#3dff8a" : "#8fa0ff") : "#fff1d6", night ? 0.35 : 1.1);
  daylight.position.set(ROOM_HALF_X + 4, 3.5, LOUNGE_WINDOW_Z);
  daylight.target.position.set(0, 0, LOUNGE_WINDOW_Z - 1.6);
  daylight.castShadow = true;
  daylight.shadow.mapSize.set(1024, 1024);
  daylight.shadow.bias = 0.0005;
  daylight.shadow.normalBias = 0.02;
  daylight.shadow.radius = 1;
  Object.assign(daylight.shadow.camera, { left: -9, right: 9, top: 7.5, bottom: -7.5, far: 24 });
  return [hemi, daylight, daylight.target];
}
