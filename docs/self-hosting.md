# Self-hosting guide

This guide takes you from nothing to a running Hoffle that your friends can join. No previous self-hosting experience is assumed. For a checklist made for your situation (commands and a ready-made settings file), try the [setup helper](https://hoffle.online/setup). If you already know Docker, the [quick start in the README](../README.md#quick-start) is all you need.

- [What you need](#what-you-need)
- [1. Install Docker](#1-install-docker)
- [2. Download Hoffle](#2-download-hoffle)
- [3. Start it](#3-start-it)
- [4. Create your account](#4-create-your-account)
- [5. Invite your friends](#5-invite-your-friends)
- [Putting Hoffle online](#putting-hoffle-online) (quick tunnel, Cloudflare Tunnel, your own domain, free voice relay)
- [Changing settings](#changing-settings)
- [Updating](#updating)
- [Backups](#backups)
- [Admin commands](#admin-commands)
- [Voice: when calls do not connect](#voice-when-calls-do-not-connect)
- [Optional extras](#optional-extras)
- [Music bot](#music-bot)
- [Single-container install (Unraid, TrueNAS, Synology)](#single-container-install-unraid-truenas-synology)
- [Troubleshooting](#troubleshooting)
- [Uninstalling](#uninstalling)

## What you need

- A computer that stays on: a home server, an old laptop, a Raspberry Pi 4/5 (64-bit OS), or a cheap VPS. 2 GB of RAM is comfortable, 1 GB works.
- About 3 GB of free disk space for the images, plus room for uploads.
- Linux, macOS or Windows. Linux is the most common choice for a server.
- About 15 minutes. Most of it is waiting for the first build.

Every command below goes in a terminal: **Terminal** on macOS and Linux, **PowerShell** on Windows. Type or paste one command at a time and wait for it to finish before the next.

## 1. Install Docker

Hoffle runs in Docker, so you install nothing else by hand.

- **Linux**: run the official install script, then log out and back in so you can use `docker` without `sudo`:

  ```bash
  curl -fsSL https://get.docker.com | sh
  ```

  ```bash
  sudo usermod -aG docker $USER
  ```

  Then log out and back in (or reboot). Until you do, every `docker` command fails with *permission denied while trying to connect to the Docker daemon socket*.

- **macOS / Windows**: install [Docker Desktop](https://www.docker.com/products/docker-desktop/) and start it. Leave it running: when Docker Desktop is closed, Hoffle stops too. On Windows, also install [Git for Windows](https://git-scm.com/download/win) for the next step.

Check that it works. Both commands should print a version:

```bash
docker --version
```

```bash
docker compose version
```

If `docker compose` says "not a docker command", you have an old Docker. Update it with the step above.

## 2. Download Hoffle

```bash
git clone https://github.com/Coxaexs/huddle.git hoffle
```

```bash
cd hoffle
```

No `git`? Download the ZIP from the GitHub page (green **Code** button → **Download ZIP**), unzip it, and open a terminal in that folder. You won't be able to update with `git pull` later, so prefer `git` if you can.

Every command from here on is run inside this `hoffle` folder. If you open a new terminal later, `cd` into it first.

## 3. Start it

```bash
docker compose up -d
```

The first start downloads Hoffle (about 1 GB, a ready-made image for both normal PCs and Raspberry Pis) and builds two small helpers, which takes a couple of minutes on a decent connection. Later starts take seconds. It is finished when you get your prompt back and every line ends in *Started*, *Running* or *Healthy*. (To build Hoffle from this folder instead, for example after changing the code, use `docker compose up -d --build`; that takes 3 to 10 minutes.)

Check that it is up:

```bash
docker compose ps
```

The `hoffle` line should say `Up`. For the first minute it says `(health: starting)`; that is normal. Then look at the log:

```bash
docker compose logs hoffle
```

You will see a box like this:

```
  ================================================================
   Hoffle is starting. Open it in your browser:

     http://localhost:8730
     (or http://<this-machine's-ip>:8730 from another device)

   Create the first account (it becomes the owner). When it asks
   for a setup code, enter:

     7KQ2MXP4HD
  ================================================================
```

The setup code is random and stops anyone else from claiming your server before you do. It only matters for the very first account.

## 4. Create your account

Open the address from the log in your browser. If Hoffle runs on another computer, use that computer's IP address. Find it with `hostname -I` on Linux, or in your router's device list.

Choose **Claim this Hoffle**, pick a username and password, and enter the setup code. That account is the owner and admin.

If the page asks you to sign in instead of offering **Claim this Hoffle**, someone already created the first account. On a fresh install that was most likely you; see [Troubleshooting](#troubleshooting) to start over.

Lost the code? Print it again:

```bash
docker exec hoffle cat /app/state/secrets.env
```

## 5. Invite your friends

Your Hoffle starts with one server, **The Hangout**, with a few text and voice channels, and you own it. Rename it or change its picture in **Server Settings**. Open **Server Settings → Invite People → Create Invite Code** and send the code to your friends. Everyone after the first account needs an invite code to sign up, and new accounts land in The Hangout (change that under **/admin → Open signup → New accounts join**).

Friends on the same Wi-Fi can use `http://<your-ip>:8730` straight away. For friends elsewhere, read [Putting Hoffle online](#putting-hoffle-online).

> **Voice and video need HTTPS.** Browsers only allow microphone and camera access on `https://` pages (and on `localhost`). Over plain `http://<ip>:8730`, chat works but voice does not. The [next section](#putting-hoffle-online) gets you an `https://` address in one command.

## Putting Hoffle online

Friends on your Wi-Fi can already use `http://<your-ip>:8730`. For everyone else, Hoffle needs an `https://` address: browsers only allow the microphone and camera on secure pages, so over plain `http://` chat works but voice does not.

Pick one. All three are free, and the first two need **no router changes at all** (they also work when your ISP uses CGNAT).

| | What you get | Account or domain? | Router changes? |
| --- | --- | --- | --- |
| [A. Quick tunnel](#a-quick-tunnel-try-it-tonight) | `https://random-words.trycloudflare.com` in one command | None | None |
| [B. Cloudflare Tunnel](#b-cloudflare-tunnel-your-own-address-no-open-ports) | `https://chat.yourdomain.com`, permanent | Free Cloudflare account + a domain | None |
| [C. Your own domain with Caddy](#c-your-own-domain-with-caddy) | `https://chat.yourdomain.com`, permanent | A domain (free from DuckDNS works) | Forward ports 80 and 443 |

Then do [voice for everyone](#voice-for-everyone-free-relay) (two lines in `.env`) so friends on mobile data or strict Wi-Fi can hear each other too.

> **Shortcut: the Finish setting up page.** Right after you claim your Hoffle it opens a page (later: **/admin → Setup**) that does most of this with buttons: **Get an instant address** starts option A for you, a token field connects option B (in Cloudflare, set the public hostname's URL to `localhost:8730`, because Hoffle runs that tunnel itself), the voice relay keys can be pasted there instead of into `.env`, and one click joins the [Hoffle network](#joining-the-hoffle-network). A tunnel started there comes back by itself after a restart.

### A. Quick tunnel: try it tonight

```bash
docker compose --profile quicktunnel up -d
```

```bash
docker compose logs hoffle
```

After about ten seconds the log shows a box with your address:

```
   Your Hoffle is online for friends at:

     https://general-suppose-thereafter-freight.trycloudflare.com
```

Send that link to your friends. That's it.

The catch: the address is random and **changes every time the tunnel restarts** (a reboot, or `docker compose down`). Cloudflare also calls quick tunnels a testing tool with no uptime promise. Great for a first evening; for every day, use B or C. Stop it with `docker compose --profile quicktunnel down`.

Lost the address? `docker compose logs quick-tunnel | grep trycloudflare`

### B. Cloudflare Tunnel: your own address, no open ports

You need a free [Cloudflare account](https://dash.cloudflare.com/sign-up) and a domain that uses Cloudflare (add one you own under **Add a domain**, or buy one there for about $10 a year).

1. In the Cloudflare dashboard open **Zero Trust → Networks → Tunnels** and press **Create a tunnel**. Pick **Cloudflared**, give it a name like `hoffle`.
2. On the install page, choose **Docker**. Don't run the command it shows; just copy the long token after `--token`.
3. Next, under **Public hostnames**, add one: subdomain `chat`, your domain, service type **HTTP**, URL `hoffle:8730`. Save.
4. Put the token and your address in `.env` (copy `.env.example` to `.env` first if you have none):

   ```
   CLOUDFLARE_TUNNEL_TOKEN=eyJhIjoi...the long token...
   PUBLIC_URL=https://chat.yourdomain.com
   ```

5. Start it:

   ```bash
   docker compose --profile tunnel up -d
   ```

Open `https://chat.yourdomain.com`. If it says the tunnel is down, `docker compose logs tunnel` tells you why (almost always a token pasted with a missing piece).

### C. Your own domain with Caddy

For when you can forward ports and want everything on your own machine. Caddy gets and renews the HTTPS certificate by itself.

1. Get a domain pointing at your public IP, for example `chat.example.com`. A free one from [DuckDNS](https://www.duckdns.org) works. Check it: `nslookup chat.example.com` should print the IP [ifconfig.me](https://ifconfig.me) shows.
2. Forward ports **80** and **443** (TCP) on your router to the Hoffle machine. A VPS already has them open.
3. Add to `.env`:

   ```
   HOFFLE_DOMAIN=chat.example.com
   PUBLIC_URL=https://chat.example.com
   ```

4. Start it:

   ```bash
   docker compose --profile https up -d
   ```

Open `https://chat.example.com`. If it doesn't load, `docker compose logs caddy` says why: almost always the domain doesn't point here yet (DNS can take an hour), or ports 80/443 aren't forwarded or are blocked by a firewall (`sudo ufw allow 80,443/tcp` on Ubuntu).

You can combine profiles, for example `docker compose --profile https --profile musicbot up -d`. To keep them on every start, put them in `.env` as `COMPOSE_PROFILES=https,musicbot`.

### What about playit.gg, ngrok, Tailscale…?

- **playit.gg**: its free plan gives plain TCP and UDP tunnels, but browsers need HTTPS before they allow the microphone, and HTTPS tunnels are part of playit's paid Premium. With Premium, make an HTTPS tunnel to `127.0.0.1:8730` and it works like option B. On the free plan, use option A or B instead.
- **Tailscale Funnel** and **ngrok** also give you an `https://` address with no open ports. Point them at port 8730.
- **Already run nginx, Traefik or Nginx Proxy Manager?** Point them at port 8730 and turn on WebSocket support. [`deploy/nginx.example.conf`](../deploy/nginx.example.conf) is a starting point: keep the WebSocket upgrade headers for `/api/realtime` and set `client_max_body_size` high enough for uploads.

### Joining the Hoffle network

Hoffles can link up: someone with an account on another Hoffle (for example chat.hoffle.online) can join your servers without making a new account, and your people can do the same there. They sign in on your login screen with **Have an account on another Hoffle?**, or through an invite. Turn it on in **/admin → Federation** (or on the Finish setting up page): **Any Hoffle**, **Only Hoffles I pick**, or off. Each server then decides for itself under **Server Settings → Access → Let people from other Hoffles join**. Visitors show up as `name@their-hoffle`; bans and roles work as usual. How it works: [docs/federation.md](federation.md).

### Voice for everyone (free relay)

Voice goes straight between browsers, which works on most home networks. It fails for friends on very strict networks (mobile data, campus or office Wi-Fi, carrier-grade NAT): they join, but some people can't hear each other. A **relay** fixes that, and Cloudflare runs one that is free up to 1,000 GB a month (a voice call uses roughly 30 MB an hour per person, and only for the people who need it):

1. In the [Cloudflare dashboard](https://dash.cloudflare.com) open **Realtime → TURN Server** and press **Create** (any name).
2. It shows a **Turn Token ID** and an **API Token**. Copy both into `.env`:

   ```
   CLOUDFLARE_TURN_KEY_ID=the Turn Token ID
   CLOUDFLARE_TURN_API_TOKEN=the API Token
   ```

3. Restart Hoffle: `docker compose up -d`

(Or paste the two values on the Finish setting up page, **/admin → Setup**: it checks them with Cloudflare before saving, and needs no restart.)

Nothing to forward and nothing else to run: every person who joins voice gets their own short-lived relay login, and the API token never leaves your server. To check it, open Hoffle, press F12 and look at the Console when you join a voice room: there should be no "no TURN server" warning. Prefer your own relay? See [running your own relay](#voice-when-calls-do-not-connect).

## Changing settings

Hoffle works without any configuration. To change something:

```bash
cp .env.example .env
```

Edit `.env` in any text editor (`nano .env` on a server: save with Ctrl+O, Enter, quit with Ctrl+X). Remove the `#` in front of a line to use it. Every option is explained in the file, and there is a full list in [configuration.md](configuration.md). Then apply it:

```bash
docker compose up -d
```

Common changes:

| I want to…                             | Set in `.env`                                        |
| -------------------------------------- | ---------------------------------------------------- |
| Use a different port than 8730         | `HOFFLE_PORT=8080`                                   |
| Search GIFs in the message box         | `KLIPY_API_KEY=...`                                  |
| Get notifications with the tab closed  | `VAPID_*` keys (see [configuration](configuration.md#push-notifications)) |
| Fix voice for friends on strict networks | `HUDDLE_ICE_SERVERS` (see [Voice](#voice-when-calls-do-not-connect)) |

## Updating

```bash
git pull
```

```bash
docker compose up -d --build
```

If you use extras, pass the same `--profile` flags as when you started them, for example `docker compose --profile musicbot up -d --build`. Otherwise those containers keep running their old version.

Your messages, accounts and uploads live in the `state/` folder and are kept across updates. Take a [backup](#backups) before big updates, just in case.

## Backups

Everything Hoffle stores is in the `state/` folder next to `docker-compose.yml`: the database, uploaded files and the generated secrets. Back up that folder and you have backed up Hoffle.

The simplest safe backup stops Hoffle for a few seconds:

```bash
docker compose stop hoffle
```

```bash
sudo tar czf hoffle-backup-$(date +%F).tar.gz state
```

```bash
docker compose start hoffle
```

(`sudo` is needed on Linux because the container creates the files as root.)

To restore, stop Hoffle, replace `state/` with the folder from the archive, and start it again.

To snapshot just the database while Hoffle keeps running:

```bash
docker compose exec hoffle npm run admin -- backup /app/state/hoffle-db-backup.sqlite
```

The file appears at `state/hoffle-db-backup.sqlite`. It does not include uploaded files.

### Full backups without stopping Hoffle

`scripts/backup.sh` snapshots everything (database, uploads and voice/hub state) while Hoffle keeps running. It copies each database with SQLite's own backup command, so the copy is never half-written. It needs `sqlite3` on the host (`sudo apt install sqlite3`).

```bash
sudo scripts/backup.sh state backups
```

This writes `backups/hoffle-<time>.tar.gz` and keeps the newest 14 (set `KEEP=30` to change that, or `KEEP=0` to keep them all). To run it every night, add it to root's crontab:

```bash
(sudo crontab -l 2>/dev/null; echo "0 4 * * * cd $PWD && scripts/backup.sh state backups") | sudo crontab -
```

To restore one, stop Hoffle first. The restore checks every database before touching anything, and moves the current `state/` aside instead of deleting it:

```bash
docker compose stop hoffle
```

```bash
sudo scripts/restore.sh backups/hoffle-<time>.tar.gz state
```

```bash
docker compose start hoffle
```

## Admin commands

Run these from the Hoffle folder:

```bash
docker compose exec hoffle npm run admin -- list-users
```

```bash
docker compose exec hoffle npm run admin -- reset-password <username> <new-password>
```

```bash
docker compose exec hoffle npm run admin -- promote <username>
```

```bash
docker compose exec hoffle npm run admin -- create-invite [max_uses] [expiry_hours]
```

`reset-password` also signs that user out everywhere. `create-invite` is handy if you locked yourself out of the web UI.

## Voice: when calls do not connect

By default, voice and video go directly between browsers (peer-to-peer). Your server's upload speed does not matter and nothing extra is needed. This works for most home networks.

It fails when someone is behind a very strict network: some mobile carriers, university or office Wi-Fi, or carrier-grade NAT. They can see the room and hear the people they can reach directly, but not the ones they cannot — so the usual report is **"some of my friends can't hear each other, but I can hear all of them"**, or a one-to-one call that never connects. Those pairs are the ones that need a relay. The easy fix is [Cloudflare's free relay](#voice-for-everyone-free-relay): two lines in `.env`, no ports. If you would rather run your own **TURN relay**, Hoffle ships with one:

1. Edit `deploy/coturn/turnserver.conf` and change the password on the `user=hoffle:...` line.
2. Set `external-ip` in that file to this machine's `<public ip>/<private ip>`:

   ```
   external-ip=203.0.113.10/192.168.1.198
   ```

   This is the address coturn hands to every peer as the relay candidate. Get
   it wrong — or leave a private address, or an address your ISP has since
   reassigned — and calls still negotiate and then carry no audio, which is
   invisible until someone on a strict network cannot hear anyone.
3. Forward these ports on your router to the Hoffle machine:

   | Port | Protocol | Why |
   | ---- | -------- | --- |
   | `3478` | TCP and UDP | the relay's control port |
   | `5349` | TCP | the same over TLS, for networks that only allow HTTPS-like traffic |
   | `49152-49200` | UDP | the relay's media ports, as `min-port`/`max-port` in the config |

   Forwards must be permanent rules, not UPnP leases: router firmware drops
   UPnP mappings on reboot, and the failure that follows looks exactly like a
   broken app.
4. Add this to `.env`, with your domain or public IP and the password you chose:

   ```
   HUDDLE_ICE_SERVERS=[{"urls":["turn:chat.example.com:3478?transport=udp","turn:chat.example.com:3478?transport=tcp"],"username":"hoffle","credential":"YOUR_PASSWORD"},{"urls":["stun:chat.example.com:3478"]}]
   ```

5. Start it:

   ```bash
   docker compose --profile turn up -d
   ```

6. Check it, from inside your network:

   ```bash
   docker compose exec hoffle sh -c 'npm run check:turn -- --ice-servers "$HUDDLE_ICE_SERVERS"'
   ```

   Every entry should say OK and print the same address it resolved the name to.
   The interesting failure is the one where it prints a relay address that is
   private, or a public address that is not the one it reached: that is
   `external-ip`, and no peer will ever connect through that relay.

   Ask a friend on a different network to run the same command if you want to
   be certain the ports really are open from outside; anything that passes from
   your own LAN but fails from theirs is a router or ISP problem, not Hoffle.

### The relay stops working after a while

Two things rot quietly on a home connection, and both produce "some people
cannot hear each other" rather than an error:

- **The public address changes.** Most ISPs hand out a new one eventually, and
  `external-ip` is a fixed line in a config file. Either move the relay to a
  host with a static address (a small VPS is plenty), or keep the line in sync
  with the script Hoffle ships for it:

  ```bash
  sudo install -m 755 deploy/coturn/sync-external-ip.sh /usr/local/sbin/
  sudo install -m 644 deploy/coturn/sync-external-ip.service deploy/coturn/sync-external-ip.timer /etc/systemd/system/
  sudo systemctl enable --now sync-external-ip.timer
  ```

  It resolves the name clients actually connect to, rewrites `external-ip`, and
  restarts coturn — but only when the address really changed, so a working relay
  is never interrupted for nothing. Check what it would do without touching
  anything:

  ```bash
  /usr/local/sbin/sync-external-ip.sh turn.example.com --dry-run
  ```

- **The port forwards disappear.** Many routers only keep UPnP or "temporary"
  forwards, and a firmware update can clear hand-written ones. Re-check with
  the check command above from outside the network.

### Big voice rooms: LiveKit

Peer-to-peer voice gets heavy past about 6 to 8 people with video, because everyone sends their stream to everyone else. [LiveKit](https://livekit.io) is a media server that fixes this. Each person sends once, and the server forwards the stream. chat.hoffle.online runs this way. With LiveKit, Hoffle also:

- sends screen shares in two sizes, so a viewer on a slow connection gets the small one without slowing down everyone else;
- skips encoding sizes nobody is watching;
- sends the mic with redundant packets, so a lost packet is rebuilt instead of heard as a gap.

Your server's **upload** speed becomes the limit: roughly 4 Mbps per viewer of a 1080p30 share and 2 Mbps per viewer at 720p. A home connection with 40 Mbps upload handles about ten 1080p viewers.

LiveKit starts with `docker compose up -d`, and Hoffle generates its key pair on first start (in `state/secrets.env`, mirrored into `state/livekit.yaml`). To switch browsers over to it:

1. LiveKit needs its own HTTPS address. Point a subdomain such as `livekit.example.com` at your server, and proxy it to port 7880 (in Caddy: `livekit.example.com { reverse_proxy localhost:7880 }`).
2. Forward ports `7881` (TCP) and `7882` (UDP) to the Hoffle machine.
3. Add to `.env`, then run `docker compose up -d`:

   ```
   LIVEKIT_URL=wss://livekit.example.com
   ```

   To use your own key pair instead of the generated one, also set `LIVEKIT_API_KEY` and `LIVEKIT_API_SECRET`.

4. Check it: `docker compose logs livekit` should show it starting without errors, and `https://livekit.example.com` should answer `OK` in the browser.

Until `LIVEKIT_URL` is set, voice stays peer-to-peer. If LiveKit is unreachable, Hoffle falls back to peer-to-peer on its own, so a mistake here never takes voice down.

LiveKit looks up your public IP once, when it starts. If your ISP gives you a new address, voice through LiveKit stops working until you restart it: `docker compose restart livekit`.

## Optional extras

Extras are grouped in *profiles*, so they only start when you ask for them. You can combine profiles:

```bash
docker compose --profile turn up -d
```

When you run `stop`, `down` or `logs` for an extra, pass the same `--profile` flags too.

### Built-in bots

The basic music player and the D&D companion start automatically with `docker compose up -d`. Switch them on per server under **Server Settings → Bots & Integrations**. For the full music bot, see [Music bot](#music-bot). For writing your own bots, see [bots.md](bots.md).

### Discord bridge

Mirrors chosen Discord channels with Hoffle channels, both ways. Each person keeps their own name and picture on the other side; pictures and files are copied; edits, deletes, replies, reactions, threads and "is typing…" follow; and messages sent while the bridge was down are carried over when it is back. One bridge and one Discord bot serve every server on your Hoffle, and each server links its own Discord server.

**Once, for the whole instance:**

1. Create an application at the [Discord Developer Portal](https://discord.com/developers/applications). On its **Bot** tab, turn on **Message Content Intent** and copy the token. Leave **Public Bot** on if other people's Discord servers should be able to add it.
2. Copy `discord-bridge/.env.example` to `discord-bridge/.env`, set `DISCORD_BOT_TOKEN`, and set `HOFFLE_PUBLIC_URL` to your public https address (Discord loads pictures and files from there).
3. Start it:

   ```bash
   docker compose --profile bridge up -d
   ```

   Without Docker, run `npm install && npm start` in `discord-bridge/` (Node 22.5 or newer) with `HOFFLE_BOT_TOKEN` set to Hoffle's `BOT_TOKEN`, or use `discord-bridge/systemd/hoffle-discord-bridge.service`.

**For each server**, in **Server Settings → Integrations → Discord Bridge**:

1. **Add the bot** to your Discord server with the button there (it asks for exactly the permissions the bridge uses).
2. In Discord, run `/hoffle link` with the code shown. Only people with **Manage Server** on Discord can.
3. Pick which channels pair up, and what crosses over.

Settings shows whether the bridge is running, when it last carried a message, and which Discord permissions are missing in which channel. `/hoffle status` in Discord shows the same from that side, and `/hoffle unlink` stops it.

**Voice calls.** A Hoffle voice room paired with a Discord voice channel carries the call too. Discord people each get their own seat in Hoffle. On Discord, the Hoffle side is one voice (the bot) unless you add **voice helpers**: one more Discord application per Hoffle person you want shown on their own, with their tokens in `DISCORD_VOICE_BOT_TOKENS` (comma separated). Each helper sits in the Discord call under a Hoffle person's name and picture; each server adds the helpers with the buttons under **Voices on Discord** in its bridge settings. See `discord-bridge/README.md` → Voice.

## Music bot

The full music bot is a separate open-source project, [musicwatchtogether](https://github.com/Coxaexs/musicwatchtogether). It is the bot chat.hoffle.online uses, and it adds to the basic player:

- a web dashboard for the queue, playlists and history
- a two-deck DJ booth (`/dj` in a voice room)
- synced lyrics
- Watch Together and Reels rooms
- optionally the same bot in your Discord server, with one shared queue

It runs as one more container. Docker builds it straight from its GitHub repository, so you download nothing extra.

1. Make sure Hoffle itself has started at least once (steps 1 to 3 above). The bot reads the passwords it needs from Hoffle's `state/secrets.env`, which Hoffle creates on its first start. You do not have to copy any passwords yourself.
2. Start it:

   ```bash
   docker compose --profile musicbot up -d
   ```

   The first build takes a few minutes.
3. Check it:

   ```bash
   docker compose --profile musicbot logs musicwatch
   ```

   You should see the dashboard start on port 8722 and *running for Hoffle only*. In Hoffle, the Music + Watch bot in the sidebar shows as online.
4. For the dashboard and Watch Together links to open in the browser, Hoffle has to be on HTTPS with the second Caddyfile from [Putting Hoffle on the internet](#putting-hoffle-online), and `.env` needs your address:

   ```
   MUSICWATCH_PUBLIC_URL=https://chat.example.com
   ```

   Then run `docker compose --profile musicbot up -d` again. Music in voice rooms works without this step; only the links need it.

**Also in Discord (optional).** Create a bot at the [Discord Developer Portal](https://discord.com/developers/applications), invite it to your server with the *Connect* and *Speak* permissions, and add its token to `.env`:

```
DISCORD_TOKEN=your-discord-bot-token
```

Run `docker compose --profile musicbot up -d` again. For Spotify links, also set `SPOTIFY_CLIENT_ID` and `SPOTIFY_CLIENT_SECRET` from the [Spotify developer dashboard](https://developer.spotify.com/dashboard).

The bot keeps its playlists, settings and history in `state/musicwatch/`, so the normal [backups](#backups) cover it. To update it to the newest version of the bot:

```bash
docker compose --profile musicbot build --no-cache musicwatch
```

```bash
docker compose --profile musicbot up -d
```

To add it to a server: sign in as the owner, open the Developer Portal at `/hangout/developers`, open **Hoffle Music** and copy its invite link. Anyone with Manage Server can add it to their server with that link, the same as any other bot.

## Single-container install (Unraid, TrueNAS, Synology)

NAS systems often prefer one container over a compose file. `Dockerfile.all-in-one` bundles Hoffle and the music bot (without the D&D compendium):

```bash
docker build -f Dockerfile.all-in-one -t hoffle-all-in-one .
```

```bash
docker run -d --name hoffle --restart unless-stopped -p 8730:8730 -v "$(pwd)/state:/app/state" hoffle-all-in-one
```

On a NAS, map `/app/state` to a share of your choice and port `8730` to any free port. Settings from [configuration.md](configuration.md) can be passed as container environment variables. The setup code appears in the container log, as described above.

## Troubleshooting

**`permission denied while trying to connect to the Docker daemon socket`.**
You added yourself to the `docker` group but have not logged out and back in yet. Do that, or put `sudo` in front of the command for now.

**`exec /app/scripts/entrypoint.sh: no such file or directory` (Windows).**
Git converted the scripts to Windows line endings. Fix it from the `hoffle` folder, then rebuild:

```bash
git config core.autocrlf false
```

```bash
git rm --cached -r . -q
```

```bash
git reset --hard
```

```bash
docker compose up -d --build
```

**`Bind for 0.0.0.0:8730 failed: port is already allocated`.**
Something else uses port 8730. Set `HOFFLE_PORT=8731` in `.env` and run `docker compose up -d`.

**`docker compose logs hoffle` shows no setup code box.**
Someone has already created an account. If that was you, sign in. If you want to start completely fresh, see [Uninstalling](#uninstalling).

**The page does not load at `http://<ip>:8730`.**
- Check the container is running and healthy: `docker compose ps`. `health: starting` is normal for the first minute.
- A firewall may block the port. On Ubuntu: `sudo ufw allow 8730/tcp`.
- Something else may already use port 8730. Set `HOFFLE_PORT=8731` in `.env` and run `docker compose up -d`.

**"This Hoffle is waiting for its owner's setup code."**
The code is wrong or missing. Print it with `docker exec hoffle cat /app/state/secrets.env` (upper or lower case both work).

**Voice: I can see people but can't hear them, or the mic button does nothing.**
- The page must be on `https://` (see [HTTPS](#putting-hoffle-online)). Browsers block microphones on plain `http://` except for `localhost`.
- Check the browser has microphone permission for the site.
- If it only fails for some friends, set up the [TURN relay](#voice-when-calls-do-not-connect).

**Music bot says it can't find songs.**
YouTube changes often. Rebuild the music containers to get the newest yt-dlp (leave out `musicwatch` if you don't use the full music bot):

```bash
docker compose --profile musicbot build --no-cache music-bot musicwatch
```

```bash
docker compose --profile musicbot up -d
```

**The Music + Watch bot shows as offline.**
Check `docker compose --profile musicbot ps`. If `musicwatch` keeps restarting, its log (`docker compose --profile musicbot logs musicwatch`) says why; *Could not read BOT_TOKEN* means Hoffle has not started yet, so run `docker compose up -d` first.

**I changed `.env` but nothing happened.**
Run `docker compose up -d` again. Docker only applies new settings when it recreates the container.

**Build fails with "no space left on device".**
Free up Docker space with `docker system prune`, then try again.

**Still stuck?**
Collect the output of `docker compose ps` and `docker compose logs --tail 100 hoffle` and [open an issue](https://github.com/Coxaexs/huddle/issues).

## Uninstalling

Stop and remove the containers (with the same `--profile` flags you use, if any):

```bash
docker compose down
```

This keeps your data. To delete everything, including all messages and accounts, also remove the `state/` folder (`sudo rm -rf state`) and then the Hoffle folder itself.
