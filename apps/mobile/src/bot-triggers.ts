import type { BotTrigger, BotTriggerRequest } from "@nexus/kit";

/**
 * What wakes a bot, as the desktop's "When it runs" offers it (`crates/nexus-desktop-models/src/bots_triggers.rs`,
 * `bot_schedule.rs`, `bot_github.rs`, `bot_slack.rs` and `bot_linear.rs`): a schedule, a GitHub event, a Slack channel
 * or a Linear event. The filters are the desktop's, so a trigger made on one app reads the same on the other.
 */

export type TriggerAddKind = "schedule" | "github" | "slack" | "linear";
export const TRIGGER_KINDS: { id: TriggerAddKind; label: string }[] = [
  { id: "schedule", label: "Schedule" },
  { id: "github", label: "GitHub" },
  { id: "slack", label: "Slack" },
  { id: "linear", label: "Linear" },
];

export type ScheduleMode = "hourly" | "days" | "cron";
export type GithubEvent = "ci_failed" | "push" | "comment" | "review";
export type LinearEvent = "issue_created" | "issue_changed" | "comment";

export const GITHUB_EVENTS: { id: GithubEvent; label: string }[] = [
  { id: "ci_failed", label: "A check fails" },
  { id: "push", label: "A push" },
  { id: "comment", label: "A comment" },
  { id: "review", label: "A review" },
];
export const LINEAR_EVENTS: { id: LinearEvent; label: string }[] = [
  { id: "issue_created", label: "An issue is created" },
  { id: "issue_changed", label: "An issue changes" },
  { id: "comment", label: "A comment" },
];
/** The hourly presets, in minutes. */
export const EVERY_MINUTES = [15, 30, 60, 120, 180, 240, 360, 720] as const;
export const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] as const;

export interface TriggerDraft {
  kind: TriggerAddKind;
  prompt: string;
  mode: ScheduleMode;
  every: number;
  /** Sunday first, as cron counts them. */
  days: boolean[];
  /** "09:00". */
  at: string;
  cron: string;
  timezone: string;
  githubEvent: GithubEvent;
  branch: string;
  repo: string;
  channel: string;
  mentions: boolean;
  linearEvent: LinearEvent;
  team: string;
}

export function emptyTrigger(kind: TriggerAddKind, timezone: string): TriggerDraft {
  return {
    kind, prompt: "", mode: "days", every: 60, days: [false, true, true, true, true, true, false], at: "09:00", cron: "0 9 * * 1-5", timezone,
    githubEvent: "ci_failed", branch: "main", repo: "", channel: "", mentions: false, linearEvent: "issue_created", team: "",
  };
}

/** "09:00" as hours and minutes; undefined when it does not read as a time of day. */
export function parseTime(text: string): [number, number] | undefined {
  const match = /^(\d{1,2}):(\d{2})$/.exec(text.trim());
  if (!match) return undefined;
  const hours = Number(match[1]);
  const minutes = Number(match[2]);
  return hours < 24 && minutes < 60 ? [hours, minutes] : undefined;
}

/** The schedule's cron line, or the line that says what to fix. A five-field line is all Gateway's parser needs here. */
export function cronLine(draft: Pick<TriggerDraft, "mode" | "every" | "days" | "at" | "cron">): { line: string } | { error: string } {
  if (draft.mode === "hourly") {
    const every = draft.every;
    return { line: every < 60 ? `*/${every} * * * *` : every === 60 ? "0 * * * *" : `0 */${every / 60} * * *` };
  }
  if (draft.mode === "cron") {
    const line = draft.cron.trim().replace(/\s+/g, " ");
    return line.split(" ").length === 5 ? { line } : { error: "A cron line has five parts: minute, hour, day, month and weekday." };
  }
  const time = parseTime(draft.at);
  if (!time) return { error: "Write the time as 09:00." };
  const picked = draft.days.flatMap((on, day) => (on ? [String(day)] : []));
  if (!picked.length) return { error: "Pick at least one day." };
  const days = picked.length === 7 ? "*" : picked.join(",") === "1,2,3,4,5" ? "1-5" : picked.join(",");
  return { line: `${time[1]} ${time[0]} * * ${days}` };
}

/** The request the draft saves, or the line that says what to fix. */
export function triggerRequestOf(draft: TriggerDraft): { request: BotTriggerRequest } | { error: string } {
  const prompt = draft.prompt.trim();
  if (!prompt) return { error: "Say what it should do when this happens." };
  switch (draft.kind) {
    case "schedule": {
      const cron = cronLine(draft);
      if ("error" in cron) return cron;
      return { request: { kind: "time", prompt, schedule: { cron: cron.line, timezone: draft.timezone } } };
    }
    case "github": {
      const filter: Record<string, unknown> = { kind: draft.githubEvent };
      const branch = draft.branch.trim();
      if (branch && draft.githubEvent === "ci_failed") filter.branch = branch;
      if (branch && draft.githubEvent === "push") filter.ref = `refs/heads/${branch}`;
      if (draft.repo.trim()) filter.repo = draft.repo.trim();
      return { request: { kind: "github", prompt, filter } };
    }
    case "slack": {
      const channel = draft.channel.trim();
      if (!channel) return { error: "Pick the channel." };
      return { request: { kind: "slack", prompt, filter: draft.mentions ? { channel, kind: "mention" } : { channel } } };
    }
    case "linear": {
      const [kind, action] = draft.linearEvent === "comment" ? ["comment", "create"] : ["issue", draft.linearEvent === "issue_created" ? "create" : "update"];
      const filter: Record<string, unknown> = { kind, action };
      if (draft.linearEvent !== "comment" && draft.team.trim()) filter.teamId = draft.team.trim();
      return { request: { kind: "linear", prompt, filter } };
    }
  }
}

const text = (value: unknown) => (typeof value === "string" ? value : undefined);

/** A saved trigger's title in the list, from its kind and filter. */
export function triggerTitle(trigger: Pick<BotTrigger, "kind" | "schedule" | "filter">): string {
  const filter = trigger.filter ?? {};
  switch (trigger.kind) {
    case "time": {
      const line = trigger.schedule?.cron;
      if (line) return `Schedule · ${line}`;
      const minutes = Math.round((trigger.schedule?.everySeconds ?? 3600) / 60);
      return minutes % 60 ? `Every ${minutes} minutes` : minutes === 60 ? "Every hour" : `Every ${minutes / 60} hours`;
    }
    case "github": {
      const event = GITHUB_EVENTS.find((one) => one.id === text(filter.kind))?.label ?? "A GitHub event";
      const branch = text(filter.branch) ?? text(filter.ref)?.replace(/^refs\/heads\//, "");
      const repo = text(filter.repo);
      return [branch ? `${event} on ${branch}` : event, repo].filter(Boolean).join(" · ");
    }
    case "slack": {
      const channel = text(filter.channel) ?? "a channel";
      return filter.kind === "mention" ? `An @-mention in #${channel}` : `A message in #${channel}`;
    }
    case "linear": {
      const team = text(filter.teamId) ?? "any team";
      if (filter.kind === "comment") return "A Linear comment";
      return filter.action === "update" ? `An issue changes in ${team}` : `A new issue in ${team}`;
    }
    case "manual":
      return "By hand";
    case "webhook":
      return "A webhook";
    case "mention":
      return "An @-mention";
    default:
      return "A trigger";
  }
}
