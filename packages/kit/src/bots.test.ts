import { expect, it } from "vitest";
import { botRouteMissing } from "./bots";
import { createCoreClient } from "./core-client";

it("treats only 404, 405, and 501 as a missing bot route", () => {
  for (const status of [404, 405, 501]) expect(botRouteMissing(status), String(status)).toBe(true);
  for (const status of [400, 401, 403, 409, 429, 500, 502]) expect(botRouteMissing(status), String(status)).toBe(false);
});

it("records the five bot calls and encodes a/b", async () => {
  const seen: { method: string; url: string; body?: unknown }[] = [];
  const core = createCoreClient({
    baseUrl: "https://gateway.invalid",
    fetch: async (url, init) => {
      seen.push({
        method: init?.method ?? "GET",
        url: String(url),
        ...(init?.body !== undefined ? { body: JSON.parse(String(init.body)) } : {}),
      });
      return new Response("{}", { status: 200, headers: { "content-type": "application/json" } });
    },
  });
  await core.bots();
  await core.botRuns("bot_1");
  await core.openBotSession("bot_1");
  await core.botSession("bot_1", "bss_1");
  await core.sendBotSessionMessage("bot_1", "bss_1", "Look");
  await core.botRuns("a/b");
  await core.botSession("bot_1", "a/b");
  expect(seen).toEqual([
    { method: "GET", url: "https://gateway.invalid/v1/bots" },
    { method: "GET", url: "https://gateway.invalid/v1/bots/bot_1/runs" },
    { method: "POST", url: "https://gateway.invalid/v1/bots/bot_1/sessions", body: {} },
    { method: "GET", url: "https://gateway.invalid/v1/bots/bot_1/sessions/bss_1" },
    { method: "POST", url: "https://gateway.invalid/v1/bots/bot_1/sessions/bss_1/messages", body: { text: "Look" } },
    { method: "GET", url: "https://gateway.invalid/v1/bots/a%2Fb/runs" },
    { method: "GET", url: "https://gateway.invalid/v1/bots/bot_1/sessions/a%2Fb" },
  ]);
});

it("posts a new bot and drops an answer with no id", async () => {
  const seen: { method: string; url: string; body?: unknown }[] = [];
  const core = createCoreClient({
    baseUrl: "https://gateway.invalid",
    fetch: async (url, init) => {
      const body = init?.body !== undefined ? JSON.parse(String(init.body)) as { name?: string } : {};
      seen.push({ method: init?.method ?? "GET", url: String(url), body });
      const answer = body.name === "Ada"
        ? { id: "bot_ada", kind: "custom", name: "Ada", job: "Watch the build", ownerKind: "person", paused: false }
        : { id: "" };
      return new Response(JSON.stringify(answer), { status: 200, headers: { "content-type": "application/json" } });
    },
  });
  const body = { name: "Ada", job: "Watch the build", ownerKind: "person" as const, agent: "claude", runsOn: "cloud" as const };
  expect(await core.createBot(body)).toEqual({
    id: "bot_ada", kind: "custom", name: "Ada", job: "Watch the build", ownerKind: "person", avatar: null, paused: false, pausedReason: null, agent: "", model: null, runsOn: "", createdAt: null, lastRunAt: null,
  });
  expect(await core.createBot({ ...body, name: "nope" })).toBeNull();
  expect(seen[0]).toEqual({ method: "POST", url: "https://gateway.invalid/v1/bots", body });
});

it("drops a bot or a card with an empty id and keeps the fields the phone reads", async () => {
  const core = createCoreClient({
    baseUrl: "https://gateway.invalid",
    fetch: async (url, init) => {
      const path = new URL(String(url)).pathname;
      const method = init?.method ?? "GET";
      const posted = init?.body !== undefined ? JSON.parse(String(init.body)) as { text?: string } : {};
      let body: unknown = {};
      if (method === "GET" && path === "/v1/bots") {
        body = {
          bots: [
            { id: "bot_1", kind: "custom", name: "Triage", job: "Sort new issues", ownerKind: "person", paused: true, pausedReason: "quota" },
            { id: "", name: "no id" },
            { name: "missing" },
            "nope",
          ],
        };
      } else if (method === "GET" && path.endsWith("/runs")) {
        body = {
          runs: [
            { id: "r2", botId: "bot_1", status: "needs_decision", queuedAt: "2026-12-02T00:00:00Z", startedAt: "2026-12-02T00:01:00Z" },
            { id: "r1", botId: "bot_1", status: "done", queuedAt: "2026-12-01T00:00:00Z", outcomeLine: "Closed 3 issues" },
            { id: "broken" },
            "nope",
          ],
        };
      } else if (method === "POST" && path.endsWith("/sessions")) {
        body = { id: "bss_1" };
      } else if (method === "GET" && path.includes("/sessions/")) {
        body = {
          session: { id: "bss_1" },
          runs: [
            { id: "brun_1", status: "done", queuedAt: "2026-12-10T12:00:00Z", startedAt: "2026-12-10T12:00:01Z", outcomeLine: "fixed it", message: "fix the build" },
            { id: "", status: "done", queuedAt: "t", message: "drop" },
            "nope",
          ],
        };
      } else if (method === "POST" && path.endsWith("/messages")) {
        body = posted.text === "Look"
          ? { id: "brun_2", status: "queued", queuedAt: "2026-12-10T12:05:00Z", message: "Look" }
          : { id: "", status: "done", queuedAt: "t", message: "drop" };
      }
      return new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } });
    },
  });

  expect(await core.bots()).toEqual([
    { id: "bot_1", kind: "custom", name: "Triage", job: "Sort new issues", ownerKind: "person", avatar: null, paused: true, pausedReason: "quota", agent: "", model: null, runsOn: "", createdAt: null, lastRunAt: null, },
  ]);
  expect(await core.botRuns("bot_1")).toEqual([
    { id: "r2", status: "needs_decision", outcomeLine: null, queuedAt: "2026-12-02T00:00:00Z", startedAt: "2026-12-02T00:01:00Z", message: null, source: null },
    { id: "r1", status: "done", outcomeLine: "Closed 3 issues", queuedAt: "2026-12-01T00:00:00Z", startedAt: null, message: null, source: null },
  ]);
  expect(await core.openBotSession("bot_1")).toEqual({ id: "bss_1" });
  expect(await core.botSession("bot_1", "bss_1")).toEqual({
    session: { id: "bss_1" },
    runs: [
      { id: "brun_1", status: "done", outcomeLine: "fixed it", queuedAt: "2026-12-10T12:00:00Z", startedAt: "2026-12-10T12:00:01Z", message: "fix the build", source: null },
    ],
  });
  expect(await core.sendBotSessionMessage("bot_1", "bss_1", "Look")).toEqual({
    id: "brun_2", status: "queued", outcomeLine: null, queuedAt: "2026-12-10T12:05:00Z", startedAt: null, message: "Look", source: null,
  });
  expect(await core.sendBotSessionMessage("bot_1", "bss_1", "nope")).toBeNull();
});

it("pauses and resumes a bot with POST and no body, and reads the answered bot", async () => {
  const seen: { method: string; url: string; hasBody: boolean; key: boolean }[] = [];
  const core = createCoreClient({
    baseUrl: "https://gateway.invalid",
    idempotency: true,
    fetch: async (url, init) => {
      const path = new URL(String(url)).pathname;
      const headers = new Headers(init?.headers);
      seen.push({ method: init?.method ?? "GET", url: String(url), hasBody: init?.body !== undefined, key: headers.has("idempotency-key") });
      const paused = path.endsWith("/pause");
      const answer = path.includes("a%2Fb") || path.includes("a/b")
        ? { id: "" }
        : { id: "bot_1", kind: "custom", name: "Triage", job: "Sort new issues", ownerKind: "person", paused, pausedReason: paused ? "owner" : null };
      return new Response(JSON.stringify(answer), { status: 200, headers: { "content-type": "application/json" } });
    },
  });
  expect(await core.pauseBot("bot_1")).toEqual({
    id: "bot_1", kind: "custom", name: "Triage", job: "Sort new issues", ownerKind: "person", avatar: null, paused: true, pausedReason: "owner", agent: "", model: null, runsOn: "", createdAt: null, lastRunAt: null,
  });
  expect(await core.resumeBot("bot_1")).toEqual({
    id: "bot_1", kind: "custom", name: "Triage", job: "Sort new issues", ownerKind: "person", avatar: null, paused: false, pausedReason: null, agent: "", model: null, runsOn: "", createdAt: null, lastRunAt: null,
  });
  expect(await core.resumeBot("a/b")).toBeNull();
  expect(seen).toEqual([
    { method: "POST", url: "https://gateway.invalid/v1/bots/bot_1/pause", hasBody: false, key: true },
    { method: "POST", url: "https://gateway.invalid/v1/bots/bot_1/resume", hasBody: false, key: true },
    { method: "POST", url: "https://gateway.invalid/v1/bots/a%2Fb/resume", hasBody: false, key: true },
  ]);
});

it("passes a refused resume on as a CoreError with its status", async () => {
  const core = createCoreClient({
    baseUrl: "https://gateway.invalid",
    fetch: async () => new Response(JSON.stringify({ error: { message: "forbidden", code: "forbidden" } }), { status: 403, headers: { "content-type": "application/json" } }),
  });
  await expect(core.resumeBot("bot_1")).rejects.toMatchObject({ status: 403 });
});

it("reads one bot with GET, and deletes one with DELETE and no body", async () => {
  const seen: { method: string; url: string; hasBody: boolean }[] = [];
  const core = createCoreClient({
    baseUrl: "https://gateway.invalid",
    fetch: async (url, init) => {
      const method = init?.method ?? "GET";
      seen.push({ method, url: String(url), hasBody: init?.body !== undefined });
      if (method === "DELETE") return new Response(null, { status: 204 });
      const answer = {
        id: "bot_1", kind: "custom", name: "Triage", job: "Sort new issues", ownerKind: "company", avatar: "orbit", agent: "codex", model: "opus",
        runsOn: "cloud", paused: true, pausedReason: "quota", skills: [], connectors: [], audience: null, pausedAt: "2026-12-17T10:00:00Z", resumesAt: "2026-12-17T11:00:00Z",
        createdAt: "2026-12-16T22:46:21.367Z", lastRunAt: "2026-12-17T09:00:00Z",
      };
      return new Response(JSON.stringify(answer), { status: 200, headers: { "content-type": "application/json" } });
    },
  });
  expect(await core.bot("bot_1")).toEqual({
    id: "bot_1", kind: "custom", name: "Triage", job: "Sort new issues", ownerKind: "company", avatar: "orbit", paused: true, pausedReason: "quota",
    agent: "codex", model: "opus", runsOn: "cloud", createdAt: "2026-12-16T22:46:21.367Z", lastRunAt: "2026-12-17T09:00:00Z",
    pausedAt: "2026-12-17T10:00:00Z", resumesAt: "2026-12-17T11:00:00Z", skills: [], connectors: [], audience: null,
  });
  await expect(core.deleteBot("a/b")).resolves.toBeUndefined();
  expect(seen).toEqual([
    { method: "GET", url: "https://gateway.invalid/v1/bots/bot_1", hasBody: false },
    { method: "DELETE", url: "https://gateway.invalid/v1/bots/a%2Fb", hasBody: false },
  ]);
});

it("passes a refused delete on as a CoreError with its status", async () => {
  const core = createCoreClient({
    baseUrl: "https://gateway.invalid",
    fetch: async () => new Response(JSON.stringify({ error: { message: "not found", code: "not_found" } }), { status: 404, headers: { "content-type": "application/json" } }),
  });
  await expect(core.deleteBot("bot_1")).rejects.toMatchObject({ status: 404 });
  await expect(core.bot("bot_1")).rejects.toMatchObject({ status: 404 });
});
