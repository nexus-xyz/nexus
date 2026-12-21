import type { ChatSessionSummary, SessionPin } from "@nexus/kit";
import { sessionKey } from "@nexus/kit/session-history";
import { describe, expect, it } from "vitest";
import { EMPTY_DRAWER_ORGANIZATION, moveDrawerSession, organizeDrawerSessions } from "./drawer-organization";
import { drawerAgents, drawerEntries, filterDrawerSessions, loudest, stateWord } from "./drawer-groups";
import { acceptPin, chatPins, chatSnapshot, migrateLocalPins, queuePin, visiblePinKeys, type PinSnapshot } from "./session-pin-state";
import type { UnifiedSession } from "./session-history";

const at = (minutesAgo: number) => new Date(Date.UTC(2026, 10, 13, 12, 0) - minutesAgo * 60_000).toISOString();

const chat = (id: string, minutesAgo = 0): UnifiedSession => ({
  source: "chat",
  id,
  updatedAt: at(minutesAgo),
  chat: { id, title: id, updatedAt: at(minutesAgo) } as ChatSessionSummary,
  origin: { kind: "chat" },
});

describe("a session's mark, as the desktop's sidebar draws it", () => {
  it("says Working or Needs you in place of the age, and nothing at rest or failed", () => {
    expect(stateWord("working")).toBe("Working");
    expect(stateWord("needsYou")).toBe("Needs you");
    expect(stateWord("failed")).toBeNull();
    expect(stateWord("idle")).toBeNull();
  });

  it("lets a folded project show its loudest state, Needs you over Working", () => {
    expect(loudest(["idle", "working", "needsYou", "failed"])).toBe("needsYou");
    expect(loudest(["failed", "working", "idle"])).toBe("working");
    expect(loudest(["idle", "failed"])).toBeNull();
    expect(loudest([])).toBeNull();
  });
});

describe("the drawer's chats", () => {
  it("shows the first rows of Recent and says it held more", () => {
    const sessions = Array.from({ length: 10 }, (_, i) => chat(`c${i}`, i));
    const groups = drawerEntries(sessions, "folder");
    expect(groups.projects).toEqual([]);
    expect(groups.recent.map(({ key }) => key)).toEqual(Array.from({ length: 8 }, (_, i) => `chat:c${i}`));
    expect(groups.more).toBe(true);
    expect(drawerEntries(sessions.slice(0, 8), "folder").more).toBe(false);
  });

  it("can pivot them without losing a row", () => {
    const sessions = [chat("a", 1), chat("b", 2)];
    const groups = (grouping: "machine" | "status") => drawerEntries(sessions, grouping).projects.map(({ name, entries }) => [name, entries.map(({ key }) => key)]);
    expect(groups("machine")).toEqual([["Chat", ["chat:a", "chat:b"]]]);
    expect(groups("status")).toEqual([["Idle and done", ["chat:a", "chat:b"]]]);
    expect(drawerEntries(sessions, "none").recent.map(({ key }) => key)).toEqual(["chat:a", "chat:b"]);
  });

  it("filters them as sessions of Nexus's own agent", () => {
    const sessions = [chat("a"), chat("b")];
    expect(drawerAgents(sessions)).toEqual([{ id: "nexus", label: "Nexus" }]);
    expect(filterDrawerSessions(sessions, "agent: NEXUS")).toEqual(sessions);
    expect(filterDrawerSessions(sessions, "agent: Codex")).toEqual([]);
    expect(filterDrawerSessions(sessions, "")).toEqual(sessions);
  });
});

it("keeps a pinned session in one place and restores its section when unpinned", () => {
  const a = chat("shared-id");
  const b = chat("other-id");
  const key = sessionKey(a);
  const moved = moveDrawerSession(EMPTY_DRAWER_ORGANIZATION, key, "Release");
  const pinned = organizeDrawerSessions([b, a], { ...moved, pinned: [key] });
  expect(pinned.pinned).toEqual([a]);
  expect(pinned.sections).toEqual([{ name: "Release", sessions: [] }]);
  expect(pinned.remaining).toEqual([b]);
  expect(organizeDrawerSessions([b, a], moved).sections).toEqual([{ name: "Release", sessions: [a] }]);
});

it("moves a session between sections and can restore its default group", () => {
  const a = chat("a");
  const key = sessionKey(a);
  const moved = moveDrawerSession(moveDrawerSession(EMPTY_DRAWER_ORGANIZATION, key, "First"), key, "Second");
  expect(organizeDrawerSessions([a], moved).sections).toEqual([
    { name: "First", sessions: [] }, { name: "Second", sessions: [a] },
  ]);
  expect(organizeDrawerSessions([a], moveDrawerSession(moved, key, null)).remaining).toEqual([a]);
});

it("migrates local pins without replacing another device’s unpin, and leaves out a computer session's", () => {
  const previous = { source: "chat" as const, sessionId: "old", pinned: false, version: 2, updatedAt: at(0) };
  const snapshot = migrateLocalPins([previous], ["chat:old", "chat:new", "synced:t1"]);
  expect(visiblePinKeys(snapshot)).toEqual(["chat:new"]);
  expect(snapshot.pending).toEqual([{ source: "chat", sessionId: "new", pinned: true, expectedVersion: 0 }]);
});

it("drops an older build's pins of computer sessions, so none is shown or sent", () => {
  const pin = (source: "chat" | "synced", sessionId: string): SessionPin => ({ source, sessionId, pinned: true, version: 1, updatedAt: at(0) });
  const stored: PinSnapshot = {
    pins: [pin("synced", "t1"), pin("chat", "c1")],
    pending: [
      { source: "synced", sessionId: "t2", pinned: true, expectedVersion: 0 },
      { source: "chat", sessionId: "c2", pinned: true, expectedVersion: 0 },
    ],
  };
  const kept = chatSnapshot(stored);
  expect(visiblePinKeys(kept)).toEqual(["chat:c2", "chat:c1"]);
  expect(kept.pending.map(({ sessionId }) => sessionId)).toEqual(["c2"]);
  expect(chatPins(stored.pins).map(({ sessionId }) => sessionId)).toEqual(["c1"]);
});

it("keeps an offline unpin when an earlier pin receives its server revision", () => {
  const draft = queuePin({ pins: [], pending: [] }, "chat", "own", true);
  const pending = draft.pending[0]!;
  const latest = queuePin(draft, "chat", "own", false);
  const acknowledged = acceptPin(latest, pending, { source: "chat", sessionId: "own", pinned: true, version: 1, updatedAt: at(0) });
  expect(visiblePinKeys(acknowledged)).toEqual([]);
  expect(acknowledged.pending).toEqual([{ source: "chat", sessionId: "own", pinned: false, expectedVersion: 1 }]);
});
