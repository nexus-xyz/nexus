import type { LinkSocket, LinkTransport, ResumeTicket, TransportOptions } from "@nexus/kit/link/device-link";
import { LinkError } from "@nexus/kit/link/device-link";
import { afterEach, describe, expect, it, vi } from "vitest";
import { backoffMs, BACKOFF_MAX_MS, classifyEnd, ComputerLinks, type ComputerLinksDeps, LINK_LINGER_MS } from "./computer-links";

/** A transport the test controls: opened by the manager's `open`, dropped by `drop`. */
type FakeTransport = LinkTransport & {
  url: string; resume?: ResumeTicket; sent: Record<string, unknown>[]; closed: boolean;
  drop(error?: LinkError): void; deliver(message: Record<string, unknown>): void; alive: boolean;
};

function harness(options: { direct?: string[]; succeed?: (url: string) => boolean | "never" | LinkError; resumed?: boolean } = {}) {
  const sockets: string[] = [];
  const transports: FakeTransport[] = [];
  /** The transport each computer session is on. */
  const holders = new Map<string, FakeTransport>();
  const remembered = new Map<string, string>();
  const peer = vi.fn(async () => ({
    scope: { gatewayOrigin: "https://gw.example", tenantId: "t", personId: "p", computerId: "c1" },
    deviceId: "phone", sign: async () => new Uint8Array(64), signText: async () => new Uint8Array(64),
    computer: { runnerDeviceId: "runner", signingKey: new Uint8Array(32) },
  }));
  const open = vi.fn((input: TransportOptions) => {
    const url = (input.socket as unknown as { url: string }).url;
    const verdict = options.succeed?.(url) ?? true;
    if (verdict === "never") return new Promise<LinkTransport>(() => {});
    if (verdict instanceof LinkError) return Promise.reject(verdict);
    if (!verdict) return Promise.reject(new LinkError("refused"));
    let onEnd: ((error: LinkError) => void) | undefined;
    let handler: ((message: Record<string, unknown>) => void) | undefined;
    const resumed = !!input.resume && (options.resumed ?? true);
    const transport: FakeTransport = {
      url,
      ...(input.resume ? { resume: input.resume } : {}),
      sent: [],
      closed: false,
      alive: true,
      hello: {
        type: "hello", name: "Studio", generation: 1, capabilities: [], direct: url.startsWith("relay") ? options.direct ?? [] : [], features: ["resume"],
        session: resumed ? input.resume!.session : `s${transports.length + 1}`, ...(input.resume ? { resumed, ...(resumed ? { n: 0 } : {}) } : {}),
      },
      resumes: true,
      get open() { return !transport.closed; },
      send(value) {
        if (transport.closed) throw new LinkError("closed");
        transport.sent.push(value as Record<string, unknown>);
        // The computer answers requests at once.
        const message = value as Record<string, unknown>;
        if (message.type === "request") setTimeout(() => handler?.({ type: "reply", id: message.id, reply: { via: url }, n: (transport.sent.filter((m) => m.type === "request").length) }), 0);
      },
      listen(next) { handler = next; },
      onEnd(next) { onEnd = next; },
      probe: async () => transport.alive,
      close() {
        if (transport.closed) return;
        transport.closed = true;
        onEnd?.(new LinkError("closed"));
      },
      drop(error = new LinkError("dead")) {
        transport.closed = true;
        onEnd?.(error);
      },
      deliver(message) { handler?.(message); },
    };
    transports.push(transport);
    // Like the computer: a resumed session moves to its newest link, and the link it was on ends with `replaced`,
    // before the new link's `hello` reaches the phone.
    const session = transport.hello.session!;
    const before = holders.get(session);
    if (resumed && before && !before.closed) before.drop(new LinkError("closed", undefined, undefined, { bye: "replaced", code: 4001 }));
    holders.set(session, transport);
    return Promise.resolve(transport as LinkTransport);
  });
  const deps: ComputerLinksDeps = {
    peer,
    relay: (computerId) => { sockets.push(`relay:${computerId}`); return { url: `relay:${computerId}` } as unknown as LinkSocket; },
    dial: (url) => { sockets.push(url); return { url } as unknown as LinkSocket; },
    remembered: { get: (id) => remembered.get(id), set: (id, url) => void remembered.set(id, url) },
    gatewayNow: () => Date.UTC(2026, 11, 4),
    verify: async () => true,
    open: open as unknown as ComputerLinksDeps["open"],
    random: () => 1,
  };
  return { manager: new ComputerLinks(deps), sockets, transports, remembered, peer, open };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  vi.useRealTimers();
});

describe("ComputerLinks", () => {
  it("opens through the relay, then moves to a direct address the hello names, resuming the session there", async () => {
    const h = harness({ direct: ["ws://10.0.0.2:5000/v1/link"] });
    const release = h.manager.acquire("c1");
    expect(h.manager.state("c1")).toEqual({ kind: "connecting" });
    await vi.waitFor(() => expect(h.manager.state("c1")).toEqual({ kind: "direct" }));
    expect(h.remembered.get("c1")).toBe("ws://10.0.0.2:5000/v1/link");
    expect(h.transports[0]!.closed).toBe(true);
    // The direct transport asked to resume the relay's session.
    expect(h.transports[1]!.resume).toEqual({ session: "s1", n: 0 });
    await expect(h.manager.request("c1", { kind: "x" })).resolves.toEqual({ via: "ws://10.0.0.2:5000/v1/link" });
    release();
  });

  it("races the remembered direct address against the relay; the first handshake wins and the other closes", async () => {
    const h = harness({ succeed: (url) => url.startsWith("ws://") ? true : "never" });
    h.remembered.set("c1", "ws://192.168.1.4:6000/v1/link");
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.state("c1")).toEqual({ kind: "direct" }));
    expect(h.sockets).toEqual(["ws://192.168.1.4:6000/v1/link", "relay:c1"]);
  });

  it("resumes after a drop, so a command in flight completes and nobody sees the drop", async () => {
    vi.useFakeTimers();
    const h = harness();
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    const states: string[] = [];
    const command = h.manager.command("c1", { threadId: "t1", action: { kind: "send", text: "hi" } }, (state) => states.push(state));
    h.transports[0]!.drop();
    expect(h.manager.state("c1")).toEqual({ kind: "connecting" });
    // The first retry waits 1 s (jitter at its top).
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    const next = h.transports[1]!;
    expect(next.resume).toEqual({ session: "s1", n: 0 });
    // The unacked command went out again on the resumed transport, under its own id.
    expect(next.sent).toEqual([expect.objectContaining({ type: "command", id: command.id, n: 1 })]);
    next.deliver({ type: "command.state", id: command.id, state: "completed", n: 1 });
    await expect(command.done).resolves.toEqual({ state: "completed" });
    expect(states).toEqual(["completed"]);
  });

  it("starts afresh when the computer cannot resume: watches again from the last event", async () => {
    vi.useFakeTimers();
    const h = harness({ resumed: false });
    h.manager.acquire("c1");
    const events = vi.fn();
    h.manager.watch("c1", "t1", 10, { events });
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    expect(h.transports[0]!.sent).toEqual([{ type: "watch", threadId: "t1", after: 10, n: 1 }]);
    h.transports[0]!.deliver({ type: "events", threadId: "t1", events: [{ seq: 14 }], n: 1 });
    expect(events).toHaveBeenCalledWith([{ seq: 14 }]);
    h.transports[0]!.drop();
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => expect(h.transports).toHaveLength(2));
    expect(h.transports[1]!.sent).toEqual([{ type: "watch", threadId: "t1", after: 14, n: 1 }]);
  });

  it("is asleep when the computer says so, and an error with a reason when it removed this phone", async () => {
    vi.useFakeTimers();
    const h = harness();
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    let refusal: LinkError | undefined = new LinkError("refused", undefined, undefined, { status: 409 });
    h.transports[0]!.drop(new LinkError("closed", undefined, undefined, { bye: "computer_sleeping", code: 1000 }));
    expect(h.manager.state("c1")).toEqual({ kind: "asleep" });
    // While it sleeps, Gateway refuses with 409: still asleep.
    const harnessOpen = h.open.getMockImplementation()!;
    h.open.mockImplementation((input) => refusal ? Promise.reject(refusal) : harnessOpen(input));
    await vi.advanceTimersByTimeAsync(1000);
    expect(h.manager.state("c1")).toEqual({ kind: "asleep" });
    // Gateway lists it again: it woke, and the next attempt resumes.
    refusal = undefined;
    h.manager.noteConnected(["c1"]);
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    h.transports.at(-1)!.drop(new LinkError("closed", undefined, undefined, { code: 4002 }));
    expect(h.manager.state("c1")).toEqual({ kind: "error", reason: "revoked" });
    // Removed: it does not keep trying on its own.
    const opens = h.open.mock.calls.length;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(h.open.mock.calls.length).toBe(opens);
  });

  it("after a network change, moves to the resuming replacement even when the live transport answers, with no reconnect", async () => {
    const h = harness();
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    const states: string[] = [];
    h.manager.subscribe("c1", () => states.push(h.manager.status("c1")));
    h.manager.networkChanged();
    await vi.waitFor(() => expect(h.transports[0]!.closed).toBe(true));
    await settle();
    // The computer moved the session to the replacement and closed the old link with `replaced`: the phone stays on
    // the replacement, and dials nothing more.
    expect(h.transports).toHaveLength(2);
    expect(h.transports[1]!.resume).toEqual({ session: "s1", n: 0 });
    expect(h.transports[1]!.closed).toBe(false);
    expect(states).not.toContain("connecting");
    expect(h.manager.live("c1")).toBe(true);
    await expect(h.manager.request("c1", { kind: "x" })).resolves.toEqual({ via: "relay:c1" });
  });

  it("keeps the live transport after a network change when it answers and no replacement opens", async () => {
    let dials = 0;
    const h = harness({ succeed: () => ++dials === 1 || new LinkError("refused", undefined, undefined, { status: 503 }) });
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    h.manager.networkChanged();
    await vi.waitFor(() => expect(dials).toBe(2));
    await settle();
    expect(h.transports).toHaveLength(1);
    expect(h.transports[0]!.closed).toBe(false);
    expect(h.manager.live("c1")).toBe(true);
  });

  it("moves to the replacement when the live transport does not answer", async () => {
    const h = harness();
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    h.transports[0]!.alive = false;
    h.manager.networkChanged();
    await vi.waitFor(() => expect(h.transports[0]!.closed).toBe(true));
    expect(h.transports[1]!.closed).toBe(false);
    expect(h.manager.live("c1")).toBe(true);
  });

  it("closes every transport in the background and resumes the used ones in the foreground", async () => {
    const h = harness();
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    h.manager.setForeground(false);
    expect(h.transports[0]!.closed).toBe(true);
    expect(h.manager.status("c1")).toBe("idle");
    await settle();
    expect(h.transports).toHaveLength(1);
    h.manager.setForeground(true);
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    expect(h.transports[1]!.resume).toEqual({ session: "s1", n: 0 });
  });

  it("closes a link nobody uses after a while, and starts a new session next time", async () => {
    vi.useFakeTimers();
    const h = harness();
    const release = h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.manager.live("c1")).toBe(true));
    release();
    vi.advanceTimersByTime(LINK_LINGER_MS - 1);
    expect(h.transports[0]!.closed).toBe(false);
    const again = h.manager.acquire("c1");
    vi.advanceTimersByTime(LINK_LINGER_MS);
    expect(h.transports[0]!.closed).toBe(false);
    again();
    vi.advanceTimersByTime(LINK_LINGER_MS);
    expect(h.transports[0]!.closed).toBe(true);
    expect(h.manager.status("c1")).toBe("idle");
    h.manager.acquire("c1");
    await vi.waitFor(() => expect(h.transports).toHaveLength(2));
    expect(h.transports[1]!.resume).toBeUndefined();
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
    expect(h.transports[0]!.closed).toBe(true);
    await vi.waitFor(() => expect(h.transports).toHaveLength(2));
    // A trust change ends the session: the new link starts afresh, it does not resume the old one.
    expect(h.transports[1]!.resume).toBeUndefined();
    expect(h.peer).toHaveBeenCalledTimes(2);
  });
});

describe("reconnect timing and reasons", () => {
  it("backs off 1 s doubling to 30 s, jittered between half and all of it", () => {
    expect([0, 1, 2, 3, 4, 5, 9].map((n) => backoffMs(n, () => 1))).toEqual([1000, 2000, 4000, 8000, 16_000, 30_000, BACKOFF_MAX_MS]);
    expect(backoffMs(0, () => 0)).toBe(500);
  });

  it("honours a refusal's Retry-After, plus up to 5 s", async () => {
    vi.useFakeTimers();
    const h = harness({ succeed: () => new LinkError("refused", undefined, undefined, { status: 429, retryAfterMs: 20_000 }) });
    h.manager.acquire("c1");
    await vi.advanceTimersByTimeAsync(1);
    expect(h.manager.status("c1")).toBe("offline");
    expect(h.open.mock.calls.length).toBe(1);
    await vi.advanceTimersByTimeAsync(24_990);
    expect(h.open.mock.calls.length).toBe(1);
    await vi.advanceTimersByTimeAsync(20);
    expect(h.open.mock.calls.length).toBe(2);
  });

  it("trusts bye over close codes and reads the relay's codes and Gateway's refusals", () => {
    const end = (detail: ConstructorParameters<typeof LinkError>[3], kind: LinkError["kind"] = "closed") => classifyEnd(new LinkError(kind, undefined, undefined, detail));
    expect(end({ bye: "remote_control_off", code: 1008 })).toMatchObject({ problem: "remote_control_off" });
    expect(end({ code: 4005 })).toEqual({ asleep: true });
    expect(end({ code: 4003 })).toMatchObject({ problem: "remote_control_off", stop: true });
    expect(end({ code: 4004 })).toMatchObject({ problem: "policy" });
    expect(end({ code: 4006 })).toEqual({ offline: true });
    expect(end({ code: 1000 })).toEqual({ problem: "taken_over" });
    expect(end({ code: 1008 })).toMatchObject({ problem: "access_ended" });
    expect(end({ code: 1012 })).toEqual({});
    expect(end({ code: 1013 })).toEqual({ offline: true });
    expect(end({ status: 409 }, "refused")).toEqual({ asleep: true });
    expect(end({ status: 401 }, "refused")).toMatchObject({ problem: "phone_signed_out" });
    expect(end({ status: 403 }, "refused")).toMatchObject({ problem: "forbidden" });
    expect(end({ status: 404 }, "refused")).toMatchObject({ problem: "not_found" });
    expect(end({ status: 503 }, "refused")).toEqual({ retryAfterMs: 30_000 });
    expect(classifyEnd(new LinkError("auth"))).toMatchObject({ problem: "auth" });
  });
});
