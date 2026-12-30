/**
 * The bar over the composer when the person's plan stopped the last turn at its usage limit. The phone's copy of
 * `crates/nexus-view-models/src/limit.rs`; both play `crates/nexus-view-models/fixtures/limit.json`. Change the rules
 * there and here together.
 */

import type { SessionRow } from "./types";

/** The label of the button that goes on at once. It sends `CONTINUE` with `sendSessionMessage`. */
export const CONTINUE_NOW = "Continue now";
export const CONTINUE = "Continue where you left off.";

export interface LimitBar {
  /** When the limit resets, in ms since 1970. Absent: nobody knows. */
  resetsAt?: number;
  /** The session goes on by itself then. */
  scheduled: boolean;
  /** The other button. A press sends `sends` as `continueAtReset`, with `updateSession`. */
  atReset?: { label: string; sends: boolean };
}

/** A session that starts, and the two final states, which take no more messages. */
const NO_BAR: readonly string[] = ["starting", "stopped", "failed"];

type Row = Pick<SessionRow, "state" | "archived" | "busy" | "openPrompts" | "limited">;

/** Undefined while a turn runs, and in a session that takes no more messages. */
export function limitBar(row: Row): LimitBar | undefined {
  if (!row.limited || row.archived || row.busy || row.openPrompts > 0 || NO_BAR.includes(row.state)) return undefined;
  const { scheduled } = row.limited;
  const resetsAt = Date.parse(row.limited.resetsAt ?? "");
  if (Number.isNaN(resetsAt)) return { scheduled };
  const atReset = scheduled ? { label: "Don't continue at reset", sends: false } : { label: "Continue at reset", sends: true };
  return { resetsAt, scheduled, atReset };
}

/** What the bar says. `when` is `resetsAt` as the app writes a time, such as "today at 3:40 PM". */
export function limitText(bar: LimitBar, when: string): string {
  const stopped = "Your plan's usage limit stopped this turn.";
  if (bar.resetsAt === undefined) return stopped;
  return bar.scheduled ? `${stopped} It continues by itself ${when}.` : `${stopped} It resets ${when}.`;
}
