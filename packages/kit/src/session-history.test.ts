import { describe, expect, it, vi } from "vitest";
import type { ChatSessionSummary, ChatSessionsResponse } from "./api";
import type { CoreClient } from "./core-client";
import { compareSessions, createChatHistory, sessionKey } from "./session-history";

const at = (second: number) => new Date(Date.UTC(2026, 10, 9, 12, 0, second)).toISOString();
const chat = (id: string, second: number): ChatSessionSummary => ({ id, title: id, mode: "chat", model: "nexus/auto", archived: false, messageCount: 1, costUsd: 0, createdAt: at(0), updatedAt: at(second) });

describe("chat history", () => {
  it("pages without dropping rows a short page left unused", async () => {
    const chatSessions = vi.fn<CoreClient["chatSessions"]>()
      .mockResolvedValueOnce({ sessions: [chat("c6", 6), chat("c5", 5), chat("c4", 4)], nextCursor: "p2" })
      .mockResolvedValueOnce({ sessions: [chat("c3", 3)] });
    const pager = createChatHistory({ chatSessions });
    const first = await pager.next({ limit: 2 });
    const second = await pager.next({ limit: 2 });
    expect(first.sessions.map(sessionKey)).toEqual(["chat:c6", "chat:c5"]);
    expect(first.more).toBe(true);
    expect(second.sessions.map(sessionKey)).toEqual(["chat:c4", "chat:c3"]);
    expect(second).toMatchObject({ more: false });
    expect(second.error).toBeUndefined();
    expect(chatSessions.mock.calls.map(([query]) => query?.cursor)).toEqual([undefined, "p2"]);
  });

  it("does not repeat a chat that moved between pages", async () => {
    const chatSessions = vi.fn<CoreClient["chatSessions"]>()
      .mockResolvedValueOnce({ sessions: [chat("c6", 6), chat("c5", 5)], nextCursor: "p2" })
      .mockResolvedValueOnce({ sessions: [chat("c5", 5), chat("c4", 4)] });
    const page = await createChatHistory({ chatSessions }).next({ limit: 10 });
    expect(page.sessions.map(sessionKey)).toEqual(["chat:c6", "chat:c5", "chat:c4"]);
  });

  it("keeps its place after a failed page and shows what it had", async () => {
    const chatSessions = vi.fn<CoreClient["chatSessions"]>()
      .mockResolvedValueOnce({ sessions: [chat("c6", 6), chat("c5", 5)], nextCursor: "p2" })
      .mockRejectedValueOnce(new Error("Gateway is unavailable"))
      .mockResolvedValueOnce({ sessions: [chat("c4", 4)] });
    const pager = createChatHistory({ chatSessions });
    expect((await pager.next({ limit: 1 })).sessions.map(sessionKey)).toEqual(["chat:c6"]);
    const partial = await pager.next({ limit: 2 });
    expect(partial).toMatchObject({ more: true, error: "Gateway is unavailable" });
    expect(partial.sessions.map(sessionKey)).toEqual(["chat:c5"]);
    const complete = await pager.next({ limit: 2 });
    expect(complete.sessions.map(sessionKey)).toEqual(["chat:c5", "chat:c4"]);
    expect(complete.more).toBe(false);
  });

  it("refuses a page that repeats its cursor", async () => {
    const chatSessions = vi.fn<CoreClient["chatSessions"]>().mockImplementation(async () => ({ sessions: [chat("c6", 6)], nextCursor: "same" }));
    const page = await createChatHistory({ chatSessions }).next({ limit: 5 });
    expect(page).toMatchObject({ more: true, error: "Session history returned an invalid page." });
    expect(chatSessions).toHaveBeenCalledTimes(2);
  });

  it("orders by activity, then by key", () => {
    const row = (id: string, second: number) => ({ source: "chat" as const, id, updatedAt: at(second) });
    expect([row("a", 1), row("b", 1), row("c", 2)].sort(compareSessions).map((each) => each.id)).toEqual(["c", "b", "a"]);
  });

  it("does not let an old refresh clear or consume the new in-flight page", async () => {
    let oldResolve: ((page: ChatSessionsResponse) => void) | undefined;
    let freshResolve: ((page: ChatSessionsResponse) => void) | undefined;
    const oldChat = new Promise<ChatSessionsResponse>((resolve) => { oldResolve = resolve; });
    const freshChat = new Promise<ChatSessionsResponse>((resolve) => { freshResolve = resolve; });
    const chatSessions = vi.fn<CoreClient["chatSessions"]>().mockReturnValueOnce(oldChat).mockReturnValueOnce(freshChat);
    const pager = createChatHistory({ chatSessions });
    const old = pager.next().catch((error: unknown) => error);
    pager.reset();
    const fresh = pager.next();
    oldResolve?.({ sessions: [chat("old", 1)] });
    expect(await old).toMatchObject({ name: "AbortError" });
    const joining = pager.next();
    freshResolve?.({ sessions: [chat("fresh", 9)] });
    expect((await fresh).sessions.map(sessionKey)).toEqual(["chat:fresh"]);
    expect((await joining).sessions.map(sessionKey)).toEqual(["chat:fresh"]);
  });
});
