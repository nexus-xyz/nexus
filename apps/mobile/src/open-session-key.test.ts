// @vitest-environment happy-dom
import { act, createElement, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// An open session locked only because its key copy has not arrived asks Gateway again every 15 s, and opens once the
// copy is there.

const app = vi.hoisted(() => ({ state: "active", listeners: new Set<(state: string) => void>() }));
const copies = vi.hoisted(() => ({ there: false, asked: 0 }));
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
vi.mock("./command-feed", () => ({ commandFeed: () => ({ open: () => () => undefined, publish: vi.fn() }) }));
vi.mock("./use-computer-links", () => ({ useComputerLink: () => ({ status: "idle" }), useComputerLinks: () => undefined, useLinksVersion: () => 0, computerLinks: () => undefined }));
vi.mock("@nexus/kit/synced-follow", () => ({ followThread: () => new Promise(() => undefined) }));
vi.mock("@nexus/kit/synced-sessions", async (importOriginal) => {
  const real = await importOriginal<typeof import("@nexus/kit/synced-sessions")>();
  // The key opens once Gateway has this phone's copy; until then it has none (`none`).
  class ThreadKeys {
    constructor(readonly threadId: string) {}
    at() { return copies.there ? Promise.resolve({}) : Promise.reject(new real.SyncedKeyError("none")); }
  }
  return { ...real, ThreadKeys, gatewayKeyCopies: () => async () => { copies.asked++; return copies.there ? { keyVersion: 1 } : undefined; } };
});

const { LOCKED_POLL_MS, useSyncedThread } = await import("./code-reader");

const ready = { kind: "ready", reader: { deviceId: "dev_phone", holder: {} }, devices: [] };
let host: HTMLDivElement;
let root: Root;
let keyHeld: boolean | undefined;
function Probe({ core, keysMove = true }: { core: object; keysMove?: boolean }) {
  keyHeld = useSyncedThread(core as never, ready as never, "t1", keysMove).keyHeld;
  return null;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  app.state = "active";
  app.listeners.clear();
  copies.there = false;
  copies.asked = 0;
  keyHeld = undefined;
  host = document.createElement("div");
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("asks again every 15 s while the copy is missing, and opens once it arrives", async () => {
  const syncedThread = vi.fn().mockResolvedValue({ threadId: "t1", keyVersion: 1, lastSeq: null });
  await act(async () => root.render(createElement(Probe, { core: { syncedThread } })));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  expect(keyHeld).toBe(false);

  await act(async () => { await vi.advanceTimersByTimeAsync(LOCKED_POLL_MS - 1); });
  expect(copies.asked).toBe(0);
  await act(async () => { await vi.advanceTimersByTimeAsync(1); });
  expect(copies.asked).toBe(1);
  expect(keyHeld).toBe(false);

  // The computer gave this phone its copy: the next ask finds it and the session loads again, unlocked.
  copies.there = true;
  await act(async () => { await vi.advanceTimersByTimeAsync(LOCKED_POLL_MS); });
  expect(copies.asked).toBe(2);
  expect(syncedThread).toHaveBeenCalledTimes(2);
  expect(keyHeld).toBe(true);
});

it("waits for no copy in an organization that is not end-to-end", async () => {
  const syncedThread = vi.fn().mockResolvedValue({ threadId: "t1", keyVersion: 1, lastSeq: null });
  await act(async () => root.render(createElement(Probe, { core: { syncedThread }, keysMove: false })));
  await act(async () => { await vi.advanceTimersByTimeAsync(LOCKED_POLL_MS * 3); });
  expect(keyHeld).toBe(false);
  expect(copies.asked).toBe(0);
});
