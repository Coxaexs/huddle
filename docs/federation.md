# Federation: one account, every Hoffle

Status: phases 0–2 are built, plus signing in from the login screen (no invite needed) and the Finish setting up page's one-click switch; hoffle.online takes part in `open` mode. Phases 0–2 are (instance identity, joining a server on another
Hoffle with your own account, remote servers on your home rail). Phases 3–6
are still plans. Nothing here is switched on unless an instance admin turns it
on (Admin → Federation), and then each server opts in for itself
(Server Settings → Access).

Where things are: `lib/federation.ts` (keys, the instance document,
assertions), `lib/federation-join.ts` (both sides of a remote join, shadow
accounts, remote memberships), `app/api/federation/*`, the consent screen
`app/federation/authorize`, the invite page form (`app/i/[code]`), the admin
tab `app/admin/federation-tab.tsx`, the server switch
`app/components/server-settings/federation-access.tsx` and the rail icons
`app/components/chat/remote-servers-rail.tsx`.

Testing two instances on one machine: set `FEDERATION_DEV=1` in both copies'
`.dev.vars` (allows http, ports and localhost; never set it live), run one on
`localhost:3043` and one on `127.0.0.1:3044` (different hostnames, so their
cookies don't mix), and give one of them `inspectorPort: false` in
vite.config.ts locally so both can start.

## What we want

Someone with an account on one Hoffle (say `chat.hoffle.online`) can join a
server that lives on another Hoffle (say a friend's self-hosted
`hoffle.mycrew.net`) **without making a second account**. They show up there
as `mira@chat.hoffle.online`, chat, react, join voice and screen share like
anyone else, and the server shows up in their own server list next to their
home servers.

Out of scope for now: talking to Mastodon and the rest of the fediverse
(ActivityPub). That can come later as a bridge; nothing below blocks it.

## The shape: servers stay home, people travel

There are two common ways to federate chat:

1. **Replicate rooms** (Matrix): every instance with a member keeps a full copy
   of the room and they merge histories. Strong, but heavy: state resolution,
   backfill, media copies, and voice still has to live somewhere.
2. **The server's instance is in charge** (how Discord guilds, Lemmy
   communities and Mastodon groups behave): a server lives on exactly one
   instance. Members from elsewhere connect to that instance to use it.

Hoffle takes **2**. A Hoffle server already has one home: its D1 rows, its hub
Durable Object, its LiveKit room, its uploads. Copying all of that between
instances buys little for groups of friends and costs a lot. So federation
is mostly about **identity**: instance B has to be sure that the person
knocking really is `mira` from instance A.

Consequences, on purpose:

- Messages, voice, uploads and moderation for a server live only on the
  server's instance. If that instance is down, its servers are down; other
  instances are unaffected.
- Voice and screen sharing need no new protocol: the visitor's client talks to
  B's hub and B's LiveKit directly, as it would for a home server.
- The server's admins have the last word over who is in it, as today.

## Identity

### Instance keys

Every instance gets an Ed25519 key pair the first time federation is used. The
private key stays in the `meta` table; the public key is published:

```
GET /.well-known/hoffle            (rewritten to /api/federation/instance)
{
  "software": "hoffle",
  "version": 1,
  "host": "chat.hoffle.online",
  "name": "Hoffle",
  "federation": "allowlist",
  "keys": [{ "id": "k1", "alg": "Ed25519", "publicKey": "<base64url raw>" }]
}
```

`keys` is a list so a key can be rotated: sign with the new key, keep
publishing the old one for a while. When federation is `off` the endpoint
answers 404, so an instance that never opted in advertises nothing.

### Handles

A federated person is `username@host`, where `host` is their home instance.
On their home instance they stay plain `mira`. Everywhere else the full handle
is shown next to their display name, always, so nobody can pass as a local
`mira` by picking the same name.

### Proving who you are: a signed assertion

Joining a server on B with an account on A works like "Sign in with Google",
except A is another Hoffle and nobody has to register an app first:

1. On B's invite page (`hoffle.mycrew.net/i/CODE`), the visitor picks
   **Join with your Hoffle account** and types their home, `chat.hoffle.online`.
   (Later: the invite link opened inside the visitor's own Hoffle fills this in.)
2. B makes a one-time `state` (the existing `oauth_states` table) and sends the
   browser to A: `https://chat.hoffle.online/federation/authorize?aud=hoffle.mycrew.net&state=…&return=https://hoffle.mycrew.net/api/federation/callback`.
3. A shows its own screen, signed in as Mira: "**hoffle.mycrew.net** wants to
   know it's you. It will see your name, picture and handle. Nothing else."
   Mira presses Continue.
4. A signs an **assertion** with its instance key and sends the browser back
   to B with it:

   ```
   { "iss": "chat.hoffle.online", "aud": "hoffle.mycrew.net",
     "sub": "<A's user id>", "username": "mira", "displayName": "Mira",
     "avatarUrl": "https://chat.hoffle.online/…", "state": "…",
     "iat": 1765000000, "exp": 1765000120, "kid": "k1" }
   ```

5. B fetches `https://chat.hoffle.online/.well-known/hoffle` (cached, HTTPS
   only, never a private address), checks the signature, `aud` is itself,
   `state` is the one it made and unused, and `exp` is under two minutes away.
6. B finds or makes a **shadow user** for `(iss, sub)`, signs the browser in on
   B (a normal B session) and lets the invite do the rest.

The shadow user is an ordinary `users` row with a `home_instance` and
`home_user_id`, no password and no email. It reuses `oauth_accounts`
(`provider = "hoffle:chat.hoffle.online"`, `provider_user_id = sub`), which
is exactly what that table is for. B's username for it is `mira@chat.hoffle.online`.

The same assertion with `aud` set is what later phases use for server-to-server
calls (signed requests), so there is one signing scheme, not two.

## Seeing remote servers from home

After step 6 Mira is signed in on B in that browser. To get B's servers into
her **home** server list:

- A keeps a list per user of **remote memberships**: `(instance, server id,
  name, icon)`, added when she finishes a remote join (B redirects back to A
  with a "joined" notice) or by hand.
- The rail shows them with a small instance badge. Opening one opens B's app
  (B's own UI, B's own session cookie) in the same window, with a "← back to
  chat.hoffle.online" bar. This needs no cross-site cookies and no CORS, and
  works in the desktop app the same way.
- Unread dots for remote servers come from a small signed poll A makes to B on
  her behalf (phase 3).

A single client holding live sockets to several instances at once (one rail,
no page switch) is the nicer end state, but it needs bearer tokens for user
sessions, CORS for peer origins and a client that juggles several hubs. That is
phase 4, after the simple version has been used for a while.

## Who may federate: admin switch

Instance settings get a **Federation** section (instance admins only):

- `off` (default): nothing federates. The well-known endpoint is 404.
- `allowlist`: only instances on the list may sign people in here, and people
  from here may only use instances on the list. Good default for friend groups.
- `open`: any Hoffle may, except blocked ones.

Plus a **blocklist** of instances, and per server: "Let people from other
Hoffles join" (off by default, owners turn it on). Banning a remote person
bans their `(iss, sub)`; it does not touch their home account.

## Security notes

- Assertions are short-lived (two minutes), single use (`state` is deleted when
  checked), bound to an audience, and signed by a key fetched over HTTPS from
  the issuer's own host. A different host cannot sign for it.
- Fetching another instance's document is SSRF-shaped: HTTPS only, hostnames
  only (no IP literals), no private or loopback ranges, 3 s timeout, 32 KB cap,
  cached for an hour, and the existing rate limiter in front.
- The `return` URL must be on the `aud` host, so A never hands an assertion to
  a third party.
- A remote person can never act as a local admin: shadow users are never
  instance admins, and server permissions treat them like any member.
- If A is compromised it can mint assertions for **its own** users only. B's
  blocklist is the answer, and B's admins see every remote member's home.
- Private data stays home: E2EE keys, email, password, DMs on A are never sent.

## Phases

0. **Instance identity** (this branch): key pair, `/.well-known/hoffle`,
   sign/verify assertions, the safe fetch, the admin mode (`off` by default).
   Tests only; no UI change.
1. **Join a remote server**: the authorize screen on A, the callback on B,
   shadow users, the invite page button, per-server switch, admin settings
   page, remote-person badges and handles.
2. **Remote servers in the rail**: remote memberships on A, the rail badge,
   opening B with the back bar.
3. **Signed server-to-server calls**: unread counts and mentions for remote
   servers, profile updates (name, avatar) pushed from A to B.
4. **One window**: bearer sessions + CORS for peers, the client holding sockets
   to several hubs, notifications from remote servers.
5. **Across instances**: friends and DMs between instances (DM keys fetched
   from the home instance; messages delivered server to server).
6. **Maybe**: an ActivityPub bridge so Mastodon people can follow announcement
   channels.

## Signing in from the login screen

When federation is on, the sign-in screen shows **Have an account on another Hoffle?**. It runs the same assertion flow as an invite, without one: a returning visitor signs back in; a new one gets an account with no servers and can join public servers whose switch allows visitors (Discover checks the switch too). Typing a site address that isn't the app (hoffle.online) works: `discoverInstance` follows the document's `host` one hop, and that host must confirm itself.

## Known limits (phases 1–2)

- A visitor's session on the other Hoffle is a normal cookie there, so opening
  a remote server from the home rail opens that Hoffle's own app in the tab.
- The home rail learns about a remote server when you say yes on the consent
  screen, not when the join itself succeeds; right-click removes a stale one.
- Fetching another instance's document blocks IP literals and local names, but
  a public hostname that resolves to a private address isn't caught. The fetch
  is a fixed-path GET whose answer must parse as an instance document, so it
  can't read anything else.
