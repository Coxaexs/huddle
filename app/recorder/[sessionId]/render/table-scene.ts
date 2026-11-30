/**
 * The "table" shot of a rendered session: the battle map laid on a wooden
 * table in 3D, the tokens standing on it as card miniatures on bases, the
 * players' portraits around the rim (lit while they speak), and the camera
 * drifting slowly round. Everything is a function of the recording time, so a
 * frame looks the same however often it is drawn.
 */
import * as THREE from "three";
import type { MapToken } from "@/lib/battlemap";
import type { RecordingState, VoiceParticipant } from "@/lib/protocol";
import type { ReplayState } from "@/lib/recording-timeline";
import { tNow } from "@/app/lib/i18n-context";

export interface TableScene {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  board: THREE.Mesh;
  boardKey: string;
  tokens: THREE.Group;
  tokensKey: string;
  seats: THREE.Group;
  seatsKey: string;
  textures: Map<string, THREE.Texture>;
  dispose: () => void;
}

const TABLE_RADIUS = 7.2;
const BOARD_SIZE = 9.6;

function texture(scene: TableScene, image: HTMLImageElement | undefined): THREE.Texture | null {
  if (!image || !image.complete || !image.naturalWidth) return null;
  let tex = scene.textures.get(image.src);
  if (!tex) {
    tex = new THREE.Texture(image);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.needsUpdate = true;
    scene.textures.set(image.src, tex);
  }
  return tex;
}

function woodTexture(): THREE.Texture {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 512;
  const g = canvas.getContext("2d")!;
  g.fillStyle = "#5a3820";
  g.fillRect(0, 0, 512, 512);
  for (let i = 0; i < 140; i += 1) {
    g.strokeStyle = `rgba(${30 + (i % 7) * 6},${18 + (i % 5) * 4},10,${0.18 + (i % 3) * 0.06})`;
    g.lineWidth = 1 + (i % 4);
    g.beginPath();
    const y = (i * 37) % 512;
    g.moveTo(0, y);
    g.bezierCurveTo(170, y + ((i * 13) % 20) - 10, 340, y - ((i * 7) % 18) + 9, 512, y + ((i * 11) % 16) - 8);
    g.stroke();
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(3, 3);
  return tex;
}

/** A round picture with a coloured rim, for a token or a seat. */
function badgeTexture(image: HTMLImageElement | undefined, label: string, color: string, lit: boolean): THREE.Texture {
  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 320;
  const g = canvas.getContext("2d")!;
  g.fillStyle = "rgba(0,0,0,0)";
  g.fillRect(0, 0, 256, 320);
  g.save();
  g.beginPath();
  g.arc(128, 128, 112, 0, Math.PI * 2);
  g.closePath();
  g.fillStyle = "#221a26";
  g.fill();
  g.clip();
  if (image?.complete && image.naturalWidth) {
    const s = Math.max(224 / image.naturalWidth, 224 / image.naturalHeight);
    g.drawImage(image, 128 - (image.naturalWidth * s) / 2, 128 - (image.naturalHeight * s) / 2, image.naturalWidth * s, image.naturalHeight * s);
  } else {
    g.fillStyle = color;
    g.fillRect(0, 0, 256, 256);
    g.fillStyle = "#fff";
    g.font = "800 110px system-ui";
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(label.slice(0, 1).toUpperCase(), 128, 132);
  }
  g.restore();
  g.lineWidth = lit ? 16 : 10;
  g.strokeStyle = lit ? "#ffd67c" : color;
  g.beginPath();
  g.arc(128, 128, 112, 0, Math.PI * 2);
  g.stroke();
  g.font = "700 34px system-ui";
  g.textAlign = "center";
  g.fillStyle = "rgba(10,8,14,.8)";
  const w = Math.min(250, g.measureText(label).width + 28);
  g.beginPath();
  g.roundRect(128 - w / 2, 262, w, 48, 14);
  g.fill();
  g.fillStyle = "#fff4df";
  g.fillText(label, 128, 298, 236);
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

export function createTableScene(width: number, height: number, _images: Map<string, HTMLImageElement>): TableScene {
  const canvas = document.createElement("canvas");
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, preserveDrawingBuffer: true });
  renderer.setPixelRatio(1);
  renderer.setSize(width, height, false);
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.setClearColor(0x120d14, 1);
  const scene = new THREE.Scene();
  scene.fog = new THREE.Fog(0x120d14, 18, 34);
  const camera = new THREE.PerspectiveCamera(42, width / height, 0.1, 100);
  scene.add(new THREE.HemisphereLight(0xffe6c4, 0x1a1020, 1.5));
  const lamp = new THREE.PointLight(0xffc48a, 260, 40, 1.6);
  lamp.position.set(0, 11, 0);
  scene.add(lamp);
  const rim = new THREE.DirectionalLight(0x8fa6ff, 0.6);
  rim.position.set(-8, 6, -10);
  scene.add(rim);

  const table = new THREE.Mesh(
    new THREE.CylinderGeometry(TABLE_RADIUS, TABLE_RADIUS * 0.96, 0.5, 72),
    new THREE.MeshStandardMaterial({ map: woodTexture(), roughness: 0.7 }),
  );
  table.position.y = -0.25;
  scene.add(table);
  const railMaterial = new THREE.MeshStandardMaterial({ color: 0x3b2414, roughness: 0.55 });
  const rail = new THREE.Mesh(new THREE.TorusGeometry(TABLE_RADIUS, 0.22, 16, 96), railMaterial);
  rail.rotation.x = Math.PI / 2;
  rail.position.y = 0.02;
  scene.add(rail);
  const floor = new THREE.Mesh(new THREE.CircleGeometry(40, 48), new THREE.MeshStandardMaterial({ color: 0x24181a, roughness: 1 }));
  floor.rotation.x = -Math.PI / 2;
  floor.position.y = -3;
  scene.add(floor);

  const board = new THREE.Mesh(
    new THREE.PlaneGeometry(BOARD_SIZE, BOARD_SIZE),
    new THREE.MeshStandardMaterial({ color: 0xd9c49a, roughness: 0.9 }),
  );
  board.rotation.x = -Math.PI / 2;
  board.position.y = 0.011;
  scene.add(board);

  const tokens = new THREE.Group();
  const seats = new THREE.Group();
  scene.add(tokens, seats);
  const result: TableScene = {
    renderer,
    scene,
    camera,
    board,
    boardKey: "",
    tokens,
    tokensKey: "",
    seats,
    seatsKey: "",
    textures: new Map(),
    dispose: () => {
      for (const tex of result.textures.values()) tex.dispose();
      renderer.dispose();
    },
  };
  return result;
}

function clearGroup(group: THREE.Group) {
  for (const child of [...group.children]) {
    group.remove(child);
    child.traverse((node) => {
      if (node instanceof THREE.Mesh || node instanceof THREE.Sprite) {
        const material = node.material as THREE.Material & { map?: THREE.Texture | null };
        material.map?.dispose();
        material.dispose();
        if (node instanceof THREE.Mesh) node.geometry.dispose();
      }
    });
  }
}

export function drawTableScene(
  table: TableScene,
  context: CanvasRenderingContext2D,
  show: RecordingState,
  people: VoiceParticipant[],
  state: ReplayState,
  speaking: Set<string>,
  focus: string | null,
  images: Map<string, HTMLImageElement>,
  t: number,
) {
  const map = state.map;
  const cols = map?.grid || 20;
  const rows = map?.rows || Math.round(cols * 0.7);
  const aspect = rows / cols;
  // The board: the map's picture, kept to its proportions within the table.
  const boardKey = `${map?.imageUrl || ""}:${cols}x${rows}`;
  if (boardKey !== table.boardKey) {
    table.boardKey = boardKey;
    const material = table.board.material as THREE.MeshStandardMaterial;
    const tex = texture(table, map?.imageUrl ? images.get(map.imageUrl) : undefined);
    material.map = tex;
    material.color.set(tex ? 0xffffff : 0xd9c49a);
    material.needsUpdate = true;
    table.board.scale.set(1, aspect, 1);
  }
  const boardW = BOARD_SIZE;
  const boardH = BOARD_SIZE * aspect;
  const cell = boardW / cols;
  const toWorld = (token: Pick<MapToken, "x" | "y">) => ({
    x: -boardW / 2 + (token.x - 0.5) * cell,
    z: -boardH / 2 + (token.y - 0.5) * cell,
  });

  const visible = (map?.tokens || []).filter((token) => !token.hidden);
  const tokensKey = JSON.stringify(visible.map((token) => [token.id, token.x, token.y, token.hp, token.label, token.avatarUrl, token.size]));
  if (tokensKey !== table.tokensKey) {
    table.tokensKey = tokensKey;
    clearGroup(table.tokens);
    for (const token of visible) {
      const at = toWorld(token);
      const size = Math.max(0.6, Math.min(3, token.size || 1)) * cell;
      const base = new THREE.Mesh(
        new THREE.CylinderGeometry(size * 0.42, size * 0.46, 0.12, 32),
        new THREE.MeshStandardMaterial({ color: new THREE.Color(token.color || "#b8a6ff"), roughness: 0.4, metalness: 0.2 }),
      );
      base.position.set(at.x, 0.07, at.z);
      const down = token.hp != null && token.hp <= 0;
      const badge = new THREE.Sprite(
        new THREE.SpriteMaterial({
          map: badgeTexture(token.avatarUrl ? images.get(token.avatarUrl) : undefined, token.label, token.color || "#b8a6ff", false),
          transparent: true,
          opacity: down ? 0.45 : 1,
        }),
      );
      const h = size * 1.5;
      badge.scale.set(h * 0.8, h, 1);
      badge.position.set(at.x, 0.12 + h / 2, at.z);
      table.tokens.add(base, badge);
      if (token.hp != null && token.maxHp) {
        const ratio = Math.max(0, Math.min(1, token.hp / token.maxHp));
        const bar = new THREE.Mesh(
          new THREE.PlaneGeometry(size * 0.9 * ratio || 0.001, 0.09),
          new THREE.MeshBasicMaterial({ color: ratio > 0.5 ? 0x5fd18a : ratio > 0.25 ? 0xf2c14e : 0xe5484d }),
        );
        bar.position.set(at.x - (size * 0.9 * (1 - ratio)) / 2, 0.12 + h + 0.1, at.z);
        table.tokens.add(bar);
      }
    }
  }

  // Seats: everyone in the room around the rim, the GM's place at the head.
  const seatsKey = JSON.stringify(people.map((p) => [p.id, p.displayName, speaking.has(p.connectionId), focus === p.id]));
  if (seatsKey !== table.seatsKey) {
    table.seatsKey = seatsKey;
    clearGroup(table.seats);
    people.forEach((person, index) => {
      const card = state.presentations.find((entry) => entry.userId === person.id);
      const url = card?.portraitUrl || card?.artworkUrl || person.avatarUrl || null;
      const lit = speaking.has(person.connectionId);
      const angle = Math.PI + (index / Math.max(1, people.length)) * Math.PI * 2;
      const r = TABLE_RADIUS + 0.9;
      const sprite = new THREE.Sprite(
        new THREE.SpriteMaterial({
          map: badgeTexture(url ? images.get(url) : undefined, card?.characterName || person.displayName, card?.accentColor || person.color || "#ffd67c", lit),
          transparent: true,
        }),
      );
      const s = lit ? 2.4 : 2;
      sprite.scale.set(s * 0.8, s, 1);
      sprite.position.set(Math.sin(angle) * r, 1.4, Math.cos(angle) * r);
      table.seats.add(sprite);
    });
  }

  // A slow drift round the table: a full turn in four minutes, leaning in a
  // little while someone speaks.
  const angle = (t / 240_000) * Math.PI * 2;
  const lean = speaking.size ? 0.92 : 1;
  const distance = 15.5 * lean;
  table.camera.position.set(Math.sin(angle) * distance, 9.5 * lean, Math.cos(angle) * distance);
  table.camera.lookAt(0, 0, 0);
  table.renderer.render(table.scene, table.camera);

  const { width, height } = context.canvas;
  context.drawImage(table.renderer.domElement, 0, 0, width, height);
  // The episode's title over the 3D, as on the other shots.
  const grad = context.createLinearGradient(0, 0, 0, 160);
  grad.addColorStop(0, "rgba(0,0,0,.55)");
  grad.addColorStop(1, "rgba(0,0,0,0)");
  context.fillStyle = grad;
  context.fillRect(0, 0, width, 160);
  context.fillStyle = "#f4eadc";
  context.font = "700 42px system-ui";
  context.fillText(show.title, 72, 78);
  const sub = [show.campaign, show.episodeNumber != null ? tNow("rec.video.episode", { n: show.episodeNumber }) : null].filter(Boolean).join(" · ");
  if (sub) {
    context.font = "500 22px system-ui";
    context.fillStyle = "#b8aebd";
    context.fillText(sub, 72, 114);
  }
}
