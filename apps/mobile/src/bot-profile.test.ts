import type { BotListItem } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { KNOWLEDGE_ADD, botConnectorItems, botSkillItems, connectorCategory, skillCategories, toggleWord, visibilityLine, PROFILE_TABS, SUGGESTIONS, activityRows, canDelete, dayOf, deleteDone, deleteText, deleteTitle, pauseControl, profileErrorLine, profileFacts, statusWords, suggestionsHidden, type ActivityRun, PAGE_TITLES, routinesValue, skillsValue, connectorsValue, runsOnWords, computerState, scheduleWords, triggerRows, editProblem, editBody, offeredConnectors, NAME_MAX, JOB_MAX } from "./bot-profile";
import type { BotTriggerItem } from "@nexus/kit";

const bot = (fields: Partial<BotListItem> = {}): BotListItem => ({
  id: "bot_1",
  kind: "custom",
  name: "Demo bot",
  job: "Say hello",
  ownerKind: "person",
  avatar: "pentagon",
  paused: false,
  pausedReason: null,
  agent: "claude",
  model: null,
  runsOn: "cloud",
  createdAt: "2026-12-16T22:46:21.367Z",
  lastRunAt: null,
  ...fields,
});

describe("pauseControl", () => {
  it("offers Pause while the bot runs", () => {
    expect(pauseControl(bot())).toEqual({ action: "pause", label: "Pause", blocked: null });
  });

  it("offers Resume for a pause set by hand", () => {
    expect(pauseControl(bot({ paused: true, pausedReason: "owner" }))).toEqual({ action: "resume", label: "Resume", blocked: null });
    expect(pauseControl(bot({ paused: true, pausedReason: "admin" })).blocked).toBeNull();
    expect(pauseControl(bot({ paused: true, pausedReason: null })).blocked).toBeNull();
  });

  it("dims Resume for a pause only the system lifts, and says why in desktop's words", () => {
    expect(pauseControl(bot({ paused: true, pausedReason: "quota" })).blocked).toBe("It used its runs for this hour. It resumes by itself.");
    expect(pauseControl(bot({ paused: true, pausedReason: "kill_switch" })).blocked).toBe("Bots are off in this organization.");
    expect(pauseControl(bot({ paused: true, pausedReason: "owner_left" })).blocked).toBe("Its owner left the organization.");
    expect(pauseControl(bot({ paused: true, pausedReason: "source_removed" })).blocked).toBe("The source of its trigger was removed.");
  });
});

describe("delete confirm", () => {
  it("titles the confirm with the bot's name", () => {
    expect(deleteTitle("Demo bot")).toBe("Delete “Demo bot”?");
  });

  it("says what delete does to a personal bot, by its newest run", () => {
    expect(deleteText(bot(), null)).toBe("Its schedules and triggers stop. You can no longer open its chat, runs or memory. This can’t be undone.");
    expect(deleteText(bot(), "done")).toBe("Its schedules and triggers stop. You can no longer open its chat, runs or memory. This can’t be undone.");
    expect(deleteText(bot(), "running")).toBe(
      "Its schedules and triggers stop, but the run in progress goes on until it ends. You can no longer open its chat, runs or memory. This can’t be undone.",
    );
    expect(deleteText(bot(), "queued")).toBe(
      "Its schedules and triggers stop, and its queued run won’t start. You can no longer open its chat, runs or memory. This can’t be undone.",
    );
  });

  it("says a company bot is lost by everyone in the organization", () => {
    const company = bot({ ownerKind: "company" });
    expect(deleteText(company, null, "Acme")).toBe(
      "Everyone in Acme loses this bot. Its schedules and triggers stop, and nobody can open its chat, runs or memory. This can’t be undone.",
    );
    expect(deleteText(company, "queued")).toBe(
      "Everyone in your organization loses this bot. Its schedules and triggers stop, and its queued run won’t start. Nobody can open its chat, runs or memory. This can’t be undone.",
    );
  });

  it("never offers to delete Nexus, and counts a 404 on delete as deleted", () => {
    expect(canDelete(bot())).toBe(true);
    expect(canDelete(bot({ kind: "nexus" }))).toBe(false);
    expect(deleteDone(null)).toBe(true);
    expect(deleteDone(404)).toBe(true);
    expect(deleteDone(403)).toBe(false);
  });
});

describe("profile facts", () => {
  it("lists status, owner, agent, look, where it runs and when it was made", () => {
    expect(profileFacts(bot())).toEqual([
      { label: "Status", value: "Active" },
      { label: "Owner", value: "You" },
      { label: "Coding agent", value: "Claude Code" },
      { label: "Look", value: "Pentagon" },
      { label: "Runs on", value: "Nexus cloud" },
      { label: "Created", value: "Dec 16, 2026" },
    ]);
  });

  it("names who or what paused the bot", () => {
    expect(statusWords(bot({ paused: true, pausedReason: "owner" }))).toBe("Paused by you");
    expect(statusWords(bot({ paused: true, pausedReason: "quota" }))).toBe("Paused: it used its runs for this hour");
    expect(statusWords(bot({ paused: true, pausedReason: "holiday" }))).toBe("Paused");
  });

  it("reads a day, and nothing from a time that does not read", () => {
    expect(dayOf("2026-01-05T00:00:00Z")).toBe("Jan 5, 2026");
    expect(dayOf("soon")).toBeNull();
    expect(dayOf(null)).toBeNull();
  });
});

describe("profile errors", () => {
  it("uses its own lines for 403, 404 and 409, and the usual line otherwise", () => {
    expect(profileErrorLine("delete", 403, false, "x")).toBe("You don’t have permission to delete this bot.");
    expect(profileErrorLine("pause", 403, false, "x")).toBe("You don’t have permission to change this bot.");
    expect(profileErrorLine("resume", 409, false, "x")).toBe("This pause can only be lifted by the system.");
    expect(profileErrorLine("pause", 409, false, "x")).toBe("The bot changed. Open its profile again.");
    expect(profileErrorLine("pause", 404, false, "x")).toBe("This bot is gone, or you can’t change it.");
    expect(profileErrorLine("delete", 404, false, "x")).toBe("Bots are not available yet.");
    expect(profileErrorLine("delete", 500, false, "usual")).toBe("usual");
    expect(profileErrorLine("delete", 500, true, "x")).toBe("This bot is gone. It was deleted, or it belongs to another organization.");
  });
});

describe("profile tabs and suggestions", () => {
  it("offers Activity, Library and Knowledge, Activity first", () => {
    expect(PROFILE_TABS.map((tab) => tab.label)).toEqual(["Activity", "Library", "Knowledge"]);
  });

  it("offers Create a routine, which writes a request, and Add to a meeting, which says it is not available", () => {
    expect(SUGGESTIONS.map((item) => [item.label, item.step])).toEqual([
      ["Create a routine", { kind: "ask", draft: "Create a routine: " }],
      ["Add to a meeting", { kind: "unavailable", line: "Adding a bot to a meeting isn’t available yet." }],
    ]);
  });

  it("hides the suggestions only when the stored value is true", () => {
    expect(suggestionsHidden(true)).toBe(true);
    expect([undefined, false, "true", 1].map(suggestionsHidden)).toEqual([false, false, false, false]);
  });
});

describe("activityRows", () => {
  const run = (fields: Partial<ActivityRun> = {}): ActivityRun => ({
    id: "brun_1",
    status: "done",
    outcomeLine: null,
    queuedAt: "2026-12-18T03:01:06.300Z",
    startedAt: "2026-12-18T03:01:07.000Z",
    message: "Hi bot, are you back?",
    source: "manual",
    ...fields,
  });
  const now = Date.parse("2026-12-18T04:00:00.000Z");

  it("titles a run by its message and says its state", () => {
    expect(activityRows({ paused: false, pausedReason: null }, [run()], now)).toEqual([
      { id: "brun_1", title: "Hi bot, are you back?", state: "Done", detail: null, at: "2026-12-18T03:01:06.300Z" },
    ]);
  });

  it("titles a run without a message by what woke it", () => {
    const rows = activityRows({ paused: false, pausedReason: null }, [
      run({ id: "a", message: null, source: "time" }),
      run({ id: "b", message: "  ", source: "github" }),
      run({ id: "c", message: null, source: "other" }),
      run({ id: "d", message: null, source: null }),
    ], now);
    expect(rows.map((row) => row.title)).toEqual(["Scheduled run", "GitHub trigger", "Trigger run", "Message"]);
  });

  it("says Expired with its retry line, and On hold while the bot is paused by hand", () => {
    expect(activityRows({ paused: false, pausedReason: null }, [run({ status: "expired" })], now)[0]).toMatchObject({
      state: "Expired",
      detail: "It stopped before it could answer. Send the message again to retry.",
    });
    expect(activityRows({ paused: true, pausedReason: "owner" }, [run({ status: "queued", startedAt: null })], now)[0]?.state).toBe("On hold");
  });
});

describe("visibilityLine", () => {
  it("says who can see the bot, and nothing when the audience is not known", () => {
    expect(visibilityLine({ audience: "private" })).toEqual({ icon: "lock", line: "Private to you" });
    expect(visibilityLine({ audience: "projects" })).toEqual({ icon: "members", line: "Visible to project members" });
    expect([visibilityLine({}), visibilityLine({ audience: null }), visibilityLine({ audience: "other" })]).toEqual([null, null, null]);
  });
});

describe("knowledge", () => {
  const known = [{ name: "review", description: "Review a pull request" }, { name: "deploy", description: "  " }];

  it("lists the bot's own skills with the description of a known skill of that name", () => {
    expect(botSkillItems(["review", "mine"], known)).toEqual([
      { key: "review", name: "/review", detail: "Review a pull request" },
      { key: "mine", name: "/mine", detail: null },
    ]);
    expect(botSkillItems([], known)).toEqual([]);
  });

  it("lists Your skills and Library with counts, and leaves out a list that could not be read", () => {
    expect(skillCategories(known, [{ name: "triage", description: "Sort issues" }]).map((c) => [c.label, c.items.map((i) => i.name)])).toEqual([
      ["Your skills", ["/review", "/deploy"]],
      ["Library", ["/triage"]],
    ]);
    expect(skillCategories(null, []).map((c) => [c.label, c.items.length])).toEqual([["Library", 0]]);
    expect(skillCategories(null, null)).toEqual([]);
  });

  it("lists the bot's connectors and the connectors you can use", () => {
    expect(botConnectorItems(["github"], [{ name: "github", description: "Repos and pull requests" }])).toEqual([
      { key: "github", name: "github", detail: "Repos and pull requests" },
    ]);
    expect(botConnectorItems(["linear"], null)).toEqual([{ key: "linear", name: "linear", detail: null }]);
    expect(connectorCategory([{ name: "linear", description: null }])).toEqual([{ id: "connectors", label: "Connectors", items: [{ key: "linear", name: "linear", detail: null }] }]);
    expect(connectorCategory(null)).toEqual([]);
  });

  it("says Show while a category is closed and Hide while it is open", () => {
    expect([toggleWord(false), toggleWord(true)]).toEqual(["Show", "Hide"]);
  });

  it("offers Add a skill and Add a connector, each writing a request", () => {
    expect(KNOWLEDGE_ADD.map((item) => [item.label, item.draft])).toEqual([["Add a skill", "Add a skill: "], ["Add a connector", "Add a connector: "]]);
  });
});

describe("settings-style profile (v6)", () => {
  const trigger = (fields: Partial<BotTriggerItem> = {}): BotTriggerItem => ({
    id: "trg_1",
    kind: "time",
    prompt: "Summarize yesterday",
    enabled: true,
    schedule: { everySeconds: 86400, cron: null, timezone: null },
    nextRunAt: null,
    ...fields,
  });

  it("names each sub-screen", () => {
    expect(PAGE_TITLES).toEqual({ main: "", library: "Library", computer: "Computer", routines: "Routines", skills: "Skills", connectors: "Connectors", edit: "Edit" });
  });

  it("counts enabled routines as N on, and says nothing until they are read", () => {
    expect(routinesValue(null)).toBe("");
    expect(routinesValue([])).toBe("0 on");
    expect(routinesValue([trigger(), trigger({ id: "trg_2", enabled: false }), trigger({ id: "trg_3" })])).toBe("2 on");
  });

  it("counts skills and connectors with the singular", () => {
    expect([skillsValue(0), skillsValue(1), skillsValue(23)]).toEqual(["0 skills", "1 skill", "23 skills"]);
    expect([connectorsValue(0), connectorsValue(1), connectorsValue(2)]).toEqual(["0 connectors", "1 connector", "2 connectors"]);
  });

  it("says where the bot runs", () => {
    expect([runsOnWords("cloud"), runsOnWords("byoc"), runsOnWords("other")]).toEqual(["Nexus cloud", "Your own runner", "other"]);
  });

  it("reads the Computer state from the newest run, then the pause", () => {
    expect(computerState({ paused: false }, null)).toBe("");
    expect(computerState({ paused: false }, [])).toBe("Idle");
    expect(computerState({ paused: false }, [{ status: "running" }, { status: "done" }])).toBe("Running");
    expect(computerState({ paused: true }, [{ status: "queued" }])).toBe("Queued");
    expect(computerState({ paused: true }, [{ status: "done" }])).toBe("Paused");
    expect(computerState({ paused: false }, [{ status: "done" }, { status: "running" }])).toBe("Idle");
    expect(computerState({ paused: false }, [{ status: "constructor" }])).toBe("Idle");
    expect(runsOnWords("toString")).toBe("toString");
  });

  it("writes a schedule in words", () => {
    expect(scheduleWords(null)).toBe("");
    expect(scheduleWords({ everySeconds: 3600, cron: null, timezone: null })).toBe("Every hour");
    expect(scheduleWords({ everySeconds: 7200, cron: null, timezone: "America/Hermosillo" })).toBe("Every 2 hours · America/Hermosillo");
    expect(scheduleWords({ everySeconds: 900, cron: null, timezone: null })).toBe("Every 15 minutes");
    expect(scheduleWords({ everySeconds: null, cron: "0 9 * * 1", timezone: null })).toBe("Cron 0 9 * * 1");
  });

  it("lists routines read-only with On or Off", () => {
    expect(triggerRows([trigger(), trigger({ id: "trg_2", kind: "webhook", enabled: false }), trigger({ id: "trg_3", kind: "odd", prompt: "" })])).toEqual([
      { id: "trg_1", title: "Schedule · Every day", detail: "Summarize yesterday", state: "On" },
      { id: "trg_2", title: "Webhook", detail: "Summarize yesterday", state: "Off" },
      { id: "trg_3", title: "Trigger", detail: "", state: "On" },
    ]);
  });

  it("checks the edit draft", () => {
    expect(editProblem({ name: "Phone demo bot", job: "", look: "page" })).toBeNull();
    expect(editProblem({ name: "   ", job: "", look: "page" })).toBe("Give the bot a name.");
    expect(editProblem({ name: "x".repeat(NAME_MAX + 1), job: "", look: "page" })).toBe("The name can be at most 60 characters.");
    expect(editProblem({ name: "ok", job: "x".repeat(JOB_MAX + 1), look: "page" })).toBe("The job can be at most 2000 characters.");
  });

  it("sends only the changed edit fields, trimmed, or nothing", () => {
    const before = { name: "Phone demo bot", job: "Demo", look: "page" };
    expect(editBody(before, { ...before })).toBeNull();
    expect(editBody(before, { ...before, name: "  Phone demo bot " })).toBeNull();
    expect(editBody(before, { ...before, name: " Phone demo 2 ", look: "orbit" })).toEqual({ name: "Phone demo 2", avatar: "orbit" });
    expect(editBody(before, { ...before, job: "" })).toEqual({ job: "" });
  });

  it("keeps only the connectors this Gateway offers", () => {
    expect(offeredConnectors(null)).toBeNull();
    expect(offeredConnectors([{ name: "a" }, { name: "b", offered: false }, { name: "c", offered: true }]).map((c) => c.name)).toEqual(["a", "c"]);
  });
});
