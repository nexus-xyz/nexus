import { describe, expect, it } from "vitest";
import { readBot, readBotMemory, readBots, readBotSessionDetail, readCard, readRunPage, readTrigger, runSessionOf, triggerRequest } from "./bots";
import { botsUnavailable, createBotsClient } from "./bots-client";
import { CoreError } from "./core-client";

const bot = { id: "bot_1", kind: "custom", name: "CI Doctor", job: "fix CI", ownerKind: "person", agent: "claude", runsOn: "cloud", createdAt: "t", updatedAt: "t" };

describe("readBots", () => {
  it("drops what does not read and reads an unknown value as unknown", () => {
    const bots = readBots({ bots: [bot, { name: "no id" }, "nope", { ...bot, id: "bot_2", kind: "team", pausedReason: "later", paused: true }] });
    expect(bots.map((one) => one.id)).toEqual(["bot_1", "bot_2"]);
    expect(bots[1]).toMatchObject({ kind: "unknown", pausedReason: "unknown", paused: true });
    expect(readBots("nope")).toEqual([]);
  });

  it("leaves a field Gateway did not send absent", () => {
    expect(readBot(bot)).not.toHaveProperty("model");
    expect(readBot({ ...bot, model: 7 })).not.toHaveProperty("model");
  });
});

describe("readCard", () => {
  it("reads a card with its sessions and reason, and needs an id and a queue time", () => {
    const card = readCard({
      id: "brun_1", botId: "bot_1", status: "queued", queuedAt: "2026-12-10T12:00:00Z", message: "fix the build",
      sessions: [{ id: "cs_r1", role: "run", attempt: 1 }, { id: "cs_w", role: "worker" }, { id: "cs_r2", role: "run", attempt: 2 }, { role: "run" }],
      reason: { code: "plan_used_up", untilMs: 5 },
    });
    expect(card?.sessions.map((session) => session.id)).toEqual(["cs_r1", "cs_w", "cs_r2"]);
    expect(card?.reason).toEqual({ code: "plan_used_up", untilMs: 5 });
    expect(card && runSessionOf(card)).toBe("cs_r2");
    expect(readCard({ id: "brun_2", status: "done" })).toBeUndefined();
    expect(readCard({ queuedAt: "t" })).toBeUndefined();
  });

  it("drops a reason without a code", () => {
    expect(readCard({ id: "r", queuedAt: "t", reason: { untilMs: 5 } })).not.toHaveProperty("reason");
  });
});

describe("readRunPage", () => {
  it("keeps a cursor only when Gateway names one", () => {
    expect(readRunPage({ runs: [{ id: "r", queuedAt: "t" }], nextBefore: "r" })).toMatchObject({ nextBefore: "r" });
    expect(readRunPage({ runs: [], nextBefore: null })).not.toHaveProperty("nextBefore");
  });
});

describe("readBotSessionDetail", () => {
  it("keeps the cards when the session does not read", () => {
    const detail = readBotSessionDetail({ runs: [{ id: "r", queuedAt: "t" }] });
    expect(detail.session.id).toBe("");
    expect(detail.runs).toHaveLength(1);
  });
});

describe("triggerRequest", () => {
  it("sends back what it does not show, without Gateway's own fields", () => {
    const trigger = readTrigger({
      id: "trg_1", botId: "bot_1", kind: "time", prompt: "triage", enabled: true, schedule: { everySeconds: 3600, timezone: "Europe/Lisbon" },
      notify: "on_change", overlap: "skip", createdAt: "t", updatedAt: "t", nextRunAt: "t",
    });
    expect(trigger && triggerRequest(trigger, { enabled: false })).toEqual({
      kind: "time", prompt: "triage", enabled: false, schedule: { everySeconds: 3600, timezone: "Europe/Lisbon" }, notify: "on_change", overlap: "skip",
    });
  });

  it("refuses a kind this client does not know", () => {
    const trigger = readTrigger({ id: "trg_1", kind: "calendar", prompt: "x" });
    expect(trigger && triggerRequest(trigger)).toBeUndefined();
  });
});

describe("createBotsClient", () => {
  it("names each path once, and keys every write", async () => {
    const calls: { method: string; path: string; key?: string }[] = [];
    const client = createBotsClient(async (method, path, _body, key) => {
      calls.push({ method, path, key });
      if (path.endsWith("/messages")) return { id: "r", queuedAt: "t" };
      if (path.endsWith("/sessions")) return { id: "bss/1" };
      return { runs: [] };
    });
    await client.runs("bot 1", { limit: 500, before: "r_9" });
    const session = await client.openSession("nexus");
    await client.send("nexus", session.id, "hi");
    expect(calls.map(({ method, path }) => `${method} ${path}`)).toEqual([
      "GET /v1/bots/bot%201/runs?limit=100&before=r_9",
      "POST /v1/bots/nexus/sessions",
      "POST /v1/bots/nexus/sessions/bss%2F1/messages",
    ]);
    const [read, open, send] = calls.map((call) => call.key);
    expect(read).toBeUndefined();
    expect(open).toBeTruthy();
    expect(send).not.toBe(open);
  });

  it("fails an answer it can't read, and counts a bot already gone as deleted", async () => {
    const client = createBotsClient(async (method) => {
      if (method === "DELETE") throw new CoreError(404, "gone");
      return {};
    });
    await expect(client.openSession("bot_1")).rejects.toMatchObject({ code: "unreadable_answer" });
    await expect(client.remove("bot_1")).resolves.toBeUndefined();
  });

  it("reads memory with a clamped limit and a trimmed search, and forgets a line", async () => {
    const calls: { method: string; path: string; key?: string }[] = [];
    const client = createBotsClient(async (method, path, _body, key) => {
      calls.push({ method, path, key });
      return method === "GET" ? { items: [] } : undefined;
    });
    await client.memory("bot 1", { limit: 500, q: "  deploy  " });
    await client.memory("nexus", { q: "   " });
    await client.forgetLine("bot_1", 7);
    expect(calls.map(({ method, path }) => `${method} ${path}`)).toEqual([
      "GET /v1/bots/bot%201/memory?limit=96&q=deploy",
      "GET /v1/bots/nexus/memory",
      "DELETE /v1/bots/bot_1/memory/lines/7",
    ]);
    expect(calls[2]?.key).toBeTruthy();
  });

  it("counts a line already forgotten as forgotten, and passes other refusals on", async () => {
    const gone = createBotsClient(async () => { throw new CoreError(404, "gone", "entry_not_found"); });
    await expect(gone.forgetLine("bot_1", 1)).resolves.toBeUndefined();
    const refused = createBotsClient(async () => { throw new CoreError(403, "no", "memory_write_forbidden"); });
    await expect(refused.forgetLine("bot_1", 1)).rejects.toMatchObject({ status: 403 });
    const noBot = createBotsClient(async () => { throw new CoreError(404, "no bot", "not_found"); });
    await expect(noBot.forgetLine("bot_1", 1)).rejects.toMatchObject({ status: 404 });
  });
});

describe("readBotMemory", () => {
  it("reads lines and summaries in order, and drops what does not read", () => {
    const items = readBotMemory({
      items: [
        { kind: "summary", level: 2, index: 0, fromSeq: 0, toSeq: 40, text: "Set up CI" },
        { id: "line:41", kind: "line", seq: 41, text: "Fixed the flaky test", source: "run:brun_1", trusted: true, createdAt: "2026-12-20T10:00:00Z" },
        { kind: "line", seq: 42 },
        { kind: "line", text: "no seq" },
        { kind: "pinned", seq: 1, text: "later kind" },
        "nope",
      ],
    });
    expect(items).toEqual([
      { kind: "summary", level: 2, fromSeq: 0, toSeq: 40, text: "Set up CI" },
      { kind: "line", id: "line:41", seq: 41, text: "Fixed the flaky test", source: "run:brun_1", trusted: true, createdAt: "2026-12-20T10:00:00Z" },
    ]);
    expect(readBotMemory("nope")).toEqual([]);
  });
});

describe("botsUnavailable", () => {
  it("reads 404, 405 and 501 as no bots on this Gateway", () => {
    expect(botsUnavailable(new CoreError(501, "x"))).toBe(true);
    expect(botsUnavailable(new CoreError(404, "x"))).toBe(true);
    expect(botsUnavailable(new CoreError(403, "x"))).toBe(false);
    expect(botsUnavailable(new Error("offline"))).toBe(false);
  });
});
