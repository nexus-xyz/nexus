// @vitest-environment happy-dom
import { act, createElement, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// A session followed on its computer's device link: a watch the computer ends goes back to Gateway's stream (after a
// few tries for a thread the computer does not know yet), and nothing follows from the background.

const app = vi.hoisted(() => ({ state: "active", listeners: new Set<(state: string) => void>() }));
const link = vi.hoisted(() => ({
  status: "live",
  watches: [] as { threadId: string; after: number; error?: (code: string, message: string) => void }[],
  follows: 0,
}));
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
vi.mock("./use-computer-links", () => {
  const links = {
    watch: (_computerId: string, threadId: string, after: number, listener: { error?: (code: string, message: string) => void }) => {
      link.watches.push({ threadId, after, ...(listener.error ? { error: listener.error } : {}) });
      return () => undefined;
    },
  };
  return { useComputerLink: () => ({ links, status: link.status }), useComputerLinks: () => links, useLinksVersion: () => 0, computerLinks: () => links };
});
vi.mock("./code-sessions", async (importOriginal) => {
  const real = await importOriginal<typeof import("./code-sessions")>();
  // The session's history names its computer.
  return { ...real, latestTitle: () => ({ title: "T", origin: { kind: "computer", computerId: "c1", name: "Studio" } }) };
});
vi.mock("@nexus/kit/synced-follow", () => ({ followThread: () => { link.follows++; return new Promise(() => undefined); } }));
vi.mock("@nexus/kit/synced-sessions", async (importOriginal) => {
  const real = await importOriginal<typeof import("@nexus/kit/synced-sessions")>();
  class ThreadKeys {
    constructor(readonly threadId: string) {}
    at() { return Promise.resolve({}); }
  }
  return { ...real, ThreadKeys, gatewayKeyCopies: () => async () => undefined };
});

const { useSyncedThread, WATCH_RETRIES, WATCH_RETRY_MS } = await import("./code-reader");

const ready = { kind: "ready", reader: { deviceId: "dev_phone", holder: {} }, devices: [] };
let host: HTMLDivElement;
let root: Root;
function Probe({ core }: { core: object }) {
  useSyncedThread(core as never, ready as never, "t1");
  return null;
}
const core = { syncedThread: vi.fn().mockResolvedValue({ threadId: "t1", keyVersion: 1, lastSeq: null }) };

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  app.state = "active";
  app.listeners.clear();
  link.status = "live";
  link.watches = [];
  link.follows = 0;
  host = document.createElement("div");
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const tick = (ms = 0) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });

it("asks again for a thread the computer does not know yet, then follows Gateway's stream", async () => {
  await act(async () => root.render(createElement(Probe, { core })));
  await tick();
  expect(link.watches).toHaveLength(1);
  expect(link.follows).toBe(0);
  for (let attempt = 1; attempt <= WATCH_RETRIES; attempt++) {
    await act(async () => link.watches.at(-1)!.error?.("unknown_thread", "Not here yet."));
    await tick(WATCH_RETRY_MS - 1);
    expect(link.watches).toHaveLength(attempt);
    await tick(1);
    expect(link.watches).toHaveLength(attempt + 1);
    expect(link.follows).toBe(0);
  }
  await act(async () => link.watches.at(-1)!.error?.("unknown_thread", "Not here yet."));
  await tick();
  expect(link.follows).toBe(1);
});

it("follows Gateway's stream at once when the computer ends the watch for another reason", async () => {
  await act(async () => root.render(createElement(Probe, { core })));
  await tick();
  await act(async () => link.watches[0]!.error?.("content_stays", "Session content stays on the computer."));
  await tick();
  expect(link.follows).toBe(1);
  await tick(WATCH_RETRY_MS * 2);
  expect(link.watches).toHaveLength(1);
});

it("opens no Gateway stream while the app is in the background", async () => {
  await act(async () => root.render(createElement(Probe, { core })));
  await tick();
  expect(link.watches).toHaveLength(1);
  // Going to the background closes the links (idle): nothing follows until the foreground.
  app.state = "background";
  link.status = "idle";
  await act(async () => { for (const listener of app.listeners) listener("background"); });
  await tick(60_000);
  expect(link.follows).toBe(0);
});
