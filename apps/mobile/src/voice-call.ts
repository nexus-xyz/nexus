import { DENIED, FAILED, HEARD_NOTHING, NETWORK, PROBLEMS, type VoiceState } from "./voice";

/**
 * A voice call in the composer (boards M1–M5), without React Native: the word the composer shows for each state, how
 * the End pill's dots move, and which problems become a notice above the composer. `voice-composer.tsx` draws them. The
 * phone's call is tap to talk: the mic in the composer is the Talk button. The words are the desktop's
 * (`nexus-desktop-voice/src/composer.rs`).
 */

/**
 * What the call knows besides the engine's state. `muted`: the person muted the call. `working`: the agent runs a step
 * of the turn. `reconnecting`: a send failed at the network and the screen tries again.
 */
export interface CallFlags {
  muted?: boolean;
  working?: boolean;
  reconnecting?: boolean;
}

/** The state word the composer shows in place of its placeholder. */
export function callWord(state: VoiceState, assistant: string, flags: CallFlags = {}): string {
  if (flags.muted) return `Muted. ${assistant} can't hear you`;
  if (flags.reconnecting) return "Reconnecting…";
  if (state === "listening" || state === "interrupted") return "Listening…";
  // The desktop adds "say "status" any time". The phone cannot listen while it thinks, so it does not offer that.
  if (state === "thinking") return flags.working ? "Working on it…" : "Thinking…";
  if (state === "speaking") return `${assistant} is speaking…`;
  if (state === "cant-hear") return "Can't hear you. Check your microphone";
  return "Tap the mic to talk";
}

/**
 * How the dots in the End pill move. `level`: they follow the voice's level (the microphone while it listens, the
 * spoken words while Nexus speaks). `pulse`: a slow pulse while it thinks, works or reconnects. `still`: at rest, in the
 * live colour, while it waits for a tap. `off`: still and grey, when it is muted or cannot hear.
 */
export type CallDots = "level" | "pulse" | "still" | "off";

export function callDots(state: VoiceState, flags: CallFlags = {}): CallDots {
  if (flags.muted || state === "cant-hear") return "off";
  if (flags.reconnecting) return "pulse";
  if (state === "listening" || state === "speaking") return "level";
  if (state === "thinking" || state === "interrupted") return "pulse";
  return "still";
}

/** A notice above the composer: its words and its one action. */
export interface CallNotice {
  title?: string;
  body: string;
  action: "settings" | "text" | "dismiss";
}

/** The Gateway's voice minutes ran out. The call goes on in the phone's own voice, so it does not end as on desktop. */
export const USED_UP: CallNotice = { title: "Voice minutes used up", body: "Nexus speaks in the phone's own voice now.", action: "dismiss" };

/** A send failed at the network, and the screen tries again: the desktop's words. */
export const POOR_CONNECTION: CallNotice = { title: "Poor connection", body: "Nexus may cut out.", action: "text" };

const fromRecognizer = (problem: string) => problem === FAILED || Object.values(PROBLEMS).includes(problem);

/**
 * The notice for the call now. Reconnecting says the connection is poor. A refused microphone opens Settings. The
 * speech service's network error is a poor connection too. Another recognizer error says what happened, and Switch to
 * text ends the call. Hearing nothing needs no notice: the state word says it. A failed ask or a refusal is in the
 * thread already, so it has none either. Used-up voice minutes come last: the person can dismiss that notice.
 */
export function callNotice(problem: string | undefined, flags: CallFlags & { usedUp?: boolean } = {}): CallNotice | undefined {
  if (flags.reconnecting) return POOR_CONNECTION;
  if (problem && problem !== HEARD_NOTHING && fromRecognizer(problem)) {
    if (problem === DENIED) return { body: DENIED, action: "settings" };
    if (problem === NETWORK) return { title: "Poor connection", body: "The phone's speech service did not answer.", action: "text" };
    return { body: problem, action: "text" };
  }
  return flags.usedUp ? USED_UP : undefined;
}
