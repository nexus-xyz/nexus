import type { Bot, RunCard } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { botActions, botMessage, botStatus, deleteText, newBotRequest, newName, resumeBlocked, sortBots } from "./bot-rules";
import { runLine } from "./bot-run-line";
import { cronLine, emptyTrigger, triggerRequestOf, triggerTitle } from "./bot-triggers";

const bot = (fields: Partial<Bot>): Bot => ({
  id: "bot", kind: "custom", name: "Bot", job: "", ownerKind: "person", agent: "claude", runsOn: "cloud", projects: [], audience: "projects",
  trust: "ask_first", limits: { runsPerHour: 20, maxWorkers: 2 }, paused: false, skippedCount: 0, createdAt: "", updatedAt: "", ...fields,
});
const NOW = Date.parse("2026-12-23T12:00:00Z");
const card = (fields: Partial<RunCard>): RunCard => ({
  id: "r", botId: "bot", status: "done", attempt: 1, readOnly: false, spendMicros: 0, queuedAt: "2026-12-23T11:59:30Z", sessions: [], ...fields,
});

describe("sortBots", () => {
  it("keeps Nexus apart, then puts personal bots before company bots, by name", () => {
    const { nexus, others } = sortBots([
      bot({ id: "c", name: "alpha", ownerKind: "company" }), bot({ id: "n", kind: "nexus", name: "Nexus" }), bot({ id: "b", name: "Zed" }), bot({ id: "a", name: "beta" }),
    ]);
    expect(nexus?.id).toBe("n");
    expect(others.map((one) => one.id)).toEqual(["a", "b", "c"]);
  });
});

describe("botStatus", () => {
  it("puts a pause first, then a running run, then the newest run", () => {
    expect(botStatus(bot({ paused: true, pausedReason: "quota" }), [card({ status: "running" })], NOW)).toEqual({ kind: "paused", reason: "quota" });
    expect(botStatus(bot({}), [card({ status: "failed" }), card({ status: "running" })], NOW)).toEqual({ kind: "running" });
    expect(botStatus(bot({}), [card({ status: "needs_decision" })], NOW)).toEqual({ kind: "needs" });
  });

  it("does not count a queued run nothing started for minutes as work", () => {
    expect(botStatus(bot({}), [card({ status: "queued", queuedAt: "2026-12-23T11:50:00Z" })], NOW)).toEqual({ kind: "idle" });
    expect(botStatus(bot({}), [card({ status: "queued" })], NOW)).toEqual({ kind: "running" });
  });
});

describe("newBotRequest", () => {
  const draft = { name: "  CI Doctor ", job: "fix CI", agent: "claude", ownerKind: "person" as const, audience: "projects" as const };
  it("names the first field to fix", () => {
    expect(newBotRequest({ ...draft, name: " " })).toEqual({ error: "Give the bot a name." });
    expect(newBotRequest({ ...draft, job: "" })).toEqual({ error: "Say what the bot's job is." });
  });
  it("names a payer only when the person said who pays", () => {
    const request = (pays?: "credits") => (newBotRequest(draft, pays) as { request: object }).request;
    expect(request()).not.toHaveProperty("pays");
    expect(request("credits")).toMatchObject({ pays: "credits" });
  });
  it("trims the text and runs on the cloud", () => {
    expect(newBotRequest(draft)).toEqual({ request: { name: "CI Doctor", job: "fix CI", agent: "claude", ownerKind: "person", runsOn: "cloud", audience: "projects" } });
  });
});

describe("botMessage", () => {
  it("refuses an empty or too long message", () => {
    expect(botMessage("  ")).toEqual({ error: "Write a message first." });
    expect(botMessage("x".repeat(4001))).toHaveProperty("error");
    expect(botMessage(" hi ")).toEqual({ text: "hi" });
  });
});

describe("the bot menu", () => {
  it("lets Nexus pause only, and a company bot change only for an admin", () => {
    expect(botActions(bot({ kind: "nexus" }), false)).toEqual(["pause"]);
    expect(botActions(bot({ paused: true }), false)).toEqual(["rename", "resume", "delete"]);
    expect(botActions(bot({ ownerKind: "company" }), false)).toEqual([]);
    expect(botActions(bot({ ownerKind: "company" }), true)).toHaveLength(3);
  });

  it("says why only the system lifts a pause", () => {
    expect(resumeBlocked("owner")).toBeUndefined();
    expect(resumeBlocked("kill_switch")).toBe("Bots are off in this organization.");
  });

  it("drops an empty or unchanged rename", () => {
    expect(newName("  Doc  ", "Doc")).toBeUndefined();
    expect(newName("", "Doc")).toBeUndefined();
    expect(newName("x".repeat(50), "Doc")).toHaveLength(40);
  });

  it("says what Delete stops", () => {
    expect(deleteText(bot({}), "running")).toBe("Its schedules and triggers stop, and its run in progress stops now. You can no longer open its chat, runs or memory. This can’t be undone.");
    expect(deleteText(bot({ ownerKind: "company" }), undefined, "Acme")).toMatch(/^Everyone in Acme loses this bot\./);
  });
});

describe("runLine", () => {
  it("starts quietly, and says plainly when a start is late", () => {
    expect(runLine(bot({}), card({ status: "queued" }), [card({ status: "queued" })], NOW)).toEqual({ kind: "starting" });
    const late = card({ status: "queued", queuedAt: "2026-12-23T11:50:00Z" });
    expect(runLine(bot({}), late, [late], NOW)).toMatchObject({ title: "Not started yet · 10 min", act: "cancel" });
  });

  it("holds a message behind a run under way, and behind a pause", () => {
    const next = card({ id: "next", status: "queued" });
    expect(runLine(bot({}), next, [next, card({ status: "running" })], NOW)).toMatchObject({ title: "Waiting its turn" });
    expect(runLine(bot({ paused: true, pausedReason: "owner" }), next, [next], NOW)).toMatchObject({ title: "The bot is paused" });
  });

  it("says a plan-paid run waits for the computer", () => {
    const waiting = card({ status: "queued", reason: { code: "waiting_for_computer" } });
    expect(runLine(bot({}), waiting, [waiting], NOW)).toMatchObject({ title: "Waiting for your computer" });
  });

  it("offers to send a failed message again, and leaves a run taken back out", () => {
    const failed = card({ status: "failed", message: "fix it", startedAt: "2026-12-23T11:59:40Z", endedAt: "2026-12-23T12:00:00Z" });
    expect(runLine(bot({}), failed, [failed], NOW)).toMatchObject({ trouble: true, title: "It stopped before it could answer", detail: "After 20 s.", act: "again" });
    expect(runLine(bot({}), card({ status: "cancelled" }), [], NOW)).toEqual({ kind: "none" });
  });
});

describe("triggers", () => {
  const draft = { ...emptyTrigger("schedule", "Europe/Lisbon"), prompt: "triage" };
  it("makes the desktop's cron lines", () => {
    expect(cronLine({ ...draft, mode: "hourly", every: 15 })).toEqual({ line: "*/15 * * * *" });
    expect(cronLine({ ...draft, mode: "hourly", every: 180 })).toEqual({ line: "0 */3 * * *" });
    expect(cronLine(draft)).toEqual({ line: "0 9 * * 1-5" });
    expect(cronLine({ ...draft, at: "9.30" })).toEqual({ error: "Write the time as 09:00." });
    expect(cronLine({ ...draft, days: draft.days.map(() => false) })).toEqual({ error: "Pick at least one day." });
  });

  it("makes the desktop's filters", () => {
    expect(triggerRequestOf({ ...draft, kind: "github", githubEvent: "push", branch: "main", repo: "acme/api" })).toEqual({
      request: { kind: "github", prompt: "triage", filter: { kind: "push", ref: "refs/heads/main", repo: "acme/api" } },
    });
    expect(triggerRequestOf({ ...draft, kind: "slack", channel: "C123", mentions: true })).toEqual({ request: { kind: "slack", prompt: "triage", filter: { channel: "C123", kind: "mention" } } });
    expect(triggerRequestOf({ ...draft, kind: "slack" })).toEqual({ error: "Pick the channel." });
    expect(triggerRequestOf({ ...draft, kind: "linear", linearEvent: "comment", team: "T1" })).toEqual({ request: { kind: "linear", prompt: "triage", filter: { kind: "comment", action: "create" } } });
    expect(triggerRequestOf({ ...draft, prompt: " " })).toEqual({ error: "Say what it should do when this happens." });
  });

  it("titles a saved trigger from its filter", () => {
    expect(triggerTitle({ kind: "github", filter: { kind: "ci_failed", branch: "main" } })).toBe("A check fails on main");
    expect(triggerTitle({ kind: "linear", filter: { kind: "issue", action: "update", teamId: "ENG" } })).toBe("An issue changes in ENG");
    expect(triggerTitle({ kind: "time", schedule: { everySeconds: 7200, timezone: "UTC" } })).toBe("Every 2 hours");
  });
});
