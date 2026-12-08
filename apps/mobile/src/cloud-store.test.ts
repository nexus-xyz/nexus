// @vitest-environment happy-dom
import { CoreError, type CoreClient } from "@nexus/kit";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CloudListRow } from "./cloud-sessions";

const cache = new Map<string, unknown>();
// As the app's `useStored`: one handle for each key, so a render does not make a new one.
const handles = new Map<string, unknown>();
vi.mock("./auth", () => ({
  useStored: (kind: string, name: string) => {
    const key = `${kind}:${name}`;
    if (!handles.has(key)) handles.set(key, { load: () => cache.get(key), save: (value: unknown) => cache.set(key, value), remove: () => cache.delete(key) });
    return handles.get(key);
  },
}));

const { forgetCloudRow, readCloud, useCloud } = await import("./cloud-store");
type CloudView = Awaited<ReturnType<typeof readCloud>>;

// The drawer, Chats, Run on and New Cloud session share one read of the cloud lists, and a failed read keeps the rows.

const session = { id: "cs_1", repo: "acme/app", agent: "codex", title: "Fix it", state: "stopped", threadId: "t_1", updatedAt: "2026-12-01T00:00:00Z", machine: null };

function gateway(sessions: () => Promise<unknown>) {
  const core = {
    cloudSessions: vi.fn(async () => ({ sessions: [await sessions()].flat() })),
    cloudMachines: vi.fn(async () => ({ machines: [] })),
    cloudHistoryEvents: vi.fn(),
  };
  return core as unknown as CoreClient & typeof core;
}

const empty: CloudView = { availability: "unknown", rows: [], loading: false };
const signal = new AbortController().signal;

let root: Root;
const seen: Record<string, ReturnType<typeof useCloud>> = {};
function Screen({ core, name }: { core: CoreClient; name: string }) {
  seen[name] = useCloud(core, true);
  return null;
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  cache.clear();
  vi.unstubAllGlobals();
});

it("reads the lists once for every screen that shows them", async () => {
  const core = gateway(async () => session);
  await act(async () => root.render(createElement("div", null, createElement(Screen, { core, name: "drawer" }), createElement(Screen, { core, name: "runOn" }))));
  expect(core.cloudSessions).toHaveBeenCalledTimes(1);
  expect(seen.drawer?.availability).toBe("ready");
  expect(seen.runOn?.rows.map((row) => row.sessionId)).toEqual(["cs_1"]);
});

it("reads a Gateway or role without cloud sessions as off, with no rows and no error", async () => {
  for (const error of [new CoreError(404, "no such endpoint"), new CoreError(403, "role required", "role_required")]) {
    const view = await readCloud(gateway(async () => { throw error; }), empty, signal);
    expect(view).toEqual({ availability: "off", rows: [], loading: false });
  }
});

it("keeps the last rows when a read fails, and says why", async () => {
  const held = await readCloud(gateway(async () => session), empty, signal);
  const view = await readCloud(gateway(async () => { throw new CoreError(500, "the provider is down"); }), held, signal);
  expect(view.availability).toBe("ready");
  expect(view.rows).toBe(held.rows);
  expect(view.error).toBe("the provider is down");
  const cold = await readCloud(gateway(async () => { throw new Error("offline"); }), empty, signal);
  expect(cold.availability).toBe("error");
});

it("shows the rows this device read last at once, keeps them when a read fails, and says the read failed", async () => {
  const oldRow: Omit<CloudListRow, "agent" | "sleptBecause"> = {
    key: "cloud:cm_old", sessionId: "cs_old", machineId: "cm_old", threadId: "t_old", title: "From last time",
    project: "app", updatedAt: "2026-12-01T00:00:00Z", live: false, starting: null, queuedUntil: null,
    failed: false, asleep: true, rootId: null, state: "idle",
  };
  cache.set("cache:cloud-rows", [oldRow]);
  let fail = true;
  const core = gateway(async () => { if (fail) throw new Error("offline"); return session; });
  await act(async () => root.render(createElement(Screen, { core, name: "drawer" })));
  expect(seen.drawer?.rows).toEqual([{ ...oldRow, agent: null, sleptBecause: null }]);
  expect(seen.drawer?.error).toBe("offline");
  fail = false;
  await act(async () => seen.drawer?.refresh());
  expect(seen.drawer?.rows.map((row) => row.sessionId)).toEqual(["cs_1"]);
  expect(seen.drawer?.error).toBeUndefined();
  expect((cache.get("cache:cloud-rows") as CloudListRow[]).map((row) => row.sessionId)).toEqual(["cs_1"]);
});

it("forgets an ended row in the shared list and cache before refreshing", async () => {
  const ended = { ...session, machine: { id: "cm_1", state: "ready" } };
  const other = { ...session, id: "cs_2" };
  const stale = Promise.withResolvers<unknown>();
  const fresh = Promise.withResolvers<unknown>();
  const core = gateway(async () => [ended, other]);
  await act(async () => root.render(createElement(Screen, { core, name: "drawer" })));
  expect(seen.drawer?.rows.map((row) => row.key)).toEqual(["cloud:cm_1", "cloud:cs_2"]);

  core.cloudSessions.mockImplementationOnce(async () => ({ sessions: await stale.promise }));
  await act(async () => seen.drawer?.refresh());
  core.cloudSessions.mockImplementationOnce(async () => ({ sessions: await fresh.promise }));
  await act(async () => forgetCloudRow(core, "cloud:cm_1", "cs_1"));
  expect(seen.drawer?.rows.map((row) => row.key)).toEqual(["cloud:cs_2"]);
  expect(cache.get("cache:cloud-rows")).toEqual(seen.drawer?.rows);
  expect(core.cloudSessions).toHaveBeenCalledTimes(3);

  await act(async () => fresh.resolve([session, other]));
  await act(async () => stale.resolve([ended]));
  expect(seen.drawer?.rows.map((row) => row.key)).toEqual(["cloud:cs_2"]);
  expect(cache.get("cache:cloud-rows")).toEqual(seen.drawer?.rows);

  const afterRestart = gateway(async () => [session, other]);
  await act(async () => root.render(createElement(Screen, { core: afterRestart, name: "drawer" })));
  expect(seen.drawer?.rows.map((row) => row.key)).toEqual(["cloud:cs_2"]);
});
