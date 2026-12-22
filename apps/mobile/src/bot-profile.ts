import type { BotDetail, BotListItem, BotPausedReason, BotRunStatus, BotTriggerItem, UpdateBotBody } from "@nexus/kit";
import { said, type BotPause, type SaidCard } from "./bot-said";
import { pauseByHand } from "./bot-said";
import { BOT_AGENTS } from "./bot-new";
import { LOOK_LABELS, lookOf } from "./bot-look";

/**
 * The phone's bot profile, read-only like the desktop's Overview: what the bot is, and the actions desktop's bot menu
 * offers (Pause or Resume, Delete). Follows `bots_menu.rs` for who may change a bot and what the delete confirm says.
 */

/** The list's bot with the detail fields, when `GET /v1/bots/{id}` answered. */
export type ProfileBot = BotListItem & Partial<Pick<BotDetail, "pausedAt" | "resumesAt" | "skills" | "connectors" | "audience">>;

export type PauseAction = "pause" | "resume";

/**
 * The pause button: Pause while the bot runs, Resume while it is paused. Resume is off when only the system can lift
 * the pause, and `blocked` says why, in desktop's words.
 */
export interface PauseControl {
  action: PauseAction;
  label: "Pause" | "Resume";
  blocked: string | null;
}

const RESUME_BLOCKED: Readonly<Record<string, string>> = {
  quota: "It used its runs for this hour. It resumes by itself.",
  kill_switch: "Bots are off in this organization.",
  owner_left: "Its owner left the organization.",
  source_removed: "The source of its trigger was removed.",
};

export function pauseControl(bot: Pick<BotListItem, "paused" | "pausedReason">): PauseControl {
  const reason: BotPausedReason = bot.pausedReason ?? "";
  const liftable = pauseByHand(reason) || reason === "" || !(reason in RESUME_BLOCKED);
  const blocked = bot.paused && !liftable ? (RESUME_BLOCKED[reason] ?? null) : null;
  return bot.paused ? { action: "resume", label: "Resume", blocked } : { action: "pause", label: "Pause", blocked: null };
}

/** The person's own Nexus can be paused, not deleted. Every other bot in the list can. */
export function canDelete(bot: Pick<BotListItem, "kind">): boolean {
  return bot.kind !== "nexus";
}

/** The delete confirm's title, as desktop writes it. */
export function deleteTitle(name: string): string {
  return `Delete “${name}”?`;
}

const RUN_STOP: Readonly<Record<string, string>> = {
  running: "Its schedules and triggers stop, but the run in progress goes on until it ends.",
  queued: "Its schedules and triggers stop, and its queued run won’t start.",
};
const COMPANY_STOP = "Its schedules and triggers stop, and nobody can open its chat, runs or memory.";
const PLAIN_STOP = "Its schedules and triggers stop.";

/**
 * The delete confirm's text, as desktop writes it (`confirm_text` in `bots_menu.rs`), given the newest run's status.
 * `org` is the organization's name, for a company bot.
 */
export function deleteText(bot: Pick<BotListItem, "ownerKind">, newest: string | null, org?: string | null): string {
  const company = bot.ownerKind === "company";
  const lead = company ? `Everyone in ${org || "your organization"} loses this bot. ` : "";
  const fallback = company ? COMPANY_STOP : PLAIN_STOP;
  const stop = (newest !== null && RUN_STOP[newest]) || fallback;
  const busy = newest === "running" || newest === "queued";
  const reach = company ? (busy ? " Nobody can open its chat, runs or memory." : "") : " You can no longer open its chat, runs or memory.";
  return `${lead}${stop}${reach} This can’t be undone.`;
}

export interface ProfileFact {
  label: string;
  value: string;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;

/** "Dec 16, 2026" from an RFC 3339 time, read as written. Null when it does not read. */
export function dayOf(at: string | null | undefined): string | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(at ?? "");
  const month = match ? MONTHS[Number(match[2]) - 1] : undefined;
  return match && month ? `${month} ${Number(match[3])}, ${match[1]}` : null;
}

const PAUSE_WORDS: Readonly<Record<string, string>> = {
  owner: "Paused by you",
  admin: "Paused by an admin",
  quota: "Paused: it used its runs for this hour",
  kill_switch: "Paused: bots are off in this organization",
  owner_left: "Paused: its owner left the organization",
  source_removed: "Paused: the source of its trigger was removed",
};

/** "Active", or "Paused" with who or what paused it. */
export function statusWords(bot: Pick<BotListItem, "paused" | "pausedReason">): string {
  return bot.paused ? (PAUSE_WORDS[bot.pausedReason ?? ""] ?? "Paused") : "Active";
}

const RUNS_ON: Readonly<Record<string, string>> = { cloud: "Nexus cloud", byoc: "Your own runner" };

function agentLabel(agent: string): string {
  return BOT_AGENTS.find((item) => item.id === agent)?.label ?? agent;
}

/** The profile's detail rows, in order. A row whose value is not known is left out. */
export function profileFacts(bot: ProfileBot): ProfileFact[] {
  const rows: readonly (ProfileFact | null)[] = [
    { label: "Status", value: statusWords(bot) },
    { label: "Owner", value: bot.ownerKind === "company" ? "Company" : "You" },
    bot.agent ? { label: "Coding agent", value: agentLabel(bot.agent) } : null,
    bot.model ? { label: "Model", value: bot.model } : null,
    { label: "Look", value: LOOK_LABELS[lookOf(bot.avatar, bot.id)] },
    bot.runsOn ? { label: "Runs on", value: RUNS_ON[bot.runsOn] ?? bot.runsOn } : null,
    dayOf(bot.createdAt) ? { label: "Created", value: dayOf(bot.createdAt) ?? "" } : null,
    dayOf(bot.lastRunAt) ? { label: "Last run", value: dayOf(bot.lastRunAt) ?? "" } : null,
    bot.paused && dayOf(bot.pausedAt) ? { label: "Paused since", value: dayOf(bot.pausedAt) ?? "" } : null,
  ];
  return rows.filter((row): row is ProfileFact => row !== null);
}

export type ProfileAction = "pause" | "resume" | "delete" | "edit";

type ActionCase = { matches: (action: ProfileAction, status: number, gone: boolean) => boolean; line: string };

const GONE = "This bot is gone. It was deleted, or it belongs to another organization.";

/** The profile's own lines for refused actions, checked in order. */
const ACTION_ERRORS: readonly ActionCase[] = [
  { matches: (_action, _status, gone) => gone, line: GONE },
  { matches: (action, status) => action === "delete" && status === 403, line: "You don’t have permission to delete this bot." },
  { matches: (action, status) => action !== "delete" && status === 403, line: "You don’t have permission to change this bot." },
  { matches: (action, status) => action === "resume" && status === 409, line: "This pause can only be lifted by the system." },
  { matches: (_action, status) => status === 409, line: "The bot changed. Open its profile again." },
  { matches: (action, status) => action !== "delete" && status === 404, line: "This bot is gone, or you can’t change it." },
  { matches: (_action, status) => status === 404 || status === 405 || status === 501, line: "Bots are not available yet." },
];

/**
 * What the profile says when Pause, Resume or Delete fails. `gone` is for a 404 on pause or resume, or on a
 * delete the caller does not count as done. Any other error uses `fallback`, the phone's usual error line.
 */
export function profileErrorLine(action: ProfileAction, status: number, gone: boolean, fallback: string): string {
  return ACTION_ERRORS.find((item) => item.matches(action, status, gone))?.line ?? fallback;
}

/** A 404 on delete means the bot is gone already, which counts as deleted, as on desktop. */
export function deleteDone(status: number | null): boolean {
  return status === null || status === 404;
}

export type ProfileTab = "activity" | "library" | "knowledge";

export const PROFILE_TABS: readonly { id: ProfileTab; label: string }[] = [
  { id: "activity", label: "Activity" },
  { id: "library", label: "Library" },
  { id: "knowledge", label: "Knowledge" },
];

export type SuggestionId = "routine" | "meeting";

/**
 * What a suggestion row does. Gateway's bot routines are its triggers (`/v1/bots/{id}/triggers`), but the phone has no
 * trigger editor and a message to a bot only starts a run, so the routine row opens the bot's chat with a request
 * written, for the person to finish and send. Nothing in Gateway or the apps adds a bot to a meeting, so that row says so.
 */
export type SuggestionStep =
  | { kind: "ask"; draft: string }
  | { kind: "unavailable"; line: string };

export interface Suggestion {
  id: SuggestionId;
  label: string;
  icon: "clock" | "bell";
  step: SuggestionStep;
}

export const SUGGESTIONS: readonly Suggestion[] = [
  { id: "routine", label: "Create a routine", icon: "clock", step: { kind: "ask", draft: "Create a routine: " } },
  { id: "meeting", label: "Add to a meeting", icon: "bell", step: { kind: "unavailable", line: "Adding a bot to a meeting isn’t available yet." } },
];

/** Where the phone keeps that the suggestions were hidden: a device preference, kept past a sign-out. */
export const SUGGESTIONS_HIDDEN_KEY = "pref:bot-suggestions-hidden";

/** Hidden only when the stored value says so. */
export function suggestionsHidden(stored: unknown): boolean {
  return stored === true;
}

export interface ActivityRun {
  id: string;
  status: BotRunStatus;
  outcomeLine: string | null;
  queuedAt: string;
  startedAt: string | null;
  message?: string | null;
  source?: string | null;
}

export interface ActivityRow {
  id: string;
  title: string;
  state: string;
  detail: string | null;
  at: string;
}

const SOURCE_TITLES: Readonly<Record<string, string>> = {
  manual: "Message",
  time: "Scheduled run",
  schedule: "Scheduled run",
  github: "GitHub trigger",
  slack: "Slack trigger",
  linear: "Linear trigger",
  webhook: "Webhook trigger",
  mention: "Mention",
};

/** The row's title: the message that woke the run, else what woke it. */
function activityTitle(run: ActivityRun): string {
  const message = (run.message ?? "").trim();
  const source = run.source ?? "";
  const fallback = SOURCE_TITLES[source] ?? (source === "" || source === "manual" ? "Message" : "Trigger run");
  return message || fallback;
}

/** The bot's runs as Activity rows, newest first as Gateway lists them. */
export function activityRows(bot: BotPause, runs: readonly ActivityRun[], nowMs: number): ActivityRow[] {
  const cards: SaidCard[] = runs.map((run) => ({ ...run, message: run.message ?? null }));
  return runs.map((run, index) => {
    const saidIt = said(bot, cards[index]!, cards, nowMs);
    return { id: run.id, title: activityTitle(run), state: saidIt.word, detail: saidIt.line, at: run.queuedAt };
  });
}

export const LIBRARY_EMPTY = { title: "No files yet", line: "Files this bot makes will show up here." };
export const ACTIVITY_EMPTY = "No activity yet. Each message or trigger starts a run.";

const VISIBILITY: Readonly<Record<string, { icon: "lock" | "members"; line: string }>> = {
  private: { icon: "lock", line: "Private to you" },
  projects: { icon: "members", line: "Visible to project members" },
};

/** Who can see the bot, from its audience, in desktop's words ("Only me", "Project members"). Null when not known. */
export function visibilityLine(bot: Pick<ProfileBot, "audience">): { icon: "lock" | "members"; line: string } | null {
  return VISIBILITY[bot.audience ?? ""] ?? null;
}

export interface KnowledgeItem {
  key: string;
  name: string;
  detail: string | null;
}

export type KnowledgeCategoryId = "yours" | "library" | "connectors";

export interface KnowledgeCategory {
  id: KnowledgeCategoryId;
  label: string;
  items: KnowledgeItem[];
}

/** A skill or connector as the lists give it. */
export interface NamedThing {
  name: string;
  description?: string | null;
}

const textOrNone = (value: string | null | undefined): string | null => ((value ?? "").trim() === "" ? null : (value ?? "").trim());

function skillItem(skill: NamedThing): KnowledgeItem {
  return { key: skill.name, name: "/" + skill.name, detail: textOrNone(skill.description) };
}

/**
 * The bot's own skills: the names `GET /v1/bots/{id}` lists, each with the description of the skill of that name among
 * yours or the library's, when there is one.
 */
export function botSkillItems(attached: readonly string[], known: readonly NamedThing[]): KnowledgeItem[] {
  return attached.map((name) => skillItem({ name, description: known.find((skill) => skill.name === name)?.description }));
}

/**
 * The skill categories under the bot's own: your skills and the library's. A category whose list could not be read
 * (null) is left out.
 */
export function skillCategories(yours: readonly NamedThing[] | null, library: readonly NamedThing[] | null): KnowledgeCategory[] {
  const all: readonly (KnowledgeCategory | null)[] = [
    yours && { id: "yours", label: "Your skills", items: yours.map(skillItem) },
    library && { id: "library", label: "Library", items: library.map(skillItem) },
  ];
  return all.filter((item): item is KnowledgeCategory => item !== null);
}

/** The connectors attached to the bot, with each one's description when the connector list names it. */
export function botConnectorItems(attached: readonly string[], known: readonly NamedThing[] | null): KnowledgeItem[] {
  return attached.map((name) => ({ key: name, name, detail: textOrNone((known ?? []).find((item) => item.name === name)?.description) }));
}

/** The connectors you can use, as a category. Left out when the list could not be read. */
export function connectorCategory(connectors: readonly NamedThing[] | null): KnowledgeCategory[] {
  return connectors ? [{ id: "connectors", label: "Connectors", items: connectors.map((item) => ({ key: item.name, name: item.name, detail: textOrNone(item.description) })) }] : [];
}

/** Show or Hide, for a category's list. */
export function toggleWord(open: boolean): "Show" | "Hide" {
  return open ? "Hide" : "Show";
}

export const BOT_SKILLS_EMPTY = "No skills yet";
export const BOT_CONNECTORS_EMPTY = "No connectors yet";
export const CATEGORY_EMPTY = "Nothing here yet";

/**
 * Add, on Knowledge. Gateway can attach skills and connectors to a bot (`PATCH /v1/bots/{id}`), but the phone has no
 * editor for it, so Add asks in the bot's chat, with the request written and not sent.
 */
export const KNOWLEDGE_ADD: readonly { id: "skill" | "connector"; label: string; draft: string }[] = [
  { id: "skill", label: "Add a skill", draft: "Add a skill: " },
  { id: "connector", label: "Add a connector", draft: "Add a connector: " },
];

/** A page inside the profile: the profile itself, or one of its rows' sub-screens. */
export type ProfilePage = "main" | "library" | "computer" | "routines" | "skills" | "connectors" | "edit";

export const PAGE_TITLES: Readonly<Record<ProfilePage, string>> = {
  main: "",
  library: "Library",
  computer: "Computer",
  routines: "Routines",
  skills: "Skills",
  connectors: "Connectors",
  edit: "Edit",
};

/** "3 on": how many of the bot's triggers are enabled. Empty until they are read. */
export function routinesValue(triggers: readonly BotTriggerItem[] | null): string {
  return triggers === null ? "" : triggers.filter((trigger) => trigger.enabled).length + " on";
}

/** "2 skills": how many skills are attached to the bot. */
export function skillsValue(count: number): string {
  return count + (count === 1 ? " skill" : " skills");
}

/** "1 connector": how many connectors are attached to the bot. */
export function connectorsValue(count: number): string {
  return count + (count === 1 ? " connector" : " connectors");
}

const RUNS_ON_WORDS: Readonly<Record<string, string>> = { cloud: "Nexus cloud", byoc: "Your own runner" };

/** Where the bot runs, in the profile's words. */
export function runsOnWords(runsOn: string): string {
  return wordOf(RUNS_ON_WORDS, runsOn) ?? runsOn;
}

const BUSY_STATES: Readonly<Record<string, string>> = { running: "Running", queued: "Queued" };

/** A lookup table's word for a key, never a word inherited from Object. */
const wordOf = (table: Readonly<Record<string, string>>, key: string): string | undefined => (Object.hasOwn(table, key) ? table[key] : undefined);

/**
 * The Computer row's state: Running or Queued while its newest run is, Paused while the bot is paused, else Idle.
 * Empty until the runs are read.
 */
export function computerState(bot: Pick<BotListItem, "paused">, runs: readonly { status: BotRunStatus }[] | null): string {
  const newest = runs?.[0]?.status ?? "";
  const states: readonly { word: string; when: boolean }[] = [
    { word: "", when: runs === null },
    { word: wordOf(BUSY_STATES, newest) ?? "", when: wordOf(BUSY_STATES, newest) !== undefined },
    { word: "Paused", when: bot.paused },
  ];
  return states.find((state) => state.when)?.word ?? "Idle";
}

const TRIGGER_KINDS: Readonly<Record<string, string>> = {
  time: "Schedule",
  github: "GitHub event",
  slack: "Slack channel",
  linear: "Linear",
  manual: "By hand",
  webhook: "Webhook",
  mention: "Mention",
};

export interface TriggerRow {
  id: string;
  title: string;
  detail: string;
  state: "On" | "Off";
}

const EVERY: readonly { seconds: number; words: string }[] = [
  { seconds: 3600, words: "Every hour" },
  { seconds: 86400, words: "Every day" },
  { seconds: 604800, words: "Every week" },
];

/** A time trigger's schedule in words: "Every hour", "Every 2 hours", or its cron line. */
export function scheduleWords(schedule: BotTriggerItem["schedule"]): string {
  const seconds = schedule?.everySeconds ?? null;
  const known = EVERY.find((item) => item.seconds === seconds)?.words;
  const hours = seconds !== null && seconds % 3600 === 0 ? "Every " + seconds / 3600 + " hours" : null;
  const every = seconds === null ? null : (known ?? hours ?? "Every " + Math.round(seconds / 60) + " minutes");
  const zone = schedule?.timezone ? " · " + schedule.timezone : "";
  const words = every ?? (schedule?.cron ? "Cron " + schedule.cron : null);
  return words ? words + zone : "";
}

/** The bot's triggers as read-only rows: what wakes it, what it does, and whether it is on. */
export function triggerRows(triggers: readonly BotTriggerItem[]): TriggerRow[] {
  return triggers.map((trigger) => {
    const kind = wordOf(TRIGGER_KINDS, trigger.kind) ?? "Trigger";
    const schedule = trigger.kind === "time" ? scheduleWords(trigger.schedule) : "";
    return {
      id: trigger.id,
      title: schedule ? kind + " · " + schedule : kind,
      detail: trigger.prompt,
      state: trigger.enabled ? "On" : "Off",
    };
  });
}

export interface EditDraft {
  name: string;
  job: string;
  look: string;
}

export const NAME_MAX = 60;
export const JOB_MAX = 2000;

type EditProblem = { when: (draft: EditDraft) => boolean; line: string };

const EDIT_PROBLEMS: readonly EditProblem[] = [
  { when: (draft) => draft.name.trim() === "", line: "Give the bot a name." },
  { when: (draft) => draft.name.trim().length > NAME_MAX, line: "The name can be at most " + NAME_MAX + " characters." },
  { when: (draft) => draft.job.length > JOB_MAX, line: "The job can be at most " + JOB_MAX + " characters." },
];

/** Why the edit can't be saved, or null. */
export function editProblem(draft: EditDraft): string | null {
  return EDIT_PROBLEMS.find((problem) => problem.when(draft))?.line ?? null;
}

/**
 * The `PATCH /v1/bots/{id}` body with only what changed: the trimmed name, the job, and the look. Null when nothing
 * changed.
 */
export function editBody(before: EditDraft, draft: EditDraft): UpdateBotBody | null {
  const name = draft.name.trim();
  const job = draft.job.trim();
  const fields: readonly [keyof UpdateBotBody, string, string][] = [
    ["name", before.name.trim(), name],
    ["job", before.job.trim(), job],
    ["avatar", before.look, draft.look],
  ];
  const changed = fields.filter(([, was, now]) => was !== now);
  return changed.length === 0 ? null : Object.fromEntries(changed.map(([key, , now]) => [key, now]));
}

export const NOTIFICATIONS_CAPTION = "Notifications for one bot aren’t available yet.";

/** The connectors this Gateway offers, from the `GET /v1/connectors` catalog, as the Integrations screen counts them. */
export function offeredConnectors<T extends { offered?: boolean }>(connectors: readonly T[] | null): readonly T[] | null {
  return connectors && connectors.filter((connector) => connector.offered !== false);
}
