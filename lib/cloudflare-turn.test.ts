import { describe, expect, it } from "vitest";
import { cloudflareIceServers } from "./cloudflare-turn";

const answer = {
  iceServers: [
    { urls: ["stun:stun.cloudflare.com:3478", "stun:stun.cloudflare.com:443"] },
    { urls: ["turn:turn.cloudflare.com:3478?transport=udp", "turns:turn.cloudflare.com:443?transport=tcp", "javascript:alert(1)"], username: "u", credential: "c" },
  ],
};

describe("Cloudflare TURN", () => {
  it("asks for a day-long login with the token and keeps only STUN/TURN urls", async () => {
    let seen: { url: string; init: RequestInit } | null = null;
    const fetcher = (async (url: string, init: RequestInit) => {
      seen = { url, init };
      return new Response(JSON.stringify(answer), { status: 201 });
    }) as unknown as typeof fetch;
    const result = await cloudflareIceServers("abcdef0123456789", "secret-token", { fetcher, now: 0 });
    expect(seen!.url).toBe("https://rtc.live.cloudflare.com/v1/turn/keys/abcdef0123456789/credentials/generate-ice-servers");
    expect((seen!.init.headers as Record<string, string>).authorization).toBe("Bearer secret-token");
    expect(JSON.parse(String(seen!.init.body))).toEqual({ ttl: 86400 });
    expect("iceServers" in result && result.iceServers[1]).toEqual({
      urls: ["turn:turn.cloudflare.com:3478?transport=udp", "turns:turn.cloudflare.com:443?transport=tcp"],
      username: "u",
      credential: "c",
    });
    expect("expiresAt" in result && result.expiresAt).toBe(86400 * 1000);
  });

  it("says plainly when the key or token is wrong", async () => {
    const fetcher = (async () => new Response("{}", { status: 401 })) as unknown as typeof fetch;
    expect(await cloudflareIceServers("abcdef0123456789", "nope", { fetcher })).toEqual({
      error: "Cloudflare refused the TURN key: check CLOUDFLARE_TURN_KEY_ID and CLOUDFLARE_TURN_API_TOKEN.",
    });
  });
});
