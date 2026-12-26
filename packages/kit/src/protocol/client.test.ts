// What the client does by itself: it reconnects, resumes, sends again, refreshes its token and notices silence. The
// test plays the server and moves the clock.
import { inspect } from "node:util";
import { afterEach, describe, expect, expectTypeOf, it, vi } from "vitest";
import { CallError, Client, type Config, type SessionPush, type Status, type WatchItem, webSocketTransport } from "./client";
import { FakeClock, type Side, WIRES, type Wire } from "./client/wires";
import type { JsonObject } from "./conformance";
import { FakeServer } from "./fake-server";
import type { SendSessionMessageAnswer, UiRequest, UpdateHoldKind } from "./types";

const ENGINE = { kind: "engine", version: "1", connection: "co_1" };
const GATEWAY = { kind: "gateway", version: "1", connection: "co_1" };
const LIMITS = { frameBytes: 1000, pingIntervalMs: 20_000, quietTimeoutMs: 45_000, reconnectBaseMs: 1_000, reconnectMaxMs: 30_000 };
const NOW = "2026-12-21T07:00:00Z";

/** One client, and the test as its server. */
class Bench {
  readonly clock = new FakeClock();
  readonly client: Client;
  readonly statuses: Status[] = [];

  constructor(readonly wire: Wire, config: Partial<Config> = {}) {
    this.client = new Client({ client: { name: "test", version: "1" }, tokens: "t", ...config }, wire.transport, this.clock);
    this.client.statusChanges((status) => this.statuses.push(status));
  }

  get connections(): number {
    return this.wire.sides.length;
  }

  get side(): Side {
    const side = this.wire.sides.at(-1);
    if (!side) throw new Error("the client opened no connection");
    return side;
  }

  settle = () => this.wire.settle();
  pass = (ms: number) => this.clock.advance(ms, this.settle);

  /** Takes the client's next frame. */
  async frame(): Promise<JsonObject> {
    await this.settle();
    const frame = this.side.frames.shift();
    if (!frame) throw new Error("the client sent nothing");
    return frame;
  }

  /** The next call, checked by name. */
  async take(name: string): Promise<{ id: number; args: JsonObject }> {
    const frame = await this.frame();
    expect(frame.call, JSON.stringify(frame)).toBe(name);
    return { id: Number(frame.id), args: frame.args as JsonObject };
  }

  async none(): Promise<void> {
    await this.settle();
    expect(this.side.frames).toEqual([]);
  }

  async send(frame: JsonObject): Promise<void> {
    this.side.send(frame);
    await this.settle();
  }

  async end(code?: number): Promise<void> {
    this.side.end(code);
    await this.settle();
  }

  /** Answers the hello of the newest connection. */
  async up(fields: JsonObject = {}): Promise<JsonObject> {
    const { hello } = await this.frame();
    await this.send({ hello: { protocol: 2, server: ENGINE, features: ["sessions"], limits: LIMITS, now: NOW, ...fields } });
    expect(this.client.status()).toEqual({ kind: "up" });
    return hello as JsonObject;
  }

  /** Answers the next `watchSession`. Gives the `after` it asked from. */
  async watched(sub: number): Promise<unknown> {
    const { id, args } = await this.take("watchSession");
    await this.send({ id, ok: { sub, head: 9 } });
    return args.after;
  }

  /** Lets `ms` pass on a server that answers each `ping` at once. Answers how many came. */
  async alive(ms: number): Promise<number> {
    let pings = 0;
    for (let passed = 0; passed < ms; passed += 100) {
      await this.pass(100);
      for (const { id, call } of this.side.frames.filter((frame) => frame.call === "ping")) {
        expect(call).toBe("ping");
        this.side.frames.splice(this.side.frames.findIndex((frame) => frame.id === id), 1);
        await this.send(ping(Number(id)));
        pings += 1;
      }
    }
    return pings;
  }

  events(sub: number, ...seqs: number[]): Promise<void> {
    const events = seqs.map((seq) => ({ seq, at: NOW, event: { kind: "user", text: "Hi" } }));
    return this.send({ event: "sessionEvents", sub, payload: { session: "cs_a", events } });
  }
}

/** The items a session watch gave, with each page as its seqs. */
function brief(items: WatchItem<SessionPush>[]): unknown[] {
  return items.splice(0).map((item) => {
    if (item.kind === "started") return `after ${item.after}`;
    if (item.kind !== "push") return `${item.kind} ${item.error.code}`;
    return item.push.event === "sessionEvents" ? item.push.payload.events.map(({ seq }) => seq) : item.push.event;
  });
}

const failure = (promise: Promise<unknown>) => promise.then(() => "answered", (error: CallError) => error.kind);
const ping = (id: number) => ({ id, ok: { now: NOW } });

let bench: Bench;
afterEach(async () => {
  bench.client.close();
  await bench.settle();
  expect(bench.clock.waiting, "a closed client leaves no timer").toBe(0);
  expect(bench.wire.sides.at(-1)?.closed ?? true).toBe(true);
});

describe.each(WIRES)("over a %s", (_, wire) => {
  const start = (config?: Partial<Config>) => (bench = new Bench(wire(), config));

  describe("resume", () => {
    it("goes on with every subscription after a drop", async () => {
      const { client } = start();
      const items: WatchItem<SessionPush>[] = [];
      const rows: string[] = [];
      client.watchSession("cs_a", 0, (item) => items.push(item));
      client.watchSessions({}, (item) => rows.push(item.kind));
      await bench.up();
      expect(await bench.watched(1)).toBe(0);
      await bench.send({ id: (await bench.take("watchSessions")).id, ok: { sub: 2 } });
      await bench.events(1, 1, 2);
      expect(brief(items)).toEqual(["after 0", [1, 2]]);

      await bench.end(1012);
      await bench.pass(1_000);
      await bench.up();
      expect(await bench.watched(7)).toBe(2);
      await bench.send({ id: (await bench.take("watchSessions")).id, ok: { sub: 8 } });
      await bench.events(7, 2, 3);
      expect(brief(items), "the overlap is skipped").toEqual(["after 2", [3]]);
      expect(rows).toEqual(["started", "started"]);
    });

    it("loses and repeats no event, wherever the connection drops", async () => {
      start();
      const server = new FakeServer();
      server.setup({ sessions: [{ row: { id: "cs_a" }, events: [{ kind: "user", text: "0" }] }] });
      const seqs: number[] = [];
      bench.client.watchSession("cs_a", 0, (item) => {
        if (item.kind === "push" && item.push.event === "sessionEvents") seqs.push(...item.push.payload.events.map(({ seq }) => seq));
      });
      let stored = 1;
      const emit = () => server.emit({ session: "cs_a", event: { kind: "user", text: String(stored++) } });
      // Each connection gives a few more frames before it drops: in the hello, the answer, the pages, the live events.
      for (let budget = 0; budget < 9; budget++) {
        server.connect();
        for (let left = budget, idle = 0; left > 0 && idle < 3; ) {
          await bench.settle();
          for (const frame of bench.side.frames.splice(0)) server.send(frame);
          const got = server.receive();
          if ("frame" in got) {
            left--;
            idle = 0;
            await bench.send(got.frame);
          } else {
            idle++;
            emit();
          }
        }
        emit();
        await bench.settle();
        await bench.end();
        await bench.pass(30_000);
      }
      server.connect();
      for (let idle = 0; idle < 2; ) {
        await bench.settle();
        for (const frame of bench.side.frames.splice(0)) server.send(frame);
        const got = server.receive();
        if ("frame" in got) await bench.send(got.frame);
        else idle++;
      }
      expect(stored).toBeGreaterThan(9);
      expect(seqs).toEqual(Array.from({ length: stored }, (_, index) => index + 1));
    });

    it("starts from 0 when the server has fewer events", async () => {
      start();
      const items: WatchItem<SessionPush>[] = [];
      bench.client.watchSession("cs_a", 9, (item) => items.push(item));
      await bench.up();
      const { id } = await bench.take("watchSession");
      await bench.send({ id, error: { type: "invalid_request_error", code: "seq_ahead", message: "Past the end." } });
      expect(await bench.watched(1)).toBe(0);
      expect(brief(items)).toEqual(["restarted seq_ahead", "after 0"]);
    });
  });

  describe("backoff", () => {
    /** Ends the connection, and gives how long the client waits. */
    const wait = async () => {
      const last = bench.statuses.at(-1);
      if (last?.kind !== "waiting") throw new Error(`not waiting: ${inspect(last)}`);
      const { connections } = bench;
      await bench.pass(last.retryInMs - 1);
      expect(bench.connections).toBe(connections);
      await bench.pass(1);
      expect(bench.connections).toBe(connections + 1);
      return last.retryInMs;
    };

    it("waits a random time up to a cap that doubles from 1 s to 30 s", async () => {
      start();
      const waits: number[] = [];
      for (let i = 0; i < 7; i++) {
        await bench.settle();
        await bench.end();
        waits.push(await wait());
      }
      expect(waits).toEqual([1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]);
      await bench.settle();
      bench.clock.random = 0.25;
      await bench.end();
      expect(await wait()).toBe(7_500);
      await bench.settle();
      bench.clock.random = 0;
      const { connections } = bench;
      await bench.end();
      expect(bench.connections, "from nothing").toBe(connections + 1);
    });

    it("takes the waits, and when they start over, from the last hello", async () => {
      start();
      const waits: number[] = [];
      await bench.settle();
      await bench.end(1012);
      waits.push(await wait());
      for (const up of [0, 0, 9_999, 10_000]) {
        await bench.up({ limits: { ...LIMITS, pingIntervalMs: 60_000, reconnectBaseMs: 3_000, reconnectMaxMs: 10_000 } });
        await bench.pass(up);
        await bench.end(1012);
        waits.push(await wait());
      }
      expect(waits, "1 s before a hello; then 3 s, doubled up to 10 s; 10 s up starts over").toEqual([1_000, 6_000, 10_000, 10_000, 3_000]);
    });

    it("starts over after 30 s up when the hello does not say", async () => {
      start();
      const silent: JsonObject = { limits: { frameBytes: 1_000 } };
      const waits: number[] = [];
      for (const up of [0, 29_999, 30_000]) {
        await bench.up(silent);
        // Stay below the first ping, or answer it.
        await bench.pass(Math.min(up, 25_000));
        if (up > 25_000) {
          await bench.send(ping((await bench.take("ping")).id));
          await bench.pass(up - 25_000);
        }
        await bench.end(1012);
        waits.push(await wait());
      }
      expect(waits).toEqual([1_000, 2_000, 1_000]);
    });

    it("gives up on a connection that never answers the hello", async () => {
      start();
      await bench.settle();
      await bench.pass(19_999);
      expect(bench.client.status().kind).toBe("connecting");
      await bench.pass(1);
      expect(bench.client.status()).toMatchObject({ kind: "waiting", retryInMs: 1_000 });
      expect(bench.wire.sides[0]?.closed).toBe(true);
    });
  });

  describe("watchdog", () => {
    it("pings after 25 s of silence, and reconnects when nothing answers for a ping interval", async () => {
      start();
      await bench.up();
      await bench.pass(24_999);
      await bench.none();
      await bench.pass(1);
      const { id } = await bench.take("ping");
      await bench.pass(19_999);
      await bench.send(ping(id));
      await bench.pass(24_999);
      await bench.none();
      await bench.pass(1);
      await bench.take("ping");
      await bench.pass(19_999);
      expect(bench.client.status().kind).toBe("up");
      await bench.pass(1);
      expect(bench.client.status()).toMatchObject({ kind: "waiting", retryInMs: 1_000 });
      expect(bench.wire.sides[0]?.closed).toBe(true);

      // The new server pings more often.
      await bench.pass(1_000);
      await bench.up({ limits: { ...LIMITS, pingIntervalMs: 4_000 } });
      await bench.pass(5_000);
      await bench.take("ping");
      await bench.pass(3_999);
      expect(bench.client.status().kind).toBe("up");
      await bench.pass(1);
      expect(bench.client.status().kind).toBe("waiting");
    });

    it("pings a slow connection again when other frames came instead of the answer", async () => {
      start();
      await bench.up();
      await bench.pass(25_000);
      await bench.take("ping");
      await bench.pass(8_000);
      await bench.send({ event: "news", payload: {} });
      await bench.pass(11_999);
      await bench.none();
      await bench.pass(1);
      await bench.take("ping");
      await bench.pass(19_999);
      expect(bench.client.status().kind).toBe("up");
      await bench.pass(1);
      expect(bench.client.status().kind, "nothing since the second one").toBe("waiting");
    });

    it("reconnect() finds a dead connection that looks up within 1.5 s", async () => {
      start();
      await bench.up();
      await bench.pass(3_000);
      bench.client.reconnect();
      bench.client.reconnect();
      await bench.take("ping");
      await bench.none();
      await bench.pass(1_499);
      expect(bench.client.status().kind).toBe("up");
      await bench.pass(1);
      expect(bench.wire.sides[0]?.closed).toBe(true);
      expect(bench.client.status()).toMatchObject({ kind: "waiting", retryInMs: 1_000 });
      await bench.pass(1_000);
      await bench.up();
    });

    it("reconnect() hurries a ping that waits already", async () => {
      start();
      await bench.up();
      await bench.pass(26_000);
      await bench.take("ping");
      bench.client.reconnect();
      await bench.none();
      await bench.pass(1_500);
      expect(bench.client.status().kind).toBe("waiting");
    });

    it("reconnect() keeps a connection that answers, and cuts a wait short", async () => {
      start();
      await bench.up();
      bench.client.reconnect();
      await bench.send(ping((await bench.take("ping")).id));
      await bench.pass(10_000);
      expect(bench.connections).toBe(1);
      await bench.end(1012);
      expect(bench.client.status().kind).toBe("waiting");
      bench.client.reconnect();
      await bench.up();
      expect(bench.connections).toBe(2);
    });

    it("notices a dead connection within 5 s of a call, and sends the message once", async () => {
      start();
      const server = new FakeServer();
      server.setup({ sessions: [{ row: { id: "cs_a" } }] });
      server.connect();
      server.send({ hello: { protocol: 2, client: { name: "test", version: "1" } } });
      server.receive();
      await bench.up();
      await bench.pass(10_000);
      const message = { session: "cs_a", text: "Hi", idempotencyKey: "k" };
      const answer = bench.client.call("sendSessionMessage", message);
      const { id, args } = await bench.take("sendSessionMessage");
      // The server takes the message, and its answer is lost with the network.
      server.send({ id, call: "sendSessionMessage", args });
      server.receive();
      await bench.pass(1_999);
      await bench.none();
      await bench.pass(1);
      await bench.take("ping");
      await bench.pass(2_999);
      expect(bench.client.status().kind).toBe("up");
      await bench.pass(1);
      expect(bench.client.status()).toMatchObject({ kind: "waiting", retryInMs: 1_000 });

      await bench.pass(1_000);
      await bench.up();
      const again = await bench.take("sendSessionMessage");
      expect(again.args).toEqual(message);
      server.send({ id: again.id, call: "sendSessionMessage", args: again.args });
      const got = server.receive();
      if ("frame" in got) await bench.send(got.frame);
      expect(await answer).toEqual({ turn: "tu_100", queued: false });
      server.send({ id: 99, call: "listSessionEvents", args: { session: "cs_a" } });
      const { frame } = server.receive() as { frame: { ok: { events: { event: { kind: string } }[] } } };
      expect(frame.ok.events.filter(({ event }) => event.kind === "user")).toHaveLength(1);
    });

    it("hurries a ping that waits already when the app asks for something", async () => {
      start();
      await bench.up();
      await bench.pass(25_000);
      await bench.take("ping");
      const read = failure(bench.client.call("listOrgs"));
      await bench.take("listOrgs");
      await bench.pass(4_999);
      expect(bench.client.status().kind).toBe("up");
      await bench.pass(1);
      expect(bench.client.status().kind).toBe("waiting");
      bench.client.close();
      expect(await read).toBe("notConnected");
    });

    it("keeps a server that takes a minute for a call, and asks it less and less", async () => {
      start();
      await bench.up();
      const read = bench.client.call("getTurn", { session: "cs_a", turn: "tu_1", waitMs: 60_000 });
      const { id } = await bench.take("getTurn");
      expect(await bench.alive(60_000), "after 2, 6, 14, 30 and 55 s").toBe(5);
      await bench.send({ id, ok: { turn: {} } });
      await read;
      expect(bench.connections).toBe(1);
    });

    it("ends a save of 10 s well, and sends it once", async () => {
      start();
      await bench.up();
      const saved = bench.client.call("runSessionGit", { session: "cs_a", action: { kind: "push" }, idempotencyKey: "k" });
      const { id } = await bench.take("runSessionGit");
      expect(await bench.alive(10_000), "after 2 and 6 s").toBe(2);
      await bench.none();
      await bench.send({ id, ok: { branch: "main" } });
      expect(await saved).toMatchObject({ branch: "main" });
      expect(bench.connections).toBe(1);
    });

    it("on a slow line loses one connection at most, and then knows how long a page takes", async () => {
      start();
      await bench.up();
      const read = bench.client.call("listSessionEvents", { session: "cs_a" });
      await bench.take("listSessionEvents");
      await bench.pass(5_000);
      expect(bench.client.status().kind).toBe("waiting");
      await bench.pass(1_000);
      await bench.up();
      // Each page takes 9 s, and the answer to a `ping` can only come after it.
      const page = { ok: { events: [], head: 0 } };
      const slow = async () => {
        const { id } = await bench.take("listSessionEvents");
        await bench.pass(9_000);
        await bench.send({ id, ...page });
        await bench.send(ping((await bench.take("ping")).id));
      };
      await slow();
      await read;
      for (let i = 0; i < 3; i++) {
        const next = bench.client.call("listSessionEvents", { session: "cs_a" });
        await slow();
        await next;
      }
      expect(bench.connections).toBe(2);
    });

    it("gives a large message time to leave", async () => {
      start();
      await bench.up({ limits: { ...LIMITS, frameBytes: 1_000_000 } });
      const upload = bench.client.request("uploadAttachment", { data: "x".repeat(320 * 1024), idempotencyKey: "k" });
      const { id } = await bench.take("uploadAttachment");
      await bench.pass(12_200);
      await bench.none();
      await bench.pass(100);
      await bench.take("ping");
      await bench.send({ id, ok: {} });
      await upload;
      expect(bench.connections).toBe(1);
    });

    it("asks at once when the computer slept, and does not judge by a timer that fires late", async () => {
      start();
      await bench.up();
      await bench.clock.sleepThrough(3_600_000, bench.settle);
      await bench.send(ping((await bench.take("ping")).id));
      expect(bench.client.status().kind).toBe("up");

      // It sleeps while a `ping` waits. The answer is there already, but the timer comes first.
      await bench.pass(25_000);
      await bench.take("ping");
      await bench.clock.sleepThrough(3_600_000, bench.settle);
      expect(bench.client.status().kind).toBe("up");
      await bench.take("ping");
      await bench.pass(1_499);
      expect(bench.client.status().kind).toBe("up");
      await bench.pass(1);
      expect(bench.client.status().kind).toBe("waiting");
    });

    it("does not storm a server that takes every hello and answers nothing", async () => {
      start();
      const read = failure(bench.client.call("sendSessionMessage", { session: "cs_a", text: "Hi", idempotencyKey: "k" }));
      await bench.settle();
      for (let second = 0; second < 300; second++) {
        const { hello } = bench.side.frames[0] ?? {};
        if (hello) await bench.up();
        await bench.pass(1_000);
      }
      expect(await read).toBe("timedOut");
      expect(bench.connections, "in five minutes").toBeLessThan(12);
    });
  });

  it("keeps a server's absurd timings within reason", async () => {
    start();
    await bench.up({ limits: { ...LIMITS, pingIntervalMs: 0, reconnectBaseMs: 0, reconnectMaxMs: 0 } });
    await bench.pass(1_249);
    await bench.none();
    await bench.pass(1);
    await bench.take("ping");
    await bench.end(1012);
    expect(bench.client.status()).toMatchObject({ retryInMs: 100 });
    await bench.pass(100);
    const huge = 2 ** 32 - 1;
    await bench.up({ limits: { ...LIMITS, pingIntervalMs: huge, reconnectBaseMs: huge, reconnectMaxMs: huge } });
    await bench.pass(750_000);
    await bench.take("ping");
    await bench.end(1012);
    expect(bench.client.status()).toMatchObject({ retryInMs: 600_000 });
    await bench.pass(600_000);
    // Not numbers a timing can be: as if absent.
    await bench.up({ limits: { ...LIMITS, pingIntervalMs: -1, reconnectBaseMs: "soon", reconnectMaxMs: null } });
    await bench.pass(25_000);
    await bench.take("ping");
    await bench.end(1012);
    expect(bench.client.status(), "the second wait: 25 s up is too short to start over").toMatchObject({ retryInMs: 2_000 });
  });

  describe("token", () => {
    it("is replaced a minute before it ends, and after the server says it ended", async () => {
      const asked: boolean[] = [];
      start({ tokens: (fresh) => `token-${asked.push(fresh)}` });
      const quiet = { limits: { ...LIMITS, pingIntervalMs: 1_000_000 }, server: GATEWAY };
      expect((await bench.up({ ...quiet, auth: { person: "pe_1", expiresAt: "2026-12-21T07:05:00Z" } })).token).toBe("token-1");
      await bench.pass(239_999);
      await bench.none();
      await bench.pass(1);
      const first = await bench.take("refreshAuth");
      expect(first.args).toEqual({ token: "token-2" });
      await bench.send({ id: first.id, ok: { expiresAt: "2026-12-21T07:10:00Z" } });
      await bench.pass(299_999);
      await bench.none();
      await bench.pass(1);
      expect((await bench.take("refreshAuth")).args).toEqual({ token: "token-3" });

      await bench.end(4001);
      expect(bench.connections, "a new token needs no wait").toBe(2);
      expect((await bench.up(quiet)).token).toBe("token-4");
      expect(asked).toEqual([false, true, true, true]);
    });

    it("gets one fresh try after a refusal, then the client stops until the app says so", async () => {
      const asked: boolean[] = [];
      start({ tokens: (fresh) => `token-${asked.push(fresh)}` });
      const items: WatchItem<SessionPush>[] = [];
      bench.client.watchSession("cs_a", 4, (item) => items.push(item));
      const error = { type: "authentication_error", code: "invalid_token", message: "Not valid." };
      for (let i = 0; i < 2; i++) {
        await bench.settle();
        await bench.send({ error });
        await bench.end(1008);
      }
      expect(asked).toEqual([false, true]);
      expect(bench.client.status()).toEqual({ kind: "stopped", code: 1008, error });
      expect(await failure(bench.client.call("ping"))).toBe("notConnected");
      expect(bench.clock.waiting).toBe(0);
      bench.client.reconnect();
      await bench.up();
      expect(await bench.watched(1), "the subscription was kept").toBe(4);
    });

    it("never shows in an error, a state, a log or a string", async () => {
      const secret = "nxs-secret-token";
      const logs = (["log", "info", "warn", "error", "debug"] as const).map((name) => vi.spyOn(console, name));
      let broken = true;
      start({
        tokens: () => {
          if (broken) throw new Error(`cannot renew ${secret}`);
          return secret;
        },
      });
      const errors: unknown[] = [];
      await bench.settle();
      expect(bench.client.status().kind).toBe("waiting");
      broken = false;
      await bench.pass(1_000);
      await bench.up({ server: GATEWAY, auth: { person: "pe_1", expiresAt: "2026-12-21T07:01:00Z" } });
      const lost = bench.client.request("someday", {}).catch((error: unknown) => errors.push(error));
      const large = bench.client.request("ping", { text: "x".repeat(2_000) }).catch((error: unknown) => errors.push(error));
      await bench.pass(30_000);
      expect(JSON.stringify(bench.side.frames), "the refresh is under way").toContain(secret);
      const shown = () => [bench.client, String(bench.client), JSON.stringify(bench.client), bench.statuses, errors];
      expect(inspect(shown(), { depth: 9, showHidden: true })).not.toContain(secret);
      await bench.end(1011);
      await Promise.all([lost, large]);
      expect(errors).toHaveLength(2);
      expect(inspect(shown(), { depth: 9, showHidden: true })).not.toContain(secret);
      for (const log of logs) {
        expect(log).not.toHaveBeenCalled();
        log.mockRestore();
      }
    });

    it("stays out of the hello when another process holds it", async () => {
      start({ tokens: undefined });
      expect(await bench.up({ server: GATEWAY, auth: { person: "pe_1", expiresAt: "2026-12-21T07:00:10Z" } })).not.toHaveProperty("token");
      await bench.pass(9_000);
      await bench.none();
    });
  });

  describe("calls", () => {
    it("sends a message once, with the same key, when the connection drops before the answer", async () => {
      start();
      const server = new FakeServer();
      server.setup({ sessions: [{ row: { id: "cs_a" } }] });
      const key = Client.newKey();
      const answer = bench.client.call("sendSessionMessage", { session: "cs_a", text: "Hi", idempotencyKey: key });
      const forward = async () => {
        await bench.settle();
        for (const frame of bench.side.frames.splice(0)) {
          if (frame.call) expect((frame.args as JsonObject).idempotencyKey).toBe(key);
          server.send(frame);
        }
      };
      server.connect();
      await forward();
      const hello = server.receive();
      if ("frame" in hello) await bench.send(hello.frame);
      await forward();
      // The server took the message. Its answer is lost.
      await bench.end();
      await bench.pass(1_000);
      server.connect();
      for (let i = 0; i < 2; i++) {
        await forward();
        const got = server.receive();
        if ("frame" in got) await bench.send(got.frame);
      }
      expect(await answer).toEqual({ turn: "tu_100", queued: false });
      server.send({ id: 99, call: "listSessionEvents", args: { session: "cs_a" } });
      expect(server.receive()).toMatchObject({ frame: { ok: { head: 2 } } });
    });

    it("sends again only what is safe, in the order of the app", async () => {
      start();
      await bench.up();
      const sent = ["sendSessionMessage", "deleteSession", "getSession"];
      const calls = [
        bench.client.request("sendSessionMessage", { text: "Hi", idempotencyKey: "k" }),
        bench.client.request("deleteSession", { idempotencyKey: "k2" }),
        bench.client.request("getSession", { session: "cs_a" }),
      ];
      const unsafe = [bench.client.request("answerUiRequest", {}), bench.client.request("someday", {})].map(failure);
      for (const name of [...sent, "answerUiRequest", "someday"]) await bench.take(name);
      await bench.end(1011);
      expect(await Promise.all(unsafe)).toEqual(["lost", "lost"]);
      // It never left, so it is safe whatever it is.
      const offline = bench.client.request("answerUiRequest", {});
      await bench.pass(1_000);
      await bench.up();
      for (const name of [...sent, "answerUiRequest"]) await bench.send({ id: (await bench.take(name)).id, ok: { name } });
      expect(await Promise.all([...calls, offline])).toEqual([...sent, "answerUiRequest"].map((name) => ({ name })));
    });

    it("does not repeat what the server closed for its size", async () => {
      start();
      await bench.up();
      const read = failure(bench.client.call("getSession", { session: "cs_a" }));
      await bench.settle();
      await bench.end(1009);
      expect(await read).toBe("lost");
    });

    it("fails a call that cannot be sent, read or answered", async () => {
      start();
      await bench.up({ limits: { ...LIMITS, pingIntervalMs: 1_000_000 } });
      // 400 characters, 1200 bytes.
      expect(await failure(bench.client.call("getSession", { session: "€".repeat(400) }))).toBe("tooLarge");
      for (const answer of [{ ok: null }, { error: { message: "?" } }] as JsonObject[]) {
        const read = failure(bench.client.call("getSession", { session: "cs_a" }));
        await bench.send({ id: (await bench.take("getSession")).id, ...answer });
        expect(await read).toBe("unreadable");
      }
      let late: string | undefined;
      void failure(bench.client.call("getTurn", { session: "cs_a", turn: "tu_1", waitMs: 2_000 })).then((kind) => (late = kind));
      await bench.pass(31_999);
      expect(late).toBeUndefined();
      await bench.pass(1);
      expect(late, "30 s, and the time the server may hold it").toBe("timedOut");
    });
  });

  describe("subscriptions", () => {
    it("watches again after a gap or lagged, with a growing pause for a server that keeps lagging", async () => {
      start();
      const items: WatchItem<SessionPush>[] = [];
      bench.client.watchSession("cs_a", 0, (item) => items.push(item));
      await bench.up();
      await bench.watched(1);
      await bench.events(1, 1, 3);
      expect(brief(items), "nothing after the gap").toEqual(["after 0", [1]]);
      const unwatch = await bench.take("unwatch");
      expect(unwatch.args).toEqual({ sub: 1 });
      await bench.send({ id: unwatch.id, ok: {} });
      expect(await bench.watched(2)).toBe(1);
      await bench.events(2, 2, 3);
      expect(brief(items)).toEqual(["after 1", [2, 3]]);
      let sub = 2;
      for (const wait of [0, 1_000, 2_000, 4_000]) {
        await bench.send({ event: "lagged", sub, payload: { session: "cs_a", after: 3 } });
        if (wait > 0) {
          await bench.pass(wait - 1);
          await bench.none();
          await bench.pass(1);
        }
        expect(await bench.watched(++sub)).toBe(3);
        expect(brief(items)).toEqual(["lagged", "after 3"]);
      }
    });

    it("does not watch again after subscriptionEnded, also on the next connection", async () => {
      start();
      const items: WatchItem<SessionPush>[] = [];
      bench.client.watchSession("cs_a", 0, (item) => items.push(item));
      await bench.up();
      await bench.watched(1);
      const error = { type: "permission_error", code: "access_revoked", message: "No access." };
      await bench.send({ event: "subscriptionEnded", sub: 1, payload: { error } });
      await bench.events(1, 1);
      expect(brief(items)).toEqual(["after 0", "ended access_revoked"]);
      await bench.end(1012);
      await bench.pass(1_000);
      await bench.up();
      await bench.none();
    });

    it("tries a refused watch again only when that can help", async () => {
      start();
      const items: WatchItem<SessionPush>[] = [];
      bench.client.watchSession("cs_a", 0, (item) => items.push(item));
      await bench.up();
      const busy = { type: "rate_limit_error", code: "rate_limited", message: "Wait.", nexus: { retryAfterMs: 7_000 } };
      await bench.send({ id: (await bench.take("watchSession")).id, error: busy });
      await bench.pass(6_999);
      await bench.none();
      await bench.pass(1);
      const gone = { type: "not_found", code: "session_not_found", message: "No session." };
      await bench.send({ id: (await bench.take("watchSession")).id, error: gone });
      expect(brief(items)).toEqual(["ended session_not_found"]);
    });

    it("watches again by itself once the engine has its sign-in", async () => {
      start();
      const items: WatchItem<SessionPush>[] = [];
      bench.client.watchSession("cs_a", 0, (item) => items.push(item));
      await bench.up();
      const error = { type: "authentication_error", code: "engine_signed_out", message: "No sign-in." };
      for (const wait of [1_000, 1_000, 2_000, 4_000, 4_000]) {
        await bench.send({ id: (await bench.take("watchSession")).id, error });
        await bench.pass(wait - 1);
        await bench.none();
        await bench.pass(1);
      }
      await bench.watched(1);
      expect(brief(items), "the app hears of no refusal").toEqual(["after 0"]);
    });

    it("waits at most ten minutes when the server asks for more", async () => {
      start();
      const error = { type: "server_error", code: "unavailable", message: "Wait.", nexus: { retryAfterMs: 2 ** 32 - 1 } };
      bench.client.watchSession("cs_a", 0, () => {});
      await bench.up({ limits: { ...LIMITS, pingIntervalMs: 1_000_000 } });
      await bench.send({ id: (await bench.take("watchSession")).id, error });
      await bench.pass(600_000);
      await bench.take("watchSession");

      await bench.end(1012);
      await bench.pass(1_000);
      await bench.send({ error });
      await bench.end(1012);
      expect(bench.client.status(), "ten minutes, and its own second wait").toMatchObject({ retryInMs: 602_000 });
    });

    it("ends the subscription that a late answer to a timed-out watch brings", async () => {
      start();
      const items: WatchItem<SessionPush>[] = [];
      bench.client.watchSession("cs_a", 0, (item) => items.push(item));
      await bench.up({ limits: { ...LIMITS, pingIntervalMs: 1_000_000 } });
      const slow = await bench.take("watchSession");
      await bench.alive(30_000);
      const second = await bench.take("watchSession");
      await bench.send({ id: slow.id, ok: { sub: 1, head: 9 } });
      expect((await bench.take("unwatch")).args).toEqual({ sub: 1 });
      await bench.events(1, 1);
      await bench.send({ id: second.id, ok: { sub: 2, head: 9 } });
      await bench.events(2, 1);
      await bench.none();
      expect(brief(items)).toEqual(["after 0", [1]]);
    });

    it("tells the server when the app ends a watch, also before its answer", async () => {
      start();
      const items: WatchItem<SessionPush>[] = [];
      const watch = bench.client.watchSession("cs_a", 0, (item) => items.push(item));
      await bench.up();
      await bench.watched(5);
      watch.end();
      watch.end();
      expect((await bench.take("unwatch")).args).toEqual({ sub: 5 });
      bench.client.watchSession("cs_a", 0, (item) => items.push(item)).end();
      await bench.watched(6);
      expect((await bench.take("unwatch")).args).toEqual({ sub: 6 });
      await bench.events(6, 1);
      await bench.none();
      expect(brief(items)).toEqual(["after 0"]);
    });

    it("lets a listener end its watch or close the client, and survives one that throws", async () => {
      start();
      const seen: string[] = [];
      const watch = bench.client.watchSession("cs_a", 0, ({ kind }) => {
        seen.push(kind);
        watch.end();
      });
      bench.client.watchSessions({}, ({ kind }) => {
        seen.push(kind);
        bench.client.close();
      });
      await bench.up();
      await bench.watched(1);
      await bench.events(1, 1);
      await bench.send({ id: (await bench.take("watchSessions")).id, ok: { sub: 2 } });
      expect(seen).toEqual(["started", "started"]);
      expect(bench.client.status()).toEqual({ kind: "closed" });
    });
  });

  describe("terminals", () => {
    /** Takes the next `watchTerminal` and answers it. Gives the cursor it asked from. */
    const terminal = async (sub: number): Promise<unknown> => {
      const { id, args } = await bench.take("watchTerminal");
      await bench.send({ id, ok: { sub, head: 99 } });
      return args.after;
    };
    const output = (sub: number, at: number, data: string, truncated?: boolean) =>
      bench.send({ event: "terminalOutput", sub, payload: { terminal: "tm_1", at, data, ...(truncated && { truncated }) } });
    /** Watches from `after`. The items read as `start 4`, `4 oSBv` for output at 4, `restarted`, `lagged`, `terminalExit`. */
    const watch = (after: number): string[] => {
      const items: string[] = [];
      start().client.watchTerminal("cs_a", "tm_1", after, (item) => {
        if (item.kind === "started") items.push(`start ${item.after}`);
        else if (item.kind !== "push") items.push(item.kind);
        else items.push(item.push.event === "terminalOutput" ? `${item.push.payload.at} ${item.push.payload.data}` : item.push.event);
      });
      return items;
    };

    it("goes on from the last byte after a drop, a lag and a hole", async () => {
      const items = watch(0);
      await bench.up();
      expect(await terminal(1)).toBe(0);
      // "abc", then the first byte of "á": three, two and one bytes have other paddings.
      await output(1, 0, "YWJj");
      await output(1, 3, "ww==");
      expect(items.splice(0)).toEqual(["start 0", "0 YWJj", "3 ww=="]);

      await bench.end(1012);
      await bench.pass(1_000);
      await bench.up();
      expect(await terminal(2), "from the byte after the last one").toBe(4);
      await output(2, 4, "oSBvaw==");
      expect(items.splice(0)).toEqual(["start 4", "4 oSBvaw=="]);

      await bench.send({ event: "lagged", sub: 2, payload: { session: "cs_a", terminal: "tm_1" } });
      expect(await terminal(3)).toBe(8);
      // A hole that the server does not name: the app never sees what comes after it.
      await output(3, 10, "eA==");
      expect((await bench.take("unwatch")).args).toEqual({ sub: 3 });
      await bench.pass(1_000);
      expect(await terminal(4)).toBe(8);
      // The server says that it no longer keeps bytes 8 and 9.
      await output(4, 10, "eA==", true);
      await output(4, 11, "eQ==");
      expect(items).toEqual(["lagged", "start 8", "start 8", "10 eA==", "11 eQ=="]);
    });

    it("reads one that started over from its first byte, and its exit is the end", async () => {
      const items = watch(50);
      await bench.up();
      const { id, args } = await bench.take("watchTerminal");
      expect(args.after).toBe(50);
      const past = { type: "invalid_request_error", code: "invalid_request", message: "Past the last byte.", param: "after" };
      await bench.send({ id, error: past });
      expect(await terminal(1)).toBe(0);
      await output(1, 0, "YQ==");
      await bench.send({ event: "terminalExit", sub: 1, payload: { terminal: "tm_1", exitCode: 0 } });
      await output(1, 1, "YQ==");
      expect(items).toEqual(["restarted", "start 0", "0 YQ==", "terminalExit"]);

      await bench.end(1012);
      await bench.pass(1_000);
      await bench.up();
      await bench.none();
    });
  });

  it("gives a session's changed files, from the first page again after a drop", async () => {
    const items: unknown[] = [];
    const args = { session: "cs_a", against: { kind: "head" as const } };
    start().client.watchSessionChanges(args, (item) => items.push(item.kind === "push" ? item.push : item.kind));
    const page = { reset: true, more: false, files: [], filesChanged: 0, additions: 0, deletions: 0 };
    for (const sub of [1, 2]) {
      await bench.up();
      const { id, args: sent } = await bench.take("watchSessionChanges");
      expect(sent).toEqual(args);
      await bench.send({ id, ok: { sub } });
      await bench.send({ event: "sessionChanges", sub, payload: page });
      await bench.end(1012);
      await bench.pass(1_000);
    }
    expect(items).toEqual(["started", page, "started", page]);
  });

  it("gives work that holds an update of the engine, of a kind that it does not know too", async () => {
    const items: unknown[] = [];
    start().client.watchEngineUpdate((item) => items.push(item.kind === "push" ? item.push : item.kind));
    await bench.up();
    const { id } = await bench.take("watchEngineUpdate");
    await bench.send({ id, ok: { sub: 1 } });
    const kind: UpdateHoldKind = "someday";
    const all = { waitsFor: [{ kind, title: "Codex", later: true }] };
    await bench.send({ event: "engineUpdateChanged", sub: 1, payload: all });
    expect(items).toEqual(["started", all]);
  });

  describe("screen work", () => {
    const request = (feature: string, id = "rq_1") =>
      ({ event: "uiRequest", payload: { id, session: "cs_a", feature, command: "ask", args: { name: "TOKEN" } } });

    it("is offered in each hello, and each request goes to its feature", async () => {
      const secrets: UiRequest[] = [];
      const browsers: UiRequest[] = [];
      start({ screenWork: { secret: (asked) => secrets.push(asked), browser: (asked) => browsers.push(asked) } });
      expect((await bench.up()).features).toEqual(["secret", "browser"]);
      await bench.send(request("secret"));
      expect(secrets).toEqual([request("secret").payload]);

      await bench.end(1012);
      await bench.pass(1_000);
      expect((await bench.up()).features).toEqual(["secret", "browser"]);
      await bench.send(request("secret"));
      expect(secrets.map(({ id }) => id), "one that still waits comes again").toEqual(["rq_1", "rq_1"]);
      expect(browsers).toEqual([]);
    });

    it("is not offered by an app without it, and a request it cannot take does no harm", async () => {
      start();
      expect((await bench.up()).features).toEqual([]);
      bench.client.close();
      await bench.settle();

      const taken: string[] = [];
      const { client } = start({ screenWork: { secret: ({ id }) => {
        taken.push(id);
        if (id === "rq_2") client.close();
      } } });
      await bench.up();
      for (const feature of ["valueOf", "browser"]) await bench.send(request(feature));
      await bench.send({ event: "uiRequest", payload: { feature: "secret" } });
      await bench.send({ event: "uiRequest", payload: null as unknown as JsonObject });
      await bench.send(request("secret", "rq_1"));
      expect(client.status()).toEqual({ kind: "up" });
      bench.side.send(request("secret", "rq_2"));
      bench.side.send(request("secret", "rq_3"));
      await bench.settle();
      expect(taken, "nothing comes after close").toEqual(["rq_1", "rq_2"]);
    });
  });

  it("closes cleanly: no timer, no item, no waiting call and no new connection", async () => {
    start();
    const items: WatchItem<SessionPush>[] = [];
    bench.client.watchSession("cs_a", 0, (item) => items.push(item));
    await bench.up();
    await bench.watched(1);
    const read = failure(bench.client.call("getSession", { session: "cs_a" }));
    const { side } = bench;
    bench.client.close();
    expect(bench.clock.waiting).toBe(0);
    expect(await read).toBe("notConnected");
    await bench.settle();
    expect(side.closed).toBe(true);
    await bench.events(1, 1);
    side.end(1012);
    await bench.settle();
    bench.client.reconnect();
    bench.client.watchSession("cs_b", 0, (item) => items.push(item));
    expect(await failure(bench.client.call("ping"))).toBe("notConnected");
    await bench.pass(100_000);
    expect(bench.connections).toBe(1);
    expect(brief(items)).toEqual(["after 0"]);
    expect(bench.statuses.map(({ kind }) => kind)).toEqual(["connecting", "up", "closed"]);
  });

  it("closes a connection that opens after the client closed", async () => {
    start();
    // The token is there, and the socket is still opening.
    await Promise.resolve();
    await Promise.resolve();
    bench.client.close();
    await bench.settle();
    for (const side of bench.wire.sides) expect(side.closed).toBe(true);
    expect(bench.wire.sides.flatMap(({ frames }) => frames)).toEqual([]);
  });
});

it("types each operation from protocol.json", () => {
  bench = new Bench(WIRES[0]![1]());
  const { client } = bench;
  expectTypeOf(client.call<"sendSessionMessage">).returns.resolves.toEqualTypeOf<SendSessionMessageAnswer>();
  // @ts-expect-error A change needs its idempotencyKey.
  const missing = () => client.call("sendSessionMessage", { session: "cs_a", text: "Hi" });
  // @ts-expect-error No such operation.
  const unknown = () => client.call("someday");
  expect([missing, unknown]).toHaveLength(2);
});

it("sends a token in clear text to this computer only", () => {
  const open = (url: string) => () => webSocketTransport(url, class {} as unknown as typeof WebSocket);
  for (const url of ["wss://gateway.example/v1/core", "ws://localhost:8787", "ws://127.0.0.1/x", "ws://[::1]:1"]) {
    expect(open(url), url).not.toThrow();
  }
  for (const url of ["ws://gateway.example", "ws://localhost.example", "ws://127.0.0.1@gateway.example", "ws://localhost:80@gateway.example", "http://localhost"]) {
    expect(open(url), url).toThrow("not secure");
  }
});
