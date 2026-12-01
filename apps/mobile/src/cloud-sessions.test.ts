import type { CloudMachine, ChatSessionSummary, Session, SyncedThread } from "@nexus/kit";
import type { UnifiedSession } from "@nexus/kit/session-history";
import { describe, expect, it } from "vitest";
import { cloudHref, cloudRows, cloudRowState, latestOf, projectOfRepo, type CloudListRow } from "./cloud-sessions";
import type { TitleState } from "./code-sessions";
import { allEntries, drawerEntries, entrySections, needsYouFirst } from "./drawer-groups";

const at = (minutesAgo: number) => new Date(Date.UTC(2026, 10, 30, 12, 0) - minutesAgo * 60_000).toISOString();

const machine = (id: string, fields: Partial<CloudMachine> = {}): CloudMachine => ({
  id, sessionId: `t_${id}`, title: `Machine ${id}`, name: `Machine ${id}`, provider: "boat", size: "default", state: "ready", error: null,
  createdAt: at(30), sleepingSince: null, stopReason: null, queuedUntil: null, hostOnline: true, ...fields,
});

const session = (id: string, fields: Partial<Session> = {}): Session => ({
  id, repo: "acme/landing-page", agent: "claude", model: null, title: `Session ${id}`, state: "running", threadId: `t_${id}`, error: null,
  startedBy: { kind: "person", id: "usr_1" }, createdAt: at(60), updatedAt: at(10), stoppedAt: null, machine: machine(`cm_${id}`, { sessionId: null }),
  fencingToken: 1, runner: null, ...fields,
});

describe("the phone's cloud sessions, as one list", () => {
  it("lists a Gateway session once with its machine, then each desktop session's machine, newest first", () => {
    const rows = cloudRows(
      [session("cs_1")],
      [machine("cm_cs_1"), machine("cm_desk", { createdAt: at(5) }), machine("cm_old", { sessionId: null })],
    );
    expect(rows.map(({ key, sessionId, machineId, threadId, project }) => ({ key, sessionId, machineId, threadId, project }))).toEqual([
      { key: "cloud:cm_desk", sessionId: null, machineId: "cm_desk", threadId: "t_cm_desk", project: null },
      { key: "cloud:cm_cs_1", sessionId: "cs_1", machineId: "cm_cs_1", threadId: "t_cs_1", project: "landing-page" },
    ]);
  });

  it("reads a sleeping machine as asleep and not live, and a failed one as failed", () => {
    const [asleep] = cloudRows([], [machine("cm_1", { state: "sleeping", sleepingSince: at(1) })]);
    expect(asleep).toMatchObject({ live: false, asleep: true, failed: false, updatedAt: at(1) });
    const [failed] = cloudRows([session("cs_1", { state: "failed" })], []);
    expect(failed).toMatchObject({ live: false, failed: true });
  });

  it("names the project as the desktop does: the repository's name", () => {
    expect(projectOfRepo("acme/landing-page")).toBe("landing-page");
    expect(projectOfRepo("https://github.com/acme/api.git")).toBe("api");
    expect(projectOfRepo("git@github.com:acme/api.git")).toBe("api");
    expect(projectOfRepo("")).toBeNull();
    expect(projectOfRepo(null)).toBeNull();
  });
});

describe("a cloud session's mark, from its latest event", () => {
  const live = { live: true, failed: false };
  it("needs you while its latest event asks, works otherwise, and rests after its turn", () => {
    expect(cloudRowState(live, { kind: "approval" })).toBe("needsYou");
    expect(cloudRowState(live, { kind: "text" })).toBe("working");
    expect(cloudRowState(live, undefined)).toBe("working");
    expect(cloudRowState(live, { kind: "turnEnd", status: "completed" })).toBe("idle");
    expect(cloudRowState(live, { kind: "turnEnd", status: "error" })).toBe("failed");
    expect(cloudRowState({ live: false, failed: false }, { kind: "approval" })).toBe("idle");
    expect(cloudRowState({ live: true, failed: true }, { kind: "approval" })).toBe("failed");
  });

  it("reads the latest event's kind and status, and nothing from a body that does not read", () => {
    expect(latestOf(JSON.stringify({ kind: "turnEnd", status: "completed", text: "ignored" }), 5)).toEqual({ kind: "turnEnd", status: "completed", at: 5 });
    expect(latestOf("{not json")).toBeUndefined();
    expect(latestOf(null)).toBeUndefined();
    expect(latestOf(JSON.stringify({ status: "x" }))).toBeUndefined();
  });

  it("opens by its session id, or by its machine and thread, and asks for the approval from a push", () => {
    expect(cloudHref({ sessionId: "cs_1", machineId: "cm_1", threadId: "t_1" })).toEqual({ pathname: "/cloud-sessions/[id]", params: { id: "cs_1" } });
    expect(cloudHref({ sessionId: null, machineId: "cm_1", threadId: "t_1" }, true)).toEqual({ pathname: "/cloud-sessions/[id]", params: { id: "cm_1", thread: "t_1", ask: "1" } });
  });
});

const cloud = (key: string, state: CloudListRow["state"], project: string | null, minutesAgo: number): CloudListRow => ({
  key, sessionId: null, machineId: key, threadId: `t_${key}`, title: key, project, updatedAt: at(minutesAgo), live: true, failed: false, asleep: false, state,
});
const code = (id: string, minutesAgo: number, status: SyncedThread["status"] = "completed"): UnifiedSession => ({
  source: "synced", id, updatedAt: at(minutesAgo), thread: { threadId: id, status, lastSeq: 3, keyVersion: 1 } as SyncedThread, origin: { kind: "unknown" },
});
const chat = (id: string, minutesAgo: number): UnifiedSession => ({
  source: "chat", id, updatedAt: at(minutesAgo), chat: { id, title: id, updatedAt: at(minutesAgo) } as ChatSessionSummary, origin: { kind: "chat" },
});
const open = (projectName: string, waiting = false): TitleState => ({ state: "open", title: { title: "t", projectName }, ...(waiting ? { waiting } : {}) });
const keys = (entries: { key: string }[]) => entries.map(({ key }) => key);

describe("the drawer with cloud sessions in it", () => {
  it("puts a cloud session under its project by name, and the sessions that need you first", () => {
    const sessions = [code("a", 1), code("b", 2), code("c", 3, "running"), chat("chat", 4)];
    const titles = { a: open("landing-page"), b: open("landing-page"), c: open("landing-page", true) };
    const groups = drawerEntries(sessions, titles, "folder", [cloud("cm_wait", "needsYou", "Landing-Page", 9), cloud("cm_api", "working", "api", 0), cloud("cm_none", "idle", null, 0)]);
    expect(groups.projects.map(({ name, entries }) => [name, keys(entries)])).toEqual([
      ["landing-page", ["synced:c", "cm_wait", "synced:a", "synced:b"]],
      ["api", ["cm_api"]],
    ]);
    expect(keys(groups.recent)).toEqual(["cm_none", "chat:chat"]);
  });

  it("keeps Recent to its rows after the cloud sessions join it, and says it holds more", () => {
    const groups = drawerEntries([chat("one", 1), chat("two", 2)], {}, "folder", [cloud("cm_1", "needsYou", null, 50), cloud("cm_2", "idle", null, 0)], 2);
    expect(keys(groups.recent)).toEqual(["cm_1", "cm_2"]);
    expect(groups.more).toBe(true);
  });

  it("groups cloud sessions as Cloud by machine, and by their state by status", () => {
    const row = cloud("cm_1", "needsYou", "api", 0);
    expect(drawerEntries([], {}, "machine", [row]).projects.map(({ key, name }) => [key, name])).toEqual([["cloud", "Cloud"]]);
    expect(drawerEntries([], {}, "status", [row]).projects.map(({ name }) => name)).toEqual(["Waiting on you"]);
    expect(keys(drawerEntries([], {}, "none", [row]).recent)).toEqual(["cm_1"]);
  });

  it("orders needs you first, then newest first", () => {
    const entries = allEntries([chat("new", 0)], {}, [cloud("cm_old", "needsYou", null, 90), cloud("cm_mid", "working", null, 30)]);
    expect(keys(needsYouFirst(entries))).toEqual(["cm_old", "chat:new", "cm_mid"]);
  });

  it("puts a cloud session that needs you in the full list's first section", () => {
    const now = new Date(Date.UTC(2026, 10, 30, 12, 0));
    const sections = entrySections(allEntries([code("done", 5)], {}, [cloud("cm_wait", "needsYou", null, 600), cloud("cm_run", "working", null, 1)]), now);
    expect(sections.map(({ title, data }) => [title, keys(data)])).toEqual([["Needs you", ["cm_wait"]], ["Running", ["cm_run"]], ["Done today", ["synced:done"]]]);
  });
});
