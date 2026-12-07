import { agreeTo, withdrawable, type Agreed } from "./ai-consent";
import { HEARING_TEXT, type Hearing } from "./voice";

/**
 * App Review 5.1.2(i): dictation streams the voice to AssemblyAI, a speech-to-text provider, and voice mode sends the
 * voice to the phone's recognizer and the spoken answers' text to ElevenLabs. Each asks once, before the microphone
 * opens, as `ai-consent.ts` asks before the first chat send. An Allow is kept on the device under its own `consent:` key,
 * so it goes on sign-out, until the person withdraws it in Privacy.
 */
export const DICTATION_CONSENT = "consent:dictation:v1";
export const VOICE_CONSENT = "consent:voice-mode:v1";

/** Where dictation's audio goes. */
export const SPEECH_TO_TEXT = "assemblyai";
/** Who says voice mode's answers aloud, when the Gateway has a voice. */
export const TEXT_TO_SPEECH = "elevenlabs";

/** The question before the first dictation. */
export const DICTATION_CONSENT_TEXT = {
  title: "Send your voice to AssemblyAI?",
  message:
    "To type what you say, Nexus sends your voice to AssemblyAI, a speech-to-text provider, while you dictate. AssemblyAI turns it into text and keeps no audio. You can withdraw this in Privacy.",
};

/** Who voice mode sends to: the recognizer that hears the voice, unless the phone does it, and the answers' voice. */
export const voiceProviders = (where: Hearing): string[] => (where === "device" ? [TEXT_TO_SPEECH] : [where, TEXT_TO_SPEECH]);

/** The question before the first voice mode: where the voice goes, and where the answers' text goes. */
export function voiceConsentText(where: Hearing): { title: string; message: string } {
  return {
    title: "Talk to Nexus",
    message: `${HEARING_TEXT[where]} To say the answers aloud, Nexus may send their text to ElevenLabs, a text-to-speech provider. You can withdraw this in Privacy.`,
  };
}

/** The device's storage, as `store.ts` gives it. `removeNow` throws when storage refuses. */
export interface Storage {
  load<T>(key: string): T | undefined;
  save(key: string, value: unknown): void;
  removeNow(key: string): void;
}

/** One kept consent under `key`, withdrawable as the AI providers' is. */
export const keptAt = (key: string, storage: Storage) =>
  withdrawable({ load: () => storage.load<string[]>(key), save: (providers) => storage.save(key, providers), remove: () => storage.removeNow(key) });

/** Whether dictation may start: at once after an Allow, else `ask` shows the question. */
export const agreeToDictation = (kept: Agreed, ask: () => Promise<boolean>) => agreeTo([SPEECH_TO_TEXT], kept, ask);

/** Whether voice mode may listen: it asks again when the voice would go somewhere new (on the phone, then to Apple). */
export const agreeToVoice = (where: Hearing, kept: Agreed, ask: () => Promise<boolean>) => agreeTo(voiceProviders(where), kept, ask);
