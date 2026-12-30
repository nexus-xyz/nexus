/**
 * Gateway's bots, as `crates/nexus-client/src/{bots,bot_sessions,bot_triggers,bot_work}.rs` define them for the
 * desktop and the CLI: a bot, its runs as the cards its chat shows, its triggers, and the requests that change them.
 *
 * A bot is a worker that sticks around: a name, a job, a model, an owner and what wakes it. Each person has one `nexus`
 * bot per organization: Nexus. It keeps many conversations; every other bot keeps one.
 *
 * Every answer reads leniently here, at the boundary: a list item that does not read is dropped, and a value of an
 * enum this client does not know reads as `"unknown"`. So a newer Gateway never fails a whole answer.
 */

/** The id that names the person's own Nexus in a path. Gateway makes the bot on its first use. */
export const NEXUS_BOT = "nexus";
/** The longest message Gateway takes, in characters (its `MAX_PROMPT`). */
export const BOT_MESSAGE_MAX = 4_000;
/** The longest bot name the desktop's rename takes, in characters. */
export const BOT_NAME_MAX = 40;

export type BotKind = "nexus" | "custom" | "unknown";
export type BotOwnerKind = "person" | "company" | "unknown";
export type BotPays = "plan" | "credits" | "api_key" | "unknown";
export type BotRunsOn = "cloud" | "byoc" | "unknown";
export type BotAudience = "projects" | "private" | "unknown";
export type BotTrust = "never" | "ask_first" | "replies" | "trusted" | "unknown";
export type BotEffort = "low" | "medium" | "high" | "xhigh" | "max" | "unknown";
/** Why a bot is paused. `owner` and `admin` pause by hand; only the system lifts the others. */
export type BotPauseReason = "owner" | "admin" | "quota" | "kill_switch" | "owner_left" | "source_removed" | "unknown";
export type BotRunStatus = "queued" | "running" | "done" | "failed" | "needs_decision" | "cancelled" | "expired" | "unknown";
/** What woke a run: its trigger's kind, a message in a chat, another bot, or a person by hand. */
export type RunSource = "time" | "github" | "slack" | "linear" | "webhook" | "mention" | "chat" | "bot" | "manual" | "unknown";
export type RunReasonCode = "waiting_for_computer" | "no_plan" | "plan_unsupported" | "plan_used_up" | "budget_limit" | "cloud_unavailable" | "start_failed" | "unknown";
export type CardRole = "run" | "worker" | "unknown";
export type TriggerKind = "time" | "github" | "slack" | "linear" | "manual" | "webhook" | "mention" | "unknown";

export interface BotLimits {
  runsPerHour: number;
  /** Worker sessions open at once. */
  maxWorkers: number;
  /** Micros of US dollars. */
  maxSpendPerRunMicros?: number;
}

/** One bot, as `GET /v1/bots` lists it. Times are RFC 3339 text. */
export interface Bot {
  id: string;
  kind: BotKind;
  name: string;
  job: string;
  /** Its look's key. */
  avatar?: string;
  ownerKind: BotOwnerKind;
  /** Set for a personal bot only. */
  ownerUserId?: string;
  /** The coding agent its sessions run. */
  agent: string;
  model?: string;
  effort?: BotEffort;
  fast?: boolean;
  pays?: BotPays;
  runsOn: BotRunsOn;
  projects: string[];
  audience: BotAudience;
  trust: BotTrust;
  limits: BotLimits;
  paused: boolean;
  pausedReason?: BotPauseReason;
  /** When a `quota` pause ends. */
  resumesAt?: string;
  /** Events dropped while it was paused. */
  skippedCount: number;
  lastRunAt?: string;
  createdAt: string;
  updatedAt: string;
}

/** One run of a bot: one wake-up, by a trigger, a message or by hand. */
export interface BotRun {
  id: string;
  botId: string;
  /** The trigger that woke it; absent for a run started by hand or by a message. */
  triggerId?: string;
  status: BotRunStatus;
  attempt: number;
  /** Its tools can't write: an untrusted event woke it. */
  readOnly: boolean;
  spendMicros: number;
  /** The line the run adds to the bot's memory. */
  outcomeLine?: string;
  queuedAt: string;
  startedAt?: string;
  endedAt?: string;
}

/** One session a run card links to: the run's own (one per attempt), or a worker it started. */
export interface CardSession {
  id: string;
  role: CardRole;
  attempt?: number;
}

/** Why a run waits or stopped, as Gateway puts it on the card. */
export interface RunReason {
  code: RunReasonCode;
  /** With `plan_used_up`: when the allowance is back, in ms since the epoch. */
  untilMs?: number;
  /** With `budget_limit`: whose limit it is (`person`, `team`, `organization` or `product`). */
  level?: string;
  /** With `budget_limit`: the person's own limit, in micro-dollars. */
  limitMicros?: number;
  /** With `start_failed`: Gateway's code for why the session did not start. */
  errorCode?: string;
}

/** A run as a chat shows it, and as the bot's history lists it. */
export interface RunCard extends BotRun {
  source?: RunSource;
  /** The message that woke it. */
  message?: string;
  botSessionId?: string;
  sessions: CardSession[];
  reason?: RunReason;
}

/** One bot-mode session: a conversation with a bot. */
export interface BotSession {
  id: string;
  botId: string;
  title?: string;
  createdAt?: string;
  updatedAt?: string;
}

/** `GET /v1/bots/{id}/sessions/{sessionId}`: the session and its cards, newest first. */
export interface BotSessionDetail {
  session: BotSession;
  runs: RunCard[];
}

/** `GET /v1/bots/{id}/runs`: newest first, and the cursor of the next page when Gateway pages. */
export interface BotRunPage {
  runs: RunCard[];
  nextBefore?: string;
}

/** A `time` trigger's schedule: every `everySeconds` (600 or more) or a `cron` line, in `timezone` (an IANA name). */
export interface TriggerSchedule {
  everySeconds?: number;
  cron?: string;
  timezone: string;
}

/** One trigger, as Gateway lists it. Fields this client does not change come back as they went, in `rest`. */
export interface BotTrigger {
  id: string;
  botId: string;
  kind: TriggerKind;
  /** What the bot does when it wakes. */
  prompt: string;
  schedule?: TriggerSchedule;
  /** Which events of `kind` match. */
  filter?: Record<string, unknown>;
  enabled: boolean;
  /** A `time` trigger's next run, from a Gateway that sends one. */
  nextRunAt?: string;
  /** The rest of Gateway's fields (notify, reportTo, overlap…), kept whole so a `PUT` sends them back unchanged. */
  rest: Record<string, unknown>;
}

/** `POST /v1/bots/{id}/triggers` and `PUT .../triggers/{triggerId}`. Fields left out take Gateway's defaults. */
export interface BotTriggerRequest {
  kind: Exclude<TriggerKind, "unknown">;
  /** 1 to 4000 characters. */
  prompt: string;
  schedule?: TriggerSchedule;
  filter?: Record<string, unknown>;
  enabled?: boolean;
  [field: string]: unknown;
}

/** `POST /v1/bots`: a new bot. Fields left out take Gateway's defaults. */
export interface CreateBotRequest {
  name: string;
  job: string;
  ownerKind: Exclude<BotOwnerKind, "unknown">;
  agent: string;
  runsOn: "cloud";
  avatar?: string;
  model?: string;
  effort?: Exclude<BotEffort, "unknown">;
  fast?: boolean;
  pays?: Exclude<BotPays, "unknown">;
  projects?: string[];
  audience?: Exclude<BotAudience, "unknown">;
}

/** `PATCH /v1/bots/{id}`: the fields to change. Nexus can't be renamed. */
export interface UpdateBotRequest {
  name?: string;
  job?: string;
  model?: string | null;
  effort?: Exclude<BotEffort, "unknown"> | null;
  fast?: boolean | null;
  pays?: Exclude<BotPays, "unknown">;
  projects?: string[];
  audience?: Exclude<BotAudience, "unknown">;
}

/** One line of a bot's memory log, word for word. */
export interface BotMemoryLine {
  kind: "line";
  /** `line:<seq>`. */
  id: string;
  seq: number;
  text: string;
  /** Where the line came from, such as a run or a person. */
  source: string;
  /** Whether it came from a trusted event. */
  trusted: boolean;
  createdAt: string;
}

/** A summary that stands for the lines from `fromSeq` up to, not including, `toSeq`. */
export interface BotMemorySummary {
  kind: "summary";
  level: number;
  fromSeq: number;
  toSeq: number;
  text: string;
}

export type BotMemoryItem = BotMemoryLine | BotMemorySummary;

/** The most items `GET /v1/bots/{id}/memory` answers with. */
export const BOT_MEMORY_MAX = 96;

type Raw = Record<string, unknown>;

const object = (value: unknown): Raw | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Raw) : undefined;
const str = (value: unknown): string | undefined => (typeof value === "string" ? value : undefined);
const num = (value: unknown): number | undefined => (typeof value === "number" && Number.isFinite(value) ? value : undefined);
const bool = (value: unknown): boolean | undefined => (typeof value === "boolean" ? value : undefined);
const strings = (value: unknown): string[] => (Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : []);
/** `value` when it is one of `values`; `"unknown"` for any other string; absent when it is no string at all. */
function oneOf<T extends string>(value: unknown, values: readonly T[]): T | "unknown" | undefined {
  if (typeof value !== "string") return undefined;
  return (values as readonly string[]).includes(value) ? (value as T) : "unknown";
}
/** The objects of a list that read, with an id: anything else is dropped. */
function each<T>(value: unknown, read: (raw: Raw) => T | undefined): T[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    const raw = object(item);
    const read_ = raw ? read(raw) : undefined;
    return read_ ? [read_] : [];
  });
}
/** Drops the keys whose value is undefined, so an absent field stays absent. */
function defined<T extends object>(value: T): T {
  return Object.fromEntries(Object.entries(value).filter(([, field]) => field !== undefined)) as T;
}

const KINDS = ["nexus", "custom"] as const;
const OWNERS = ["person", "company"] as const;
const PAYS = ["plan", "credits", "api_key"] as const;
const RUNS_ON = ["cloud", "byoc"] as const;
const AUDIENCES = ["projects", "private"] as const;
const TRUST = ["never", "ask_first", "replies", "trusted"] as const;
const EFFORTS = ["low", "medium", "high", "xhigh", "max"] as const;
const PAUSES = ["owner", "admin", "quota", "kill_switch", "owner_left", "source_removed"] as const;
const STATUSES = ["queued", "running", "done", "failed", "needs_decision", "cancelled", "expired"] as const;
const SOURCES = ["time", "github", "slack", "linear", "webhook", "mention", "chat", "bot", "manual"] as const;
const REASONS = ["waiting_for_computer", "no_plan", "plan_unsupported", "plan_used_up", "budget_limit", "cloud_unavailable", "start_failed"] as const;
const ROLES = ["run", "worker"] as const;
const TRIGGERS = ["time", "github", "slack", "linear", "manual", "webhook", "mention"] as const;

/** One bot (`GET`, `POST`, `PATCH`, pause and resume answer with it); undefined when it does not read. */
export function readBot(value: unknown): Bot | undefined {
  const raw = object(value);
  const id = str(raw?.id);
  if (!raw || !id) return undefined;
  const limits = object(raw.limits);
  return defined({
    id,
    kind: oneOf(raw.kind, KINDS) ?? "custom",
    name: str(raw.name) ?? "",
    job: str(raw.job) ?? "",
    avatar: str(raw.avatar),
    ownerKind: oneOf(raw.ownerKind, OWNERS) ?? "person",
    ownerUserId: str(raw.ownerUserId),
    agent: str(raw.agent) ?? "",
    model: str(raw.model),
    effort: oneOf(raw.effort, EFFORTS),
    fast: bool(raw.fast),
    pays: oneOf(raw.pays, PAYS),
    runsOn: oneOf(raw.runsOn, RUNS_ON) ?? "cloud",
    projects: strings(raw.projects),
    audience: oneOf(raw.audience, AUDIENCES) ?? "projects",
    trust: oneOf(raw.trust, TRUST) ?? "ask_first",
    limits: defined({
      runsPerHour: num(limits?.runsPerHour) ?? 0,
      maxWorkers: num(limits?.maxWorkers) ?? 0,
      maxSpendPerRunMicros: num(limits?.maxSpendPerRunMicros),
    }),
    paused: bool(raw.paused) ?? false,
    pausedReason: oneOf(raw.pausedReason, PAUSES),
    resumesAt: str(raw.resumesAt),
    skippedCount: num(raw.skippedCount) ?? 0,
    lastRunAt: str(raw.lastRunAt),
    createdAt: str(raw.createdAt) ?? "",
    updatedAt: str(raw.updatedAt) ?? "",
  });
}

/** `GET /v1/bots`. An answer that is no object reads as no bots. */
export function readBots(value: unknown): Bot[] {
  return each(object(value)?.bots, readBot);
}

function readRunFields(raw: Raw): BotRun | undefined {
  const id = str(raw.id);
  const queuedAt = str(raw.queuedAt);
  if (!id || queuedAt === undefined) return undefined;
  return defined({
    id,
    botId: str(raw.botId) ?? "",
    triggerId: str(raw.triggerId),
    status: oneOf(raw.status, STATUSES) ?? "unknown",
    attempt: num(raw.attempt) ?? 0,
    readOnly: bool(raw.readOnly) ?? false,
    spendMicros: num(raw.spendMicros) ?? 0,
    outcomeLine: str(raw.outcomeLine),
    queuedAt,
    startedAt: str(raw.startedAt),
    endedAt: str(raw.endedAt),
  });
}

/** One run card (`POST .../messages` and `POST .../runs` answer with one); undefined when it does not read. */
export function readCard(value: unknown): RunCard | undefined {
  const raw = object(value);
  const run = raw && readRunFields(raw);
  if (!raw || !run) return undefined;
  const reason = object(raw.reason);
  const code = oneOf(reason?.code, REASONS);
  return defined({
    ...run,
    source: oneOf(raw.source, SOURCES),
    message: str(raw.message),
    botSessionId: str(raw.botSessionId),
    sessions: each(raw.sessions, (session) => {
      const id = str(session.id);
      return id ? defined({ id, role: oneOf(session.role, ROLES) ?? "unknown", attempt: num(session.attempt) }) : undefined;
    }),
    reason: reason && code
      ? defined({ code, untilMs: num(reason.untilMs), level: str(reason.level), limitMicros: num(reason.limitMicros), errorCode: str(reason.errorCode) })
      : undefined,
  });
}

/** `GET /v1/bots/{id}/runs`, with its cursor when this Gateway pages. */
export function readRunPage(value: unknown): BotRunPage {
  const raw = object(value);
  const next = str(raw?.nextBefore);
  return defined({ runs: each(raw?.runs, readCard), nextBefore: next || undefined });
}

/** One bot-mode session (`POST /v1/bots/{id}/sessions` answers with it); undefined when it does not read. */
export function readBotSession(value: unknown): BotSession | undefined {
  const raw = object(value);
  const id = str(raw?.id);
  if (!raw || !id) return undefined;
  return defined({ id, botId: str(raw.botId) ?? "", title: str(raw.title) || undefined, createdAt: str(raw.createdAt), updatedAt: str(raw.updatedAt) });
}

/** `GET /v1/bots/{id}/sessions`: newest first. */
export function readBotSessions(value: unknown): BotSession[] {
  return each(object(value)?.sessions, readBotSession);
}

/** `GET /v1/bots/{id}/sessions/{sessionId}`. A session that does not read keeps only its cards. */
export function readBotSessionDetail(value: unknown): BotSessionDetail {
  const raw = object(value);
  return { session: readBotSession(raw?.session) ?? { id: "", botId: "" }, runs: each(raw?.runs, readCard) };
}

/** One trigger (`POST` and `PUT` answer with it); undefined when it does not read. */
export function readTrigger(value: unknown): BotTrigger | undefined {
  const raw = object(value);
  const id = str(raw?.id);
  if (!raw || !id) return undefined;
  const { id: _id, botId, kind, prompt, schedule, filter, enabled, nextRunAt, ...rest } = raw;
  const every = object(schedule);
  return defined({
    id,
    botId: str(botId) ?? "",
    kind: oneOf(kind, TRIGGERS) ?? "manual",
    prompt: str(prompt) ?? "",
    schedule: every ? defined({ everySeconds: num(every.everySeconds), cron: str(every.cron), timezone: str(every.timezone) ?? "UTC" }) : undefined,
    filter: object(filter),
    enabled: bool(enabled) ?? true,
    nextRunAt: str(nextRunAt),
    rest,
  });
}

/** `GET /v1/bots/{id}/triggers`. */
export function readTriggers(value: unknown): BotTrigger[] {
  return each(object(value)?.triggers, readTrigger);
}

/**
 * The request that saves `trigger` as it is with `change` applied, for a `PUT`, which replaces the whole trigger: every
 * setting this client does not show goes back as it came. Gateway's own read-only fields stay out.
 */
export function triggerRequest(trigger: BotTrigger, change: Partial<BotTriggerRequest> = {}): BotTriggerRequest | undefined {
  if (trigger.kind === "unknown") return undefined;
  const { createdAt: _created, updatedAt: _updated, lastFiredAt: _fired, ...rest } = trigger.rest;
  return defined({
    ...rest,
    kind: trigger.kind,
    prompt: trigger.prompt,
    schedule: trigger.schedule,
    filter: trigger.filter,
    enabled: trigger.enabled,
    ...change,
  });
}

/**
 * `GET /v1/bots/{id}/memory`: lines and summaries in Gateway's order. An item without its kind, seqs or text is
 * dropped, and an answer that is no object reads as an empty memory.
 */
export function readBotMemory(value: unknown): BotMemoryItem[] {
  return each<BotMemoryItem>(object(value)?.items, (raw) => {
    const text = str(raw.text);
    if (text === undefined) return undefined;
    if (raw.kind === "line") {
      const seq = num(raw.seq);
      if (seq === undefined) return undefined;
      return {
        kind: "line",
        id: str(raw.id) ?? `line:${seq}`,
        seq,
        text,
        source: str(raw.source) ?? "",
        trusted: bool(raw.trusted) ?? false,
        createdAt: str(raw.createdAt) ?? "",
      };
    }
    if (raw.kind === "summary") {
      const fromSeq = num(raw.fromSeq);
      const toSeq = num(raw.toSeq);
      if (fromSeq === undefined || toSeq === undefined) return undefined;
      return { kind: "summary", level: num(raw.level) ?? 1, fromSeq, toSeq, text };
    }
    return undefined;
  });
}

/** Whether `status` is a run that has not ended. */
export function runLive(status: BotRunStatus): boolean {
  return status === "queued" || status === "running";
}

/** A pause the person can lift with Resume. The system lifts the others itself. */
export function pausedByHand(reason: BotPauseReason | undefined): boolean {
  return reason === "owner" || reason === "admin" || reason === undefined || reason === "unknown";
}

/** The session of `card`'s newest attempt: where its answer is. */
export function runSessionOf(card: Pick<RunCard, "sessions">): string | undefined {
  let best: CardSession | undefined;
  for (const session of card.sessions) {
    if (session.role === "run" && (!best || (session.attempt ?? 0) >= (best.attempt ?? 0))) best = session;
  }
  return best?.id;
}
