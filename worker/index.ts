/**
 * Cloudflare Worker entry point.
 *
 * vinext handles every HTTP request except the realtime upgrade: a 101 response
 * has immutable headers, and the framework's response pipeline wants to add
 * Vary to whatever it gets back, so the socket is answered here instead.
 */
import handler from "vinext/server/app-router-entry";
import { extractInviteCodeFromUrl } from "../app/lib/chat/invites";
import { APP_TOKEN_PREFIX, applicationByToken } from "../lib/applications";
import { currentUser, readCookie } from "../lib/auth";
import { discordBridgeToken, dndBotToken } from "../lib/bot-auth";
import { bridgeSeatIdentity } from "../lib/discord-voice-seat";
import { hub, roomHub } from "../lib/hub-client";
import { allDisabledFeatures, disabledFeatureFor, featureFlags, SIDE_FEATURES } from "../lib/features";
import { apiRateLimit } from "../lib/api-rate-limits";
import { withSecurityHeaders } from "../lib/security-headers";
import { publicWsOrigin } from "../lib/public-origin";
import { SPEECH_HOST } from "../lib/speech";

/** Set by the recorder service on the capture browser (see recorder-service/src/server.js). */
const RECORDER_COOKIE = "hoffle_recorder";

export { HuddleHub } from "../lib/hub";
export { DiscordGateway } from "../lib/discord/gateway";

const DEFAULT_BASE_PATH = "/hangout";

interface WorkerEnv {
  ASSETS?: Fetcher;
  DISCORD_GATEWAY?: DurableObjectNamespace;
  BOT_TOKEN?: string;
  RECORDER_SERVICE_TOKEN?: string;
  FEATURE_RECORD_SESSIONS?: string;
  FEATURES_DISABLED?: string;
  DB?: D1Database;
  BASE_PATH?: string;
  LANDING_DOMAINS?: string;
  /** Set to a truthy value to send the recommended Content-Security-Policy. */
  HUDDLE_CSP?: string;
  /** An exact Content-Security-Policy to send instead of the recommended one. */
  HUDDLE_CSP_POLICY?: string;
  /** PatientDesk key: Alania text-to-speech and Duyu live captions. */
  SPEECH_API_KEY?: string;
}

/** One live-caption stream lasts at most this long; the client reconnects. */
const STT_SESSION_MS = 20 * 60_000;

export default {
  /**
   * Every response — pages, API routes, uploads, the bot surface — leaves
   * through here so the security headers in `lib/security-headers.ts` are
   * applied in exactly one place. WebSocket upgrades pass through untouched.
   */
  async fetch(request: Request, env: WorkerEnv, ctx: ExecutionContext) {
    const started = Date.now();
    let response: Response;
    try {
      response = await handleRequest(request, env, ctx);
    } catch (error) {
      logRequest(request, 500, started, error);
      response = Response.json({ error: "Something went wrong." }, { status: 500 });
      return withSecurityHeaders(request, response, {
        csp: env?.HUDDLE_CSP,
        cspPolicy: env?.HUDDLE_CSP_POLICY,
      });
    }
    if (response.status >= 500) logRequest(request, response.status, started);
    return withSecurityHeaders(request, response, {
      csp: env?.HUDDLE_CSP,
      cspPolicy: env?.HUDDLE_CSP_POLICY,
    });
  },
};

/**
 * One JSON line per server error, so `wrangler tail`, `docker logs` or any log
 * shipper can filter and count them. Query strings are left out: they can carry
 * invite codes and tokens.
 */
function logRequest(request: Request, status: number, started: number, error?: unknown) {
  const url = new URL(request.url);
  console.error(
    JSON.stringify({
      level: "error",
      at: new Date().toISOString(),
      method: request.method,
      path: url.pathname,
      status,
      ms: Date.now() - started,
      ray: request.headers.get("cf-ray") ?? undefined,
      error:
        error instanceof Error
          ? { name: error.name, message: error.message, stack: error.stack }
          : error === undefined
            ? undefined
            : String(error),
    }),
  );
}

async function handleRequest(
  request: Request,
  env: WorkerEnv,
  ctx: ExecutionContext,
): Promise<Response> {
  {
    const url = new URL(request.url);
    const basePath = (env?.BASE_PATH ?? DEFAULT_BASE_PATH).replace(/\/+$/, "");
    const effectiveBasePath = basePath || DEFAULT_BASE_PATH;
    const realtimePaths = new Set([
      `${effectiveBasePath}/api/realtime`,
      "/api/realtime",
    ]);

    // Bot invite links and the Developer Portal need the app's sign-in, whose
    // cookie lives on chat.<domain>. Opened on the landing domain they showed a
    // sign-up form to people who were already signed in, so send them over.
    {
      const landingHost = (request.headers.get("host") || url.host).split(":")[0].toLowerCase();
      const landingDomains = (env?.LANDING_DOMAINS || "hoffle.online,www.hoffle.online")
        .split(",")
        .map((d) => d.trim().toLowerCase())
        .filter(Boolean);
      const appPage = url.pathname.match(/^(?:\/hangout|)\/(oauth2\/|developers(?:\/|$)|screen(?:\/|$)|dnd-login(?:\/|$))/);
      if (landingDomains.includes(landingHost) && appPage && request.method === "GET") {
        const apex = landingHost.replace(/^www\./, "");
        const path = url.pathname.startsWith(`${effectiveBasePath}/`) ? url.pathname : `${effectiveBasePath}${url.pathname}`;
        return new Response(null, { status: 302, headers: { location: `https://chat.${apex}${path}${url.search}` } });
      }
    }

    // Built assets are emitted without the basePath, so a request for
    // /hangout/assets/x.js or /assets/x.js matches here.
    if (
      env?.ASSETS &&
      (url.pathname.startsWith(`${effectiveBasePath}/assets/`) ||
        url.pathname.startsWith("/assets/"))
    ) {
      const target = new URL(request.url);
      if (url.pathname.startsWith(`${effectiveBasePath}/assets/`)) {
        target.pathname = url.pathname.slice(effectiveBasePath.length);
      }
      return env.ASSETS.fetch(new Request(target, request));
    }

    // Hoffle has no server actions. Scanners post made-up action ids anyway,
    // which the framework answered with a 500 and a stack trace in the log.
    if (
      request.method === "POST" &&
      (request.headers.has("next-action") || request.headers.has("x-rsc-action"))
    ) {
      return new Response("Not found.", { status: 404 });
    }

    const previewInvite = invitePreviewRedirect(request, url, effectiveBasePath);
    if (previewInvite) return previewInvite;

    if (realtimePaths.has(url.pathname)) {
      if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
        return new Response("Expected a WebSocket upgrade.", { status: 426 });
      }

      // Browsers use their session cookie. The server-side music publisher has
      // a separate bearer token and a fixed identity it cannot override.
      const authorization = request.headers.get("authorization");
      // The music bot's application token works too, in servers that added it.
      const musicApp =
        env.DB && authorization?.startsWith(`Bearer ${APP_TOKEN_PREFIX}`)
          ? await applicationByToken(env.DB, authorization.slice(7)).catch(() => null)
          : null;
      const isMusicBot = Boolean(
        (env.BOT_TOKEN && authorization === `Bearer ${env.BOT_TOKEN}`) || musicApp?.kind === "music",
      );
      // The recorder participant is refused entirely while the feature is off,
      // so a stale recorder-service cannot connect or record anything.
      // Its token comes as a bearer header, or as the hoffle_recorder cookie:
      // the capture browser cannot put a header on a WebSocket handshake for
      // this host alone (a browser-wide header also reached LiveKit, which then
      // refused its own access token), but a cookie stays with this host.
      const isRecorder = Boolean(
        featureFlags(env).recordSessions &&
          env.RECORDER_SERVICE_TOKEN &&
          (authorization === `Bearer ${env.RECORDER_SERVICE_TOKEN}` ||
            readCookie(request, RECORDER_COOKIE) === env.RECORDER_SERVICE_TOKEN),
      );
      // The Discord bridge: its monitor, or one seat per person in a paired
      // Discord voice channel. Who that person is here is decided below, not
      // by the service (see lib/discord-voice-seat.ts).
      const isBridge = Boolean(
        !isMusicBot &&
          !isRecorder &&
          env.BOT_TOKEN &&
          authorization?.startsWith("Bearer hfl_bridge_") &&
          authorization === `Bearer ${await discordBridgeToken(env.BOT_TOKEN)}`,
      );
      // The D&D bot's bard: a voice seat that plays the table's music, ambience
      // and sound effects (dndbot's bard/hoffle_voice.py), like the music bot.
      const isBard = Boolean(
        !isMusicBot &&
          !isRecorder &&
          !isBridge &&
          env.BOT_TOKEN &&
          authorization?.startsWith("Bearer hfl_dnd_") &&
          authorization === `Bearer ${await dndBotToken(env.BOT_TOKEN)}`,
      );
      if (isBard) {
        const stub = hub();
        if (!stub) return new Response("Realtime is not configured.", { status: 503 });
        const target = new URL("https://huddle.hub/socket");
        target.searchParams.set("userId", "bot:bard");
        target.searchParams.set("username", "bard");
        target.searchParams.set("displayName", "The Bard");
        target.searchParams.set("avatar", "🎻");
        target.searchParams.set("color", "#c9a45c");
        target.searchParams.set("bot", "1");
        return stub.fetch(target.toString(), { headers: { upgrade: "websocket" } });
      }
      if (isBridge) {
        const seat = await bridgeSeatIdentity(env.DB, url.searchParams, effectiveBasePath);
        if (!seat) return new Response("Bad Discord account.", { status: 400 });
        const stub = hub();
        if (!stub) return new Response("Realtime is not configured.", { status: 503 });
        const target = new URL("https://huddle.hub/socket");
        target.searchParams.set("userId", seat.userId);
        target.searchParams.set("username", seat.username);
        target.searchParams.set("displayName", seat.displayName);
        target.searchParams.set("avatar", seat.avatar);
        if (seat.avatarUrl) target.searchParams.set("avatarUrl", seat.avatarUrl);
        target.searchParams.set("color", seat.color);
        target.searchParams.set("bridge", "1");
        if (seat.discord) target.searchParams.set("discord", "1");
        // Not "online" anywhere: a Discord seat is a seat, not a presence.
        target.searchParams.set("invisible", "1");
        for (const name of ["resume", "ticket"]) {
          const value = url.searchParams.get(name);
          if (value) target.searchParams.set(name, value.slice(0, 200));
        }
        return stub.fetch(target.toString(), { headers: { upgrade: "websocket" } });
      }

      const user = isMusicBot || isRecorder ? null : await currentUser(request);
      if (!isMusicBot && !isRecorder && !user) {
        return new Response("Unauthorized", { status: 401 });
      }

      const roomParam = url.searchParams.get("room")?.trim().slice(0, 64) || "";
      if (musicApp?.kind === "music" && roomParam) {
        const added = await env.DB!.prepare(
          `SELECT 1 AS ok FROM channels c JOIN server_bots b ON b.server_id = c.server_id
            WHERE c.id = ? AND b.application_id = ? AND b.enabled = 1 LIMIT 1`,
        )
          .bind(roomParam, musicApp.id)
          .first<{ ok: number }>();
        if (!added) return new Response("This server has not added the bot.", { status: 403 });
      }
      const stub = roomParam ? roomHub(roomParam) : hub();
      if (!stub) {
        return new Response("Realtime is not configured.", { status: 503 });
      }

      const target = new URL("https://huddle.hub/socket");
      if (roomParam) target.searchParams.set("room", roomParam);
      target.searchParams.set(
        "userId",
        isRecorder ? "bot:recorder" : isMusicBot ? "bot:music" : user!.id,
      );
      target.searchParams.set(
        "username",
        isRecorder ? "recorder" : isMusicBot ? "musicbot" : user!.username,
      );
      target.searchParams.set(
        "displayName",
        isRecorder
          ? "D&D Session Recorder"
          : isMusicBot
            ? "Music + Watch"
            : user!.display_name,
      );
      target.searchParams.set("avatar", isRecorder ? "REC" : isMusicBot ? "♫" : user!.avatar);
      if (!isMusicBot && !isRecorder && user!.avatar_url) {
        target.searchParams.set("avatarUrl", user!.avatar_url);
      }
      target.searchParams.set(
        "color",
        isRecorder ? "#e14d4d" : isMusicBot ? "#a99af5" : user!.color,
      );
      for (const name of ["resume", "ticket"]) {
        const value = url.searchParams.get(name);
        if (value) target.searchParams.set(name, value.slice(0, 200));
      }
      if (isMusicBot || isRecorder) target.searchParams.set("bot", "1");
      // The music bot's club light feed: a room shard socket kept off the roster.
      if (isMusicBot && roomParam && url.searchParams.get("feed") === "1") target.searchParams.set("feed", "1");
      if (isRecorder) target.searchParams.set("recorder", "1");
      if (!isMusicBot && !isRecorder && user!.status === "invisible") {
        target.searchParams.set("invisible", "1");
      }

      return stub.fetch(target.toString(), {
        headers: { upgrade: "websocket" },
      });
    }

    // ---- Discord-compatible bot surface ----
    // Bots reach these with their own base URL configured, so both the
    // basePath-prefixed and bare forms have to resolve.
    const discordPath = url.pathname.startsWith(`${effectiveBasePath}/api/`)
      ? url.pathname.slice(effectiveBasePath.length)
      : url.pathname.startsWith("/api/")
        ? url.pathname
        : null;

    // A side feature switched off (FEATURES_DISABLED or from /admin) answers
    // here, before any of its code runs. Core chat routes are never in that list.
    const switchedOff =
      discordPath && /^\/api\/[a-z]/.test(discordPath)
        ? disabledFeatureFor(discordPath, await allDisabledFeatures(env))
        : null;
    if (switchedOff) {
      return Response.json(
        { error: `${SIDE_FEATURES[switchedOff]} is turned off right now.`, feature: switchedOff },
        { status: 503, headers: { "Retry-After": "3600" } },
      );
    }

    // One budget per caller across the whole API, before any route runs.
    if (discordPath) {
      const limited = await apiRateLimit(request, discordPath);
      if (limited) return limited;
    }

    if (discordPath === "/api/gateway") {
      if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
        return new Response("Expected a WebSocket upgrade.", { status: 426 });
      }
      const namespace = env.DISCORD_GATEWAY;
      if (!namespace) {
        return new Response("The bot gateway is not configured.", { status: 503 });
      }
      // IDENTIFY carries the token, so the upgrade itself is unauthenticated —
      // exactly as on Discord, where an un-identified socket can do nothing but
      // sit through its heartbeat interval and get closed.
      const stub = namespace.get(namespace.idFromName("discord-gateway"));
      const target = new URL("https://hoffle.gateway/socket");
      for (const [key, value] of url.searchParams) {
        target.searchParams.set(key, value);
      }
      // READY carries resume_gateway_url, and the Durable Object cannot know
      // the public origin a bot reached us on, so it is passed down here.
      target.searchParams.set(
        "resumeUrl",
        `${publicWsOrigin(request)}${effectiveBasePath}/api/gateway`,
      );
      return stub.fetch(target.toString(), {
        headers: { upgrade: "websocket" },
      });
    }

    if (discordPath === "/api/stt/stream") {
      return proxySpeechStream(request, env);
    }

    const discordRest = discordPath?.match(/^\/api\/v(\d+)(\/.*)?$/);
    // v1 is Hoffle's own simpler bot API and stays where it is.
    if (discordRest && discordRest[1] !== "1") {
      const { handleDiscordRest } = await import("../lib/discord/rest");
      const segments = (discordRest[2] || "")
        .split("/")
        .filter(Boolean)
        .map((segment) => decodeURIComponent(segment));
      return handleDiscordRest(request, discordRest[1], segments, effectiveBasePath);
    }

    if (discordPath?.startsWith("/api/cdn/")) {
      const { handleCdn } = await import("../lib/discord/cdn");
      return handleCdn(request, discordPath.slice("/api/cdn".length), effectiveBasePath);
    }

    if (!url.pathname.startsWith(effectiveBasePath)) {
      const target = new URL(request.url);
      const rawHost = request.headers.get("host") || url.host;
      const host = rawHost.split(":")[0].toLowerCase();
      const configuredLandingDomains = (env?.LANDING_DOMAINS || "hoffle.online,www.hoffle.online")
        .split(",")
        .map((d) => d.trim().toLowerCase())
        .filter(Boolean);
      const isLanding = configuredLandingDomains.includes(host);
      // Downloads are a section of the landing page; /download/<platform> are files.
      if (isLanding && /^\/(tr\/)?download\/?$/.test(url.pathname)) {
        const home = url.pathname.startsWith("/tr/") ? "/tr" : "/";
        return new Response(null, { status: 302, headers: { location: `${home}#download` } });
      }
      if (url.pathname === "/" && isLanding) {
        target.pathname = `${effectiveBasePath}/landing`;
      } else if (url.pathname === "/.well-known/hoffle") {
        // Federation: this instance's public key (docs/federation.md).
        target.pathname = `${effectiveBasePath}/api/federation/instance`;
      } else {
        const sub = url.pathname.startsWith("/") ? url.pathname : `/${url.pathname}`;
        target.pathname = `${effectiveBasePath}${sub}`;
      }
      const forwarded = new Request(target, request);
      // The root layout sets <html lang> from this; it can't see the path.
      // The manual at /help is in Turkish first.
      if (isLanding && /^\/(tr|help)(\/|$)/.test(url.pathname)) forwarded.headers.set("x-hoffle-lang", "tr");
      const res = await handler.fetch(forwarded, env as never, ctx as never);
      if (
        isLanding &&
        request.method === "GET" &&
        res.status === 200 &&
        !request.headers.get("rsc") &&
        (url.pathname === "/" ||
          url.pathname === "/tr" ||
          url.pathname === "/vs-discord" ||
          url.pathname === "/tr/vs-discord" ||
          url.pathname === "/dnd" ||
          url.pathname === "/tr/dnd" ||
          url.pathname === "/discover" ||
          url.pathname === "/tr/discover" ||
          url.pathname === "/setup" ||
          url.pathname === "/tr/setup" ||
          url.pathname === "/docs" ||
          url.pathname.startsWith("/docs/") ||
          url.pathname === "/help" ||
          url.pathname.startsWith("/help/") ||
          url.pathname === "/en/help" ||
          url.pathname.startsWith("/en/help/") ||
          url.pathname === "/terms" ||
          url.pathname === "/privacy")
      ) {
        const headers = new Headers(res.headers);
        headers.set("cache-control", "public, max-age=60, s-maxage=300, stale-while-revalidate=86400");
        return new Response(res.body, { status: res.status, statusText: res.statusText, headers });
      }
      return res;
    }

    return handler.fetch(request, env as never, ctx as never);
  }
}

/** User agents of the services that draw link previews in chats and feeds. */
const PREVIEW_BOTS =
  /facebookexternalhit|Facebot|WhatsApp|Twitterbot|Slackbot|Discordbot|TelegramBot|LinkedInBot|Applebot|SkypeUriPreview|redditbot|Iframely|Embedly|vkShare|Pinterest|Mastodon|Bluesky|Googlebot|bingbot/i;

/**
 * Invite links from before /i/CODE point at the app with ?invite=CODE, which
 * is a sign-in screen to a link preview. Preview bots are sent to the invite
 * page instead, so those links show the server's name and picture too.
 */
function invitePreviewRedirect(request: Request, url: URL, basePath: string): Response | null {
  if (request.method !== "GET" || !PREVIEW_BOTS.test(request.headers.get("user-agent") || "")) return null;
  if (url.pathname !== "/" && url.pathname !== basePath && url.pathname !== `${basePath}/`) return null;
  const code = extractInviteCodeFromUrl(url.search);
  if (!code) return null;
  const prefix = url.pathname.startsWith(basePath) ? basePath : "";
  // Relative, so it keeps https: the worker itself only sees plain http.
  return new Response(null, { status: 302, headers: { Location: `${prefix}/i/${encodeURIComponent(code)}` } });
}

/**
 * Live captions through Duyu. The browser streams 16-bit PCM here and gets
 * Duyu's JSON events back; this socket only relays both ways, so the API key
 * never reaches the browser (Duyu's own browser tokens need a signing secret
 * we do not have).
 */
async function proxySpeechStream(request: Request, env: WorkerEnv): Promise<Response> {
  if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
    return new Response("Expected a WebSocket upgrade.", { status: 426 });
  }
  if (!(await currentUser(request))) return new Response("Unauthorized", { status: 401 });
  const key = env.SPEECH_API_KEY?.trim();
  if (!key) return new Response("Speech-to-text is not configured.", { status: 503 });

  const upstream = await fetch(
    `https://${SPEECH_HOST}/v1/audio/stream?key=${encodeURIComponent(key)}`,
    { headers: { upgrade: "websocket" } },
  ).catch(() => null);
  const remote = upstream?.webSocket;
  if (!remote) return new Response("The speech service is unavailable.", { status: 502 });
  remote.accept();

  const [client, socket] = Object.values(new WebSocketPair());
  socket.accept();
  let open = true;
  const closeBoth = (code = 1000, reason = "") => {
    if (!open) return;
    open = false;
    clearTimeout(timer);
    for (const end of [socket, remote]) {
      try {
        end.close(code, reason);
      } catch {
        // Already closed.
      }
    }
  };
  const timer = setTimeout(() => closeBoth(4000, "session limit"), STT_SESSION_MS);
  // Binary frames can arrive as Blobs, which send() would stringify; turning
  // them back into bytes is async, so a chain keeps the audio in order.
  let outgoing: Promise<void> = Promise.resolve();
  socket.addEventListener("message", (event) => {
    const data = event.data as string | ArrayBuffer | Blob;
    outgoing = outgoing.then(async () => {
      try {
        remote.send(data instanceof Blob ? await data.arrayBuffer() : data);
      } catch {
        closeBoth(1011, "upstream gone");
      }
    });
  });
  remote.addEventListener("message", (event) => {
    try {
      socket.send(event.data);
    } catch {
      closeBoth();
    }
  });
  // 1005/1006 are reserved and cannot be sent on; pass a plain close instead.
  const relayClose = (event: CloseEvent) =>
    closeBoth(event.code >= 3000 || event.code === 1000 || event.code === 1011 ? event.code : 1000, event.reason);
  socket.addEventListener("close", relayClose);
  remote.addEventListener("close", relayClose);
  socket.addEventListener("error", () => closeBoth(1011));
  remote.addEventListener("error", () => closeBoth(1011));

  return new Response(null, { status: 101, webSocket: client });
}
