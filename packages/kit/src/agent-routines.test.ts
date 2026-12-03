import { describe, expect, it } from "vitest";
import { createAgentClient, type AgentMessage } from "./agent-chat";
import {
  agentRoutineDetailOf,
  agentRoutineListOf,
  agentRoutineOf,
  noticeRoutineProposal,
  routineKeepBody,
  routineLastFailed,
  routinePath,
  routineProposalOf,
  routineRunOf,
  routineRunText,
  routinesOff,
  agentRoutineScheduleOf,
} from "./agent-routines";

// The agent API's routines as every app reads them: strictly, leaving out a row that is not one.

const RUN = { at: "2026-11-30T09:00:05.000Z", outcome: "done", text: "Two PRs need you: #12 and #14." };
const ROUTINE = {
  id: "r1",
  title: "My PRs",
  prompt: "Summarize what my PRs need",
  schedule: { at: "09:00", timezone: "Europe/Madrid" },
  nextRunAt: "2026-12-01T08:00:00.000Z",
  paused: false,
  since: "2026-11-29T18:00:00.000Z",
  said: "every morning, summarize what my PRs need",
  lastRun: RUN,
};
const PROPOSAL = { title: "My PRs", prompt: "Summarize what my PRs need", schedule: { at: "09:00", days: ["fri", "mon"], timezone: "UTC" }, said: "every weekday morning" };

describe("routines on the wire", () => {
  it("reads a schedule: a time on known days, or an interval of 10 minutes to 7 days", () => {
    expect(agentRoutineScheduleOf({ at: "09:00", timezone: "UTC" })).toEqual({ at: "09:00", timezone: "UTC" });
    expect(agentRoutineScheduleOf({ at: "09:00", days: ["fri", "mon"], timezone: "UTC" })).toEqual({ at: "09:00", days: ["mon", "fri"], timezone: "UTC" });
    expect(agentRoutineScheduleOf({ everySeconds: 3600, timezone: "America/New_York" })).toEqual({ everySeconds: 3600, timezone: "America/New_York" });
    for (const bad of [
      { at: "9:00", timezone: "UTC" },
      { at: "24:00", timezone: "UTC" },
      { at: "09:00", days: [], timezone: "UTC" },
      { at: "09:00", days: ["mon", "mon"], timezone: "UTC" },
      { at: "09:00", days: ["someday"], timezone: "UTC" },
      { at: "09:00" },
      { at: "09:00", timezone: "../x y" },
      { everySeconds: 599, timezone: "UTC" },
      { everySeconds: 604_801, timezone: "UTC" },
      { everySeconds: 1.5e3 + 0.5, timezone: "UTC" },
      { everySeconds: 3600, at: "09:00", timezone: "UTC" },
      null,
    ]) {
      expect(agentRoutineScheduleOf(bad), JSON.stringify(bad)).toBeUndefined();
    }
  });

  it("reads a run, and refuses one that is not one", () => {
    expect(routineRunOf(RUN)).toEqual(RUN);
    expect(routineRunOf({ at: RUN.at, outcome: "failed", error: "GitHub did not answer", dry: true, asks: 2 })).toEqual({ at: RUN.at, outcome: "failed", error: "GitHub did not answer", dry: true, asks: 2 });
    expect(routineRunOf({ ...RUN, outcome: "skipped" })).toBeUndefined();
    expect(routineRunOf({ ...RUN, at: "soon" })).toBeUndefined();
    expect(routineRunOf({ ...RUN, text: "x".repeat(4_001) })).toBeUndefined();
    expect(routineRunOf({ ...RUN, dry: false })).toBeUndefined();
    expect(routineRunOf({ ...RUN, asks: -1 })).toBeUndefined();
  });

  it("reads a routine strictly", () => {
    expect(agentRoutineOf(ROUTINE)).toEqual(ROUTINE);
    expect(agentRoutineOf({ ...ROUTINE, nextRunAt: null, paused: true, lastRun: null })).toMatchObject({ nextRunAt: null, paused: true, lastRun: null });
    for (const [field, bad] of [
      ["id", "w1"],
      ["id", "r0"],
      ["id", "r12345"],
      ["title", " "],
      ["schedule", { at: "nine" }],
      ["nextRunAt", "tomorrow"],
      ["nextRunAt", undefined],
      ["paused", "no"],
      ["since", 1],
      ["lastRun", { at: RUN.at }],
      ["lastRun", undefined],
    ] as const) {
      expect(agentRoutineOf({ ...ROUTINE, [field]: bad }), `${field}`).toBeUndefined();
    }
  });

  it("reads the list and one routine, leaving out a row that is not one", () => {
    expect(agentRoutineListOf({ routines: [ROUTINE, { id: "bad" }, null], max: 10 })).toEqual({ routines: [ROUTINE], max: 10 });
    expect(agentRoutineListOf({ routines: [] })).toBeUndefined();
    expect(agentRoutineListOf({ max: 10 })).toBeUndefined();
    expect(agentRoutineDetailOf({ routine: ROUTINE, runs: [RUN, { outcome: "done" }] })).toEqual({ routine: ROUTINE, runs: [RUN] });
    expect(agentRoutineDetailOf({ routine: { id: "r1" }, runs: [] })).toBeUndefined();
    expect(agentRoutineDetailOf({ routine: ROUTINE })).toBeUndefined();
  });

  it("reads the chat's proposal, and keeps it in the device's zone", () => {
    const notice = (fields: Partial<Extract<AgentMessage, { kind: "notice" }>>): AgentMessage => ({ kind: "notice", topic: "routines", state: "proposed", text: "I can do that every weekday at 9:00.", ...fields });
    const proposal = noticeRoutineProposal(notice({ routine: PROPOSAL }));
    expect(proposal).toEqual({ ...PROPOSAL, schedule: { at: "09:00", days: ["mon", "fri"], timezone: "UTC" } });
    expect(noticeRoutineProposal(notice({ state: "kept", routine: PROPOSAL }))).toBeUndefined();
    expect(noticeRoutineProposal(notice({ topic: "watches", routine: PROPOSAL }))).toBeUndefined();
    expect(routineProposalOf({ ...PROPOSAL, said: "" })).toBeUndefined();
    expect(JSON.parse(routineKeepBody(proposal!, "Europe/Madrid")).schedule).toEqual({ at: "09:00", days: ["mon", "fri"], timezone: "Europe/Madrid" });
    expect(JSON.parse(routineKeepBody(proposal!, "not a zone")).schedule.timezone).toBe("UTC");
  });

  it("says what each run did, and whether the last one failed", () => {
    expect(routineRunText({ at: RUN.at, outcome: "done", text: "Two PRs" })).toBe("Two PRs");
    expect(routineRunText({ at: RUN.at, outcome: "nothing" })).toBe("Nothing new");
    expect(routineRunText({ at: RUN.at, outcome: "failed", error: "GitHub did not answer" })).toBe("GitHub did not answer");
    expect(routineLastFailed(agentRoutineOf({ ...ROUTINE, lastRun: { at: RUN.at, outcome: "failed" } })!)).toBe(true);
    expect(routineLastFailed(agentRoutineOf(ROUTINE)!)).toBe(false);
    expect(routinePath("r12")).toBe("/agent/routines/r12");
    expect([routinePath("r0"), routinePath("../r1"), routinePath("r12345")]).toEqual([undefined, undefined, undefined]);
    expect([routinesOff(404), routinesOff(503, { error: "routines_off" }), routinesOff(503, { error: "routines_unavailable" }), routinesOff(404, { error: "not_found" })]).toEqual([true, true, false, true]);
  });
});

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
const client = (answer: (url: string, init?: RequestInit) => Response) => createAgentClient({ baseUrl: "https://agents.test", apiKey: "k", fetch: async (url, init) => answer(String(url), init) });

describe("the agent client's routine calls", () => {
  it("reads the list, off with routines off, and a failure otherwise", async () => {
    expect(await client(() => json({ routines: [ROUTINE], max: 10 })).routines()).toEqual({ kind: "list", list: { routines: [ROUTINE], max: 10 } });
    expect((await client(() => json({ error: "routines_off", detail: "x" }, 503)).routines()).kind).toBe("off");
    expect((await client(() => json({}, 404)).routines()).kind).toBe("off");
    expect(await client(() => json({ error: "routines_unavailable", detail: "Later" }, 503)).routines()).toEqual({ kind: "failed", failure: { status: 503, error: "routines_unavailable", detail: "Later" } });
    expect(await client(() => json({ nope: 1 })).routines()).toEqual({ kind: "failed", failure: { status: 502 } });
  });

  it("reads one routine with its runs, and a missing one is gone", async () => {
    const seen: string[] = [];
    const api = client((url) => {
      seen.push(url);
      return url.endsWith("/r2") ? json({ error: "not_found", detail: "No such routine" }, 404) : json({ routine: ROUTINE, runs: [RUN] });
    });
    expect(await api.routine("r1")).toEqual({ kind: "routine", detail: { routine: ROUTINE, runs: [RUN] } });
    expect((await api.routine("r2")).kind).toBe("gone");
    expect((await api.routine("../x")).kind).toBe("gone");
    expect(seen).toEqual(["https://agents.test/agent/routines/r1", "https://agents.test/agent/routines/r2"]);
  });

  it("keeps a proposal in the device's zone, and deletes a routine", async () => {
    const sent: { url: string; method?: string; body?: unknown }[] = [];
    const api = client((url, init) => {
      sent.push({ url, method: init?.method, body: init?.body ? JSON.parse(String(init.body)) : undefined });
      if (init?.method === "DELETE") return url.endsWith("/r1") ? json({ deleted: true }) : json({ error: "not_found" }, 404);
      return json({ routine: ROUTINE }, 201);
    });
    const proposal = routineProposalOf(PROPOSAL)!;
    expect(await api.keepRoutine(proposal, "Europe/Madrid")).toEqual({ kind: "kept", routine: ROUTINE });
    expect(sent[0]).toEqual({ url: "https://agents.test/agent/routines", method: "POST", body: { ...proposal, schedule: { ...proposal.schedule, timezone: "Europe/Madrid" } } });
    expect(await api.deleteRoutine("r1")).toEqual({ kind: "deleted" });
    expect(await api.deleteRoutine("r2")).toEqual({ kind: "gone" });
    expect(sent.slice(1).map((call) => call.method)).toEqual(["DELETE", "DELETE"]);
  });

  it("says why Keep was refused", async () => {
    const proposal = routineProposalOf(PROPOSAL)!;
    expect(await client(() => json({ error: "routines_full", detail: "You keep 10 already." }, 409)).keepRoutine(proposal)).toEqual({ kind: "failed", failure: { status: 409, error: "routines_full", detail: "You keep 10 already." } });
    expect((await client(() => json({ error: "routines_off" }, 503)).keepRoutine(proposal)).kind).toBe("off");
    expect(await client(() => json({ routine: { id: "r1" } }, 201)).keepRoutine(proposal)).toEqual({ kind: "failed", failure: { status: 502 } });
  });
});
