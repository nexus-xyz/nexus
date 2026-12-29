import { BOT_MESSAGE_MAX, BOT_NAME_MAX, CoreError, pausedByHand, type Bot, type BotPauseReason, type BotRunStatus, type CreateBotRequest, type RunCard } from "@nexus/kit";

/**
 * The plain rules the bot screens draw with, as the desktop's (`crates/nexus-desktop-models/src/bots_rows.rs` and
 * `bots_menu.rs`) and with its words: the drawer's order, a bot's status, the New bot form's checks and the menu.
 */

/** The bot rows the drawer shows before "All bots" takes the rest. */
export const DRAWER_BOTS = 6;

/** Nexus apart, then the person's own bots, then company bots, each by name (case folded), then by id. */
export function sortBots(bots: readonly Bot[]): { nexus?: Bot; others: Bot[] } {
  const nexus = bots.find((bot) => bot.kind === "nexus");
  const others = bots
    .filter((bot) => bot.kind !== "nexus")
    .sort((a, b) => {
      const company = Number(a.ownerKind === "company") - Number(b.ownerKind === "company");
      return company || a.name.toLowerCase().localeCompare(b.name.toLowerCase()) || a.id.localeCompare(b.id);
    });
  return { nexus, others };
}

export type BotStatus = { kind: "idle" | "running" | "needs" | "failed" } | { kind: "paused"; reason: BotPauseReason };

/** The longest a start normally takes: Gateway looks for queued runs every 30 seconds. */
export const SLOW_START_MS = 2 * 60_000;

const ms = (time: string | undefined) => {
  const at = time ? Date.parse(time) : NaN;
  return Number.isFinite(at) ? at : undefined;
};

/** Whether nothing has started a queued run for longer than a start takes. */
export function overdue(run: Pick<RunCard, "status" | "queuedAt">, now: number): boolean {
  const queued = ms(run.queuedAt);
  return run.status === "queued" && queued !== undefined && now - queued >= SLOW_START_MS;
}

/** What `bot` is doing, from its newest runs (newest first). A pause wins; a queued run long overdue is not work. */
export function botStatus(bot: Pick<Bot, "paused" | "pausedReason">, runs: readonly Pick<RunCard, "status" | "queuedAt">[] | undefined, now: number): BotStatus {
  if (bot.paused) return { kind: "paused", reason: bot.pausedReason ?? "unknown" };
  if (runs?.some((run) => run.status === "running")) return { kind: "running" };
  const newest = runs?.[0];
  if (!newest || overdue(newest, now)) return { kind: "idle" };
  if (newest.status === "queued") return { kind: "running" };
  if (newest.status === "needs_decision") return { kind: "needs" };
  if (newest.status === "failed") return { kind: "failed" };
  return { kind: "idle" };
}

/** The drawer's word for a status, as a session's row says "Working" or "Needs you"; none while idle. */
export function statusWord(status: BotStatus): string | null {
  switch (status.kind) {
    case "running":
      return "Working";
    case "needs":
      return "Needs you";
    case "failed":
      return "Failed";
    case "paused":
      return "Paused";
    default:
      return null;
  }
}

/** The New bot form, as the person fills it. */
export interface NewBotDraft {
  name: string;
  job: string;
  agent: string;
  ownerKind: "person" | "company";
  audience: "projects" | "private";
}

/** A payer the person can name when their plan can't pay. */
export type BotBudget = "credits" | "api_key";

/** Who can pay for a bot in the cloud that no plan can run. Both cost money, so none is chosen for the person. */
export const BUDGETS: { id: BotBudget; label: string }[] = [
  { id: "credits", label: "Nexus credits" },
  { id: "api_key", label: "Your organization's API key" },
];

/** The person's plan can't pay for this bot, so they name who does. */
export const needsPayer = (error: unknown): boolean => error instanceof CoreError && error.code === "plan_agent_unsupported";

/** The request to send, with its text trimmed, or the line that names the one field to fix. `pays`: the payer the person named. */
export function newBotRequest(draft: NewBotDraft, pays?: BotBudget): { request: CreateBotRequest } | { error: string } {
  const name = draft.name.trim();
  const job = draft.job.trim();
  const agent = draft.agent.trim();
  if (!name) return { error: "Give the bot a name." };
  if (!job) return { error: "Say what the bot's job is." };
  if (!agent) return { error: "Pick a coding agent." };
  return { request: { name: name.slice(0, BOT_NAME_MAX), job, agent, ownerKind: draft.ownerKind, runsOn: "cloud", audience: draft.audience, ...(pays && { pays }) } };
}

/** A message's text to send, or the line to show instead. */
export function botMessage(text: string): { text: string } | { error: string } {
  const trimmed = text.trim();
  if (!trimmed) return { error: "Write a message first." };
  if ([...trimmed].length > BOT_MESSAGE_MAX) return { error: "That message is too long. Keep it to 4,000 characters." };
  return { text: trimmed };
}

/** The person may rename, pause and delete `bot`: a personal bot in the list is always theirs; a company bot, admins. */
export function canChange(bot: Pick<Bot, "ownerKind">, admin: boolean): boolean {
  return bot.ownerKind === "person" || (bot.ownerKind === "company" && admin);
}

export type BotAction = "rename" | "pause" | "resume" | "delete";

/** The bot's menu: Nexus pauses but is never renamed or deleted. Empty for a bot the person can't change. */
export function botActions(bot: Pick<Bot, "kind" | "ownerKind" | "paused">, admin: boolean): BotAction[] {
  if (!canChange(bot, admin)) return [];
  const pause: BotAction = bot.paused ? "resume" : "pause";
  return bot.kind === "nexus" ? [pause] : ["rename", pause, "delete"];
}

/** Why Resume can't lift a pause, or undefined when it can. Gateway refuses those with 409 `bot_system_pause`. */
export function resumeBlocked(reason: BotPauseReason | undefined): string | undefined {
  if (pausedByHand(reason)) return undefined;
  switch (reason) {
    case "quota":
      return "It used its runs for this hour. It resumes by itself.";
    case "kill_switch":
      return "Bots are off in this organization.";
    case "owner_left":
      return "Its owner left the organization.";
    case "source_removed":
      return "The source of its trigger was removed.";
    default:
      return undefined;
  }
}

/** The name a rename sends: trimmed and cut to the limit; undefined when empty or unchanged. */
export function newName(text: string, old: string): string | undefined {
  const name = [...text.trim()].slice(0, BOT_NAME_MAX).join("").trimEnd();
  return name && name !== old ? name : undefined;
}

/** What Delete does to `bot`, given its newest run. `org` names the organization, for a company bot. */
export function deleteText(bot: Pick<Bot, "ownerKind">, newest: BotRunStatus | undefined, org?: string): string {
  const company = bot.ownerKind === "company";
  const lead = company ? `Everyone in ${org || "your organization"} loses this bot. ` : "";
  const stop =
    newest === "running" ? "Its schedules and triggers stop, and its run in progress stops now."
    : newest === "queued" ? "Its schedules and triggers stop, and its queued run won’t start."
    : company ? "Its schedules and triggers stop, and nobody can open its chat, runs or memory."
    : "Its schedules and triggers stop.";
  const reach = !company ? " You can no longer open its chat, runs or memory." : newest === "running" || newest === "queued" ? " Nobody can open its chat, runs or memory." : "";
  return `${lead}${stop}${reach} This can’t be undone.`;
}
