# Hoffle

Hoffle is a free, open-source (AGPL-3.0) Discord alternative built for friend groups. It brings LiveKit voice chat, free 1080p60 screen sharing with sound, end-to-end encrypted DMs, six shared 3D hangout spaces (Living Room, Club, Tabletop, Cinema, Board Hall, Meadow), built-in D&D battlemaps and 3D physics dice, a synced music bot & Watch Together, a full Y2K / Windows Live Messenger mode, unmodified `discord.js` / `discord.py` bot compatibility, and zero-config Docker self-hosting.

Try it live at **[chat.hoffle.online](https://chat.hoffle.online)** (free, nothing to install) · [Website](https://hoffle.online) ([Türkçe](https://hoffle.online/tr)) · [Docs](https://hoffle.online/docs) · [Download apps](https://hoffle.online/download).

[![Open Web App](https://img.shields.io/badge/Live-chat.hoffle.online-10b981)](https://chat.hoffle.online)
[![Website](https://img.shields.io/badge/Website-hoffle.online-7c3aed)](https://hoffle.online)
[![Verify CI](https://github.com/Coxaexs/huddle/actions/workflows/verify.yml/badge.svg)](https://github.com/Coxaexs/huddle/actions/workflows/verify.yml)
[![Docker Image](https://github.com/Coxaexs/huddle/actions/workflows/docker.yml/badge.svg)](https://github.com/Coxaexs/huddle/pkgs/container/huddle)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](LICENSE)
[![Hoffle | AlternativeTo](https://alternativeto.net/static/badges/badge-compact-color.svg)](https://alternativeto.net/software/hoffle/about/?utm_source=badge&utm_medium=referral)
[![XERJ Corpus Hub contributor](https://hub.xerj.org/contributors/Coxaexs/badge.svg)](https://hub.xerj.org/contributors/Coxaexs)

![A Hoffle server in the Cozy theme: channels on the left, a friend group's chat in the middle, who's online on the right](public/shots/hoffle-cozy-theme-1280.webp)

## See it in action

| | |
| :---: | :---: |
| ![Hoffle in the Y2K / Windows Live Messenger theme with "says:" messages, emoticons, winks, handwriting, and nudge button](public/shots/hoffle-msn-messenger-theme-1280.webp)<br>**Y2K / Windows Live Messenger mode** — full alternate layout with working nudges that shake the window, winks, handwriting & sign-in sounds (plus 17+ themes & custom CSS) | ![Hoffle's 3D Living Room with fireplace, couch seating, and shared screen TV](public/help-media/img/oda-gozunden.webp)<br>**3D Living Room & Spaces** — sit on the couch by the fire and share screens onto the TV, plus Cinema, Meadow & Board Hall with 3D spatial audio |
| ![Hoffle's 3D Tabletop room with battlemap, chairs around the table, and 3D dice tray](public/help-media/img/oda-masa.webp)<br>**Built-in D&D & Tabletop** — 3D tabletop room, 2D battlemaps with tokens & fog of war, 3D physics dice & 5e spell/monster compendium | ![Hoffle's 3D Club room with beat-synced lights, dance floor, and DJ decks](public/help-media/img/oda-kulup.webp)<br>**3D Club, Music Bot & Watch Together** — beat-synced nightclub lights, shared queue, two-deck DJ booth, lyrics & synced YouTube/Reels |

## Highlights

- **Voice & 1080p60 screen sharing** with system audio, 24 fps film modes, on-device RNNoise, spatial audio & real-time singing/voice effects (free, no Nitro)
- **6 shared 3D spaces** right inside any voice room: Living Room, beat-synced Club, candlelit Tabletop, 150-seat Cinema, life-size Board Hall, and campfire Meadow
- **Tabletop & D&D tools**: battlemaps with fog of war & tokens, 3D physics dice, and an in-call D&D 5e SRD compendium
- **Synced music & Watch Together**: built-in music bot plus the optional [Music + Watch bot](https://github.com/Coxaexs/musicwatchtogether) (two-deck DJ booth, lyrics, Watch Together rooms)
- **Easy Discord migration & bot compatibility**: import channels, roles & permissions from a **Discord Server Template link**, run unmodified **`discord.js` and `discord.py` bots** (Discord v10 Gateway + REST), and optionally mirror channels with the **Discord bridge**
- **17+ themes & custom CSS**, including the full **Y2K / Windows Live Messenger** alternate UI and Winamp skin
- **Every client, tiny footprint**: browser/PWA with zero install, full Electron desktop app, Rust/Tauri **Hoffle Lite**, **sub-1 MB native desktop apps** (WebKit / WebView2), and Capacitor mobile
- **End-to-end encrypted DMs**: 1-on-1, self, and group direct messages encrypted on-device with WebCrypto (`ECDH P-256` + `HKDF-SHA256` + `AES-256-GCM`), per-device keys, and verifiable 30-digit safety numbers
- **Full chat suite**: text, announcement, forum & stage channels, encrypted DMs, threads, replies, reactions, polls, custom emoji/stickers, automod, and filtered search

## Quick start

You need [Docker](https://docs.docker.com/get-docker/). Then:

```bash
git clone https://github.com/Coxaexs/huddle.git hoffle
cd hoffle
docker compose up -d
```

The first start takes a few minutes while it builds. Then get your setup code:

```bash
docker compose logs hoffle
```

Open **http://localhost:8730**, create your account, and enter the setup code from the log. The first account becomes the owner. Invite friends from **Server Settings → Invite People**.

That's it. No config files needed.

> **New to self-hosting?** The [self-hosting guide](docs/self-hosting.md) walks through every step: installing Docker, opening Hoffle to your friends over HTTPS, backups, updates and fixing common problems.

## Next steps

| I want to…                                       | Read |
| ------------------------------------------------ | ---- |
| Let friends outside my home network join          | [Putting Hoffle on the internet](docs/self-hosting.md#putting-hoffle-on-the-internet-https) |
| Change the port, add GIF search, push notifications | [Configuration reference](docs/configuration.md) |
| Fix voice for friends who can't hear anyone       | [Voice troubleshooting](docs/self-hosting.md#voice-when-calls-do-not-connect) |
| Back up or update my server                       | [Backups](docs/self-hosting.md#backups) · [Updating](docs/self-hosting.md#updating) |
| Reset a password or promote an admin              | [Admin commands](docs/self-hosting.md#admin-commands) |
| Run Hoffle on Unraid, TrueNAS or Synology         | [Single-container install](docs/self-hosting.md#single-container-install-unraid-truenas-synology) |
| Add the full music bot (dashboard, DJ booth, Watch Together) | [Music bot](docs/self-hosting.md#music-bot) |
| Run my Discord bot, or write a new one            | [Bots](docs/bots.md) |
| Bridge a Discord server                           | [Discord bridge](docs/self-hosting.md#discord-bridge) |
| Understand the codebase or contribute             | [Architecture](ARCHITECTURE.md) · [Codebase guide](docs/codebase.md) · [Contributing](CONTRIBUTING.md) |

## Everyday commands

Run these from the `hoffle` folder:

| Command                                   | What it does |
| ----------------------------------------- | ------------ |
| `docker compose up -d`                    | Start Hoffle (or apply changed settings) |
| `docker compose down`                     | Stop Hoffle. Your data is kept. |
| `docker compose logs -f hoffle`           | Watch the logs (Ctrl+C to exit) |
| `docker compose ps`                       | Check everything is running |
| `git pull && docker compose up -d --build` | Update to the latest version |

Everything Hoffle stores (messages, accounts, uploads) is in the `state/` folder. Back up that folder and you have backed up Hoffle.

## How it fits together

```
 browser ──► hoffle (port 8730) ──► music-bot   (song lookup with yt-dlp, internal)
                │                └► dnd-bot     (5e SRD, internal)
                └── state/  database, uploads, secrets

 optional:  livekit (big voice rooms) · musicwatch (full music bot)
            coturn (TURN relay) · discord-bridge
```

The `hoffle` container runs the web app and realtime server: a Cloudflare Worker running locally in Wrangler, with SQLite for data and the disk for uploads. The bot containers are only reachable from inside Docker. Voice is peer-to-peer by default, so it needs no extra servers until your rooms get large; then add LiveKit, which chat.hoffle.online uses.

More detail: [system architecture](ARCHITECTURE.md) · [codebase guide](docs/codebase.md) · [audio architecture](docs/audio-architecture.md) · [spatial audio](docs/spatial-audio.md) · [voice input chain](docs/voice-input-chain.md).

## Repository structure

Like [Spacebar](https://github.com/spacebarchat/server), this repository is organized into clear, self-contained modules covering the backend server, web client, native desktop/mobile apps, and companion services:

| Directory / Module | Description |
| ------------------ | ----------- |
| [`worker/`](worker/) | **Worker Host & Gateway Router** — HTTP entrypoint, WebSocket upgrade router (`/api/realtime`, `/api/gateway`), and security header pipeline |
| [`lib/`](lib/) | **Core Server & Domain Logic** — Auth & passkeys (`auth.ts`), SQLite schema & migrations (`schema.ts`), `HuddleHub` Durable Object (`hub.ts`), wire protocol (`protocol.ts`), permissions, automod, feeds, webhooks and i18n |
| [`lib/discord/`](lib/discord/) | **Discord v10 Compatibility** — `DiscordGateway` WebSocket server (`gateway.ts`), Discord v10 REST API (`rest.ts`), Slash Command interactions (`interactions.ts`), CDN (`cdn.ts`) and Snowflakes |
| [`app/api/`](app/api/) | **HTTP REST API** — Next.js App Router endpoints for channels, guilds/servers, messages, voice, uploads, admin, native bot API (`v1/`) and feature routes (`app/api/(features)/`) |
| [`app/components/`](app/components/) | **Web Client UI** — Modular chat shell (`chat/shell/`), voice stage (`voice-stage/`), 3D Living Room & Club (`living-room.tsx`, `club-scene.ts`), battlemap, 3D dice, settings and retro skins (Y2K, Winamp) |
| [`app/hooks/`](app/hooks/) & [`app/lib/`](app/lib/) | **Client Hooks & Audio DSP** — 9-part chat shell state hooks (`chat-shell/`), WebRTC/LiveKit voice (`use-voice.ts`), AudioWorklet RNNoise/singing DSP (`mic-chain.ts`) and 3D HRTF spatial audio (`spatial-audio.ts`) |
| [`desktop/`](desktop/) & [`desktop-tauri/`](desktop-tauri/) | **Desktop Clients** — Full Electron app (`desktop/`, with per-app audio capture) and lightweight Rust/Tauri **Hoffle Lite** (`desktop-tauri/`) |
| [`desktop-native-macos/`](desktop-native-macos/) · [`windows/`](desktop-native-windows/) · [`linux/`](desktop-native-linux/) | **Hoffle Native** — Ultra-lightweight native C++/Objective-C desktop apps using system WebKit / WebView2 (~500 KB bundle) |
| [`mobile/`](mobile/) | **Mobile Clients** — Android & iOS Capacitor app with background voice, CallKit, floating call bubble and FCM push notifications |
| [`services/`](services/) & [`discord-bridge/`](discord-bridge/) | **Companion Containers** — `music-bot` (`yt-dlp`), `dnd-bot` (5e SRD), `musicwatch` (DJ booth & Watch Together), `party-bot` and the Discord bridge |
| [`deploy/`](deploy/) & [`scripts/`](scripts/) | **Operations & Tooling** — Zero-downtime `deploy.sh`, `workerd` systemd units, Nginx/Coturn configs, Unraid template and admin CLI (`admin.mjs`) |
| [`docs/`](docs/) & [`ARCHITECTURE.md`](ARCHITECTURE.md) | **Documentation** — User guides (published at [hoffle.online/docs](https://hoffle.online/docs)), [System Architecture](ARCHITECTURE.md) and [Codebase Developer Guide](docs/codebase.md) |

## Search operators

Type these into the search box, mixed freely with normal words:

| Operator | Example | Finds |
| -------- | ------- | ----- |
| `from:` | `from:alice` | Messages by that person. Username or display name, `@` optional. |
| `in:` | `in:general` | Messages in that channel. Name or id, `#` optional. |
| `has:link` | `has:link` | Messages with a link preview. |
| `has:image` | `has:image` | Messages with an image attached. |
| `has:file` | `has:file` | Messages with any attachment. |
| `has:audio` | `has:audio` | Voice messages. |
| `before:` / `after:` | `after:2024-01-01` | Messages outside a date. `before:` excludes that day. |
| `pinned:` | `pinned:true` | Pinned messages only. |
| `"…"` | `"exact phrase"` | Keeps those words together. |

`from:` and `in:` accept a comma-separated list (`from:alice,bob`). An operator
with a value Hoffle does not recognise is searched for as plain text, so a typo
shows you that it found nothing instead of quietly ignoring your filter.

## Development

Requires Node.js 22.

```bash
npm install
cp .dev.vars.example .dev.vars
npm run dev                     # dev server on http://localhost:3001
npm run verify                  # typecheck + Vitest unit/component/a11y suite
npm run build && npm run serve  # production build on :8730
```

On a server that is already running (`npm run serve` or a systemd unit around it), deploy with `npm run deploy` instead of building in place. It builds in a separate copy and swaps the finished build in, so the running server reloads once instead of crashing mid-build; `scripts/deploy.sh --rollback` puts the previous build back.

### Checks

`npm run verify` runs both checks CI enforces before pushing:

| Command | What it does |
| ------- | ------------ |
| `npm run typecheck` | `tsc --noEmit`. The build strips types rather than checking them, so this is the only thing that catches a type error. |
| `npm test` | Vitest. Unit tests plus the accessibility and component tests. |
| `npm run verify` | Both, in order. |

`.github/workflows/verify.yml` runs the same two commands on every push and pull request, and `deploy.yml` will not deploy unless it passes. See [CONTRIBUTING.md](CONTRIBUTING.md#testing-conventions) for testing conventions (jsdom, axe-core, and Cloudflare bindings fakes).

## License

Hoffle is free and open-source software licensed under the **[GNU Affero General Public License v3.0 (GNU AGPLv3)](LICENSE)**.

Under this license:
- You are free to run, study, modify, and distribute Hoffle.
- If you run a modified version of Hoffle on a server and provide network services to users, you are required to make the complete corresponding source code of that modified version available to those users under the GNU AGPLv3.

See the [LICENSE](LICENSE) file for the full license terms and conditions.

## Third-Party Open Source Attributions

Hoffle is built with and grateful to the following open source projects and communities:
- **React** (MIT License) - Meta Platforms, Inc.
- **Three.js** (MIT License) - Ricardo Cabello (mrdoob) and Three.js authors
- **Lucide Icons** (ISC License) - Lucide Contributors
- **RNNoise** (Apache-2.0 License) - Jean-Marc Valin / Xiph.Org Foundation
- **pdf-lib** & **@pdf-lib/fontkit** (MIT & Apache-2.0 Licenses) - Andrew Dillon / Hopding
- **pdfjs-dist** (Apache-2.0 License) - Mozilla Foundation
- **@3d-dice/dice-box** (MIT License) - Frank S
- **yt-dlp** (The Unlicense) - yt-dlp contributors
- **ffmpeg** (LGPL / GPL) - FFmpeg team
