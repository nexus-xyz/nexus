/**
 * The Assistant's routines, as every app reads them. A routine is a prompt the Assistant runs on a schedule, such as
 * "every morning, summarize what my PRs need". Each run's result is kept to read.
 *
 * - `GET /agent/routines` answers `AgentRoutineList`: the routines in the order they were kept, and the most a person keeps.
 * - `GET /agent/routines/{id}` answers `AgentRoutineDetail`: the routine and its runs, newest first, at most 20.
 * - `POST /agent/routines` with an `AgentRoutineProposal` (Keep) answers 201 `{ routine }`. A trial run starts right
 *   after; its result shows in `lastRun` (`dry: true`) a few seconds later.
 * - `DELETE /agent/routines/{id}` answers `{ deleted: true }`.
 * - A routine starts as a proposal: the chat answers a notice (`topic: "routines"`, `state: "proposed"`) that carries
 *   it ([`noticeRoutineProposal`]). Nothing is kept until Keep. The proposal's zone is UTC; an app sends Keep with the
 *   device's zone ([`routineKeepBody`]).
 * - The API answers 503 `routines_off` while it keeps none, and an older API 404: both read as off ([`routinesOff`]).
 *
 * Each reader is strict: a body that is not one is undefined, and a row that is not one is left out.
 */
import type { AgentMessage } from "./agent-chat";
import type { RoutineDay } from "./api";

export const AGENT_ROUTINES_PATH = "/agent/routines";

/** A routine's id: `r` and its number, 1 to 9999. */
export const AGENT_ROUTINE_ID = /^r[1-9]\d{0,3}$/;

/** The days a time of day may run on, in week order (`RoutineDay` is Gateway routines' own). */
export const AGENT_ROUTINE_DAYS: readonly RoutineDay[] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/** The shortest and the longest interval, in seconds: 10 minutes and 7 days. */
export const ROUTINE_EVERY_MIN = 600;
export const ROUTINE_EVERY_MAX = 7 * 24 * 3600;

/** The longest text a run keeps. */
export const ROUTINE_RUN_TEXT_CHARS = 4_000;

/** A time of day ("HH:MM", 24-hour) on some days (every day without `days`), or an interval. */
export type AgentRoutineSchedule = { at: string; days?: RoutineDay[]; timezone: string } | { everySeconds: number; timezone: string };

export type AgentRoutineOutcome = "done" | "nothing" | "failed";

/** One run of a routine. */
export interface AgentRoutineRun {
  /** When it ran (ISO 8601). */
  at: string;
  outcome: AgentRoutineOutcome;
  /** The Assistant's answer for a done run, in Markdown. */
  text?: string;
  /** Why it failed, in one line for people. */
  error?: string;
  /** The trial run right after Keep. */
  dry?: true;
  /** The writes it proposed, each waiting on an approval card. */
  asks?: number;
}

export interface AgentRoutine {
  id: string;
  /** Short, for the sidebar's row. */
  title: string;
  /** What the Assistant does each run. */
  prompt: string;
  schedule: AgentRoutineSchedule;
  /** When it runs next (ISO 8601); null when paused or unknown. */
  nextRunAt: string | null;
  paused: boolean;
  /** When it was kept (ISO 8601). */
  since: string;
  /** The words that made it. */
  said: string;
  lastRun: AgentRoutineRun | null;
}

/** What the chat proposes: the routine Keep would keep. */
export interface AgentRoutineProposal {
  title: string;
  prompt: string;
  schedule: AgentRoutineSchedule;
  said: string;
}

/** `GET /agent/routines`. */
export interface AgentRoutineList {
  routines: AgentRoutine[];
  max: number;
}

/** `GET /agent/routines/{id}`: the routine and its runs, newest first. */
export interface AgentRoutineDetail {
  routine: AgentRoutine;
  runs: AgentRoutineRun[];
}

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;
const ZONE = /^[A-Za-z0-9_+\-/]{1,64}$/;

const textOf = (value: unknown, max: number): string | undefined => (typeof value === "string" && value.trim() && value.length <= max ? value : undefined);
const isoOf = (value: unknown): string | undefined => (typeof value === "string" && !Number.isNaN(Date.parse(value)) ? value : undefined);

/** `/agent/routines/{id}` for a routine id; undefined for any other id. */
export function routinePath(id: string): string | undefined {
  return AGENT_ROUTINE_ID.test(id) ? `${AGENT_ROUTINES_PATH}/${id}` : undefined;
}

/** Whether a failed read means the API keeps no routines: an older API's 404, or 503 `routines_off`. */
export function routinesOff(status: number, body?: unknown): boolean {
  const error = isObject(body) ? body.error : undefined;
  return (status === 404 && (error === undefined || error === "not_found")) || (status === 503 && error === "routines_off");
}

/** A schedule, read strictly: a time of day on known days, each once, or an interval of 10 minutes to 7 days. */
export function agentRoutineScheduleOf(value: unknown): AgentRoutineSchedule | undefined {
  if (!isObject(value) || typeof value.timezone !== "string" || !ZONE.test(value.timezone)) return undefined;
  const timezone = value.timezone;
  if ("everySeconds" in value) {
    const every = value.everySeconds;
    if ("at" in value || typeof every !== "number" || !Number.isInteger(every) || every < ROUTINE_EVERY_MIN || every > ROUTINE_EVERY_MAX) return undefined;
    return { everySeconds: every, timezone };
  }
  if (typeof value.at !== "string" || !TIME.test(value.at)) return undefined;
  if (value.days === undefined) return { at: value.at, timezone };
  const days = value.days;
  if (!Array.isArray(days) || !days.length || days.some((day) => !AGENT_ROUTINE_DAYS.includes(day as RoutineDay)) || new Set(days).size !== days.length) return undefined;
  return { at: value.at, days: AGENT_ROUTINE_DAYS.filter((day) => days.includes(day as RoutineDay)), timezone };
}

/** One run, read strictly. */
export function routineRunOf(value: unknown): AgentRoutineRun | undefined {
  if (!isObject(value)) return undefined;
  const at = isoOf(value.at);
  const outcome = value.outcome;
  if (!at || (outcome !== "done" && outcome !== "nothing" && outcome !== "failed")) return undefined;
  if (value.text !== undefined && !textOf(value.text, ROUTINE_RUN_TEXT_CHARS)) return undefined;
  if (value.error !== undefined && !textOf(value.error, 1_000)) return undefined;
  if (value.dry !== undefined && value.dry !== true) return undefined;
  if (value.asks !== undefined && (typeof value.asks !== "number" || !Number.isInteger(value.asks) || value.asks < 0)) return undefined;
  return {
    at,
    outcome,
    ...(typeof value.text === "string" ? { text: value.text } : {}),
    ...(typeof value.error === "string" ? { error: value.error } : {}),
    ...(value.dry === true ? { dry: true as const } : {}),
    ...(typeof value.asks === "number" ? { asks: value.asks } : {}),
  };
}

/** A routine, read strictly. */
export function agentRoutineOf(value: unknown): AgentRoutine | undefined {
  if (!isObject(value) || typeof value.id !== "string" || !AGENT_ROUTINE_ID.test(value.id)) return undefined;
  const title = textOf(value.title, 200);
  const prompt = textOf(value.prompt, 8_000);
  const said = textOf(value.said, 8_000);
  const schedule = agentRoutineScheduleOf(value.schedule);
  const since = isoOf(value.since);
  if (!title || !prompt || !said || !schedule || !since || typeof value.paused !== "boolean") return undefined;
  if (value.nextRunAt !== null && !isoOf(value.nextRunAt)) return undefined;
  const lastRun = value.lastRun === null ? null : routineRunOf(value.lastRun);
  if (lastRun === undefined) return undefined;
  return {
    id: value.id,
    title: title.trim(),
    prompt,
    schedule,
    nextRunAt: value.nextRunAt as string | null,
    paused: value.paused,
    since,
    said,
    lastRun,
  };
}

/** `GET /agent/routines`'s body: a routine that does not read is left out. */
export function agentRoutineListOf(body: unknown): AgentRoutineList | undefined {
  if (!isObject(body) || !Array.isArray(body.routines)) return undefined;
  const max = body.max;
  if (typeof max !== "number" || !Number.isInteger(max) || max < 0) return undefined;
  return { routines: body.routines.flatMap((row) => agentRoutineOf(row) ?? []), max };
}

/** `GET /agent/routines/{id}`'s body: a run that does not read is left out. */
export function agentRoutineDetailOf(body: unknown): AgentRoutineDetail | undefined {
  if (!isObject(body) || !Array.isArray(body.runs)) return undefined;
  const routine = agentRoutineOf(body.routine);
  return routine ? { routine, runs: body.runs.flatMap((row) => routineRunOf(row) ?? []) } : undefined;
}

/** `POST /agent/routines`'s answer: `{ routine }`. */
export function routineKeptOf(body: unknown): AgentRoutine | undefined {
  return isObject(body) ? agentRoutineOf(body.routine) : undefined;
}

/** A proposal, read strictly. */
export function routineProposalOf(value: unknown): AgentRoutineProposal | undefined {
  if (!isObject(value)) return undefined;
  const title = textOf(value.title, 200);
  const prompt = textOf(value.prompt, 8_000);
  const said = textOf(value.said, 8_000);
  const schedule = agentRoutineScheduleOf(value.schedule);
  return title && prompt && said && schedule ? { title: title.trim(), prompt, schedule, said } : undefined;
}

/** The proposal a chat message carries: a notice about routines in the `proposed` state. */
export function noticeRoutineProposal(message: AgentMessage): AgentRoutineProposal | undefined {
  if (message.kind !== "notice" || message.topic !== "routines" || message.state !== "proposed") return undefined;
  return routineProposalOf(message.routine);
}

/**
 * `POST /agent/routines`'s body: the proposal as the person kept it, in `timezone` (the device's zone, such as
 * `Intl.DateTimeFormat().resolvedOptions().timeZone`). A zone that is not one keeps the proposal's.
 */
export function routineKeepBody(proposal: AgentRoutineProposal, timezone?: string): string {
  const zone = timezone && ZONE.test(timezone) ? timezone : proposal.schedule.timezone;
  return JSON.stringify({ title: proposal.title, prompt: proposal.prompt, schedule: { ...proposal.schedule, timezone: zone }, said: proposal.said });
}

/** What a run says: its answer, "Nothing new", or why it failed. */
export function routineRunText(run: AgentRoutineRun): string {
  if (run.outcome === "nothing") return "Nothing new";
  if (run.outcome === "failed") return run.error ?? "It failed.";
  return run.text ?? "Done";
}

/** Whether the routine's last run failed: its row shows a failed mark. */
export function routineLastFailed(routine: AgentRoutine): boolean {
  return routine.lastRun?.outcome === "failed";
}
