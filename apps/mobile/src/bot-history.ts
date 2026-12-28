import { centsText, type Bot, type BotRunStatus, type BotTrigger, type RunCard } from "@nexus/kit";
import { runLine, waitWords } from "@/bot-run-line";
import { triggerTitle } from "@/bot-triggers";

/**
 * The words of a bot's History, as the desktop's `bots_history.rs` puts them: each run's state, what woke it, how it
 * ended, when, how long it took and what it cost.
 */

/** A run's state, as the desktop's status mark names it. */
export const HISTORY_STATUS: Record<BotRunStatus, string> = {
  queued: "Waiting to start", running: "Running", done: "Done", failed: "Failed", needs_decision: "Needs you",
  cancelled: "Cancelled", expired: "Expired", unknown: "Unknown",
};

const ms = (time: string | undefined) => {
  const at = time ? Date.parse(time) : NaN;
  return Number.isFinite(at) ? at : undefined;
};

/** What woke `run`: its trigger's title, the message itself, or its source. */
export function wokeBy(run: Pick<RunCard, "triggerId" | "message" | "source">, triggers: readonly BotTrigger[] | undefined): string {
  const trigger = run.triggerId ? triggers?.find((one) => one.id === run.triggerId) : undefined;
  if (trigger) return triggerTitle(trigger);
  if (run.message) return `“${run.message}”`;
  switch (run.source) {
    case "time":
      return "Schedule";
    case "github":
      return "A GitHub event";
    case "chat":
    case "mention":
      return "A message";
    case "bot":
      return "Message from another bot";
    case "manual":
      return "Run now";
    default:
      return "A trigger";
  }
}

/** How `run` ended, or what it waits for: its outcome line first, as the desktop's Outcome column. */
export function outcome(bot: Pick<Bot, "paused" | "pausedReason">, run: RunCard, runs: readonly RunCard[], now: number): string {
  if (run.outcomeLine) return run.outcomeLine;
  const line = runLine(bot, run, runs, now);
  if (line.kind === "note") return line.title;
  switch (run.status) {
    case "running":
      return "Working…";
    case "queued":
      return "Waiting to start";
    case "cancelled":
      return "Cancelled";
    default:
      return HISTORY_STATUS[run.status];
  }
}

/** How long `run` took, or has worked so far; undefined before it starts. */
export function took(run: Pick<RunCard, "startedAt" | "endedAt">, now: number): string | undefined {
  const started = ms(run.startedAt);
  if (started === undefined) return undefined;
  return waitWords((ms(run.endedAt) ?? now) - started);
}

/** What `run` cost: undefined when nothing, "<$0.01" under a cent. */
export function cost(spendMicros: number): string | undefined {
  if (spendMicros <= 0) return undefined;
  return spendMicros < 10_000 ? "<$0.01" : centsText(spendMicros);
}

/**
 * When, in local time and the device's own clock and date order, as the app's other times: "Today, 9:05 AM" or
 * "Yesterday, 18:21", then "Tue, Dec 16, 5:12 PM". `locale` is for tests; the app passes none, which means the device's.
 */
export function when(time: string, now: number, locale?: string): string {
  const at = new Date(time);
  if (Number.isNaN(at.getTime())) return "";
  const locales = locale ? [locale] : [];
  const clock = at.toLocaleTimeString(locales, { hour: "numeric", minute: "2-digit" });
  const day = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  if (day(at) === day(new Date(now))) return `Today, ${clock}`;
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  if (day(at) === day(yesterday)) return `Yesterday, ${clock}`;
  return `${at.toLocaleDateString(locales, { weekday: "short", day: "numeric", month: "short" })}, ${clock}`;
}

/** A run's line under its outcome: when, what woke it, how long it took and its cost. */
export function historyDetail(run: RunCard, triggers: readonly BotTrigger[] | undefined, now: number): string {
  return [when(run.startedAt ?? run.queuedAt, now), wokeBy(run, triggers), took(run, now), cost(run.spendMicros)].filter(Boolean).join(" · ");
}
