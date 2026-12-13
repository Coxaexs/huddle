/**
 * The look of hoffle.online's landing page: Hoffy's diner. Warm cream (or
 * late-night plum), syrup and butter accents, chunky keycap buttons that
 * press down, sticker cards with a hard bottom edge, and a waffle grid behind
 * the hero. Headlines are Fraunces turned all the way to soft and wonky.
 *
 * Only the landing page loads this (SiteShell className "lp-fun"), so /docs
 * and the other site pages keep their quieter look.
 */

/** Fraunces with its SOFT and WONK axes, heavier than the app's own copy loads. */
const FONT = "https://fonts.googleapis.com/css2?family=Fraunces:opsz,wght,SOFT,WONK@9..144,600..900,0..100,0..1&display=swap";

const WAFFLE_LIGHT =
  "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='56' height='56'%3E%3Crect x='5' y='5' width='46' height='46' rx='12' fill='%23f39b2f' fill-opacity='.09'/%3E%3C/svg%3E\")";
const WAFFLE_DARK =
  "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='56' height='56'%3E%3Crect x='5' y='5' width='46' height='46' rx='12' fill='%23b39dff' fill-opacity='.07'/%3E%3C/svg%3E\")";
const WAFFLE_ON_VIOLET =
  "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='56' height='56'%3E%3Crect x='5' y='5' width='46' height='46' rx='12' fill='%23ffffff' fill-opacity='.08'/%3E%3C/svg%3E\")";

const LIGHT = `
  --paper: #fffaf1;
  --paper-2: #fff2da;
  --card: #ffffff;
  --ink: #1f1533;
  --ink-2: #4b4063;
  --muted: #74698a;
  --line: #ecdcc0;
  --violet: #6a4ddb;
  --violet-tint: #f0ebff;
  --violet-fill: #6a4ddb;
  --violet-fill-hover: #5a3ecb;
  --slab: #1f1533;
  --edge: #1f1533;
  --syrup: #f39b2f;
  --butter: #ffd84d;
  --berry: #e8457a;
  --mint: #3ccf9e;
  --waffle: ${WAFFLE_LIGHT};
`;

const DARK = `
  --paper: #130f1f;
  --paper-2: #1a1430;
  --card: #221a3b;
  --ink: #f7f2ff;
  --ink-2: #d3c9ea;
  --muted: #a69cc4;
  --line: #3a2f5c;
  --violet: #b9a5ff;
  --violet-tint: #261d48;
  --violet-fill: #6a4ddb;
  --violet-fill-hover: #7d63ec;
  --slab: #0b0815;
  --edge: #07050d;
  --syrup: #ffae42;
  --butter: #ffd84d;
  --berry: #ff6f9a;
  --mint: #3ccf9e;
  --waffle: ${WAFFLE_DARK};
`;

export const LANDING_FUN_CSS = `
@import url("${FONT}");

.lp-root.lp-fun {${LIGHT}}
html[data-lp-theme="dark"] .lp-root.lp-fun {${DARK}}
@media (prefers-color-scheme: dark) { html:not([data-lp-theme]) .lp-root.lp-fun {${DARK}} }
html[data-lp-theme="light"] body:has(.lp-fun) { background: #fffaf1; }
html[data-lp-theme="dark"] body:has(.lp-fun) { background: #130f1f; }

.lp-fun .fx-display, .lp-fun .lp-display {
  font-family: Fraunces, Georgia, serif;
  font-weight: 850;
  font-variation-settings: "SOFT" 100, "WONK" 1, "opsz" 144;
  letter-spacing: -0.03em;
}
.lp-fun .fx-h1 { font-size: clamp(42px, 5.5vw, 78px); line-height: .98; }
.lp-fun .fx-h2 { font-size: clamp(34px, 4.6vw, 60px); line-height: 1; }
.lp-fun .fx-h3 { font-size: clamp(24px, 2.6vw, 32px); line-height: 1.08; }

/* ── Waffle grid ─────────────────────────────────────────────────────── */
.fx-waffle { position: relative; isolation: isolate; }
.fx-waffle::before {
  content: ""; position: absolute; inset: 0; z-index: -1; pointer-events: none;
  background-image: var(--waffle); background-position: center top;
  -webkit-mask-image: radial-gradient(120% 90% at 70% 30%, #000 30%, transparent 80%);
          mask-image: radial-gradient(120% 90% at 70% 30%, #000 30%, transparent 80%);
}

/* ── Syrup underline ─────────────────────────────────────────────────── */
.fx-syrup { position: relative; display: inline-block; white-space: nowrap; z-index: 0; }
.fx-syrup > svg { position: absolute; left: -2%; width: 104%; bottom: -.1em; height: .42em; z-index: -1; overflow: visible; }
.fx-syrup > svg path { fill: none; stroke: var(--syrup); stroke-width: 14; stroke-linecap: round; stroke-dasharray: 340; stroke-dashoffset: 340; animation: fx-pour 1s .35s cubic-bezier(.3,.7,.2,1) forwards; }
.fx-drip { position: absolute; top: calc(100% - .02em); width: .1em; min-width: 6px; height: .34em; border-radius: 0 0 99px 99px; background: var(--syrup); transform-origin: top; transform: scaleY(0); animation: fx-drip 2.6s 1.2s ease-in-out infinite; z-index: -1; }
.fx-drip::after { content: ""; position: absolute; left: 50%; bottom: -.07em; width: .16em; min-width: 9px; aspect-ratio: 1; translate: -50% 0; border-radius: 50% 50% 50% 50% / 60% 60% 40% 40%; background: var(--syrup); }
.fx-drip-1 { left: 24%; }
.fx-drip-2 { left: 71%; height: .22em; animation-delay: 1.6s; animation-duration: 3.4s; }
@keyframes fx-pour { to { stroke-dashoffset: 0; } }
@keyframes fx-drip { 0% { transform: scaleY(0); } 30%, 70% { transform: scaleY(1); } 85% { transform: scaleY(1.12); } 100% { transform: scaleY(1); } }

/* ── Buttons that press down ─────────────────────────────────────────── */
.fx-key {
  display: inline-flex; align-items: center; justify-content: center; gap: .5em;
  height: 52px; padding: 0 22px; border-radius: 14px; border: 2px solid var(--edge);
  background: var(--violet-fill); color: #fff; font-weight: 800; font-size: 16px; white-space: nowrap;
  box-shadow: 0 5px 0 var(--edge); transition: transform .08s ease, box-shadow .08s ease, background .15s;
  cursor: pointer; user-select: none;
}
.fx-key:hover { transform: translateY(-1px); box-shadow: 0 6px 0 var(--edge); background: var(--violet-fill-hover); }
.fx-key:active { transform: translateY(4px); box-shadow: 0 1px 0 var(--edge); }
.fx-key-ghost { background: var(--card); color: var(--ink); }
.fx-key-ghost:hover { background: var(--paper-2); }
.fx-key-butter { background: var(--butter); color: #1f1533; }
.fx-key-butter:hover { background: #ffe27a; }
.fx-key-sm { height: 38px; padding: 0 14px; font-size: 14px; border-radius: 11px; box-shadow: 0 3px 0 var(--edge); }
.fx-key-sm:hover { box-shadow: 0 4px 0 var(--edge); }
.fx-key-sm:active { transform: translateY(3px); box-shadow: 0 0 0 var(--edge); }
/* The site's own download button keeps its markup; this dresses it as a key. */
.fx-hero-actions > a, .fx-hero-actions > button { height: 52px; border-radius: 14px; border: 2px solid var(--edge) !important; box-shadow: 0 5px 0 var(--edge); font-weight: 800; transition: transform .08s, box-shadow .08s; }
.fx-hero-actions > a:active, .fx-hero-actions > button:active { transform: translateY(4px); box-shadow: 0 1px 0 var(--edge); }

/* ── Stickers, cards, tags ───────────────────────────────────────────── */
.fx-card { background: var(--card); border: 2px solid var(--edge); border-radius: 20px; box-shadow: 0 5px 0 var(--edge); }
.fx-tag {
  display: inline-flex; align-items: center; gap: 6px; padding: 5px 12px; border-radius: 999px;
  background: var(--butter); color: #1f1533; border: 2px solid var(--edge); box-shadow: 0 3px 0 var(--edge);
  font-weight: 800; font-size: 13px; letter-spacing: .04em; text-transform: lowercase; rotate: -2deg;
}
.fx-tag-mint { background: var(--mint); }
.fx-tag .fx-live-dot { background: #fff; border: 2px solid #1f1533; width: 11px; height: 11px; }
.fx-tag-berry { background: #ff9dbd; }
.fx-tag-violet { background: #cbbcff; }
.fx-stamp {
  display: inline-flex; align-items: center; gap: 6px; padding: 8px 14px; border-radius: 999px; white-space: nowrap;
  border: 2px solid var(--edge); box-shadow: 0 4px 0 var(--edge); font-weight: 800; font-size: 14px; color: #1f1533;
}
.fx-stamp-mint { background: var(--mint); }
.fx-stamp-berry { background: #ff9dbd; }

/* ── Hero playground ─────────────────────────────────────────────────── */
.fx-playground { position: relative; height: 540px; max-width: 600px; margin-inline: auto; width: 100%; }
.fx-playground-glow { position: absolute; inset: 14% 12%; border-radius: 50%; background: radial-gradient(closest-side, color-mix(in srgb, var(--syrup) 30%, transparent), transparent); filter: blur(10px); }
.fx-sticker { position: absolute; cursor: grab; touch-action: none; user-select: none; -webkit-user-select: none; transition: scale .15s ease, filter .15s ease, translate .5s cubic-bezier(.3,1.5,.5,1); z-index: 1; }
.fx-sticker > * { animation: fx-float 7s ease-in-out infinite; }
.fx-sticker.is-lifted { cursor: grabbing; scale: 1.06; z-index: 10; filter: drop-shadow(0 18px 18px rgba(31,21,51,.25)); transition: scale .15s ease, filter .15s ease; }
.fx-st-hoffy.is-hungry { scale: 1.1; filter: drop-shadow(0 0 22px color-mix(in srgb, var(--syrup) 70%, transparent)); }
.fx-dance { animation: fx-dance .9s ease-in-out 2; transform-origin: 50% 90%; }
@keyframes fx-dance { 0%, 100% { rotate: 0deg; translate: 0 0; } 25% { rotate: -9deg; translate: -6px -10px; } 50% { rotate: 0deg; translate: 0 0; } 75% { rotate: 9deg; translate: 6px -10px; } }
.fx-sticker.is-lifted > * { animation-play-state: paused; }
.fx-st-voice { left: 0; top: 3%; transform: rotate(-4deg); }
.fx-st-voice > * { animation-delay: -1s; }
.fx-st-music { right: 0; top: 0; transform: rotate(3deg); }
.fx-st-music > * { animation-delay: -3s; }
.fx-st-hoffy { left: 50%; top: 52%; width: 230px; height: 230px; margin: -115px 0 0 -115px; z-index: 2; }
.fx-st-hoffy > * { animation: none; }
.fx-st-die { left: 7%; bottom: 0; transform: rotate(-3deg); }
.fx-st-die > * { animation-delay: -2s; }
.fx-st-price { right: 3%; bottom: 5%; transform: rotate(7deg); }
.fx-st-price > * { animation-delay: -5s; }
.fx-st-hd { right: -2%; top: 37%; transform: rotate(-7deg); }
.fx-st-hd > * { animation-delay: -4s; }
.fx-st-e2ee { left: -1%; top: 46%; transform: rotate(5deg); }
.fx-st-e2ee > * { animation-delay: -6s; }
.fx-drag-hint { position: absolute; left: 40%; top: 20%; font-family: Fraunces, Georgia, serif; font-style: italic; font-weight: 600; font-size: 15px; color: var(--muted); rotate: -8deg; pointer-events: none; }
@keyframes fx-float { 0%, 100% { translate: 0 0; } 50% { translate: 0 -7px; } }

.fx-mini { width: 216px; padding: 12px 14px; font-size: 14px; color: var(--ink); }
.fx-mini-head { display: flex; align-items: center; gap: 6px; font-weight: 800; }
.fx-mini-foot { margin-top: 8px; font-size: 12px; color: var(--muted); font-weight: 600; }
.fx-mini-dark { background: #1f1533; color: #fff; width: 240px; }
.fx-mini-kicker { font-size: 11px; font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: var(--butter); }
.fx-live-dot { width: 9px; height: 9px; border-radius: 50%; background: var(--mint); box-shadow: 0 0 0 0 rgba(60,207,158,.6); animation: fx-ping 1.6s infinite; }
@keyframes fx-ping { 70% { box-shadow: 0 0 0 7px rgba(60,207,158,0); } 100% { box-shadow: 0 0 0 0 rgba(60,207,158,0); } }

.fx-avatar { display: inline-grid; place-items: center; border-radius: 999px; font-weight: 800; color: #1f1533; border: 2px solid var(--edge); flex: none; transition: box-shadow .2s; }
.fx-avatar.is-speaking { box-shadow: 0 0 0 2px var(--card), 0 0 0 5px var(--mint); }
.fx-mini-dark .fx-avatar.is-speaking, .fx-toy-music .fx-avatar.is-speaking { box-shadow: 0 0 0 2px #1f1533, 0 0 0 5px var(--mint); }

.fx-vinyl { width: 40px; height: 40px; border-radius: 50%; flex: none; background: radial-gradient(circle, var(--syrup) 0 18%, #1f1533 19% 22%, #3a2d5a 23% 30%, #120c20 31% 40%, #2e2449 41% 48%, #120c20 49%); animation: fx-spin 3s linear infinite; box-shadow: 0 0 0 2px rgba(255,255,255,.15); }
.fx-vinyl-big { width: 72px; height: 72px; }
@keyframes fx-spin { to { rotate: 360deg; } }
.fx-bars { display: inline-flex; align-items: flex-end; gap: 3px; height: 22px; margin-left: auto; }
.fx-bars i { width: 4px; height: 100%; border-radius: 2px; background: var(--butter); transform-origin: bottom; animation: fx-eq .9s ease-in-out infinite alternate; }
@keyframes fx-eq { from { transform: scaleY(.25); } to { transform: scaleY(1); } }

.fx-hoffy-button { display: block; width: 100%; height: 100%; cursor: pointer; border-radius: 40%; }
.fx-hoffy-button > span { display: block; width: 100%; height: 100%; }
.fx-hop { animation: fx-hop .55s cubic-bezier(.3,.6,.4,1); }
@keyframes fx-hop { 0% { translate: 0 0; scale: 1 1; } 25% { translate: 0 -34px; scale: .96 1.05; } 55% { translate: 0 0; scale: 1.08 .92; } 75% { scale: .98 1.03; } 100% { scale: 1 1; } }
.fx-speech {
  position: absolute; left: 50%; bottom: 96%; translate: -50% 0; width: max-content; max-width: 230px; padding: 10px 14px; text-align: center;
  background: var(--card); color: var(--ink); border: 2px solid var(--edge); border-radius: 16px;
  box-shadow: 0 4px 0 var(--edge); font-weight: 700; font-size: 14px; line-height: 1.3; animation: fx-pop .28s cubic-bezier(.3,1.6,.5,1); pointer-events: none;
}
.fx-speech::after { content: ""; position: absolute; left: 50%; top: 100%; width: 14px; height: 14px; margin: -6px 0 0 -7px; background: var(--card); border: solid var(--edge); border-width: 0 2px 2px 0; rotate: 45deg; }
@keyframes fx-pop { from { scale: .4; opacity: 0; } to { scale: 1; opacity: 1; } }

.fx-d20-button { position: relative; display: flex; flex-direction: column; align-items: center; gap: 8px; cursor: pointer; }
.fx-d20 { display: grid; place-items: center; width: 96px; height: 106px; background: var(--violet-fill); color: #fff; clip-path: polygon(50% 0,93% 25%,93% 75%,50% 100%,7% 75%,7% 25%); font: 900 34px/1 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100; filter: drop-shadow(0 5px 0 var(--edge)); transition: background .2s; position: relative; }
.fx-d20::before { content: ""; position: absolute; inset: 0; background: linear-gradient(160deg, rgba(255,255,255,.25), transparent 45%); clip-path: polygon(50% 18%, 82% 70%, 18% 70%); }
.fx-d20.is-rolling { animation: fx-tumble .5s linear; }
.fx-d20.is-crit { background: var(--butter); color: #1f1533; }
.fx-d20-label { padding: 3px 10px; border-radius: 999px; background: var(--card); border: 2px solid var(--edge); font-size: 12px; font-weight: 800; color: var(--ink); }
@keyframes fx-tumble { 0% { rotate: 0deg; scale: 1; } 50% { rotate: 200deg; scale: .85; } 100% { rotate: 360deg; scale: 1; } }

.fx-confetti { position: absolute; left: 50%; top: 40%; width: 0; height: 0; pointer-events: none; z-index: 5; }
.fx-confetti i { position: absolute; width: 8px; height: 12px; border-radius: 2px; animation: fx-confetti .95s cubic-bezier(.15,.7,.3,1) forwards; }
@keyframes fx-confetti { from { transform: translate(0,0) rotate(0); opacity: 1; } to { transform: translate(var(--dx), calc(var(--dy) + 60px)) rotate(var(--r)); opacity: 0; } }

.fx-price { position: relative; display: flex; flex-direction: column; padding: 12px 18px 12px 34px; background: var(--butter); color: #1f1533; border: 2px solid var(--edge); border-radius: 10px 20px 20px 10px; box-shadow: 0 5px 0 var(--edge); }
.fx-price b { font: 900 46px/1 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100, "WONK" 1; }
.fx-price span { font-size: 11px; font-weight: 800; letter-spacing: .06em; text-transform: uppercase; }
.fx-price .fx-price-hole { position: absolute; left: 11px; top: 50%; width: 11px; height: 11px; margin-top: -5px; border-radius: 50%; background: var(--paper); border: 2px solid var(--edge); }

@media (max-width: 640px) {
  .fx-playground { height: 450px; }
  .fx-sticker { scale: .78; }
  .fx-sticker.is-lifted { scale: .84; }
  .fx-st-hoffy { width: 190px; height: 190px; margin: -95px 0 0 -95px; scale: 1; }
  .fx-st-voice { left: -6%; }
  .fx-st-music { right: -8%; }
  .fx-st-hd { right: -10%; }
  .fx-st-e2ee { left: -9%; }
  .fx-drag-hint { display: none; }
}

/* ── Ticker ──────────────────────────────────────────────────────────── */
.fx-tickers { position: relative; height: 128px; overflow: hidden; margin-block: 8px; }
.fx-ticker { position: absolute; left: -5%; width: 110%; top: 50%; overflow: hidden; border-block: 2px solid var(--edge); }
.fx-ticker-a { background: var(--violet-fill); color: #fff; rotate: -2.2deg; margin-top: -30px; z-index: 1; }
.fx-ticker-b { background: var(--butter); color: #1f1533; rotate: 1.8deg; margin-top: -24px; }
.fx-ticker-track { display: flex; width: max-content; animation: fx-marquee 60s linear infinite; }
.fx-ticker-b .fx-ticker-track { animation-direction: reverse; animation-duration: 75s; }
.fx-ticker ul { display: flex; align-items: center; flex: none; }
.fx-ticker li { display: flex; align-items: center; gap: 22px; padding: 11px 0 11px 22px; white-space: nowrap; font: 800 22px/1.2 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100, "WONK" 1; }
.fx-ticker li svg { flex: none; }
@keyframes fx-marquee { to { transform: translateX(-50%); } }

/* ── Tonight's menu ─────────────────────────────────────────────────── */
.fx-menu { background: var(--card); border: 2px solid var(--edge); border-radius: 28px; box-shadow: 0 8px 0 var(--edge); overflow: hidden; }
.fx-tabs { display: flex; flex-wrap: wrap; gap: 10px; padding: 16px; border-bottom: 2px dashed var(--line); background: var(--paper-2); }
.fx-tab { display: inline-flex; align-items: center; gap: 8px; height: 46px; padding: 0 18px; border-radius: 999px; border: 2px solid var(--edge); background: var(--card); color: var(--ink); font-weight: 800; font-size: 16px; cursor: pointer; transition: transform .1s, box-shadow .1s, background .15s; box-shadow: 0 3px 0 var(--edge); }
.fx-tab:hover { transform: translateY(-1px); }
.fx-tab[aria-selected="true"] { background: var(--ink); color: var(--paper); box-shadow: 0 3px 0 var(--syrup); }
.fx-plate { display: grid; gap: 32px; padding: 28px; }
@media (min-width: 1024px) { .fx-plate:not([hidden]) { grid-template-columns: 5fr 7fr; padding: 40px; gap: 48px; align-items: start; } }
.fx-plate-price { display: flex; align-items: last baseline; gap: 12px; font: 850 28px/1.1 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100, "WONK" 1; }
.fx-plate-price > span:first-child { flex: 0 1 auto; }
.fx-dots { flex: 1 1 24px; min-width: 24px; border-bottom: 3px dotted var(--muted); translate: 0 -6px; }
.fx-plate-price b { font-family: "Instrument Sans", system-ui, sans-serif; font-size: 13px; font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: #1f1533; background: var(--mint); padding: 3px 10px; border-radius: 999px; border: 2px solid var(--edge); }
.fx-plate-points { margin-top: 20px; display: grid; gap: 12px; }
.fx-plate-points li { position: relative; padding-left: 28px; font-size: 16px; line-height: 1.55; color: var(--ink-2); }
.fx-plate-points li::before { content: "✦"; position: absolute; left: 2px; top: 0; color: var(--syrup); font-size: 17px; }
.fx-plate-points a { color: var(--violet); font-weight: 700; text-decoration: underline; text-decoration-style: dotted; text-underline-offset: 3px; }
.fx-plate-toy { position: relative; }
.fx-try { position: absolute; top: -16px; right: 18px; z-index: 2; padding: 2px 10px; border-radius: 999px; background: #ff9dbd; color: #1f1533; border: 2px solid var(--edge); font-weight: 800; font-size: 13px; rotate: 4deg; }

.fx-toy { background: var(--paper-2); border: 2px solid var(--edge); border-radius: 22px; padding: 18px; min-height: 360px; display: flex; flex-direction: column; gap: 16px; color: var(--ink); }
.fx-toy-bar { display: flex; align-items: center; justify-content: space-between; font-weight: 800; }
.fx-pill { padding: 2px 9px; border-radius: 999px; font-size: 11px; font-weight: 800; letter-spacing: .06em; }
.fx-pill-live { background: #ff5d6c; color: #fff; }
.fx-screen { position: relative; aspect-ratio: 16 / 7; border-radius: 14px; overflow: hidden; border: 2px solid var(--edge); }
.fx-screen-game { position: absolute; inset: 0; background: linear-gradient(#7cc8ff, #c7ecff 70%); }
.fx-screen-sun { position: absolute; right: 16%; top: 16%; width: 15%; aspect-ratio: 1; border-radius: 50%; background: var(--butter); box-shadow: 0 0 30px var(--butter); }
.fx-screen-hill { position: absolute; left: -10%; bottom: -55%; width: 75%; aspect-ratio: 1.5; border-radius: 50%; background: #5bc97b; border: 2px solid #2d7a45; }
.fx-screen-hill-2 { left: 40%; bottom: -70%; width: 80%; background: #46b468; animation: fx-pan 9s ease-in-out infinite alternate; }
@keyframes fx-pan { to { translate: -12% 0; } }
.fx-screen-label { position: absolute; left: 10px; bottom: 10px; padding: 4px 10px; border-radius: 8px; background: rgba(15,10,30,.8); color: #fff; font-size: 12px; font-weight: 700; }
.fx-seats { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; }
.fx-seat { position: relative; display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 12px 4px 10px; border-radius: 14px; background: var(--card); border: 2px solid var(--line); font-size: 13px; font-weight: 700; }
.fx-noise { position: absolute; top: -12px; left: 50%; translate: -50% 0; white-space: nowrap; padding: 1px 8px; border-radius: 8px; background: #ff5d6c; color: #fff; font-size: 11px; font-weight: 800; font-style: italic; animation: fx-wiggle .35s ease-in-out infinite alternate; }
@keyframes fx-wiggle { from { rotate: -5deg; } to { rotate: 5deg; } }
.fx-switch { display: flex; align-items: center; gap: 12px; text-align: left; font-size: 14px; cursor: pointer; }
.fx-switch-track { position: relative; width: 50px; height: 28px; flex: none; border-radius: 999px; background: var(--muted); border: 2px solid var(--edge); transition: background .2s; }
.fx-switch-knob { position: absolute; left: 2px; top: 2px; width: 20px; height: 20px; border-radius: 50%; background: #fff; border: 2px solid var(--edge); transition: translate .2s cubic-bezier(.3,1.4,.5,1); }
.fx-switch[aria-checked="true"] .fx-switch-track { background: var(--mint); }
.fx-switch[aria-checked="true"] .fx-switch-knob { translate: 22px 0; }

.fx-toy-music { background: #1f1533; color: #fff; }
.fx-np { display: flex; align-items: center; gap: 16px; }
.fx-toy-music .fx-key-ghost { background: #2d2250; color: #fff; }
.fx-progress { margin-top: 10px; height: 6px; border-radius: 99px; background: rgba(255,255,255,.14); overflow: hidden; }
.fx-progress i { display: block; height: 100%; background: var(--butter); border-radius: inherit; transition: width .4s linear; }
.fx-lyrics { font: 850 clamp(20px, 2.3vw, 26px)/1.28 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100, "WONK" 1; }
.fx-lyrics span { color: rgba(255,255,255,.28); transition: color .2s; }
.fx-lyrics span.is-sung { color: #fff; }
.fx-lyrics span.is-now { color: var(--butter); }
.fx-queue-head { font-size: 11px; font-weight: 800; letter-spacing: .1em; text-transform: uppercase; opacity: .6; }
.fx-queue ol { margin-top: 6px; }
.fx-queue li { display: flex; justify-content: space-between; gap: 10px; padding: 7px 0; border-top: 1px dashed rgba(255,255,255,.16); font-size: 14px; }

.fx-dice-picker { display: flex; flex-wrap: wrap; gap: 8px; }
.fx-chip { height: 36px; padding: 0 12px; border-radius: 10px; border: 2px solid var(--edge); background: var(--card); color: var(--ink); font-weight: 800; font-size: 14px; cursor: pointer; box-shadow: 0 3px 0 var(--edge); transition: transform .08s, box-shadow .08s; }
.fx-chip:active { transform: translateY(3px); box-shadow: 0 0 0 var(--edge); }
.fx-chip[aria-pressed="true"] { background: var(--violet-fill); color: #fff; }
.fx-dice-stage { position: relative; display: flex; flex-direction: column; align-items: center; gap: 16px; padding: 8px 0; }
.fx-die { position: relative; display: grid; place-items: center; width: 118px; height: 118px; background: var(--violet-fill); color: #fff; font: 900 42px/1 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100; filter: drop-shadow(0 6px 0 var(--edge)); transition: background .2s, clip-path .25s; }
.fx-die-4 { clip-path: polygon(50% 0, 100% 100%, 0 100%); }
.fx-die-4 span { padding-top: 34%; font-size: 34px; }
.fx-die-6 { border-radius: 22px; width: 104px; height: 104px; }
.fx-die-8 { clip-path: polygon(50% 0, 100% 50%, 50% 100%, 0 50%); }
.fx-die-10 { clip-path: polygon(50% 0, 100% 42%, 50% 100%, 0 42%); }
.fx-die-12 { clip-path: polygon(50% 0, 100% 37%, 81% 100%, 19% 100%, 0 37%); }
.fx-die-12 span { padding-top: 12%; }
.fx-die-20 { clip-path: polygon(50% 0, 93% 25%, 93% 75%, 50% 100%, 7% 75%, 7% 25%); }
.fx-die.is-rolling { animation: fx-tumble .55s linear; }
.fx-die.is-crit { background: var(--butter); color: #1f1533; }
.fx-dice-note { min-height: 1.4em; font-weight: 800; color: var(--berry); text-align: center; }
.fx-dice-log ul { margin-top: 6px; display: flex; flex-wrap: wrap; gap: 6px; }
.fx-dice-log li { padding: 4px 10px; border-radius: 999px; background: var(--card); border: 2px solid var(--line); font-size: 13px; }
.fx-dice-log .is-hot { color: var(--berry); font-weight: 900; }
.fx-dice-log .fx-queue-head { color: var(--muted); opacity: 1; }

.fx-pads { display: grid; grid-template-columns: repeat(3, 1fr); gap: 14px; }
.fx-pad { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; aspect-ratio: 1 / .78; border-radius: 18px; border: 2px solid var(--edge); box-shadow: 0 6px 0 var(--edge); color: #1f1533; font-weight: 800; font-size: 15px; cursor: pointer; transition: transform .07s, box-shadow .07s, filter .15s; }
.fx-pad:hover { filter: brightness(1.05); }
.fx-pad:active, .fx-pad.is-hit { transform: translateY(5px); box-shadow: 0 1px 0 var(--edge); }
.fx-pad-butter { background: var(--butter); }
.fx-pad-mint { background: var(--mint); }
.fx-pad-violet { background: #cbbcff; }
.fx-pad-sky { background: #8fd3ff; }
.fx-pad-berry { background: #ff9dbd; }
.fx-pad-syrup { background: #ffb662; }

/* ── Rooms: polaroids ───────────────────────────────────────────────── */
.fx-polaroid { background: #fff; color: #1f1533; padding: 12px 12px 18px; border: 2px solid var(--edge); border-radius: 8px; box-shadow: 0 6px 0 var(--edge); transition: rotate .25s ease, scale .25s ease; }
.fx-polaroid:nth-child(4n+1) { rotate: -1.8deg; }
.fx-polaroid:nth-child(4n+2) { rotate: 1.4deg; }
.fx-polaroid:nth-child(4n+3) { rotate: 1.1deg; }
.fx-polaroid:nth-child(4n+4) { rotate: -1.3deg; }
.fx-polaroid:hover { rotate: 0deg; scale: 1.015; }
.fx-polaroid img { border-radius: 4px; border: 2px solid #1f1533; }
.fx-polaroid a { color: #6a4ddb; }

/* ── Sticky notes and the bill ──────────────────────────────────────── */
.fx-note { position: relative; padding: 26px 22px 22px; color: #1f1533; border: 2px solid var(--edge); box-shadow: 0 5px 0 var(--edge); border-radius: 4px 4px 18px 4px; }
.fx-note::before { content: ""; position: absolute; top: -12px; left: 50%; width: 76px; height: 22px; translate: -50% 0; rotate: -3deg; background: rgba(255,255,255,.55); border: 1px solid rgba(31,21,51,.15); }
.fx-note:nth-child(3n+1) { background: var(--butter); rotate: -1.5deg; }
.fx-note:nth-child(3n+2) { background: #a9ecd5; rotate: 1.2deg; }
.fx-note:nth-child(3n+3) { background: #ffc2d6; rotate: -.8deg; }
.fx-note-num { font: 900 40px/1 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100, "WONK" 1; }

.fx-receipt {
  position: relative; background: #fffdf6; color: #1f1533; padding: 28px 22px 26px; rotate: .8deg;
  font-family: "JetBrains Mono", ui-monospace, monospace; font-size: 13px;
  filter: drop-shadow(2px 0 0 var(--edge)) drop-shadow(-2px 0 0 var(--edge)) drop-shadow(0 -2px 0 var(--edge)) drop-shadow(0 6px 0 var(--edge));
}
.fx-receipt::after { content: ""; position: absolute; left: 0; right: 0; top: 100%; height: 12px; background: linear-gradient(135deg, #fffdf6 50%, transparent 50%) 0 0 / 16px 12px repeat-x, linear-gradient(225deg, #fffdf6 50%, transparent 50%) 0 0 / 16px 12px repeat-x; }
.fx-receipt-head { text-align: center; font-weight: 700; letter-spacing: .12em; }
.fx-receipt-sub { text-align: center; color: #6b6280; margin-top: 4px; }
.fx-receipt hr { border: 0; border-top: 2px dashed #cfc5b0; margin: 16px 0; }
.fx-receipt table { width: 100%; border-collapse: collapse; }
.fx-receipt th, .fx-receipt td { padding: 7px 6px; text-align: left; vertical-align: top; border-bottom: 1px dashed #e2d9c6; }
.fx-receipt thead th { font-weight: 700; border-bottom: 2px dashed #cfc5b0; }
.fx-receipt tbody th { font-weight: 700; }
.fx-receipt td.fx-hoffle-col, .fx-receipt th.fx-hoffle-col { background: #f2edff; }
.fx-receipt-total { display: flex; justify-content: space-between; align-items: baseline; font-weight: 700; font-size: 16px; }
.fx-receipt-total b { font: 900 34px/1 Fraunces, Georgia, serif; font-variation-settings: "SOFT" 100, "WONK" 1; color: #6a4ddb; }
.fx-receipt-thanks { text-align: center; margin-top: 14px; color: #6b6280; }

@media (max-width: 640px) { .fx-receipt { padding: 22px 12px 22px; font-size: 12px; rotate: 0deg; } .fx-receipt th, .fx-receipt td { padding: 6px 4px; } }

/* ── Little bits ─────────────────────────────────────────────────────── */
.fx-points-grid { display: grid; gap: 16px; }
@media (min-width: 640px) { .fx-points-grid { grid-template-columns: 1fr 1fr; } }
.fx-point { padding: 18px 20px; }
.fx-point dt { font-weight: 800; }
.fx-point dd { margin-top: 6px; font-size: 15px; line-height: 1.6; color: var(--ink-2); }
.fx-phone { rotate: 3deg; border-radius: 44px; border: 10px solid #1f1533; background: #1f1533; box-shadow: 0 8px 0 var(--edge), 0 30px 60px -30px rgba(31,21,51,.5); }
.fx-terminal { border: 2px solid #000; border-radius: 18px; box-shadow: 0 6px 0 #000; background: #0e0b16; overflow: hidden; }
.fx-terminal-bar { display: flex; align-items: center; gap: 7px; height: 42px; padding: 0 14px; border-bottom: 2px solid #000; background: #1d1630; }
.fx-terminal-bar i { width: 12px; height: 12px; border-radius: 50%; border: 2px solid #000; }
.fx-faq details { border: 2px solid var(--edge); border-radius: 18px; background: var(--card); box-shadow: 0 4px 0 var(--edge); padding: 0 20px; }
.fx-faq details + details { margin-top: 12px; }
.fx-faq summary { list-style: none; cursor: pointer; display: flex; align-items: center; justify-content: space-between; gap: 20px; padding: 18px 0; font-weight: 800; font-size: 18px; }
.fx-faq summary::-webkit-details-marker { display: none; }
.fx-faq summary::after { content: "+"; display: grid; place-items: center; flex: none; width: 32px; height: 32px; border-radius: 50%; background: var(--butter); color: #1f1533; border: 2px solid var(--edge); font-size: 20px; line-height: 1; transition: rotate .2s; }
.fx-faq details[open] summary::after { rotate: 45deg; }
.fx-closing { position: relative; overflow: hidden; background: var(--violet-fill); color: #fff; border: 2px solid var(--edge); border-radius: 36px; box-shadow: 0 8px 0 var(--edge); }
.fx-closing::before { content: ""; position: absolute; inset: 0; background-image: ${WAFFLE_ON_VIOLET}; pointer-events: none; }
.fx-closing .fx-syrup > svg path { stroke: var(--butter); }
.fx-closing .fx-drip, .fx-closing .fx-drip::after { background: var(--butter); }
.fx-live-wrap .rounded-\\[14px\\] { border-radius: 18px; border: 2px solid var(--edge); box-shadow: 0 8px 0 var(--edge); }

@media (prefers-reduced-motion: reduce) {
  .lp-fun [class*="fx-"], .lp-fun [class*="fx-"] > *, .lp-fun [class*="fx-"]::before, .lp-fun [class*="fx-"]::after { animation: none !important; transition: none !important; }
  .lp-fun .fx-syrup > svg path { stroke-dashoffset: 0; }
  .lp-fun .fx-drip { transform: scaleY(1); }
}
`;
