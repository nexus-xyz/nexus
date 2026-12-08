import { afterEach, describe, expect, it, vi } from "vitest";
import { openCloudRelay, relayApprove, relaySend, relayStop, relayTaskOutput, relayTaskStop, relayThreadEvents, RelayError, type RelaySocket } from "./cloud-relay";
import { createCoreClient } from "./core-client";

/** A socket the test drives: what the client sent, and the host's side as calls. */
class FakeSocket implements RelaySocket {
  readyState = 0;
  sent: unknown[] = [];
  closed = false;
  onopen: ((event: never) => void) | null = null;
  onerror: ((event: never) => void) | null = null;
  onclose: ((event: never) => void) | null = null;
  onmessage: ((event: never) => void) | null = null;
  send(data: string) { this.sent.push(JSON.parse(data)); }
  close() { this.closed = true; this.readyState = 3; }
  open() { this.readyState = 1; this.onopen?.(undefined as never); }
  receive(value: unknown) { this.onmessage?.({ data: JSON.stringify(value) } as never); }
  drop() { this.readyState = 3; this.onclose?.(undefined as never); }
}

afterEach(() => vi.useRealTimers());

async function greeted(socket = new FakeSocket(), onClose?: () => void) {
  const opening = openCloudRelay(socket, { onClose });
  socket.open();
  socket.receive({ hello: { version: "0.40.0", protocol: 1, machine: "cm-host" } });
  return { relay: await opening, socket };
}

describe("a cloud machine's stream", () => {
  it("says hello with the protocol and an empty token, then calls by id and reads each answer", async () => {
    const { relay, socket } = await greeted();
    expect(socket.sent[0]).toEqual({ hello: { token: "", protocol: 1 } });

    const sending = relaySend(relay, "t_1", "Ship it", true);
    const approving = relayApprove(relay, "t_1", { requestId: "r_1", decision: "allow", message: null, answers: null });
    const stopping = relayStop(relay, "t_1");
    expect(socket.sent.slice(1)).toEqual([
      { id: 1, call: "wb_send", args: { threadId: "t_1", text: "Ship it", images: [], files: [], queued: true } },
      { id: 2, call: "wb_approve", args: { threadId: "t_1", requestId: "r_1", decision: "allow", message: null, answers: null } },
      { id: 3, call: "wb_interrupt", args: { threadId: "t_1" } },
    ]);
    // Answers come in the order they finish, and a pushed event between them changes nothing.
    socket.receive({ event: "wb:event", payload: { seq: 9 } });
    socket.receive({ id: 2, ok: null });
    socket.receive({ id: 3, error: "Nothing to stop." });
    socket.receive({ id: 1, ok: { seq: 10 } });
    await expect(approving).resolves.toBeNull();
    await expect(stopping).rejects.toThrow("Nothing to stop.");
    await expect(sending).resolves.toEqual({ seq: 10 });
  });

  it("passes the host's refusal of the hello on, and closes", async () => {
    const socket = new FakeSocket();
    const opening = openCloudRelay(socket);
    socket.open();
    socket.receive({ error: "This Nexus host speaks protocol 2, not 1: update it." });
    await expect(opening).rejects.toMatchObject({ kind: "host", message: "This Nexus host speaks protocol 2, not 1: update it." });
    expect(socket.closed).toBe(true);
  });

  it("reads incremental thread events, reads task output and stops one task", async () => {
    const { relay, socket } = await greeted();
    const task = { threadId: "t_1", taskId: "b1" };
    const events = relayThreadEvents(relay, { threadId: "t_1", afterSeq: 4 });
    const output = relayTaskOutput(relay, task);
    const stop = relayTaskStop(relay, task);
    expect(socket.sent.slice(1)).toEqual([
      { id: 1, call: "wb_thread_events", args: { threadId: "t_1", afterSeq: 4 } },
      { id: 2, call: "wb_task_output", args: task },
      { id: 3, call: "wb_task_stop", args: task },
    ]);
    const log = [{ threadId: "t_1", seq: 5, at: 1200, event: { kind: "backgroundTasks", tasks: [] } }];
    socket.receive({ id: 1, ok: log });
    socket.receive({ id: 2, ok: { output: "ready\n", totalBytes: 8700, truncated: true } });
    socket.receive({ id: 3, ok: null });
    await expect(events).resolves.toEqual(log);
    await expect(output).resolves.toEqual({ output: "ready\n", totalBytes: 8700, truncated: true });
    await expect(stop).resolves.toBeNull();
  });

  it("rejects missing output fields and passes on a task stop refusal", async () => {
    const { relay, socket } = await greeted();
    const task = { threadId: "t_1", taskId: "b1" };
    const output = relayTaskOutput(relay, task);
    const stop = relayTaskStop(relay, task);
    socket.receive({ id: 1, ok: { output: "ready" } });
    socket.receive({ id: 2, error: "That task is not running." });
    await expect(output).rejects.toThrow("The host sent invalid task output.");
    await expect(stop).rejects.toThrow("That task is not running.");
  });

  it("refuses when the stream closes before the hello: an asleep machine's host is not there", async () => {
    const socket = new FakeSocket();
    const opening = openCloudRelay(socket);
    socket.drop();
    await expect(opening).rejects.toBeInstanceOf(RelayError);
  });

  it("ends the calls in flight when the stream drops, and says so once", async () => {
    const onClose = vi.fn();
    const { relay, socket } = await greeted(new FakeSocket(), onClose);
    const sending = relaySend(relay, "t_1", "hi");
    socket.drop();
    await expect(sending).rejects.toMatchObject({ kind: "closed" });
    expect(relay.open()).toBe(false);
    await expect(relayStop(relay, "t_1")).rejects.toMatchObject({ kind: "closed" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("gives up on a call the host never answers, and ends the stream so the next call opens a new one", async () => {
    vi.useFakeTimers();
    const socket = new FakeSocket();
    const onClose = vi.fn();
    const opening = openCloudRelay(socket, { callMs: 1000, onClose });
    socket.open();
    socket.receive({ hello: {} });
    const relay = await opening;
    const stopping = relayStop(relay, "t_1");
    vi.advanceTimersByTime(500);
    const sending = relaySend(relay, "t_1", "hi");
    vi.advanceTimersByTime(500);
    await expect(stopping).rejects.toMatchObject({ kind: "timeout" });
    // A half-open stream gets no close from the network: the timeout ends it here, and the other call with it.
    await expect(sending).rejects.toMatchObject({ kind: "closed" });
    expect(relay.open()).toBe(false);
    expect(socket.closed).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(1);
    // A late close from the socket is not heard twice.
    socket.drop();
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("the core client's cloud machine calls", () => {
  it("addresses the machine's stream with this client's sign-in, as a WebSocket", () => {
    const core = createCoreClient({ baseUrl: "https://gw.test/", apiKey: "nx_token", client: "mobile/1" });
    const opened = core.cloudMachineConnect("cm 1", (url, headers) => ({ url, headers }));
    expect(opened).toEqual({ url: "wss://gw.test/v1/cloud/machines/cm%201/connect", headers: { authorization: "Bearer nx_token", "x-nexus-client": "mobile/1" } });
    expect(createCoreClient({ baseUrl: "http://localhost:4640" }).cloudMachineConnect("cm_1", (url) => url)).toBe("ws://localhost:4640/v1/cloud/machines/cm_1/connect");
    expect(() => createCoreClient({ baseUrl: "" }).cloudMachineConnect("cm_1", (url) => url)).toThrow();
  });

  it("lists machines, reads one, reads its history's threads and wakes it", async () => {
    const calls: { url: string; method: string; key: string | null }[] = [];
    const core = createCoreClient({
      baseUrl: "https://gw.test",
      fetch: async (input, init) => {
        const headers = new Headers(init?.headers);
        calls.push({ url: String(input), method: init?.method ?? "GET", key: headers.get("idempotency-key") });
        return new Response(JSON.stringify({ machines: [], threads: [], enabled: true, machineId: "cm_1", id: "cm_1" }), { headers: { "content-type": "application/json" } });
      },
    });
    await core.cloudMachines();
    await core.cloudMachine("cm_1");
    await core.cloudHistoryThreads("cm_1");
    await core.wakeCloudMachine("cm_1", "wake-1");
    expect(calls).toEqual([
      { url: "https://gw.test/v1/cloud/machines", method: "GET", key: null },
      { url: "https://gw.test/v1/cloud/machines/cm_1", method: "GET", key: null },
      { url: "https://gw.test/v1/cloud/machines/cm_1/history", method: "GET", key: null },
      { url: "https://gw.test/v1/cloud/machines/cm_1/wake", method: "POST", key: "wake-1" },
    ]);
  });
});
