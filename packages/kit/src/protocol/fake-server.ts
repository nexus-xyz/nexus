// An in-memory core protocol server with a fake clock and a fake engine, for tests. It is the twin of the Rust fake
// (crates/nexus-protocol-fake): both play every scenario in crates/nexus-protocol/conformance. It keeps no byte
// limit and does not merge waiting deltas: a queue fills by message count only.
import type { Json, JsonObject, Received, Setup, Target } from "./conformance";

const START_MS = Date.UTC(2026, 11, 21, 7, 0, 0);
const HELLO_WITHIN_MS = 10_000;
/** The fake's queue per connection, in messages, when a scenario names none. */
const QUEUE = 1024;
/** The limits the fake applies: the example values, as the Rust fake's `Limits::default()`. */
const LIMITS = {
  frameBytes: 1 << 20,
  pingIntervalMs: 20_000,
  quietTimeoutMs: 45_000,
  reconnectBaseMs: 1_000,
  reconnectMaxMs: 30_000,
  callsPerMinute: 300,
  subscriptions: 200,
  turnWaitMs: 60_000,
  turnTextUnits: 100_000,
};

/** The operations that change state: each needs idempotencyKey. */
const CHANGES_STATE = new Set([
  "sendSessionMessage",
  "changeQueuedMessage",
  "answerSessionPrompt",
  "interruptSession",
  "configureSession",
  "rewindSession",
  "uploadAttachment",
  "createSession",
  "stopSession",
  "updateSession",
  "deleteSession",
  "runAppAction",
  "undoAppAction",
]);

/** The fields each operation the fake offers needs. */
const REQUIRED: Record<string, string[]> = {
  ping: [],
  unwatch: ["sub"],
  listSessions: [],
  getSession: ["session"],
  listSessionEvents: ["session"],
  watchSession: ["session", "after"],
  getTurn: ["session", "turn"],
  sendSessionMessage: ["session", "text"],
  answerSessionPrompt: ["session", "requestId", "decision"],
  configureSession: ["session"],
  updateSession: ["session"],
  deleteSession: ["session"],
};

const ERROR_TYPES: Record<string, string> = {
  protocol_unsupported: "invalid_request_error",
  seq_ahead: "invalid_request_error",
  subscription_limit: "rate_limit_error",
  prompt_not_open: "invalid_request_error",
  name_taken: "invalid_request_error",
  turn_not_found: "not_found",
  invalid_token: "authentication_error",
  unknown_call: "invalid_request_error",
  invalid_request: "invalid_request_error",
  session_not_found: "not_found",
  session_deleted: "not_found",
  idempotency_key_required: "invalid_request_error",
  idempotency_key_reused: "invalid_request_error",
};

/** A time as the wire writes one: RFC 3339 in UTC. */
const TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d*)?Z$/;

/** A session's name: the rule of `crates/nexus-session-types/src/session_name.rs`. */
const NAME = /^(?!t_)[A-Za-z0-9][A-Za-z0-9._-]{0,39}$/;

/** What a session set to continue gets when its plan's usage limit resets. */
const CONTINUE = "Continue where you left off.";

type Answer = { ok: JsonObject } | { error: JsonObject };

class Refusal {
  constructor(
    readonly code: string,
    readonly message: string,
    readonly param?: string,
    readonly nexus?: JsonObject,
  ) {}

  static answer(run: () => JsonObject): Answer {
    try {
      return { ok: run() };
    } catch (error) {
      if (error instanceof Refusal) return { error: error.object() };
      throw error;
    }
  }

  object(): JsonObject {
    const error: JsonObject = { type: ERROR_TYPES[this.code] ?? "server_error", code: this.code, message: this.message };
    if (this.param) error.param = this.param;
    if (this.nexus) error.nexus = this.nexus;
    return error;
  }
}

interface Turn {
  id: string;
  state: "queued" | "running" | "done" | "failed" | "interrupted";
  startedAt?: string;
  endedAt?: string;
  result?: JsonObject;
}

interface Prompt {
  requestId: string;
  kind: "approval";
  summary: string;
  options: JsonObject[];
}

interface Session {
  row: JsonObject;
  events: JsonObject[];
  partials: Map<string, string>;
  prompts: Map<string, Prompt>;
  turns: Map<string, Turn>;
  running?: string;
  queue: string[];
  /** The last text of each turn, for its result. */
  lastText: Map<string, string>;
}

interface Queued {
  frame: JsonObject;
  sub?: number;
  /** The last seq this frame carries, for `lagged`. */
  seq?: number;
}

/** A `getTurn` call that waits for its turn to end, or for its deadline. */
interface Waiting {
  id: number;
  session: string;
  turn: string;
  offset: number;
  deadline: number;
}

interface Watch {
  session: string;
  /** The last seq the app has read on this subscription. */
  read: number;
}

/**
 * Changes where people put a session. A session whose first row has no `listing` stands for an older server's, which
 * ignores this. Undefined takes a field out.
 */
function relist(session: Session, change: { pinned?: boolean; settled?: boolean; snoozedUntil?: string | undefined }): void {
  if (!session.row.listing) return;
  const listing = { ...(session.row.listing as JsonObject), ...change };
  session.row.listing = Object.fromEntries(Object.entries(listing).filter(([, value]) => value !== undefined)) as JsonObject;
}

/** The fake server. One connection at a time. */
export class FakeServer implements Target {
  private clock = 0;
  private token?: string;
  private tokenExpiresMs?: number;
  private queueLimit = QUEUE;
  private sessions = new Map<string, Session>();
  /** Each idempotencyKey's call, its arguments and its first answer. */
  private remembered = new Map<string, { call: string; args: string; answer: Answer }>();
  private turnCounter = 100;
  private connections = 0;

  private helloed = false;
  private openedAt = 0;
  private closing?: number;
  private outbox: Queued[] = [];
  private paused = false;
  private watches = new Map<number, Watch>();
  private nextSub = 1;
  private waits: Waiting[] = [];

  setup(setup: Setup): void {
    this.token = setup.token;
    this.tokenExpiresMs = setup.tokenExpiresMs;
    this.queueLimit = setup.queue ?? QUEUE;
    for (const { row, events = [] } of setup.sessions ?? []) {
      const session: Session = {
        row: { ...row },
        events: [],
        partials: new Map(),
        prompts: new Map(),
        turns: new Map(),
        queue: [],
        lastText: new Map(),
      };
      this.sessions.set(String(row.id), session);
      for (const event of events) this.store(session, event);
    }
  }

  connect(): void {
    this.connections += 1;
    this.helloed = false;
    this.openedAt = this.clock;
    this.closing = undefined;
    this.outbox = [];
    this.paused = false;
    this.watches.clear();
    this.waits = [];
  }

  send(frame: JsonObject): void {
    if (this.closing !== undefined) return;
    if (!this.helloed) {
      this.hello(frame);
      return;
    }
    if (typeof frame.call !== "string" || typeof frame.id !== "number") {
      this.closeWith(1008, { error: new Refusal("invalid_request", "A message after hello is a call.").object() });
      return;
    }
    const id = frame.id;
    const args = (frame.args ?? {}) as JsonObject;
    if (frame.call === "getTurn" && this.waitForTurn(id, args)) return;
    // What the call makes happen after its answer, such as the first pushes of a watch.
    const after: (() => void)[] = [];
    const answer = this.call(frame.call, args, after);
    this.push({ frame: { id, ...answer } });
    for (const effect of after) effect();
  }

  receive(): Received {
    if (this.paused) return { quiet: true };
    const next = this.outbox.shift();
    if (next) {
      if (next.sub !== undefined && next.seq !== undefined) {
        const watch = this.watches.get(next.sub);
        if (watch) watch.read = next.seq;
      }
      return { frame: next.frame };
    }
    if (this.closing !== undefined) return { closed: this.closing };
    return { quiet: true };
  }

  advance(ms: number): void {
    this.clock += ms;
    this.continueAtResets();
    if (this.closing !== undefined) return;
    this.answerWaits((wait) => wait.deadline <= this.clock);
    if (!this.helloed && this.clock - this.openedAt >= HELLO_WITHIN_MS) this.closing = 1008;
    else if (this.helloed && this.tokenExpiresMs !== undefined && this.clock >= this.tokenExpiresMs) this.closing = 4001;
  }

  emit(emit: JsonObject): void {
    const session = this.session(emit.session);
    const stored = this.store(session, emit.event as JsonObject, emit.turn as string | undefined);
    const sessionId = String(emit.session);
    this.fanOut(sessionId, "sessionEvents", { session: sessionId, events: [stored] }, Number(stored.seq));
    const event = emit.event as JsonObject;
    if (event.kind === "turnEnd") {
      this.answerWaits((wait) => wait.session === sessionId && wait.turn === String(event.turnId));
    }
  }

  emitDelta(emit: JsonObject): void {
    const session = this.session(emit.session);
    const delta = emit.delta as JsonObject;
    const id = String(delta.id);
    const text = String(delta.text);
    if (typeof delta.offset === "number") {
      session.partials.set(id, (session.partials.get(id) ?? "").slice(0, delta.offset) + text);
    } else if (text === "") session.partials.delete(id);
    else session.partials.set(id, text);
    this.fanOut(String(emit.session), "sessionDelta", { session: String(emit.session), delta });
  }

  pause(): void {
    this.paused = true;
  }

  resume(): void {
    this.paused = false;
  }

  // The connection.

  private now(): string {
    return new Date(START_MS + this.clock).toISOString();
  }

  private serverHello(): JsonObject {
    const hello: JsonObject = {
      protocol: 2,
      server: { kind: "engine", version: "fake", connection: `co_${this.connections}` },
      features: ["sessions"],
      limits: LIMITS,
      now: this.now(),
    };
    if (this.tokenExpiresMs !== undefined) {
      hello.auth = { person: "pe_fake", expiresAt: new Date(START_MS + this.tokenExpiresMs).toISOString() };
    }
    return hello;
  }

  private hello(frame: JsonObject): void {
    const hello = frame.hello as JsonObject | undefined;
    if (!hello || typeof hello !== "object") {
      this.closeWith(1008, { error: new Refusal("invalid_request", "The first message is a hello.").object() });
    } else if (hello.protocol !== 2) {
      const refusal = new Refusal("protocol_unsupported", "This server speaks protocol 2.", "protocol", {
        hello: this.serverHello(),
      });
      this.closeWith(1008, { error: refusal.object() });
    } else if (this.token !== undefined && hello.token !== this.token) {
      this.closeWith(1008, { error: new Refusal("invalid_token", "The token is not valid.").object() });
    } else {
      this.helloed = true;
      this.push({ frame: { hello: this.serverHello() } });
    }
  }

  private closeWith(code: number, frame: JsonObject): void {
    this.push({ frame });
    this.closing = code;
  }

  private push(item: Queued): void {
    this.outbox.push(item);
  }

  /** Sends a push to each watch of a session. A full queue ends the watch with `lagged`. */
  private fanOut(sessionId: string, event: string, payload: JsonObject, seq?: number): void {
    for (const [sub, watch] of this.watches) {
      if (watch.session !== sessionId) continue;
      if (this.outbox.length >= this.queueLimit) {
        this.outbox = this.outbox.filter((item) => item.sub !== sub);
        this.watches.delete(sub);
        this.push({ frame: { event: "lagged", sub, payload: { session: sessionId, after: watch.read } } });
        continue;
      }
      this.push({ frame: { event, sub, payload }, sub, seq });
    }
  }

  // The operations.

  private call(name: string, args: JsonObject, after: (() => void)[]): Answer {
    const required = REQUIRED[name];
    const changes = CHANGES_STATE.has(name);
    const checked = Refusal.answer(() => {
      if (!required) throw new Refusal("unknown_call", `The fake server does not offer ${name}.`);
      if (changes && typeof args.idempotencyKey !== "string") {
        throw new Refusal("idempotency_key_required", `${name} changes state: send idempotencyKey.`, "idempotencyKey");
      }
      for (const field of required) {
        if (args[field] === undefined) throw new Refusal("invalid_request", `${name} needs ${field}.`, field);
      }
      return {};
    });
    if ("error" in checked) return checked;
    if (!changes) return Refusal.answer(() => this.read(name, args, after));
    const key = String(args.idempotencyKey);
    const { idempotencyKey: _, ...rest } = args;
    const fingerprint = JSON.stringify(rest);
    const seen = this.remembered.get(key);
    if (seen) {
      if (seen.call === name && seen.args === fingerprint) return seen.answer;
      return { error: new Refusal("idempotency_key_reused", "This key went with other arguments.", "idempotencyKey").object() };
    }
    const answer = Refusal.answer(() => this.change(name, args, after));
    this.remembered.set(key, { call: name, args: fingerprint, answer });
    return answer;
  }

  private read(name: string, args: JsonObject, after: (() => void)[]): JsonObject {
    switch (name) {
      case "ping":
        return { now: this.now() };
      case "unwatch":
        this.watches.delete(Number(args.sub));
        return {};
      case "listSessions":
        return { rows: [...this.sessions.values()].map((session) => this.row(session)), next: null };
      case "getSession": {
        const session = this.session(args.session);
        return { row: this.row(session), prompts: [...session.prompts.values()] as unknown as Json[], turn: this.current(session) };
      }
      case "listSessionEvents": {
        const session = this.session(args.session);
        const from = this.after(session, args.after);
        const limit = typeof args.limit === "number" ? args.limit : 100;
        return { events: session.events.filter((event) => Number(event.seq) > from).slice(0, limit), head: session.events.length };
      }
      case "watchSession":
        return this.watch(args, after);
      case "getTurn":
        return this.turnPage(args.session, args.turn, args.offset);
      default:
        throw new Refusal("unknown_call", `The fake server does not offer ${name}.`);
    }
  }

  private change(name: string, args: JsonObject, after: (() => void)[]): JsonObject {
    const session = this.session(args.session);
    const sessionId = String(args.session);
    switch (name) {
      case "sendSessionMessage": {
        const id = `tu_${this.turnCounter++}`;
        session.row.actedAt = this.now();
        delete session.row.limited;
        relist(session, { settled: false });
        if (session.running) {
          session.turns.set(id, { id, state: "queued" });
          session.queue.push(id);
          return { turn: id, queued: true, position: session.queue.length };
        }
        session.turns.set(id, { id, state: "queued" });
        after.push(() => {
          this.emit({ session: sessionId, event: { kind: "user", text: String(args.text) } });
          this.emit({ session: sessionId, turn: id, event: { kind: "turnStart", turnId: id } });
        });
        return { turn: id, queued: false };
      }
      case "answerSessionPrompt": {
        const requestId = String(args.requestId);
        if (!session.prompts.has(requestId)) {
          throw new Refusal("prompt_not_open", `Prompt ${requestId} is not open.`, "requestId");
        }
        session.prompts.delete(requestId);
        const event = { kind: "approvalResolved", requestId, decision: String(args.decision), message: args.message ?? null };
        after.push(() => this.emit({ session: sessionId, event }));
        return {};
      }
      case "configureSession":
        if (typeof args.fast === "boolean") {
          if (session.row.fast !== undefined) session.row.fast = args.fast;
          else if (args.fast) throw new Refusal("invalid_request", "This session cannot have fast mode.", "fast");
        }
        for (const field of ["agent", "model", "effort", "mode"]) {
          if (typeof args[field] === "string") session.row[field] = args[field];
        }
        if (session.row.model === "") session.row.model = null;
        if (session.row.effort === "") delete session.row.effort;
        return { row: this.row(session) };
      case "updateSession": {
        const until = args.snoozedUntil;
        const limited = session.row.limited as JsonObject | undefined;
        if (typeof args.name === "string" && args.name !== "") this.checkName(args.name, sessionId);
        if (args.continueAtReset === true && limited?.resetsAt === undefined) {
          const message = "This session is not waiting for a plan's usage limit to reset.";
          throw new Refusal("invalid_request", message, "continueAtReset");
        }
        if (typeof until === "string" && !TIME.test(until)) {
          throw new Refusal("invalid_request", "snoozedUntil is a time, as RFC 3339 writes it.", "snoozedUntil");
        }
        if (typeof args.title === "string" && args.title.trim() !== "") session.row.title = args.title.trim();
        if (typeof args.archived === "boolean") session.row.archived = args.archived;
        // A row with no name in it stands for an older server's, which ignores this.
        if (typeof args.name === "string" && session.row.name !== undefined) session.row.name = args.name;
        if (typeof args.continueAtReset === "boolean" && limited) {
          session.row.limited = { ...limited, scheduled: args.continueAtReset };
        }
        // It rests now, so it does not go on by itself when the limit resets.
        if (args.archived === true || args.settled === true) delete session.row.limited;
        if (typeof args.pinned === "boolean") relist(session, { pinned: args.pinned });
        if (typeof args.settled === "boolean") relist(session, { settled: args.settled });
        if (typeof until === "string") {
          relist(session, { snoozedUntil: Date.parse(until) > START_MS + this.clock ? until : undefined });
        }
        return { row: this.row(session) };
      }
      case "deleteSession":
        after.push(() => {
          this.sessions.delete(sessionId);
          for (const [sub, watch] of this.watches) {
            if (watch.session !== sessionId) continue;
            this.watches.delete(sub);
            const error = new Refusal("session_deleted", `Session ${sessionId} was deleted.`).object();
            this.push({ frame: { event: "subscriptionEnded", sub, payload: { error } } });
          }
        });
        return {};
      default:
        throw new Refusal("unknown_call", `The fake server does not offer ${name}.`);
    }
  }

  /** Refuses a name that is none, or that a session other than `own` has. */
  private checkName(name: string, own: string): void {
    if (!NAME.test(name)) throw new Refusal("invalid_request", `${name} is not a session name.`, "name");
    for (const [id, { row }] of this.sessions) {
      if (id === own || String(row.name ?? "").toLowerCase() !== name.toLowerCase()) continue;
      throw new Refusal("name_taken", `${name} is another session's name.`, "name");
    }
  }

  /**
   * Continues each session whose plan's usage limit has reset, when it is set to: with the message a person would send.
   * No person did, so `actedAt` stays.
   */
  private continueAtResets(): void {
    for (const [id, session] of this.sessions) {
      const limited = session.row.limited as JsonObject | undefined;
      if (limited?.scheduled !== true || Date.parse(String(limited.resetsAt)) > START_MS + this.clock) continue;
      delete session.row.limited;
      const turn = `tu_${this.turnCounter++}`;
      this.emit({ session: id, event: { kind: "user", text: CONTINUE } });
      this.emit({ session: id, turn, event: { kind: "turnStart", turnId: turn } });
    }
  }

  private watch(args: JsonObject, after: (() => void)[]): JsonObject {
    const sessionId = String(args.session);
    const session = this.session(sessionId);
    const from = this.after(session, args.after);
    if (this.watches.size >= LIMITS.subscriptions) throw new Refusal("subscription_limit", "Too many subscriptions.");
    const sub = this.nextSub++;
    const head = session.events.length;
    after.push(() => {
      this.watches.set(sub, { session: sessionId, read: from });
      const events = session.events.slice(from);
      for (let start = 0; start < events.length; start += 100) {
        const page = events.slice(start, start + 100);
        const frame = { event: "sessionEvents", sub, payload: { session: sessionId, events: page } };
        this.push({ frame, sub, seq: Number(page[page.length - 1]?.seq) });
      }
      const live = {
        session: sessionId,
        head,
        partials: [...session.partials].map(([id, text]) => ({ id, text })),
        prompts: [...session.prompts.values()] as unknown as Json[],
        turn: this.current(session),
      };
      this.push({ frame: { event: "sessionLive", sub, payload: live }, sub });
    });
    return { sub, head };
  }

  /** A turn as `getTurn` answers it, with one page of its result's text from `offset`, in UTF-16 units. */
  private turnPage(sessionId: Json | undefined, turnId: Json | undefined, offset: Json | undefined): JsonObject {
    const turn = this.session(sessionId).turns.get(String(turnId));
    if (!turn) throw new Refusal("turn_not_found", `No turn ${String(turnId)} in this session.`, "turn");
    const answer = { ...turn } as unknown as JsonObject;
    const text = turn.result?.text;
    if (typeof text === "string") {
      const start = Math.min(typeof offset === "number" ? offset : 0, text.length);
      const end = Math.min(start + LIMITS.turnTextUnits, text.length);
      const nextOffset = end < text.length ? end : null;
      answer.result = { ...turn.result, text: text.slice(start, end), textLength: text.length, nextOffset };
    }
    return answer;
  }

  /** Holds a `getTurn` with `waitMs` while its turn is queued or running. False: answer it now. */
  private waitForTurn(id: number, args: JsonObject): boolean {
    const wait = Math.min(typeof args.waitMs === "number" ? args.waitMs : 0, LIMITS.turnWaitMs);
    const state = this.sessions.get(String(args.session))?.turns.get(String(args.turn))?.state;
    if (wait === 0 || (state !== "queued" && state !== "running")) return false;
    const offset = typeof args.offset === "number" ? args.offset : 0;
    this.waits.push({ id, session: String(args.session), turn: String(args.turn), offset, deadline: this.clock + wait });
    return true;
  }

  /** Answers the waiting `getTurn` calls that `done` picks, with the turn as it is now. */
  private answerWaits(done: (wait: Waiting) => boolean): void {
    const ready = this.waits.filter(done);
    this.waits = this.waits.filter((wait) => !done(wait));
    for (const wait of ready) {
      const answer = Refusal.answer(() => this.turnPage(wait.session, wait.turn, wait.offset));
      this.push({ frame: { id: wait.id, ...answer } });
    }
  }

  private after(session: Session, after: Json | undefined): number {
    const from = typeof after === "number" ? after : 0;
    if (from > session.events.length) {
      throw new Refusal("seq_ahead", `after is past the last seq, ${session.events.length}.`, "after");
    }
    return from;
  }

  private session(id: Json | undefined): Session {
    const session = this.sessions.get(String(id));
    if (!session) throw new Refusal("session_not_found", `No session ${String(id)}.`, "session");
    return session;
  }

  private row(session: Session): JsonObject {
    return { ...session.row, busy: session.running !== undefined, openPrompts: session.prompts.size, queued: session.queue.length };
  }

  private current(session: Session): JsonObject | null {
    const turn = session.running ? session.turns.get(session.running) : undefined;
    return turn ? ({ ...turn } as unknown as JsonObject) : null;
  }

  // The engine.

  /** Stores an event with the next seq, and applies it to the session's prompts, turns and partials. */
  private store(session: Session, event: JsonObject, turn?: string): JsonObject {
    const at = this.now();
    const seq = session.events.length + 1;
    const turnId = turn ?? (event.kind === "turnStart" ? String(event.turnId) : session.running);
    const stored: JsonObject = { seq, at, event };
    if (turnId) stored.turn = turnId;
    session.events.push(stored);
    if (event.kind === "turnEnd" || event.kind === "approval") session.row.attentionAt = at;
    switch (event.kind) {
      case "turnStart": {
        const id = String(event.turnId);
        session.turns.set(id, { id, state: "running", startedAt: at });
        session.running = id;
        session.queue = session.queue.filter((queued) => queued !== id);
        delete session.row.background;
        relist(session, { settled: false });
        break;
      }
      case "turnEnd": {
        const id = String(event.turnId);
        const status = String(event.status);
        const state = status === "completed" ? "done" : status === "interrupted" ? "interrupted" : "failed";
        const result: JsonObject = { text: session.lastText.get(id) ?? null };
        if (typeof event.costUsd === "number") result.costUsd = event.costUsd;
        session.turns.set(id, { ...session.turns.get(id), id, state, endedAt: at, result });
        if (session.running === id) session.running = undefined;
        break;
      }
      case "text":
        session.partials.delete(String(event.id));
        if (turnId && (event.parent === null || event.parent === undefined)) {
          session.lastText.set(turnId, String(event.text));
        }
        break;
      case "approval":
        session.prompts.set(String(event.requestId), {
          requestId: String(event.requestId),
          kind: "approval",
          summary: String(event.description ?? event.tool ?? ""),
          options: [
            { decision: "allow", label: "Allow" },
            { decision: "allowSession", label: "Allow for this session" },
            { decision: "deny", label: "Deny" },
          ],
        });
        relist(session, { snoozedUntil: undefined });
        break;
      case "modeChanged":
        session.row.mode = String(event.mode);
        break;
      case "approvalResolved":
        session.prompts.delete(String(event.requestId));
        break;
    }
    return stored;
  }
}
