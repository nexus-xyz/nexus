import type { DeviceLink, LinkSocket, OpenLinkOptions, WatchListener } from "@nexus/kit/link/device-link";
import { LinkError } from "@nexus/kit/link/device-link";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ComputerLinks, type ComputerLinksDeps, LINK_LINGER_MS } from "./computer-links";

/** A link the test controls: opened by `open`, dropped by `drop`. */
type FakeLink = DeviceLink & { url: string; drop(): void; watched: Array<{ threadId: string; after: number }>; closed: boolean };

function harness(options: { direct?: string[]; succeed?: (url: string) => boolean | "never" } = {}) {
  const sockets: string[] = [];
  const links: FakeLink[] = [];
  const remembered = new Map<string, string>();
  const peer = vi.fn(async () => ({
    scope: { gatewayOrigin: "https://gw.example", tenantId: "t", personId: "p", computerId: "c1" },
    deviceId: "phone", sign: async () => new Uint8Array(64), signText: async () => new Uint8Array(64),
    computer: { runnerDeviceId: "runner", signingKey: new Uint8Array(32) },
  }));
  const open = vi.fn((input: OpenLinkOptions) => {
    const url = (input.socket as unknown as { url: string }).url;
    const verdict = options.succeed?.(url) ?? true;
    if (verdict === "never") return new Promise<DeviceLink>(() => {});
    if (!verdict) return Promise.reject(new LinkError("refused"));
    const watches = new Map<string, WatchListener>();
    const link: FakeLink = {
      url,
      closed: false,
      watched: [],
      hello: { type: "hello", name: "Studio", generation: 1, capabilities: [], direct: url.startsWith("relay") ? options.direct ?? [] : [] },
      get open() { return !link.closed; },
      request: async (request) => ({ via: url, request }),
      command: () => ({ id: "cmd", sent: true, done: Promise.resolve({ state: "completed" as const }) }),
      watch: (threadId, after, listener) => {
        link.watched.push({ threadId, after });
        watches.set(threadId, listener);
        return () => watches.delete(threadId);
      },
      control: () => undefined,
      idle: () => Promise.resolve(),
      close: () => { link.closed = true; },
      drop: () => { link.closed = true; input.onClose?.(new LinkError("dead")); },
    };
    (link as unknown as { emit: (threadId: string, seq: number) => void }).emit = (threadId, seq) => watches.get(threadId)?.events?.([{ seq }]);
    links.push(link);
    return Promise.resolve(link);
  });
  const deps: ComputerLinksDeps = {
    peer,
    relay: (computerId) => { sockets.push(`relay:${computerId}`); return { url: `relay:${computerId}` } as unknown as LinkSocket; },
    dial: (url) => { sockets.push(url); return { url } as unknown as LinkSocket; },
    remembered: { get: (id) => remembered.get(id), set: (id, url) => void remembered.set(id, url) },
    gatewayNow: () => Date.UTC(2026, 11, 4),
    verify: async () => true,
    open: open as unknown as ComputerLinksDeps["open"],
  };
  return { manager: new ComputerLinks(deps), sockets, links, remembered, peer, open };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  vi.useRealTimers();
});

describe("ComputerLinks", () => {
  it("opens through the relay, then moves to a direct address the hello names and remembers it", async () => {
    const h = harness({ direct: ["ws://10.0.0.2:5000/v1/link"] });
    const release = h.manager.acquire("c1");
    expect(h.manager.status("c1")).toBe("connecting");
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("live"));
    await vi.waitFor(() => expect(h.remembered.get("c1")).toBe("ws://10.0.0.2:5000/v1/link"));
    await vi.waitFor(() => expect(h.links[0]!.closed).toBe(true));
    await expect(h.manager.request("c1", { kind: "x" })).resolves.toEqual({ via: "ws://10.0.0.2:5000/v1/link", request: { kind: "x" } });
    release();
  });

  it("races the remembered direct address against the relay; the first handshake wins and the other closes", async () => {
    const h = harness({ succeed: (url) => url.startsWith("ws://") ? true : "never" });
    h.remembered.set("c1", "ws://192.168.1.4:6000/v1/link");
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("live"));
    expect(h.sockets).toEqual(["ws://192.168.1.4:6000/v1/link", "relay:c1"]);
    await expect(h.manager.request("c1", {})).resolves.toMatchObject({ via: "ws://192.168.1.4:6000/v1/link" });
  });

  it("is offline when nothing answers and tries again with backoff; a connected list retries at once", async () => {
    let up = false;
    const h = harness({ succeed: () => up });
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("offline"));
    expect(h.manager.online("c1")).toBe(false);
    await expect(h.manager.request("c1", {})).rejects.toMatchObject({ kind: "closed" });
    up = true;
    h.manager.noteConnected(["c1"]);
    expect(h.manager.online("c1")).toBe(true);
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("live"));
  });

  it("keeps a watch across links and resumes it after the last event delivered", async () => {
    const h = harness();
    h.manager.acquire("c1");
    const events = vi.fn();
    h.manager.watch("c1", "t1", 10, { events });
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("live"));
    expect(h.links[0]!.watched).toEqual([{ threadId: "t1", after: 10 }]);
    (h.links[0] as unknown as { emit: (t: string, s: number) => void }).emit("t1", 14);
    expect(events).toHaveBeenCalledWith([{ seq: 14 }]);
    h.links[0]!.drop();
    // A link that dropped soon after it opened waits out the first backoff step before the next.
    expect(h.manager.status("c1")).toBe("connecting");
    await vi.waitFor(() => expect(h.links).toHaveLength(2), { timeout: 3000 });
    await vi.waitFor(() => expect(h.links[1]!.watched).toEqual([{ threadId: "t1", after: 14 }]));
  });

  it("closes every link in the background and opens the used ones again in the foreground", async () => {
    const h = harness();
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("live"));
    h.manager.setForeground(false);
    expect(h.links[0]!.closed).toBe(true);
    expect(h.manager.status("c1")).toBe("idle");
    await settle();
    expect(h.links).toHaveLength(1);
    h.manager.setForeground(true);
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("live"));
    expect(h.links).toHaveLength(2);
  });

  it("closes a link nobody uses after a while", async () => {
    vi.useFakeTimers();
    const h = harness();
    const release = h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.status("c1")).toBe("live"));
    release();
    vi.advanceTimersByTime(LINK_LINGER_MS - 1);
    expect(h.links[0]!.closed).toBe(false);
    // Used again in time: kept.
    const again = h.manager.acquire("c1");
    vi.advanceTimersByTime(LINK_LINGER_MS);
    expect(h.links[0]!.closed).toBe(false);
    again();
    vi.advanceTimersByTime(LINK_LINGER_MS);
    expect(h.links[0]!.closed).toBe(true);
    expect(h.manager.status("c1")).toBe("idle");
  });

  it("counts a listed computer as online only until this phone fails to reach it, and waits for its link on request", async () => {
    let up = false;
    const h = harness({ succeed: () => up });
    h.manager.noteConnected(["c1"]);
    expect(h.manager.online("c1")).toBe(true);
    expect(h.manager.listed("c1")).toBe(true);
    await expect(h.manager.ready("c1", 2000)).resolves.toBe(false);
    expect(h.manager.status("c1")).toBe("offline");
    expect(h.manager.online("c1")).toBe(false);
    up = true;
    await expect(h.manager.ready("c1", 2000)).resolves.toBe(true);
    expect(h.manager.online("c1")).toBe(true);
    await expect(h.manager.request("c1", {})).resolves.toMatchObject({ via: "relay:c1" });
  });

  it("says a command was not sent when no link is live", () => {
    const h = harness();
    const command = h.manager.command("c1", { threadId: "t", action: {} });
    expect(command.sent).toBe(false);
    command.done.catch(() => undefined);
  });

  it("opens nothing for a computer that is not a destination, and does not keep trying", async () => {
    vi.useFakeTimers();
    const h = harness();
    h.peer.mockResolvedValue(undefined as never);
    h.manager.acquire("c1");
    await vi.advanceTimersByTimeAsync(1);
    expect(h.manager.status("c1")).toBe("offline");
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(h.peer).toHaveBeenCalledTimes(1);
    expect(h.sockets).toEqual([]);
  });

  it("dials no direct address when direct is off (Android), and stays on the relay", async () => {
    const h = harness({ direct: ["ws://10.0.0.2:5000/v1/link"] });
    const manager = new ComputerLinks({ ...(h.manager as unknown as { deps: ComputerLinksDeps }).deps, direct: false });
    h.remembered.set("c1", "ws://10.0.0.9:5000/v1/link");
    manager.acquire("c1");
    await vi.waitFor(() => expect(manager.live("c1")).toBe(true));
    await settle();
    expect(h.sockets).toEqual(["relay:c1"]);
  });

  it("closes its links on a trust change, and opens the ones in use again after verifying anew", async () => {
    const h = harness();
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    h.manager.reset();
    expect(h.links[0]!.closed).toBe(true);
    await vi.waitFor(() => expect(h.links).toHaveLength(2));
    expect(h.peer).toHaveBeenCalledTimes(2);
  });
});
