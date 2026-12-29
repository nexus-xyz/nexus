import { DENIED, FAILED, HEARD_NOTHING, NETWORK, PROBLEMS, type VoiceState } from "./voice";

/**
 * A voice call in the composer (boards M1–M5), without React Native: the word the composer shows for each state, how
 * the End pill's dots move, and which engine problems become a notice above the composer. `voice-composer.tsx` draws
 * them. The phone's call is tap to talk: the mic in the composer is the Talk button.
 */

/** The state word the composer shows in place of its placeholder. */
export function callWord(state: VoiceState, assistant: string): string {
  if (state === "listening" || state === "interrupted") return "Listening…";
  if (state === "thinking") return "Thinking…";
  if (state === "speaking") return `${assistant} is speaking…`;
  if (state === "cant-hear") return "Can't hear you. Check your microphone";
  return "Tap the mic to talk";
}

/**
 * How the dots in the End pill move. `level`: they follow the voice's level (the microphone while it listens, the
 * spoken words while Nexus speaks). `pulse`: a slow pulse while it thinks. `still`: at rest, in the live colour, while
 * it waits for a tap. `off`: still and grey, when it cannot hear.
 */
export type CallDots = "level" | "pulse" | "still" | "off";

export function callDots(state: VoiceState): CallDots {
  if (state === "listening" || state === "speaking") return "level";
  if (state === "thinking" || state === "interrupted") return "pulse";
  if (state === "cant-hear") return "off";
  return "still";
}

/** A notice above the composer: its words and its one action. */
export interface CallNotice {
  title?: string;
  body: string;
  action: "settings" | "text";
}

const fromRecognizer = (problem: string) => problem === FAILED || Object.values(PROBLEMS).includes(problem);

/**
 * The notice for the engine's problem line. A refused microphone opens Settings. The speech service's network error is
 * a poor connection. Another recognizer error says what happened, and Switch to text ends the call. Hearing nothing
 * needs no notice: the state word says it. A failed ask or a refusal is in the thread already, so it has none either.
 */
export function callNotice(problem: string | undefined): CallNotice | undefined {
  if (!problem || problem === HEARD_NOTHING || !fromRecognizer(problem)) return undefined;
  if (problem === DENIED) return { body: DENIED, action: "settings" };
  if (problem === NETWORK) return { title: "Poor connection", body: "The phone's speech service did not answer.", action: "text" };
  return { body: problem, action: "text" };
}
