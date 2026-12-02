import { describe, expect, it } from "vitest";
import {
  agreeToDictation,
  agreeToVoice,
  DICTATION_CONSENT,
  DICTATION_CONSENT_TEXT,
  keptAt,
  VOICE_CONSENT,
  voiceConsentText,
  voiceProviders,
  type Storage,
} from "./dictation-consent";

/** The device's storage as a map, and how many times the question was asked. */
function device(start: Record<string, unknown> = {}) {
  const kept = new Map(Object.entries(start));
  const storage: Storage = {
    load: <T,>(key: string) => kept.get(key) as T | undefined,
    save: (key, value) => void kept.set(key, value),
    removeNow: (key) => void kept.delete(key),
  };
  let asked = 0;
  const answer = (allow: boolean) => async () => (asked++, allow);
  return { kept, storage, answer, asked: () => asked };
}

describe("dictation-consent", () => {
  it("asks before the first dictation, keeps an Allow, and asks again after a decline", async () => {
    const { kept, storage, answer, asked } = device();
    const dictation = keptAt(DICTATION_CONSENT, storage);
    expect(await agreeToDictation(dictation, answer(false))).toBe(false);
    expect(kept.has(DICTATION_CONSENT)).toBe(false);
    expect(await agreeToDictation(dictation, answer(true))).toBe(true);
    expect(kept.get(DICTATION_CONSENT)).toEqual(["assemblyai"]);
    expect(await agreeToDictation(dictation, answer(false))).toBe(true);
    expect(asked()).toBe(2);
  });

  it("asks again after a withdrawal in Privacy, and keeps dictation's and voice mode's apart", async () => {
    const { kept, storage, answer, asked } = device({ [DICTATION_CONSENT]: ["assemblyai"], [VOICE_CONSENT]: ["apple", "elevenlabs"] });
    const dictation = keptAt(DICTATION_CONSENT, storage);
    expect(dictation.withdraw()).toBe(true);
    expect(kept.get(VOICE_CONSENT)).toEqual(["apple", "elevenlabs"]);
    expect(await agreeToDictation(dictation, answer(false))).toBe(false);
    expect(await agreeToVoice("apple", keptAt(VOICE_CONSENT, storage), answer(false))).toBe(true);
    expect(asked()).toBe(1);
  });

  it("says when storage refuses the withdrawal, and still asks until the next Allow", async () => {
    const { storage, answer, asked } = device({ [DICTATION_CONSENT]: ["assemblyai"] });
    const dictation = keptAt(DICTATION_CONSENT, {
      ...storage,
      removeNow: () => {
        throw new Error("SQLITE_BUSY");
      },
    });
    expect(dictation.withdraw()).toBe(false);
    expect(await agreeToDictation(dictation, answer(false))).toBe(false);
    expect(asked()).toBe(1);
  });

  it("asks voice mode again when the voice would go somewhere new", async () => {
    const { storage, answer, asked } = device();
    const voice = keptAt(VOICE_CONSENT, storage);
    expect(await agreeToVoice("device", voice, answer(true))).toBe(true);
    expect(await agreeToVoice("device", voice, answer(false))).toBe(true);
    expect(await agreeToVoice("apple", voice, answer(true))).toBe(true);
    expect(asked()).toBe(2);
    expect(voice.load()).toEqual(["elevenlabs", "apple"]);
  });

  it("names who gets the voice and the answers", () => {
    expect(voiceProviders("device")).toEqual(["elevenlabs"]);
    expect(voiceProviders("android")).toEqual(["android", "elevenlabs"]);
    expect(DICTATION_CONSENT_TEXT.message).toContain("AssemblyAI");
    expect(voiceConsentText("apple").message).toMatch(/Apple.*ElevenLabs/);
  });
});
