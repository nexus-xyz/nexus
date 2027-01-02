import type { SessionEvent } from "@nexus/kit";
import type { OpenedEvent, SyncedLimitStop } from "@nexus/kit/synced-sessions";
import { agentName } from "./code-sessions";

/**
 * The rows over a Code session's composer after its last turn stopped short, as the desktop app shows them
 * (`LimitBar.tsx` and `ContinueBar.tsx`): the plan's usage limit, with Continue now and Continue at reset, or an
 * interrupted turn, with Continue. No React Native, so vitest runs it.
 */

/** What Continue and Continue now send: the desktop's words (`nexus-session-types` `limit_stop::CONTINUE`). */
export const CONTINUE = "Continue where you left off.";
export const CONTINUE_TEXT = "The agent stopped before it finished this turn.";

export interface LimitRow {
  text: string;
  /** "Continue now" shows. Not while only paid credits could go on before the reset: the phone can't pick that payer. */
  continueNow: boolean;
  /** The other button, and the `on` a press sends as `continueAtReset`. Absent when nobody knows the reset time. */
  atReset?: { label: string; on: boolean };
}

/** The limit stop the runner sealed with the newest event that opened. */
export function limitStopOf(events: readonly OpenedEvent[]): SyncedLimitStop | undefined {
  let newest: Extract<OpenedEvent, { state: "open" }> | undefined;
  for (const event of events) if (event.state === "open" && (!newest || event.seq > newest.seq)) newest = event;
  return newest?.thread.limited;
}

/** The plan's name: "Claude" of Claude Code, "ChatGPT" of Codex. */
export function planOf(agent: string | null | undefined): string {
  return agent === "claude" ? "Claude" : agent === "codex" ? "ChatGPT" : agentName(agent ?? null) ?? "Your";
}

/** "at 3:40 PM" today, "tomorrow at 9:00 AM", "Fri at 9:00 AM" within the week, else "Nov 14 at 9:00 AM". */
export function resetsSoon(at: number, now: number, timeZone?: string): string {
  const part = (ms: number, options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat("en-US", { ...options, timeZone }).format(ms);
  // Newer ICU data puts a narrow no-break space before AM and PM.
  const time = part(at, { hour: "numeric", minute: "2-digit", hour12: true }).replace(/\s/g, " ");
  const date = (ms: number) => Date.parse(`${part(ms, { year: "numeric", month: "2-digit", day: "2-digit" })} UTC`);
  const days = Math.round((date(at) - date(now)) / 86_400_000);
  if (days <= 0) return `at ${time}`;
  if (days === 1) return `tomorrow at ${time}`;
  if (days < 7) return `${part(at, { weekday: "short" })} at ${time}`;
  return `${part(at, { month: "short", day: "numeric" })} at ${time}`;
}

/** The turn that ended last ended complete: with paid credits, only what the person sends next waits. */
function lastTurnDone(events: readonly SessionEvent[]): boolean {
  for (let i = events.length - 1; i >= 0; i--) {
    const event = events[i]!;
    if (event.kind === "turnEnd") return event.status === "completed";
  }
  return false;
}

/** The limit row, or undefined while a turn runs or with no stop. `now` is ms since 1970. */
export function limitRow(stop: SyncedLimitStop | undefined, input: { agent: string | null | undefined; running: boolean; events: readonly SessionEvent[]; now: number; timeZone?: string }): LimitRow | undefined {
  if (!stop || input.running) return undefined;
  const ends = stop.resetsAt !== null && stop.resetsAt > input.now ? stop.resetsAt : undefined;
  const credits = stop.credits && ends !== undefined;
  const whole = credits && lastTurnDone(input.events);
  const when = stop.resetsAt === null ? "" : ` ${stop.scheduled && !whole ? "Continues" : "Resets"} ${resetsSoon(stop.resetsAt, input.now, input.timeZone)}.`;
  const atReset = whole || stop.resetsAt === null ? undefined : stop.scheduled ? { label: "Don't continue at reset", on: false } : { label: "Continue at reset", on: true };
  return { text: `${planOf(input.agent)} plan used up.${when}`, continueNow: !credits, ...(atReset ? { atReset } : {}) };
}

/** The Continue row shows after a turn that ended interrupted since the person's last message, while nothing runs. */
export function continueShown(events: readonly SessionEvent[], running: boolean, limited: boolean): boolean {
  if (running || limited) return false;
  for (let i = events.length - 1; i >= 0; i--) {
    const event = events[i]!;
    if (event.kind === "user") return false;
    if (event.kind === "turnEnd" && event.status === "interrupted") return true;
  }
  return false;
}
