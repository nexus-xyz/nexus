/**
 * The bot fields the phone reads, and whether a bot route is missing.
 * Gateway answers are read leniently: a list item that is not an object is dropped.
 */

/** A run's status. Gateway may add statuses, so any other string still reads. */
export type BotRunStatus = "queued" | "running" | "done" | "failed" | "needs_decision" | "cancelled" | "expired" | (string & {});

/** Why a bot is paused (`BotPauseReason` in `crates/nexus-client/src/bots.rs`). Any other string still reads. */
export type BotPausedReason = "owner" | "admin" | "quota" | "kill_switch" | "owner_left" | "source_removed" | (string & {});

/** A bot's kind. `nexus` is the organization's Nexus bot. Any other string still reads. */
export type BotKind = "nexus" | "custom" | (string & {});

/** Who owns a bot. Any other string still reads. */
export type BotOwnerKind = "person" | "company" | (string & {});

/** One bot from `GET /v1/bots`, limited to the fields the phone reads. */
export interface BotListItem {
  id: string;
  kind: BotKind;
  name: string;
  job: string;
  ownerKind: BotOwnerKind;
  /** The Facets key Gateway stored, or null when the bot has none. */
  avatar: string | null;
  paused: boolean;
  pausedReason: BotPausedReason | null;
  /** The coding agent its sessions run: `claude` or `codex`. Empty when Gateway left it out. */
  agent: string;
  model: string | null;
  /** Where it runs: `cloud`, or `byoc` for the owner's own runner. */
  runsOn: string;
  /** RFC 3339. Null when Gateway left it out. */
  createdAt: string | null;
  lastRunAt: string | null;
}

/**
 * One bot from `GET /v1/bots/{id}`: the list's fields, plus when it was paused and when a quota pause ends, the skills
 * and connectors attached to it, and who can see it (`private`: only its owner; `projects`: its project members).
 */
export interface BotDetail extends BotListItem {
  pausedAt: string | null;
  resumesAt: string | null;
  skills: string[];
  connectors: string[];
  audience: string | null;
}

/** One run from `GET /v1/bots/{id}/runs`, limited to the fields the phone reads. */
export interface BotRunItem {
  id: string;
  status: BotRunStatus;
  outcomeLine: string | null;
  queuedAt: string;
  startedAt: string | null;
  /** The text that woke the run, when Gateway sends it. */
  message?: string | null;
  /** What woke the run ("manual", "time", "github", ...), when Gateway sends it. */
  source?: string | null;
}

/** A run as a chat card. `message` is the text that woke the run. */
export interface BotRunCard extends BotRunItem {
  message: string | null;
}

/** The session `POST /v1/bots/{id}/sessions` opens. */
export interface BotSessionItem {
  id: string;
}

/** `GET /v1/bots/{id}/sessions/{sessionId}`. A card with an empty id is absent. */
export interface BotSessionDetail {
  session: BotSessionItem;
  runs: BotRunCard[];
}

/** 404, 405, or 501: the route is not mounted, or it is mounted and not built yet. */
export function botRouteMissing(status: number): boolean {
  return status === 404 || status === 405 || status === 501;
}

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
}

function text(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

/** The strings in a list, in order. Anything else reads as an empty list. */
function strings(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === "string" && item !== "") : [];
}

function textOrNull(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function items(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

/** One bot object, limited to the fields the phone reads. Undefined when it is not an object or has an empty id. */
function toBot(item: unknown): BotListItem | undefined {
  const bot = record(item);
  const id = bot && text(bot.id);
  return bot && id
    ? {
        id,
        kind: text(bot.kind) ?? "",
        name: text(bot.name) ?? "",
        job: text(bot.job) ?? "",
        ownerKind: text(bot.ownerKind) ?? "",
        avatar: textOrNull(bot.avatar),
        paused: bot.paused === true,
        pausedReason: textOrNull(bot.pausedReason),
        agent: text(bot.agent) ?? "",
        model: textOrNull(bot.model),
        runsOn: text(bot.runsOn) ?? "",
        createdAt: textOrNull(bot.createdAt),
        lastRunAt: textOrNull(bot.lastRunAt),
      }
    : undefined;
}

/** `GET /v1/bots/{id}`. Null when the answer has no id. */
export function readBotDetail(answer: unknown): BotDetail | null {
  const bot = toBot(answer);
  const fields = record(answer);
  return bot
    ? {
        ...bot,
        pausedAt: textOrNull(fields?.pausedAt),
        resumesAt: textOrNull(fields?.resumesAt),
        skills: strings(fields?.skills),
        connectors: strings(fields?.connectors),
        audience: textOrNull(fields?.audience),
      }
    : null;
}

/** `GET /v1/bots`. A bot with an empty id is dropped. */
export function readBotList(answer: unknown): BotListItem[] {
  return items(record(answer)?.bots).flatMap((item) => {
    const bot = toBot(item);
    return bot ? [bot] : [];
  });
}

function readRun(item: unknown): BotRunItem | undefined {
  const run = record(item);
  const id = text(run?.id);
  const status = text(run?.status);
  const queuedAt = text(run?.queuedAt);
  return run && id !== undefined && status !== undefined && queuedAt !== undefined
    ? {
        id,
        status,
        outcomeLine: textOrNull(run.outcomeLine),
        queuedAt,
        startedAt: textOrNull(run.startedAt),
        message: textOrNull(run.message),
        source: textOrNull(run.source),
      }
    : undefined;
}

/** `GET /v1/bots/{id}/runs`. A run that does not read is dropped. */
export function readBotRuns(answer: unknown): BotRunItem[] {
  return items(record(answer)?.runs).flatMap((item) => {
    const run = readRun(item);
    return run ? [run] : [];
  });
}

/** A card (`POST .../messages` answers with one). Null when its id is empty or it does not read. */
export function readBotRunCard(answer: unknown): BotRunCard | null {
  const run = readRun(answer);
  return run && run.id !== "" ? { ...run, message: textOrNull(record(answer)?.message) } : null;
}

/** One session. An answer that does not read has an empty id. */
export function readBotSession(answer: unknown): BotSessionItem {
  return { id: text(record(answer)?.id) ?? "" };
}

/** `POST /v1/bots`. Gateway fills every field this body leaves out. */
export interface CreateBotBody {
  name: string;
  job: string;
  ownerKind: "person" | "company";
  agent: string;
  runsOn: "cloud";
  /** A Facets key: `triangle`, `diamond`, `pentagon`, `orbit`, `page`, or `lens`. */
  avatar?: string;
}

/** One bot (`POST /v1/bots` answers with it). Null when it has no id. */
export function readBot(answer: unknown): BotListItem | null {
  return toBot(answer) ?? null;
}

/** One session and its cards, newest first as Gateway sent them. */
export function readBotSessionDetail(answer: unknown): BotSessionDetail {
  const body = record(answer);
  return {
    session: readBotSession(body?.session),
    runs: items(body?.runs).flatMap((item) => {
      const card = readBotRunCard(item);
      return card ? [card] : [];
    }),
  };
}

/** One trigger of a bot, from `GET /v1/bots/{id}/triggers`: what wakes it, and whether it is on. */
export interface BotTriggerItem {
  id: string;
  /** `time`, `github`, `slack`, `linear`, `manual`, `webhook` or `mention`. */
  kind: string;
  prompt: string;
  enabled: boolean;
  schedule: { everySeconds: number | null; cron: string | null; timezone: string | null } | null;
  nextRunAt: string | null;
}

/** The fields `PATCH /v1/bots/{id}` changes here. Fields left out stay as they are. */
export interface UpdateBotBody {
  name?: string;
  job?: string;
  avatar?: string | null;
}

function readTrigger(item: unknown): BotTriggerItem | undefined {
  const trigger = record(item);
  const id = trigger && text(trigger.id);
  const schedule = record(trigger?.schedule);
  return trigger && id
    ? {
        id,
        kind: text(trigger.kind) ?? "",
        prompt: text(trigger.prompt) ?? "",
        enabled: trigger.enabled === true,
        schedule: schedule
          ? {
              everySeconds: typeof schedule.everySeconds === "number" ? schedule.everySeconds : null,
              cron: textOrNull(schedule.cron),
              timezone: textOrNull(schedule.timezone),
            }
          : null,
        nextRunAt: textOrNull(trigger.nextRunAt),
      }
    : undefined;
}

/** `GET /v1/bots/{id}/triggers`. A trigger with an empty id is dropped. */
export function readBotTriggers(answer: unknown): BotTriggerItem[] {
  return items(record(answer)?.triggers).flatMap((item) => {
    const trigger = readTrigger(item);
    return trigger ? [trigger] : [];
  });
}
