// @vitest-environment happy-dom
import { act, createElement, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { SyncedThread } from "@nexus/kit";

// A session that opened locked, before a computer gave this phone its key copy, unlocks on its own: the list asks
// again while a thread is locked, and stops once none is.

const app = vi.hoisted(() => ({ state: "active", listeners: new Set<(state: string) => void>() }));
vi.mock("react-native", () => ({
  Platform: { OS: "ios" },
  AppState: {
    get currentState() { return app.state; },
    addEventListener: (_: string, listener: (state: string) => void) => { app.listeners.add(listener); return { remove: () => app.listeners.delete(listener) }; },
  },
}));
vi.mock("expo-router", () => ({ useFocusEffect: (effect: () => void | (() => void)) => useEffect(effect, [effect]) }));
vi.mock("./device-key", () => ({ createDeviceKey: vi.fn(), forgetDeviceKey: vi.fn(), loadDeviceKey: vi.fn() }));
vi.mock("./gateway-device", () => ({ ensureGatewayDevice: vi.fn(), needsGatewayRegistration: () => false }));
vi.mock("./command-feed", () => ({ commandFeed: vi.fn() }));
vi.mock("./use-computer-links", () => ({ useComputerLink: () => ({ status: "idle" }), useComputerLinks: () => undefined, useLinksVersion: () => 0, computerLinks: () => undefined }));

const { LOCKED_POLL_MS, useHeldThreads } = await import("./code-reader");

const thread = (threadId: string) => ({ threadId, keyVersion: 1, lastSeq: 3 }) as SyncedThread;
let host: HTMLDivElement;
let root: Root;
let held: Set<string> | undefined;
function Probe({ core, threads }: { core: object; threads: SyncedThread[] }) {
  held = useHeldThreads(core as never, { deviceId: "dev_phone" } as never, threads);
  return null;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  app.state = "active";
  app.listeners.clear();
  held = undefined;
  host = document.createElement("div");
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("asks again while a listed thread is locked, and stops once every thread opens", async () => {
  const deviceThreadKeys = vi.fn()
    .mockResolvedValueOnce({ keys: [], nextAfter: null })
    .mockResolvedValue({ keys: [{ threadId: "t1" }], nextAfter: null });
  const core = { deviceThreadKeys };
  const threads = [thread("t1")];
  await act(async () => root.render(createElement(Probe, { core, threads })));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  expect(held?.has("t1")).toBe(false);
  const first = deviceThreadKeys.mock.calls.length;

  await act(async () => { await vi.advanceTimersByTimeAsync(LOCKED_POLL_MS); });
  expect(held?.has("t1")).toBe(true);
  const unlocked = deviceThreadKeys.mock.calls.length;
  expect(unlocked).toBeGreaterThan(first);

  // Nothing is locked: no more reads.
  await act(async () => { await vi.advanceTimersByTimeAsync(LOCKED_POLL_MS * 3); });
  expect(deviceThreadKeys).toHaveBeenCalledTimes(unlocked);
});

it("asks again when the app comes back to the foreground, and not in the background", async () => {
  const deviceThreadKeys = vi.fn().mockResolvedValue({ keys: [], nextAfter: null });
  const core = { deviceThreadKeys };
  await act(async () => root.render(createElement(Probe, { core, threads: [thread("t1")] })));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  const before = deviceThreadKeys.mock.calls.length;

  app.state = "background";
  await act(async () => { await vi.advanceTimersByTimeAsync(LOCKED_POLL_MS * 2); });
  expect(deviceThreadKeys).toHaveBeenCalledTimes(before);

  app.state = "active";
  await act(async () => { for (const listener of app.listeners) listener("active"); await vi.advanceTimersByTimeAsync(0); });
  expect(deviceThreadKeys.mock.calls.length).toBeGreaterThan(before);
});
