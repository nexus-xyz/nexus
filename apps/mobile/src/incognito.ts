import type { ChatHistoryTurn, CreateChatSessionRequest, SendChatMessageRequest } from "@nexus/kit";

/**
 * The rules of an incognito chat on the phone. Gateway keeps no message and no title of it, so the phone holds the
 * transcript in memory only, sends it back with each message, and writes none of it to the device: no `cache:`,
 * `draft:` or `place:` key. It ends when the person leaves it, starts a new chat, or after 30 minutes idle.
 */

/** How long an incognito chat lives with no activity, in the foreground or not. */
export const IDLE_MS = 30 * 60 * 1000;
/** The most prior turns a message carries (Gateway's limit). */
export const HISTORY_LIMIT = 100;

export const ANNOUNCE_ON = "Incognito on. This chat will not be saved.";
export const ANNOUNCE_OFF = "Incognito off.";
/** Why a model is locked in an incognito chat: none of its hosts keeps zero data. */
export const HOST_KEEPS = "The host keeps requests";

/**
 * The toggle, from the organization's `incognito` setting: hidden while Gateway does not report it or reports `off`,
 * optional for `allowed`, and on for every new chat for `required`.
 */
export type IncognitoToggle = "hidden" | "optional" | "required";

export function incognitoToggle(policy: unknown): IncognitoToggle {
  if (policy === "allowed") return "optional";
  if (policy === "required") return "required";
  return "hidden";
}

/** One stored value, as `useStored` gives it. */
export interface Kept<T> {
  load: () => T | undefined;
  save: (value: T) => void;
  remove: () => void;
}

/** `store` for a normal chat; for an incognito one, a store that reads nothing and writes nothing. */
export function inMemoryOnly<T>(store: Kept<T>, incognito: boolean): Kept<T> {
  return incognito ? { load: () => undefined, save: () => undefined, remove: () => undefined } : store;
}

/** Leaving asks first only when the incognito chat has messages: an empty one has nothing to lose. */
export function confirmsLeave(incognito: boolean, messages: readonly unknown[]): boolean {
  return incognito && messages.length > 0;
}

type Turn = { id: string; role: "user" | "assistant"; content: string; status: string };

/**
 * A question or answer still being sent, or one that failed or stopped, has the screen's own id. Gateway never ran
 * that turn to the end, so it stays out of the history.
 */
const UNSETTLED = /^(question|answer|error)(-|$)/;

/** The prior turns Gateway reads for the next answer: settled ones with words, oldest first, the last 100. */
export function incognitoHistory(messages: readonly Turn[]): ChatHistoryTurn[] {
  return messages
    .filter((m) => !UNSETTLED.test(m.id) && m.status === "complete" && m.content.trim())
    .slice(-HISTORY_LIMIT)
    .map(({ role, content }) => ({ role, content }));
}

/** A new session's body: incognito only when asked, so a Gateway without incognito chats reads the same body. */
export function createBody(base: CreateChatSessionRequest, incognito: boolean): CreateChatSessionRequest {
  return incognito ? { ...base, incognito: true } : base;
}

/** A message's body: an incognito one carries the prior turns, since Gateway keeps none. */
export function messageBody(base: SendChatMessageRequest, incognito: boolean, prior: readonly Turn[]): SendChatMessageRequest {
  return incognito ? { ...base, history: incognitoHistory(prior) } : base;
}

/** Whether an incognito chat last active at `lastActive` has ended by `now`. */
export const idleOver = (lastActive: number, now: number) => now - lastActive >= IDLE_MS;

/** Why the model picker locks `model` in this chat, if it does. A catalog that does not say `zdr` locks nothing. */
export const lockReason = (incognito: boolean, model: { zdr?: boolean }) => (incognito && model.zdr === false ? HOST_KEEPS : undefined);

/** The composer's placeholder in an incognito chat. */
export const privatePlaceholder = (hasMessages: boolean) => (hasMessages ? "Reply privately" : "Ask privately");
