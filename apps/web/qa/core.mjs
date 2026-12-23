// The core protocol on the fake Gateway's origin: one WebSocket for each tab, in front of the kit's fake server
// (packages/kit/src/protocol/fake-server.ts), which the protocol's own scenarios check. This file adds what a test of an
// app needs: real time, an engine that answers messages word by word, and faults.
import path from "node:path";
import { runnerImport } from "vite";
import { WebSocketServer } from "ws";

const kit = path.resolve(import.meta.dirname, "../../../packages/kit/src/protocol/fake-server.ts");
const { module: { FakeServer } } = await runnerImport(kit);

/** The error type and code Gateway sends where its REST API answers the status. */
const REFUSED = {
  403: ["permission_error", "test_403"],
  404: ["not_found", "test_404"],
  429: ["rate_limit_error", "rate_limited"],
  500: ["server_error", "test_500"],
  503: ["server_error", "test_503"],
  // The session's machine is asleep or gone.
  offline: ["server_error", "host_offline"],
};

/** A chat of the cases, `{ id, title, updatedAt, messages }`, as a stored session. `events` replaces the messages, and
 * `workspace` is its folder. */
function session({ id, title = "", updatedAt = new Date().toISOString(), messages = [], events, row, workspace }, at) {
  const stored = [];
  let turn = 0;
  for (const [i, { role, content }] of messages.entries()) {
    if (role === "user") {
      turn += 1;
      stored.push({ kind: "user", text: content }, { kind: "turnStart", turnId: `tu_${at}_${turn}` });
    } else {
      stored.push({ kind: "text", id: `${id}_m${i}`, text: content, parent: null });
      if (turn) stored.push(ended(`tu_${at}_${turn}`));
    }
  }
  const place = { where: { kind: "cloud", machine: "cm_1" }, org: "acme", project: null, agent: "nexus", model: null, parent: null };
  return { row: { id, kind: "chat", title, state: "running", ...place, archived: false, createdAt: updatedAt, updatedAt, ...row }, events: events ?? stored, workspace };
}

const ended = (turnId, status = "completed", error = null) => ({ kind: "turnEnd", turnId, status, costUsd: null, durationMs: 0, error });

export class Core {
  /** `gateway` holds the cases' chats, the way answers stream and the tokens that ended. */
  constructor(gateway) {
    this.gateway = gateway;
    /** Each call an app made: `{ call, args, at }`. */
    this.calls = [];
    this.faults = [];
    /** False: a Gateway from before the core protocol. */
    this.on = true;
    this.fake = new FakeServer();
    this.sockets = new WebSocketServer({ noServer: true });
    this.tabs = new Set();
  }

  /** The chats of the case, once: what the case changes after a tab connects does not reach the server. */
  seed() {
    if (this.seeded) return;
    this.seeded = true;
    // A session on someone's computer. The web never shows one.
    const local = { id: "cs_local", title: "On my laptop", row: { where: { kind: "local", machine: "laptop" } } };
    this.fake.setup({ sessions: [...this.gateway.chats, local].map(session), projects: this.gateway.projects, start: this.gateway.start });
    // The fake's clock starts on a fixed day. It goes on with the real one from here.
    this.engine = this.fake.open();
    const { hello } = this.ask({ hello: { protocol: 2, token: "engine" } });
    this.fake.advance(Date.now() - Date.parse(hello.now));
    this.clock = Date.now();
    this.fake.onTurn = (id, turn) => setTimeout(() => this.answer(id, turn).catch((error) => console.error("fake engine:", error)));
    this.timer = setInterval(() => { this.tick(); this.flush(); }, 500);
  }

  /** A call the engine makes for itself, on its own connection. */
  ask(frame) {
    return this.fake.as(this.engine, () => { this.fake.send(frame); return this.fake.receive().frame; });
  }

  tick() {
    const now = Date.now();
    this.fake.advance(now - this.clock);
    this.clock = now;
  }

  /** The texts people sent, in order. A call sent again with its key counts once. */
  get sent() {
    const sent = this.calls.filter(({ call }) => call === "sendSessionMessage");
    return [...new Map(sent.map(({ args }) => [args.idempotencyKey, args.text])).values()];
  }

  close() {
    clearInterval(this.timer);
    this.closed = true;
    for (const { socket } of this.tabs) socket.terminate();
  }

  /** Refuses the next `times` calls of `call`, as Gateway does where REST answers `status` (`REFUSED`). No status: only slower. */
  fail(call, status, { times = Infinity, retryAfterMs, delayMs = 0 } = {}) {
    this.faults.push({ call, status, times, retryAfterMs, delayMs });
  }

  /** A new chat of the REST call, which the protocol does not have. */
  add(chat) {
    this.seed();
    this.fake.add(session(chat, chat.id));
    this.flush();
  }

  upgrade(req, socket, head) {
    this.seed();
    this.sockets.handleUpgrade(req, socket, head, (ws) => {
      this.tick();
      const tab = { socket: ws, app: this.fake.open() };
      this.tabs.add(tab);
      ws.on("message", (text) => {
        const frame = JSON.parse(text);
        const fault = this.fault(frame);
        if (fault?.delayMs) setTimeout(() => this.receive(tab, frame, fault), fault.delayMs);
        else this.receive(tab, frame, fault);
      });
      ws.on("close", () => { this.tabs.delete(tab); this.fake.close(tab.app); });
    });
  }

  fault(frame) {
    const fault = this.faults.find((one) => one.times > 0 && one.call === frame.call);
    if (fault) fault.times -= 1;
    return fault;
  }

  receive(tab, frame, fault) {
    if (tab.socket.readyState !== tab.socket.OPEN) return;
    this.tick();
    if (frame.hello) {
      tab.token = frame.hello.token;
      if (this.gateway.expired.has(tab.token) || this.gateway.withdrawn.has(tab.token) || !tab.token) {
        tab.socket.send(JSON.stringify({ error: { type: "authentication_error", code: "invalid_token", message: "This sign-in has expired" } }));
        return tab.socket.close(1008);
      }
    }
    if (frame.call && this.gateway.withdrawn.has(tab.token)) {
      return tab.socket.send(JSON.stringify({ id: frame.id, error: { type: "authentication_error", code: "invalid_token", message: "The token does not sign a person in. Get a new one." } }));
    }
    if (frame.call) this.calls.push({ call: frame.call, args: frame.args ?? {}, at: Date.now() });
    if (fault?.status) {
      const [type, code] = REFUSED[fault.status];
      const nexus = fault.retryAfterMs ? { nexus: { retryAfterMs: fault.retryAfterMs } } : {};
      return tab.socket.send(JSON.stringify({ id: frame.id, error: { type, code, message: `made to fail with ${fault.status}`, ...nexus } }));
    }
    if (frame.call === "rewindSession" || frame.call === "stopSession") {
      tab.socket.send(JSON.stringify({ id: frame.id, ok: {} }));
      return this.steer(frame);
    }
    // The protocol's fake has no models to tell.
    const { models, agents = models.length ? [{ agent: "nexus", name: "Nexus", models }] : [] } = this.gateway;
    if (frame.call === "listModels" && agents.length) {
      return tab.socket.send(JSON.stringify({ id: frame.id, ok: { agents } }));
    }
    this.fake.as(tab.app, () => this.fake.send(frame));
    this.flush();
  }

  /** What a machine does for the two calls the fake server does not offer. */
  steer({ call, args }) {
    if (call === "rewindSession") this.fake.emit({ session: args.session, event: { kind: "rewind", before: args.to, cursor: null } });
    else {
      this.fake.sessions.get(args.session).row.state = "stopped";
      this.fake.sendChanges();
    }
    this.flush();
  }

  /** Sends each tab what the fake has for it. */
  flush() {
    for (const tab of this.tabs) {
      if (this.gateway.expired.has(tab.token)) { tab.socket.close(4001); continue; }
      if (this.gateway.withdrawn.has(tab.token)) continue;
      for (;;) {
        const next = this.fake.as(tab.app, () => this.fake.receive());
        if (next.frame) tab.socket.send(JSON.stringify(next.frame));
        else { if (next.closed) tab.socket.close(next.closed); break; }
      }
    }
  }

  /** Breaks every connection without a goodbye, as a network does. */
  drop() {
    for (const { socket } of this.tabs) socket.terminate();
  }

  /** One answer, as `gateway.stream` says. The engine goes on, whoever still listens. */
  async answer(id, turn) {
    const { words, gapMs, end, at } = this.gateway.stream;
    const answer = `a_${turn}`;
    let said = "";
    const emit = (event) => { this.tick(); this.fake.emit({ session: id, turn, event }); this.flush(); };
    // The words that come in one moment go out as one delta: a real engine sends about 30 a second.
    let waiting = "";
    const send = () => {
      if (waiting) this.fake.emitDelta({ session: id, delta: { id: answer, text: waiting, offset: said.length - waiting.length } });
      waiting = "";
      this.flush();
    };
    for (const [i, word] of words.entries()) {
      if (i === at && end !== "finish") {
        send();
        if (end === "stall") return;
        if (end === "drop") { this.drop(); await sleep(300); }
        if (end === "unknown") emit({ kind: "hologram", beam: 3 });
        if (end === "machine") emit({ kind: "error", text: 'API Error: 502 {"type":"error","message":"upstream"}', detail: "exit 1" });
        if (end === "error" || end === "early") {
          emit({ kind: "text", id: answer, text: said, parent: null });
          return emit(ended(turn, "error", end === "error" ? "The model stopped answering" : null));
        }
      }
      said += `${word} `;
      waiting += `${word} `;
      if (gapMs || i % 200 === 199) { send(); await sleep(gapMs); }
      // Stopped by the person, or the case is over.
      if (this.closed || this.fake.running(id) !== turn) return;
    }
    send();
    emit({ kind: "text", id: answer, text: said, parent: null });
    // Gateway names a new chat after its first message.
    const { row } = this.ask({ id: 1, call: "getSession", args: { session: id } }).ok;
    if (!row.title) this.ask({ id: 1, call: "updateSession", args: { session: id, title: this.sent[0].slice(0, 40), idempotencyKey: turn } });
    emit(ended(turn));
  }
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
