"use client";

import { useState } from "react";
import { Mic } from "lucide-react";
import { CHARACTER_RACES, designCharacterVoice, measureVoice, type CharacterRace, type CharacterVoice } from "../../lib/voice-effects";
import type { MicSettings } from "../../lib/mic-chain";
import { useI18n } from "../../lib/i18n-context";

const MEASURE_SECONDS = 10;

/**
 * The character voice: pick your character's race, let it listen to you for a
 * few seconds, and your own voice is fitted toward theirs (pitch, tone, room).
 * Try it with the mic test below; everyone in the call hears it once saved.
 */
export function CharacterVoicePanel({ settings, onChange, micId }: {
  settings: MicSettings;
  onChange: (next: Partial<MicSettings>) => void;
  micId: string;
}) {
  const { t } = useI18n();
  const voice = settings.characterVoice ?? null;
  const [race, setRace] = useState<CharacterRace>(voice?.race ?? "human");
  const [measuring, setMeasuring] = useState<number | null>(null);
  const [error, setError] = useState("");

  const apply = (next: CharacterVoice) => onChange({ characterVoice: next });
  const pickRace = (value: CharacterRace) => {
    setRace(value);
    apply(designCharacterVoice(value, voice?.measured ?? null));
  };
  const measure = async () => {
    setError("");
    setMeasuring(0);
    try {
      const found = await measureVoice(micId || undefined, MEASURE_SECONDS, setMeasuring);
      if (!found.pitchHz) {
        setError(t("settings.voice.character.noVoice"));
        return;
      }
      apply(designCharacterVoice(race, { pitchHz: found.pitchHz, brightnessHz: found.brightnessHz }));
    } catch {
      setError(t("settings.voice.character.noMic"));
    } finally {
      setMeasuring(null);
    }
  };

  const signed = (value: number, unit: string) => `${value > 0 ? "+" : ""}${value}${unit}`;
  return (
    <div className="character-voice">
      <label className="appearance-switch">
        <span>
          <strong>{t("settings.voice.character.race")}</strong>
          <small>{t("settings.voice.character.raceHint")}</small>
        </span>
        <select className="voice-effect-select" value={race} onChange={(event) => pickRace(event.target.value as CharacterRace)}>
          {CHARACTER_RACES.map((id) => (
            <option key={id} value={id}>{t(`settings.voice.character.races.${id}` as Parameters<typeof t>[0])}</option>
          ))}
        </select>
      </label>
      <div className="character-voice-measure">
        <button type="button" className="secondary-button" onClick={() => void measure()} disabled={measuring !== null}>
          <Mic size={14} />
          {measuring !== null
            ? t("settings.voice.character.listening", { percent: Math.round(measuring * 100) })
            : voice?.measured ? t("settings.voice.character.measureAgain") : t("settings.voice.character.measure")}
        </button>
        <small className="modal-hint">
          {measuring !== null ? t("settings.voice.character.speak") : t("settings.voice.character.private")}
        </small>
      </div>
      {error && <p className="modal-hint character-voice-error">{error}</p>}
      {voice && (
        <p className="modal-hint character-voice-summary">
          {voice.measured
            ? t("settings.voice.character.yours", { hz: voice.measured.pitchHz, bright: voice.measured.brightnessHz })
            : t("settings.voice.character.notMeasured")}
          {" "}
          {t("settings.voice.character.result", {
            pitch: signed(voice.pitch, " st"),
            low: signed(voice.low, " dB"),
            high: signed(voice.high, " dB"),
          })}
          {voice.room ? ` ${t("settings.voice.character.withRoom")}` : ""}
          {voice.double ? ` ${t("settings.voice.character.withDouble")}` : ""}
        </p>
      )}
    </div>
  );
}
