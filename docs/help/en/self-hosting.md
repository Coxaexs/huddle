# Host your own Hoffle

## Why your own Hoffle?

chat.hoffle.online is open to everyone and free, and for most groups it's all you need. If you host your own, everything lives on your computer: messages, uploads, accounts. You run the place and decide who gets in.

You don't need to be a programmer; you copy and paste a few commands. Not sure which steps are yours? The **[Setup helper](/setup)** asks three questions and gives you your own checklist: the commands, copy buttons and a ready-made settings file.

What you need:

- A computer that stays on: a home server, an old laptop, a Raspberry Pi 4/5 or a cheap VPS. 2 GB of memory is plenty.
- About 3 GB of free disk space (plus room for uploads).
- 15 minutes.

## 1. Install Docker

Hoffle runs in Docker, so you install nothing else by hand.

- **Linux**: paste this in a terminal, then log out and back in:

  ```bash
  curl -fsSL https://get.docker.com | sh
  ```

  ```bash
  sudo usermod -aG docker $USER
  ```

- **Mac / Windows**: install [Docker Desktop](https://www.docker.com/products/docker-desktop/) and leave it running. On Windows, also install [Git for Windows](https://git-scm.com/download/win).

Check it works; both should print a version:

```bash
docker --version
```

```bash
docker compose version
```

## 2. Download and start Hoffle

```bash
git clone https://github.com/Coxaexs/huddle.git hoffle
```

```bash
cd hoffle
```

```bash
docker compose up -d
```

The first start downloads Hoffle (about 1 GB) and takes a couple of minutes. Later starts take seconds.

## 3. Claim your server

This shows the address and a **setup code**:

```bash
docker compose logs hoffle
```

Open `http://localhost:8730` in your browser (or the computer's IP address if Hoffle runs elsewhere). Choose **Claim this Hoffle**, pick a username and password, and enter the setup code. That first account owns the place and is its admin.

Hoffle starts with a server called **The Hangout**, with a few text and voice channels, and you own it. Rename it or change its picture in **Server Settings**. To bring friends, open **Server Settings → Invites** and press **Create Invite Code**. Everyone after the first account needs an invite code to sign up.

Right after claiming, a **Finish setting up** page opens (later: the **Setup** tab in the admin panel). It does most of the steps below with buttons: an instant internet address, your Cloudflare Tunnel token, the voice relay keys, and joining the Hoffle network.

Lost the code?

```bash
docker exec hoffle cat /app/state/secrets.env
```

## 4. Put it online for friends

Friends on your Wi-Fi can use `http://<your-ip>:8730` right away. Everyone else needs an `https://` address: browsers only allow the microphone on secure pages. Over `http://`, chat works but voice doesn't.

Three ways, all free. The first two need **no router changes** (they also work if your ISP uses CGNAT).

| | What you get | Account or domain | Router |
| --- | --- | --- | --- |
| **A. Quick tunnel** | `https://random-words.trycloudflare.com` in one command | None | Nothing |
| **B. Cloudflare Tunnel** | `https://chat.yourdomain.com`, permanent | Free Cloudflare account + a domain | Nothing |
| **C. Your own domain with Caddy** | `https://chat.yourdomain.com`, permanent | A domain (a free DuckDNS one works) | Forward ports 80 and 443 |

**Easiest:** the **Get an instant address** button on the Finish setting up page starts option A for you; the address shows there and in `docker compose logs hoffle`. When Hoffle restarts, the tunnel comes back by itself (with a new address).

**A. Quick tunnel: try it tonight**

```bash
docker compose --profile quicktunnel up -d
```

```bash
docker compose logs hoffle
```

After about ten seconds the log shows a box with your address: **Your Hoffle is online for friends at: https://...trycloudflare.com**. Send that link to your friends. That's it. The catch: the address is random and changes whenever the tunnel restarts (a reboot, or `docker compose down`). Great for a first evening; for every day, use B or C.

**B. Cloudflare Tunnel: a permanent address, no open ports**

1. Make a free [Cloudflare](https://dash.cloudflare.com/sign-up) account and add your domain (or buy one there for about $10 a year).
2. **Zero Trust → Networks → Tunnels → Create a tunnel**, pick **Cloudflared**, name it `hoffle`.
3. On the install page choose **Docker**. Don't run the command; just copy the long token after `--token`.
4. Under **Public hostnames**, add one: subdomain `chat`, your domain, type **HTTP**, URL `hoffle:8730`.
5. In the `.env` file in your `hoffle` folder (copy `.env.example` if you have none):

   ```
   CLOUDFLARE_TUNNEL_TOKEN=the long token
   PUBLIC_URL=https://chat.yourdomain.com
   ```

6. Start it:

   ```bash
   docker compose --profile tunnel up -d
   ```

**C. Your own domain with Caddy**

1. Point your domain at your public IP (a free [DuckDNS](https://www.duckdns.org) name works).
2. Forward ports **80** and **443** on your router to the Hoffle computer.
3. In `.env`:

   ```
   HOFFLE_DOMAIN=chat.yourdomain.com
   PUBLIC_URL=https://chat.yourdomain.com
   ```

4. Start it:

   ```bash
   docker compose --profile https up -d
   ```

Caddy gets and renews the HTTPS certificate by itself.

**playit.gg?** Its free plan gives plain TCP/UDP tunnels; HTTPS tunnels are part of the paid Premium. Browsers need HTTPS for the microphone, so free playit isn't enough on its own; use A or B.

## 5. Make sure everyone can hear (free relay)

Voice goes straight between browsers and works on most home networks. Friends on strict networks (mobile data, school or office Wi-Fi) can join but not hear some people. A **relay (TURN)** fixes that, and Cloudflare runs one that's free up to 1,000 GB a month:

1. In the [Cloudflare dashboard](https://dash.cloudflare.com), press **Realtime → TURN Server → Create**.
2. Copy the **Turn Token ID** and **API Token** it shows into `.env`:

   ```
   CLOUDFLARE_TURN_KEY_ID=the Turn Token ID
   CLOUDFLARE_TURN_API_TOKEN=the API Token
   ```

3. Restart Hoffle:

   ```bash
   docker compose up -d
   ```

You can also paste the two values on the Finish setting up page instead of `.env`: they're checked with Cloudflare first, then saved, no restart needed.

No port forwarding and nothing else to run. Everyone who joins voice gets their own short-lived relay login; the API token never leaves your server.

## Join the Hoffle network

Hoffles can link up: people with an account on another Hoffle (like chat.hoffle.online) can join your servers without a new account, and yours can do the same there. They sign in with **Have an account on another Hoffle?** on the login screen, or through an invite, and show up as `name@their-hoffle`. Pick **Any Hoffle** on the Finish setting up page (or the **Federation** tab in the admin panel); then each server decides with **Server Settings → Access → Let people from other Hoffles join**.

## Updating and backups

To update, in the `hoffle` folder:

```bash
git pull
```

```bash
docker compose pull
```

```bash
docker compose up -d
```

To back up, copy the `hoffle/state` folder: accounts, messages and uploads all live there. More detail, troubleshooting and the optional extras (music bot, Discord bridge, LiveKit for big voice rooms) are in the [full self-hosting guide](/docs/self-hosting).
