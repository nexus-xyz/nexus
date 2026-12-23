import { describe, expect, it } from "vitest";
import { readBot, readBots, readBotSessionDetail, readCard, readRunPage, readTrigger, runSessionOf, triggerRequest } from "./bots";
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
});

describe("botsUnavailable", () => {
  it("reads 404, 405 and 501 as no bots on this Gateway", () => {
    expect(botsUnavailable(new CoreError(501, "x"))).toBe(true);
    expect(botsUnavailable(new CoreError(404, "x"))).toBe(true);
    expect(botsUnavailable(new CoreError(403, "x"))).toBe(false);
    expect(botsUnavailable(new Error("offline"))).toBe(false);
  });
});
