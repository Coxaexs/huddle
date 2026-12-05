"use client";

import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { Hoffy } from "./hoffy";
import type { FunCopy } from "./landing-copy";
import type { HoffyCostume, HoffyFace, HoffyPose } from "@/lib/hoffy-svg";

/**
 * The toys on hoffle.online's landing page: the hero's sticker playground and
 * the "tonight's menu" demos. They only pretend: nothing here talks to a
 * server. Everything they show is something the real app does (see the copy).
 *
 * Motion: every timer checks prefers-reduced-motion and the CSS in
 * landing-styles.ts stops the loops, so a visitor who asked for less motion
 * gets still pictures that still respond to clicks.
 */

function useReducedMotion(): boolean {
  const [reduced, setReduced] = useState(false);
  useEffect(() => {
    const query = window.matchMedia("(prefers-reduced-motion: reduce)");
    const read = () => setReduced(query.matches);
    read();
    query.addEventListener?.("change", read);
    return () => query.removeEventListener?.("change", read);
  }, []);
  return reduced;
}

/** Calls `tick` every `ms` while the element is on screen and motion is allowed. */
function useTicker(ms: number, tick: () => void, enabled = true) {
  const ref = useRef<HTMLDivElement>(null);
  const reduced = useReducedMotion();
  const tickRef = useRef(tick);
  tickRef.current = tick;
  useEffect(() => {
    if (reduced || !enabled) return;
    const element = ref.current;
    let timer: number | undefined;
    const start = () => {
      if (timer === undefined) timer = window.setInterval(() => tickRef.current(), ms);
    };
    const stop = () => {
      if (timer !== undefined) window.clearInterval(timer);
      timer = undefined;
    };
    if (!element || !("IntersectionObserver" in window)) {
      start();
      return stop;
    }
    const observer = new IntersectionObserver(([entry]) => (entry.isIntersecting ? start() : stop()));
    observer.observe(element);
    return () => {
      observer.disconnect();
      stop();
    };
  }, [ms, reduced, enabled]);
  return ref;
}

const FRIENDS = [
  { name: "Mira", initial: "M", color: "#b9a6f7" },
  { name: "Kai", initial: "K", color: "#7fd6c2" },
  { name: "Sam", initial: "S", color: "#ffb36b" },
  { name: "Lou", initial: "L", color: "#ff8fb1" },
];

function Avatar({ friend, speaking = false, size = 36 }: { friend: (typeof FRIENDS)[number]; speaking?: boolean; size?: number }) {
  return (
    <span
      className={`fx-avatar${speaking ? " is-speaking" : ""}`}
      style={{ width: size, height: size, background: friend.color, fontSize: size * 0.42 }}
      aria-hidden
    >
      {friend.initial}
    </span>
  );
}

/* ─── Dice ────────────────────────────────────────────────────────────── */

const roll = (sides: number) => 1 + Math.floor(Math.random() * sides);

/** Rolls with a short tumble; returns the face showing and whether it's mid-roll. */
function useDie(sides: number, onLanded?: (value: number) => void) {
  const [value, setValue] = useState(sides);
  const [rolling, setRolling] = useState(false);
  const reduced = useReducedMotion();
  const timers = useRef<number[]>([]);
  useEffect(() => () => timers.current.forEach((t) => window.clearTimeout(t)), []);
  function go() {
    if (rolling) return;
    const final = roll(sides);
    if (reduced) {
      setValue(final);
      onLanded?.(final);
      return;
    }
    setRolling(true);
    const steps = 9;
    for (let i = 0; i < steps; i++) {
      timers.current.push(window.setTimeout(() => setValue(roll(sides)), i * 55));
    }
    timers.current.push(
      window.setTimeout(() => {
        setValue(final);
        setRolling(false);
        onLanded?.(final);
      }, steps * 55 + 40),
    );
  }
  return { value, rolling, go };
}

/** A burst of confetti for a natural 20. Pure CSS; each bit flies its own way. */
function Confetti({ burst }: { burst: number }) {
  if (!burst) return null;
  const colors = ["#ffd84d", "#ff5d8f", "#6a4ddb", "#3ccf9e", "#4cb8ff", "#ffae42"];
  return (
    <span key={burst} className="fx-confetti" aria-hidden>
      {Array.from({ length: 18 }, (_, i) => {
        const angle = (i / 18) * Math.PI * 2;
        const distance = 70 + (i % 3) * 26;
        return (
          <i
            key={i}
            style={
              {
                background: colors[i % colors.length],
                "--dx": `${Math.cos(angle) * distance}px`,
                "--dy": `${Math.sin(angle) * distance - 30}px`,
                "--r": `${(i * 47) % 360}deg`,
              } as CSSProperties
            }
          />
        );
      })}
    </span>
  );
}

/* ─── Hero playground ─────────────────────────────────────────────────── */

type Offset = { x: number; y: number };

/**
 * A sticker you can drag around the playground. A press that doesn't move
 * still counts as a click, so the d20 rolls and links work.
 */
function Sticker({
  id,
  className,
  style,
  offsets,
  setOffset,
  children,
  label,
  onDragAt,
  onDropAt,
}: {
  id: string;
  className: string;
  style?: CSSProperties;
  offsets: Record<string, Offset>;
  setOffset: (id: string, offset: Offset) => void;
  children: ReactNode;
  label?: string;
  /** Where the pointer is while this sticker is being dragged. */
  onDragAt?: (id: string, x: number, y: number) => void;
  /** Let go at x, y (page pixels). */
  onDropAt?: (id: string, x: number, y: number) => void;
}) {
  const drag = useRef<{ startX: number; startY: number; from: Offset; moved: boolean; pointer: number } | null>(null);
  const [lifted, setLifted] = useState(false);
  const offset = offsets[id] ?? { x: 0, y: 0 };

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    drag.current = { startX: event.clientX, startY: event.clientY, from: offset, moved: false, pointer: event.pointerId };
  };
  const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || d.pointer !== event.pointerId) return;
    const dx = event.clientX - d.startX;
    const dy = event.clientY - d.startY;
    if (!d.moved && Math.hypot(dx, dy) < 5) return;
    if (!d.moved) {
      d.moved = true;
      setLifted(true);
      event.currentTarget.setPointerCapture(event.pointerId);
    }
    setOffset(id, { x: d.from.x + dx, y: d.from.y + dy });
    onDragAt?.(id, event.clientX, event.clientY);
  };
  const end = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (drag.current?.moved) onDropAt?.(id, event.clientX, event.clientY);
    setLifted(false);
    // Keep `moved` until the click that follows a drag has been swallowed.
    window.setTimeout(() => (drag.current = null), 0);
  };
  const onClickCapture = (event: ReactMouseEvent) => {
    if (drag.current?.moved) {
      event.preventDefault();
      event.stopPropagation();
    }
  };

  return (
    <div
      className={`fx-sticker ${className}${lifted ? " is-lifted" : ""}`}
      style={{ ...style, translate: `${offset.x}px ${offset.y}px` }}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={end}
      onPointerCancel={end}
      onClickCapture={onClickCapture}
      aria-label={label}
      role={label ? "group" : undefined}
    >
      {children}
    </div>
  );
}

function Bars({ count = 5 }: { count?: number }) {
  return (
    <span className="fx-bars" aria-hidden>
      {Array.from({ length: count }, (_, i) => (
        <i key={i} style={{ animationDelay: `${(i * 137) % 600}ms` }} />
      ))}
    </span>
  );
}

/** The stickers Hoffy can be fed, and how Hoffy looks after each. */
type FeedId = "voice" | "music" | "die" | "price" | "hd" | "e2ee";
const REACTIONS: Record<FeedId, { face: HoffyFace; pose: HoffyPose; costume?: HoffyCostume; dance?: boolean }> = {
  voice: { face: "talk", pose: "wave", costume: "headset" },
  music: { face: "laugh", pose: "cheer", costume: "party", dance: true },
  die: { face: "excited", pose: "cheer" },
  price: { face: "love", pose: "cheer" },
  hd: { face: "surprised", pose: "shrug" },
  e2ee: { face: "wink", pose: "point" },
};

export function HeroPlayground({ copy }: { copy: FunCopy }) {
  const [offsets, setOffsets] = useState<Record<string, Offset>>({});
  const setOffset = (id: string, offset: Offset) => setOffsets((all) => ({ ...all, [id]: offset }));
  const [speaker, setSpeaker] = useState(0);
  const ref = useTicker(1100, () => setSpeaker((s) => (s + 1 + Math.floor(Math.random() * 2)) % FRIENDS.length));

  const [burst, setBurst] = useState(0);
  const die = useDie(20, (value) => value === 20 && setBurst((b) => b + 1));

  const [line, setLine] = useState(-1);
  const [hop, setHop] = useState(0);
  // What Hoffy is doing because a sticker landed on them, if anything.
  const [reaction, setReaction] = useState<{ id: FeedId; text: string; n: number } | null>(null);
  const [hungry, setHungry] = useState(false);
  const hoffyRef = useRef<HTMLButtonElement>(null);
  const pokeHoffy = () => {
    setReaction(null);
    setLine((l) => (l + 1) % copy.hoffyLines.length);
    setHop((h) => h + 1);
  };

  const overHoffy = (x: number, y: number) => {
    const box = hoffyRef.current?.getBoundingClientRect();
    if (!box) return false;
    const pad = box.width * 0.12;
    return x > box.left + pad && x < box.right - pad && y > box.top + pad && y < box.bottom - pad;
  };
  const onDragAt = (id: string, x: number, y: number) => setHungry(id !== "hoffy" && overHoffy(x, y));
  const onDropAt = (id: string, x: number, y: number) => {
    setHungry(false);
    if (id === "hoffy" || !overHoffy(x, y)) return;
    const feed = id as FeedId;
    let text = copy.reactions[feed];
    if (feed === "die") {
      const n = 1 + Math.floor(Math.random() * 20);
      text = n === 20 ? copy.reactions.nat20 : n === 1 ? copy.reactions.nat1 : text.replace("{n}", String(n));
      if (n === 20) setBurst((b) => b + 1);
    }
    setReaction((r) => ({ id: feed, text, n: (r?.n ?? 0) + 1 }));
    setLine(-1);
    setHop((h) => h + 1);
    // The sticker springs back home (CSS animates the translate).
    setOffset(id, { x: 0, y: 0 });
  };
  const look = reaction ? REACTIONS[reaction.id] : null;
  const dragProps = { offsets, setOffset, onDragAt, onDropAt };

  return (
    <div ref={ref} className="fx-playground">
      <div className="fx-playground-glow" aria-hidden />

      <Sticker id="voice" className="fx-st-voice" {...dragProps}>
        <div className="fx-card fx-mini">
          <p className="fx-mini-head">
            <span className="fx-live-dot" aria-hidden /> 🔊 {copy.stickers.lounge}
          </p>
          <div className="mt-2 flex items-center gap-1.5">
            {FRIENDS.map((friend, i) => (
              <Avatar key={friend.name} friend={friend} speaking={i === speaker} size={34} />
            ))}
          </div>
          <p className="fx-mini-foot">{copy.stickers.inCall}</p>
        </div>
      </Sticker>

      <Sticker id="music" className="fx-st-music" {...dragProps}>
        <div className="fx-card fx-mini fx-mini-dark">
          <p className="fx-mini-kicker">♪ {copy.stickers.nowPlaying}</p>
          <div className="mt-1.5 flex items-center gap-3">
            <span className="fx-vinyl" aria-hidden />
            <div className="min-w-0">
              <p className="truncate font-bold">{copy.stickers.song}</p>
              <p className="truncate text-[12px] opacity-70">{copy.stickers.songBy}</p>
            </div>
            <Bars />
          </div>
        </div>
      </Sticker>

      <Sticker id="hoffy" className={`fx-st-hoffy${hungry ? " is-hungry" : ""}`} {...dragProps}>
        <button ref={hoffyRef} type="button" className="fx-hoffy-button" onClick={pokeHoffy} aria-label={copy.hoffyLabel}>
          <span key={hop} className={hop ? (look?.dance ? "fx-dance" : "fx-hop") : undefined}>
            <Hoffy
              size="100%"
              motion="boot"
              id="hoffy-hero"
              face={hungry ? "surprised" : look ? look.face : line === -1 ? "happy" : line % 2 ? "laugh" : "excited"}
              pose={look ? look.pose : line === -1 ? "wave" : "cheer"}
              costume={look?.costume}
            />
          </span>
        </button>
        {hungry ? (
          <p className="fx-speech" role="status">{copy.reactions.hover}</p>
        ) : reaction ? (
          <p key={`r${reaction.n}`} className="fx-speech" role="status">{reaction.text}</p>
        ) : (
          line >= 0 && (
            <p key={line} className="fx-speech" role="status">
              {copy.hoffyLines[line]}
            </p>
          )
        )}
      </Sticker>

      <Sticker id="die" className="fx-st-die" {...dragProps}>
        <button type="button" className="fx-d20-button" onClick={die.go} aria-label={`d20: ${die.value}. ${copy.stickers.roll}`}>
          <span className={`fx-d20${die.rolling ? " is-rolling" : ""}${!die.rolling && die.value === 20 ? " is-crit" : ""}`}>
            <span>{die.value}</span>
          </span>
          <span className="fx-d20-label">
            {!die.rolling && die.value === 20 && burst ? copy.stickers.nat20 : !die.rolling && die.value === 1 ? copy.stickers.nat1 : copy.stickers.roll}
          </span>
          <Confetti burst={burst} />
        </button>
      </Sticker>

      <Sticker id="price" className="fx-st-price" {...dragProps}>
        <div className="fx-price">
          <span className="fx-price-hole" aria-hidden />
          <b>{copy.stickers.price}</b>
          <span>{copy.stickers.priceSmall}</span>
        </div>
      </Sticker>

      <Sticker id="hd" className="fx-st-hd" {...dragProps}>
        <span className="fx-stamp fx-stamp-mint">📺 {copy.stickers.hd}</span>
      </Sticker>

      <Sticker id="e2ee" className="fx-st-e2ee" {...dragProps}>
        <span className="fx-stamp fx-stamp-berry">🔒 {copy.stickers.e2ee}</span>
      </Sticker>

      <span className="fx-drag-hint" aria-hidden>
        ↖ {copy.stickers.drag}
      </span>
    </div>
  );
}

/* ─── Tonight's menu ──────────────────────────────────────────────────── */

type MenuTab = "voice" | "music" | "dice" | "party";

export interface MenuPlate {
  id: MenuTab;
  emoji: string;
  /** The real feature list for this plate, from the copy (plain strings). */
  points: string[];
}

function VoiceToy({ copy }: { copy: FunCopy["menu"]["voice"] }) {
  const [quiet, setQuiet] = useState(true);
  const [speaker, setSpeaker] = useState(1);
  const ref = useTicker(950, () => setSpeaker(Math.floor(Math.random() * FRIENDS.length)));
  return (
    <div ref={ref} className="fx-toy fx-toy-voice">
      <div className="fx-toy-bar">
        <span>🔊 {copy.room}</span>
        <span className="fx-pill fx-pill-live">● LIVE</span>
      </div>
      <div className="fx-screen">
        <div className="fx-screen-game" aria-hidden>
          <span className="fx-screen-sun" />
          <span className="fx-screen-hill" />
          <span className="fx-screen-hill fx-screen-hill-2" />
        </div>
        <p className="fx-screen-label">{copy.share}</p>
      </div>
      <div className="fx-seats">
        {FRIENDS.map((friend, i) => (
          <div key={friend.name} className="fx-seat">
            <Avatar friend={friend} speaking={i === speaker} size={44} />
            <span>{friend.name}</span>
            {!quiet && (
              <span className="fx-noise" aria-hidden style={{ animationDelay: `${i * 160}ms` }}>
                {copy.noises[i % copy.noises.length]}
              </span>
            )}
          </div>
        ))}
      </div>
      <button type="button" role="switch" aria-checked={quiet} onClick={() => setQuiet((q) => !q)} className="fx-switch">
        <span className="fx-switch-track" aria-hidden>
          <span className="fx-switch-knob" />
        </span>
        <span>
          <b>{copy.noise}</b> · {quiet ? copy.noiseOn : copy.noiseOff}
        </span>
      </button>
    </div>
  );
}

function MusicToy({ copy }: { copy: FunCopy["menu"]["music"] }) {
  const words = copy.lyrics.map((line) => line.split(" "));
  const total = words.reduce((n, line) => n + line.length, 0);
  const [queue, setQueue] = useState(copy.queue);
  const [word, setWord] = useState(0);
  const ref = useTicker(420, () => setWord((w) => (w + 1) % (total + 4)));
  let counted = 0;
  const skip = () => {
    setQueue((q) => [...q.slice(1), q[0]]);
    setWord(0);
  };
  return (
    <div ref={ref} className="fx-toy fx-toy-music">
      <div className="fx-np">
        <span className="fx-vinyl fx-vinyl-big" aria-hidden />
        <div className="min-w-0 flex-1">
          <p className="truncate text-lg font-bold">{queue[0].song}</p>
          <p className="text-[13px] opacity-70">
            {copy.addedBy} {queue[0].by}
          </p>
          <div className="fx-progress" aria-hidden>
            <i style={{ width: `${Math.min(100, (word / total) * 100)}%` }} />
          </div>
        </div>
        <button type="button" onClick={skip} className="fx-key fx-key-sm">
          {copy.skip} ⏭
        </button>
      </div>
      <div className="fx-lyrics" aria-hidden>
        {words.map((line, li) => (
          <p key={li}>
            {line.map((w, wi) => {
              const index = counted++;
              return (
                <span key={wi} className={index < word ? "is-sung" : index === word ? "is-now" : undefined}>
                  {w}{" "}
                </span>
              );
            })}
          </p>
        ))}
      </div>
      <div className="fx-queue">
        <p className="fx-queue-head">{copy.upNext}</p>
        <ol>
          {queue.slice(1).map((item) => (
            <li key={item.song}>
              <span>{item.song}</span>
              <span className="opacity-60">
                {copy.addedBy} {item.by}
              </span>
            </li>
          ))}
        </ol>
      </div>
    </div>
  );
}

const DICE = [4, 6, 8, 10, 12, 20];

function DiceToy({ copy }: { copy: FunCopy["menu"]["dice"] }) {
  const [sides, setSides] = useState(20);
  const [history, setHistory] = useState<{ sides: number; value: number; who: string }[]>([
    { sides: 20, value: 14, who: "Mira" },
    { sides: 6, value: 3, who: "Kai" },
  ]);
  const [burst, setBurst] = useState(0);
  const die = useDie(sides, (value) => {
    setHistory((h) => [{ sides, value, who: copy.you }, ...h].slice(0, 6));
    if (sides === 20 && value === 20) setBurst((b) => b + 1);
  });
  const last = history[0];
  const crit = !die.rolling && last?.who === copy.you && last.sides === 20 && last.value === 20;
  const fumble = !die.rolling && last?.who === copy.you && last.sides === 20 && last.value === 1;
  return (
    <div className="fx-toy fx-toy-dice">
      <div className="fx-dice-picker" role="group" aria-label={copy.title}>
        {DICE.map((d) => (
          <button key={d} type="button" aria-pressed={d === sides} onClick={() => setSides(d)} className="fx-chip">
            d{d}
          </button>
        ))}
      </div>
      <div className="fx-dice-stage">
        <span className={`fx-die fx-die-${sides}${die.rolling ? " is-rolling" : ""}${crit ? " is-crit" : ""}`} aria-live="polite">
          <span>{die.value}</span>
        </span>
        <Confetti burst={burst} />
        <button type="button" onClick={die.go} className="fx-key">
          🎲 {copy.roll} d{sides}
        </button>
        <p className="fx-dice-note" role="status">
          {crit ? copy.nat20 : fumble ? copy.nat1 : " "}
        </p>
      </div>
      <div className="fx-dice-log">
        <p className="fx-queue-head">{copy.history}</p>
        <ul>
          {history.map((h, i) => (
            <li key={`${history.length}-${i}`}>
              <b>{h.who}</b> d{h.sides} → <span className={h.sides === 20 && (h.value === 20 || h.value === 1) ? "is-hot" : undefined}>{h.value}</span>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}

/**
 * The toy soundboard: six tiny synth sounds made on the spot with Web Audio,
 * so there are no files to fetch and nothing plays until someone presses.
 */
function playPad(index: number) {
  const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctx) return;
  const ctx = new Ctx();
  const out = ctx.createGain();
  out.gain.value = 0.18;
  out.connect(ctx.destination);
  const t = ctx.currentTime;
  const tone = (type: OscillatorType, freq: number, start: number, length: number, slideTo?: number, level = 1) => {
    const osc = ctx.createOscillator();
    const env = ctx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, t + start);
    if (slideTo) osc.frequency.exponentialRampToValueAtTime(slideTo, t + start + length);
    env.gain.setValueAtTime(0.0001, t + start);
    env.gain.exponentialRampToValueAtTime(level, t + start + 0.01);
    env.gain.exponentialRampToValueAtTime(0.0001, t + start + length);
    osc.connect(env).connect(out);
    osc.start(t + start);
    osc.stop(t + start + length + 0.05);
  };
  const noise = (start: number, length: number, level = 0.6) => {
    const buffer = ctx.createBuffer(1, Math.floor(ctx.sampleRate * length), ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < data.length; i++) data[i] = (Math.random() * 2 - 1) * (1 - i / data.length) ** 2;
    const src = ctx.createBufferSource();
    const filter = ctx.createBiquadFilter();
    const env = ctx.createGain();
    filter.type = "highpass";
    filter.frequency.value = 6000;
    env.gain.value = level;
    src.buffer = buffer;
    src.connect(filter).connect(env).connect(out);
    src.start(t + start);
  };
  let end = 1;
  switch (index) {
    case 0: // ding
      tone("sine", 1320, 0, 1.1);
      tone("sine", 2640, 0, 0.5, undefined, 0.25);
      break;
    case 1: // boing
      tone("sine", 160, 0, 0.5, 620);
      tone("sine", 620, 0.18, 0.35, 220, 0.6);
      break;
    case 2: // ba-dum-tss
      tone("sine", 150, 0, 0.18, 70);
      tone("sine", 110, 0.2, 0.22, 55);
      noise(0.42, 0.7);
      end = 1.3;
      break;
    case 3: // womp womp
      tone("sawtooth", 233, 0, 0.45, 220, 0.5);
      tone("sawtooth", 207, 0.5, 0.9, 165, 0.5);
      end = 1.6;
      break;
    case 4: // ta-da
      [523, 659, 784, 1047].forEach((f, i) => tone("triangle", f, i * 0.09, i === 3 ? 0.9 : 0.25));
      end = 1.4;
      break;
    default: // honk
      tone("square", 392, 0, 0.35, undefined, 0.35);
      tone("square", 494, 0, 0.35, undefined, 0.25);
      tone("square", 392, 0.42, 0.5, undefined, 0.35);
      tone("square", 494, 0.42, 0.5, undefined, 0.25);
      end = 1.1;
  }
  window.setTimeout(() => void ctx.close(), (end + 0.3) * 1000);
}

const PAD_COLORS = ["fx-pad-butter", "fx-pad-mint", "fx-pad-violet", "fx-pad-sky", "fx-pad-berry", "fx-pad-syrup"];
const PAD_EMOJI = ["🔔", "🦘", "🥁", "🎺", "🎉", "📯"];

function PartyToy({ copy }: { copy: FunCopy["menu"]["party"] }) {
  const [pressed, setPressed] = useState<number | null>(null);
  return (
    <div className="fx-toy fx-toy-party">
      <p className="text-[15px] leading-relaxed opacity-80">{copy.body}</p>
      <div className="fx-pads" role="group" aria-label={copy.padsLabel}>
        {copy.pads.map((pad, i) => (
          <button
            key={pad}
            type="button"
            className={`fx-pad ${PAD_COLORS[i]}${pressed === i ? " is-hit" : ""}`}
            onClick={() => {
              playPad(i);
              setPressed(i);
              window.setTimeout(() => setPressed((p) => (p === i ? null : p)), 260);
            }}
          >
            <span aria-hidden className="text-2xl">{PAD_EMOJI[i]}</span>
            <span>{pad}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

/** Tabs across the top, a toy on one side and the real feature list on the other. */
export function TonightMenu({ copy, plates, extra }: { copy: FunCopy["menu"]; plates: MenuPlate[]; extra?: Partial<Record<MenuTab, ReactNode>> }) {
  const [tab, setTab] = useState<MenuTab>("voice");
  const plate = plates.find((p) => p.id === tab) ?? plates[0];
  const labelFor = (id: MenuTab) => copy[id].label;
  const titleFor = (id: MenuTab) => copy[id].title;

  const onKey = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const i = plates.findIndex((p) => p.id === tab);
    const next = event.key === "ArrowRight" ? i + 1 : event.key === "ArrowLeft" ? i - 1 : null;
    if (next === null) return;
    event.preventDefault();
    const id = plates[(next + plates.length) % plates.length].id;
    setTab(id);
    document.getElementById(`fx-tab-${id}`)?.focus();
  };

  return (
    <div className="fx-menu">
      <div className="fx-tabs" role="tablist" aria-label={copy.title} onKeyDown={onKey}>
        {plates.map((p) => (
          <button
            key={p.id}
            id={`fx-tab-${p.id}`}
            type="button"
            role="tab"
            aria-selected={p.id === tab}
            aria-controls={`fx-panel-${p.id}`}
            tabIndex={p.id === tab ? 0 : -1}
            onClick={() => setTab(p.id)}
            className="fx-tab"
          >
            <span aria-hidden>{p.emoji}</span> {labelFor(p.id)}
          </button>
        ))}
      </div>
      {plates.map((p) => (
        <div
          key={p.id}
          id={`fx-panel-${p.id}`}
          role="tabpanel"
          aria-labelledby={`fx-tab-${p.id}`}
          hidden={p.id !== plate.id}
          className="fx-plate"
        >
          <div className="fx-plate-copy">
            <p className="fx-plate-price">
              <span>{titleFor(p.id)}</span>
              <span className="fx-dots" aria-hidden />
              <b>{copy.free}</b>
            </p>
            <ul className="fx-plate-points">
              {extra?.[p.id] && <li>{extra[p.id]}</li>}
              {p.points.map((point) => (
                <li key={point}>{point}</li>
              ))}
            </ul>
          </div>
          <div className="fx-plate-toy">
            <span className="fx-try" aria-hidden>
              {copy.tryIt} ↓
            </span>
            {p.id === plate.id &&
              (p.id === "voice" ? (
                <VoiceToy copy={copy.voice} />
              ) : p.id === "music" ? (
                <MusicToy copy={copy.music} />
              ) : p.id === "dice" ? (
                <DiceToy copy={copy.dice} />
              ) : (
                <PartyToy copy={copy.party} />
              ))}
          </div>
        </div>
      ))}
    </div>
  );
}
