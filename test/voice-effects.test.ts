import { afterEach, beforeEach, describe, expect, it } from "vitest";

// mic-chain reads and writes window.localStorage; the suite runs in node.
const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  (globalThis as unknown as { window: unknown }).window = {
    localStorage: {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => void store.set(key, value),
    },
  };
});
afterEach(() => {
  delete (globalThis as unknown as { window?: unknown }).window;
});

describe("voice effects setting", () => {
  it("defaults to no effect", async () => {
    const { readMicSettings } = await import("../app/lib/mic-chain");
    expect(readMicSettings().voiceEffect).toBe("none");
  });

  it("saves and reads back an effect", async () => {
    const { readMicSettings, writeMicSettings } = await import("../app/lib/mic-chain");
    writeMicSettings({ voiceEffect: "vampire" });
    expect(readMicSettings().voiceEffect).toBe("vampire");
    writeMicSettings({ voiceEffect: "gramophone" });
    expect(readMicSettings().voiceEffect).toBe("gramophone");
  });

  it("ignores an unknown saved value", async () => {
    const { readMicSettings } = await import("../app/lib/mic-chain");
    store.set("huddle-voice-effect", "chipmunk");
    expect(readMicSettings().voiceEffect).toBe("none");
  });

  it("lists every effect with a label", async () => {
    const { VOICE_EFFECTS } = await import("../app/lib/voice-effects");
    expect(VOICE_EFFECTS.map((effect) => effect.id)).toEqual(["none", "singer", "vampire", "gramophone", "character"]);
  });

  it("keeps a character voice, rebuilt from its race and measurement", async () => {
    const { readMicSettings, writeMicSettings } = await import("../app/lib/mic-chain");
    const { designCharacterVoice } = await import("../app/lib/voice-effects");
    const voice = designCharacterVoice("dwarf", { pitchHz: 150, brightnessHz: 2000 });
    writeMicSettings({ voiceEffect: "character", characterVoice: voice });
    const back = readMicSettings();
    expect(back.voiceEffect).toBe("character");
    expect(back.characterVoice).toEqual(voice);
    // A hand-edited value cannot push the voice past what the race allows.
    store.set("huddle-character-voice", JSON.stringify({ ...voice, pitch: -40 }));
    expect(readMicSettings().characterVoice?.pitch).toBe(voice.pitch);
    writeMicSettings({ characterVoice: null });
    expect(readMicSettings().characterVoice).toBeNull();
  });
});
