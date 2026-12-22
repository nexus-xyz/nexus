import { botRouteMissing, type BotRunCard } from "@nexus/kit";
import { pauseByHand, said, type BotPause, type Said } from "./bot-said";
import { shownError } from "./shown-error";

export { pauseByHand, type BotPause };

const NEEDS_YOU = "Needs you";

/** The open run: one card, its waking message, and the words `said` gives it. */
export interface OpenBotRun {
  card: BotRunCard;
  waking: string | null;
  words: Said;
}

/** The first card of a newest-first session. No card means no waking line and no words. */
export function openRun(bot: BotPause, cards: readonly BotRunCard[], nowMs: number): OpenBotRun | null {
  const card = cards[0];
  return card ? { card, waking: card.message, words: said(bot, card, cards, nowMs) } : null;
}

/** After Send, the open run is only the card the post returned. */
export function sentRun(bot: BotPause, card: BotRunCard, nowMs: number): OpenBotRun {
  return { card, waking: card.message, words: said(bot, card, [card], nowMs) };
}

/** Needs you when the newest run waits for a decision. */
export function rowMark(runs: readonly { status: string }[]): typeof NEEDS_YOU | null {
  return runs[0]?.status === "needs_decision" ? NEEDS_YOU : null;
}

/** The mark stays as it was when Send returns. The returned card does not choose a new mark. */
export function keepMark(mark: typeof NEEDS_YOU | null, _returned: { status: string }): typeof NEEDS_YOU | null {
  return mark;
}

/** What the phone says when a bot route is missing. It takes no arguments. */
export function botsUnavailable(): string {
  return "Bots are not available yet.";
}

const PAUSED_RESUME = "This bot is paused. Resume it to send a message.";
const PAUSED_WAIT = "This bot is paused. This waits until the pause ends.";
/** When the pause reason is not known, the line promises neither Resume nor a wait. */
const PAUSED_UNKNOWN = "This bot is paused.";

/**
 * What the phone says on the paused bar of a paused bot.
 * A hand pause, or a pause with no reason, offers Resume on the paused bar. Any other pause waits until it ends.
 */
export function botPausedLine(reason?: string | null): string {
  return reason !== undefined && reason !== null && !pauseByHand(reason) ? PAUSED_WAIT : PAUSED_RESUME;
}

/**
 * What the phone says when a paused bot refuses a message (409 bot_paused).
 * With the bot's known reason it says what the paused bar says. Without it, it does not tell the person to Resume,
 * because the pause may be one the system set.
 */
export function pausedRefusalLine(reason?: string | null): string {
  return reason === undefined ? PAUSED_UNKNOWN : botPausedLine(reason);
}

function codeOf(error: unknown): string | undefined {
  return typeof error === "object" && error !== null && "code" in error && typeof error.code === "string" ? error.code : undefined;
}

type ErrorCase = { matches: (status: number, error: unknown) => boolean; line: (pausedReason: string | null | undefined) => string };

/** The phone's own lines for bot errors, checked in order. Any other error uses the phone's usual error line. */
const ERROR_CASES: readonly ErrorCase[] = [
  { matches: (status) => botRouteMissing(status), line: botsUnavailable },
  { matches: (status, error) => status === 409 && codeOf(error) === "bot_paused", line: pausedRefusalLine },
];

/**
 * A missing bot route uses that sentence. A paused bot gets its own line, not Gateway's CLI words
 * ("the bot is paused: resume it first"). Any other status uses the phone's usual error line.
 * `pausedReason` is the open bot's pause reason when the phone knows it.
 */
export function botsErrorLine(status: number, error: unknown, pausedReason?: string | null): string {
  const hit = ERROR_CASES.find((item) => item.matches(status, error));
  return hit ? hit.line(pausedReason) : shownError(error);
}
