// @vitest-environment happy-dom
import { CoreError, type CoreClient } from "@nexus/kit";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { readCloud, useCloud, type CloudView } from "./cloud-store";

// The drawer, Chats, Run on and New Cloud session share one read of the cloud lists, and a failed read keeps the rows.

const session = { id: "cs_1", repo: "acme/app", title: "Fix it", state: "stopped", threadId: "t_1", updatedAt: "2026-12-01T00:00:00Z", machine: null };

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
const seen: Record<string, CloudView> = {};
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
