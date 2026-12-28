import { CoreError } from "@nexus/kit";
import type { Transport } from "@nexus/kit/protocol/client";
import { FakeServer } from "@nexus/kit/protocol/fake-server";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { CoreSession, TRIES } from "./core-session";

const SESSION = "cs_a";
const settle = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

/** A Gateway that holds one session, on connections that bring each frame at once. `open: false`: it refuses each one. */
function gateway(events: Record<string, unknown>[], { open = true, after = 0 } = {}) {
  const server = new FakeServer();
  server.setup({ token: "t", sessions: [{ row: { id: SESSION, kind: "code", state: "running", busy: true }, events }] } as never);
  let deliver = () => {};
  let drop = () => {};
  let opened = 0;
  const transport: Transport = {
    open(app) {
      opened++;
      if (!open) { queueMicrotask(() => app.closed()); return { send() {}, close() {} }; }
      server.connect();
      deliver = () => { for (let got = server.receive(); "frame" in got; got = server.receive()) app.text(JSON.stringify(got.frame)); };
      drop = () => { deliver = () => {}; app.closed(); };
      queueMicrotask(() => app.open());
      return { send: (text) => { server.send(JSON.parse(text)); queueMicrotask(() => deliver()); }, close: () => { deliver = () => {}; } };
    },
  };
  const on = { events: vi.fn(), text: vi.fn(), waiting: vi.fn(), live: vi.fn(), refused: vi.fn() };
  const session = new CoreSession(SESSION, after, { transport, token: "t", version: "1" }, on);
  const emit = async (event: Record<string, unknown>) => { server.emit({ session: SESSION, event } as never); deliver(); await settle(); };
  const delta = async (value: Record<string, unknown>) => { server.emitDelta({ session: SESSION, delta: value } as never); deliver(); await settle(); };
  return { server, on, session, emit, delta, drop: () => drop(), opened: () => opened };
}

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

it("brings only the events after the ones held, as the cloud history gives them", async () => {
  const { on, session, emit } = gateway([{ kind: "user", text: "Fix it" }, { kind: "turnStart", turnId: "tu_1" }], { after: 1 });
  await settle();
  expect(on.live).toHaveBeenLastCalledWith(true);
  await emit({ kind: "text", id: "m_1", text: "Done." });
  const got = on.events.mock.calls.flatMap(([events]) => events as { seq: number; at: number; body: string }[]);
  expect(got.map(({ seq }) => seq)).toEqual([2, 3]);
  expect(JSON.parse(got[1]!.body)).toMatchObject({ kind: "text", id: "m_1", text: "Done." });
  expect(got[1]!.at).toBeGreaterThan(0);
  session.close();
});

it("shows streaming text a paragraph at a time, then leaves it to its event", async () => {
  const { on, session, emit, delta } = gateway([{ kind: "turnStart", turnId: "tu_1" }]);
  await settle();
  await delta({ id: "m_1", text: "First part.\n\nSecond" });
  expect(on.text).toHaveBeenLastCalledWith([{ id: "m_1", text: "First part.\n\n", parent: undefined }]);
  await settle(1_000);
  expect(on.text).toHaveBeenLastCalledWith([{ id: "m_1", text: "First part.\n\nSecond", parent: undefined }]);
  await emit({ kind: "text", id: "m_1", text: "First part.\n\nSecond part." });
  expect(on.text).toHaveBeenLastCalledWith([]);
  session.close();
});

it("goes on after a drop without a gap or a repeat", async () => {
  const { server, on, session, emit, drop } = gateway([{ kind: "user", text: "Fix it" }]);
  await settle();
  drop();
  expect(on.live).toHaveBeenLastCalledWith(false);
  server.emit({ session: SESSION, event: { kind: "notice", text: "meanwhile" } } as never);
  await settle(5_000);
  expect(on.live).toHaveBeenLastCalledWith(true);
  await emit({ kind: "notice", text: "after" });
  expect(on.events.mock.calls.flatMap(([events]) => (events as { seq: number }[]).map(({ seq }) => seq))).toEqual([1, 2, 3]);
  session.close();
});

it("gives up on a Gateway that never opens it, so the screen reads as before", async () => {
  const { on, opened } = gateway([], { open: false });
  await settle(60_000);
  expect(opened()).toBe(TRIES);
  expect(on.refused).toHaveBeenCalledTimes(1);
});

it("sends, and says a refusal in the server's words", async () => {
  const { session } = gateway([{ kind: "user", text: "Fix it" }]);
  await settle();
  const sent = session.send("And the tests", "key-1");
  await settle();
  expect(await sent).toBe(true);
  const wrong = session.answer("rq_gone", "allow", null).catch((error: unknown) => error);
  await settle();
  expect(await wrong).toBeInstanceOf(CoreError);
  expect(await wrong).toMatchObject({ code: "prompt_not_open" });
  session.close();
});

it("shows what waits, and Resume lets the first message go", async () => {
  const { on, session } = gateway([{ kind: "turnStart", turnId: "tu_1" }]);
  await settle();
  void session.send("And the tests", "key-1");
  await settle();
  void session.changeWaiting(on.waiting.mock.lastCall![0][0].turn, { kind: "hold", held: true });
  void session.interrupt();
  await settle();
  const waiting = on.waiting.mock.lastCall![0];
  expect(waiting).toMatchObject([{ text: "And the tests", held: true }]);
  const sent = session.changeWaiting(waiting[0].turn, { kind: "sendNow" });
  await settle();
  expect(await sent).toBe(true);
  expect(on.waiting).toHaveBeenLastCalledWith([]);
  session.close();
});
