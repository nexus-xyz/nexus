/**
 * What a bot's run says on the phone: a word for its state, and the line under it.
 * Copied from `said` in `crates/nexus-desktop-models/src/bots_run_state.rs`. Times are read the way `epoch_ms` reads
 * them (`crates/nexus-desktop-services/src/model.rs`), not with `Date.parse`. This returns words only.
 */

import type { BotPausedReason, BotRunStatus } from "@nexus/kit";

/** One card `said` reads. The call's `cards` holds every card in the chat, including this one. */
export interface SaidCard {
  status: BotRunStatus;
  outcomeLine: string | null;
  queuedAt: string;
  startedAt: string | null;
  message: string | null;
}

/** The word for a run's state, and the line under it. `line` is null when the desktop function returns None. */
export interface Said {
  word: string;
  line: string | null;
}

/** The longest a start normally takes. */
const SLOW_START_MS = 2 * 60_000;

/** The longest a run waits and still starts. A longer wait is too late. */
const MAX_WAIT_MS = 6 * 60 * 60_000;

/** A bot's pause, as the phone reads it. */
export interface BotPause {
  paused: boolean;
  pausedReason: BotPausedReason | null;
}

/** A pause a person set (owner, admin), which Resume can lift. The system lifts the others itself. */
export function pauseByHand(reason: BotPausedReason | null | undefined): boolean {
  return reason === "owner" || reason === "admin";
}

type StateLine = [word: string, line: string | null];

/** What `card`'s run of `bot` says at `nowMs`. `cards` are the chat's cards, this one too. */
export function said(bot: BotPause, card: SaidCard, cards: readonly SaidCard[], nowMs: number): Said {
  const [word, line] = stateLine(bot, card, cards, nowMs);
  return { word, line: card.outcomeLine ?? line };
}

const UNKNOWN_STATE: StateLine = ["Unknown state", null];

/** The words for each status but `queued`, which depends on the bot and the chat. */
const LINES: Readonly<Record<string, (card: SaidCard) => StateLine>> = {
  running: () => ["Working…", "It is working on it."],
  done: () => ["Done", null],
  failed: (card) =>
    startedTooLate(card)
      ? ["Not started", again(card, "It waited more than 6 hours, so it did not run.")]
      : ["Failed", again(card, "It stopped before it could answer.")],
  needs_decision: () => ["Needs your decision", null],
  cancelled: () => ["Cancelled", null],
  expired: (card) => ["Expired", again(card, "It stopped before it could answer.")],
};

function stateLine(bot: BotPause, card: SaidCard, cards: readonly SaidCard[], nowMs: number): StateLine {
  return card.status === "queued" ? queued(bot, card, cards, nowMs) : (LINES[card.status] ?? (() => UNKNOWN_STATE))(card);
}

type QueuedStep = (bot: BotPause, card: SaidCard, cards: readonly SaidCard[], nowMs: number) => StateLine | undefined;

/** Hold, then any running card, then overdue, else the short queue. */
const QUEUED_STEPS: readonly QueuedStep[] = [
  (bot) =>
    held(bot)
      ? ["On hold", pauseByHand(bot.pausedReason) ? "The bot is paused. Resume it to start this." : "The bot is paused. This waits until the pause ends."]
      : undefined,
  (_bot, _card, cards) => (cards.some((other) => other.status === "running") ? ["Waiting", "It starts when the current run ends."] : undefined),
  (_bot, card, _cards, nowMs) =>
    overdue(card, nowMs)
      ? ["Not started", `Nothing has started it for ${waited(waitedMs(card, nowMs))}. It is still in line, so you don't need to send it again.`]
      : undefined,
];

const SHORT_QUEUE: StateLine = ["Queued", "It starts soon."];

function queued(bot: BotPause, card: SaidCard, cards: readonly SaidCard[], nowMs: number): StateLine {
  return QUEUED_STEPS.map((step) => step(bot, card, cards, nowMs)).find((line) => line !== undefined) ?? SHORT_QUEUE;
}

/** A pause holds queued runs, except a quota pause, which stops new triggers only. */
function held(bot: BotPause): boolean {
  return bot.paused && bot.pausedReason !== "quota";
}

/** `line`, and for a message what the person can do. A trigger's run has no message to send again. */
function again(card: SaidCard, line: string): string {
  return typeof card.message === "string" ? `${line} Send the message again to retry.` : line;
}

function overdue(card: SaidCard, nowMs: number): boolean {
  return card.status === "queued" && waitedMs(card, nowMs) >= SLOW_START_MS;
}

function startedTooLate(card: SaidCard): boolean {
  const started = card.startedAt === null ? null : epochMs(card.startedAt);
  return started !== null && waitedMs(card, started) > MAX_WAIT_MS;
}

/** How long the run had waited at `atMs`. Zero when its queued time does not read, or when the clock is behind. */
function waitedMs(card: SaidCard, atMs: number): number {
  const queuedAt = epochMs(card.queuedAt);
  return queuedAt === null ? 0 : Math.max(atMs - queuedAt, 0);
}

/** The units a wait is said in, smallest first. `under` is the minute count below which the unit is used. */
const WAIT_UNITS: readonly { under: number; count: (minutes: number) => number; unit: string }[] = [
  { under: 60, count: (minutes) => Math.max(minutes, 1), unit: "minute" },
  { under: 1_440, count: (minutes) => Math.floor(minutes / 60), unit: "hour" },
];
const WAIT_DAYS = { count: (minutes: number) => Math.floor(minutes / 1_440), unit: "day" };

/** A wait in its largest whole unit: "1 minute", "5 hours", "2 days". */
function waited(ms: number): string {
  const minutes = Math.floor(ms / 60_000);
  const picked = WAIT_UNITS.find((item) => minutes < item.under) ?? WAIT_DAYS;
  const count = picked.count(minutes);
  return `${count} ${picked.unit}${count === 1 ? "" : "s"}`;
}

/** An RFC 3339 time in milliseconds since 1970, read as UTC to the second. A zone suffix is not applied. */
function epochMs(at: string): number | null {
  const day = epochDay(at);
  const clock = at.length >= 19 ? at.slice(11, 19) : "00:00:00";
  const parts = clock.split(":");
  const hours = readInt(parts[0]);
  const minutes = readInt(parts[1]);
  const seconds = readInt(parts[2]);
  return day === null || hours === null || minutes === null || seconds === null
    ? null
    : (day * 86_400 + hours * 3_600 + minutes * 60 + seconds) * 1_000;
}

function epochDay(at: string): number | null {
  const parts = at.slice(0, 10).split("-");
  const yearPart = readInt(parts[0]);
  const month = readInt(parts[1]);
  const day = readInt(parts[2]);
  const reads = at.length >= 10 && yearPart !== null && month !== null && day !== null;
  const inRange = month !== null && day !== null && month >= 1 && month <= 12 && day >= 1 && day <= 31;
  return reads && inRange && yearPart !== null && month !== null && day !== null ? civilDay(yearPart, month, day) : null;
}

/** Days since 1970-01-01 of a civil date, by Howard Hinnant's algorithm. */
function civilDay(yearPart: number, month: number, day: number): number {
  const year = month <= 2 ? yearPart - 1 : yearPart;
  const era = Math.floor(year / 400);
  const yearOfEra = year - era * 400;
  const dayOfYear = Math.floor((153 * (month > 2 ? month - 3 : month + 9) + 2) / 5) + day - 1;
  const dayOfEra = yearOfEra * 365 + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100) + dayOfYear;
  return era * 146_097 + dayOfEra - 719_468;
}

function readInt(part: string | undefined): number | null {
  return part === undefined || !/^-?\d+$/.test(part) ? null : Number(part);
}
