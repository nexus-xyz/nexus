/**
 * The core protocol's client (docs/protocol): one connection to one server, for the engine or for Gateway. It is the
 * twin of the Rust client (crates/nexus-protocol-client).
 *
 * - It reconnects after a drop, with a wait that doubles, and does what the close code asks for.
 * - After a reconnect it watches each subscription again, a session from its last `seq`.
 * - It sends a call again only when that is safe: a read, or a change with an `idempotencyKey`.
 * - It calls `ping` when the server goes quiet, sooner while a call waits, and reconnects when nothing answers.
 * - It puts a new token on a Gateway connection before the old one ends.
 * - It offers the screen work that the app does for agents, and gives the app each request.
 */
import { newIdempotencyKey } from "../idempotency-key";
import { Calls } from "./client/calls";
import { type Fields, isObject, readFrame } from "./client/frames";
import { Link, type Ping } from "./client/link";
import { type End, Reconnect, Waits } from "./client/reconnect";
import { type Runtime, systemRuntime } from "./client/runtime";
import type { Socket, Transport } from "./client/transport";
import { type PullRequestPush, type SessionPush, type Subject, type TerminalPush, type Watch, Watches, type WatchItem } from "./client/watches";
import {
  type AccountChanged,
  type AgentsChanged,
  type ProjectsChanged,
  type Bytes,
  type ClientHello,
  type ClientInfo,
  type EngineUpdateChanged,
  type ErrorObject,
  type Feature,
  type MachinesChanged,
  type OperationName,
  OPERATIONS,
  type Operations,
  PROTOCOL_VERSION,
  type SchedulesChanged,
  type Seq,
  type ServerHello,
  type SessionChanges,
  type SessionsChanged,
  type SharedMemoryChanged,
  type UiRequest,
  type WatchAgentsArgs,
  type WatchSessionChangesArgs,
  type WatchSessionsArgs,
  type TerminalsChanged,
} from "./types";

export { CallError, type CallErrorKind } from "./client/errors";
export { type Runtime, systemRuntime } from "./client/runtime";
export { messagePortTransport, type PortClosed, type Socket, type SocketEvents, type Transport, webSocketTransport } from "./client/transport";
export type { PullRequestPush, SessionPush, TerminalPush, Watch, WatchItem } from "./client/watches";

/**
 * Where the client gets the token for its hello: a token that never changes, such as the local engine's, or a function.
 * `fresh`: the server refused the last one or it ends soon, so do not answer from a cache. A failure counts as a failed
 * connection: the client waits, then asks again.
 */
export type Tokens = string | ((fresh: boolean) => string | Promise<string>);

/**
 * How long the client waits for what, in milliseconds. The waits for a ping and before a reconnect are not here: the
 * server's hello sets them in its limits.
 */
export interface Timings {
  /** Opening the socket, and the server's hello after it. */
  connectMs: number;
  /** A call's answer. `getTurn` adds its `waitMs`. */
  answerMs: number;
  /** How long before the token ends a Gateway connection gets a new one. */
  refreshBeforeMs: number;
}

const TIMINGS: Timings = { connectMs: 20_000, answerMs: 30_000, refreshBeforeMs: 60_000 };

/**
 * The screen work that the app does for agents: a function for each feature, such as `secret`. The client offers these
 * features in its hello, and gives each request to its feature's function.
 *
 * Answer with `answerUiRequest`, or say no with `answerSessionPrompt` and `deny`. A request that still waits comes again
 * after a reconnect, with the same `id`. Someone else may close it first: then its prompt leaves the session, and an
 * answer gets `prompt_not_open`.
 */
export type ScreenWork = { readonly [Name in Feature]?: (request: UiRequest) => void };

export interface Config {
  /** The app's name and version, for the server's logs and for consent on an engine. */
  client: ClientInfo;
  /** Leave it out when the process behind a `MessagePort` holds the token and adds it to the hello. */
  tokens?: Tokens;
  screenWork?: ScreenWork;
  timings?: Partial<Timings>;
}

export type Status =
  | { kind: "connecting" }
  | { kind: "up" }
  /** The connection dropped or did not open. The client tries again after `retryInMs`. */
  | { kind: "waiting"; code?: number; retryInMs: number }
  /**
   * The server refused the app, or closed the connection as done. Trying again unchanged will not help.
   * `reconnect()` tries once the cause is fixed.
   */
  | { kind: "stopped"; code?: number; error?: ErrorObject }
  /** The app closed the client. */
  | { kind: "closed" };

/** Calls about the connection they go out on. On the next one they mean something else, or nothing. */
const OF_ONE_CONNECTION = new Set<string>([
  "answerUiRequest", "refreshAuth", "unwatch", "watchAccount", "watchAgents", "watchEngineUpdate", "watchMachines", "watchProjects",
  "watchPullRequests", "watchSchedules", "watchSession", "watchSessionChanges", "watchSessions", "watchSharedMemory",
  "watchTerminal", "watchTerminals",
] satisfies OperationName[]);
const READS = new Set<string>(
  OPERATIONS.filter((operation) => !operation.idempotencyKey && !OF_ONE_CONNECTION.has(operation.name)).map(({ name }) => name),
);

/** One try to connect, and the connection that comes of it. */
interface Attempt {
  deadline: number;
  socket?: Socket;
  /** The error that answered the hello. The close code comes after it. */
  refusal?: ErrorObject;
  /** Set once the server took the hello. */
  link?: Link;
}

type Args<Name extends OperationName> =
  Record<never, never> extends Operations[Name]["args"] ? [args?: Operations[Name]["args"]] : [args: Operations[Name]["args"]];

/** The app's handle on one server. It connects at once, and stays connected until `close()`. */
export class Client {
  readonly #config: Config;
  readonly #transport: Transport;
  readonly #runtime: Runtime;
  readonly #timings: Timings;
  readonly #calls = new Calls();
  readonly #watches: Watches;
  readonly #reconnect = new Reconnect();

  #status: Status = { kind: "connecting" };
  #hello?: ServerHello;
  #listeners = new Set<(status: Status) => void>();
  /** Undefined while the client waits, is stopped or is closed. */
  #attempt?: Attempt;
  #retryAt = Infinity;
  /** The last connection counted as dead soon, so give the next one more time. */
  #patient = false;

  /** What the app must hear. It goes out when the client's own state is whole, so a listener can call the client. */
  #notices: (() => void)[] = [];
  #telling = false;
  #timer?: { at: number; cancel(): void };

  constructor(config: Config, transport: Transport, runtime: Runtime = systemRuntime) {
    this.#config = config;
    this.#transport = transport;
    this.#runtime = runtime;
    this.#timings = { ...TIMINGS, ...config.timings };
    this.#watches = new Watches({
      calls: this.#calls,
      now: () => runtime.now(),
      waits: () => new Waits(this.#attempt?.link?.limits),
      answerMs: this.#timings.answerMs,
    });
    this.#do(() => this.#connect());
  }

  /** A new `idempotencyKey`. Keep it with the change it names, and use it again when you send that change again. */
  static newKey(): string {
    return newIdempotencyKey();
  }

  /** Calls an operation. It goes out now, or on the next connection, in order with the others. Fails with `CallError`. */
  call<Name extends OperationName>(name: Name, ...[args]: Args<Name>): Promise<Operations[Name]["answer"]> {
    return this.request(name, args as Fields | undefined) as Promise<Operations[Name]["answer"]>;
  }

  /** Calls an operation by name, with plain JSON. */
  request(call: string, args: Fields = {}): Promise<Fields> {
    return new Promise((resolve, reject) => {
      this.#do(() => {
        const held = typeof args.waitMs === "number" ? args.waitMs : 0;
        // An operation this version does not know may change state.
        const safe = READS.has(call) || typeof args.idempotencyKey === "string";
        this.#calls.ask(call, args, {
          deadline: this.#runtime.now() + this.#timings.answerMs + held,
          keep: safe ? "always" : "unsent",
          reply: (answer) => ("ok" in answer ? resolve(answer.ok) : reject(answer.error)),
        });
        if (this.#idle) this.#calls.fail();
      });
    });
  }

  /**
   * Watches one session from the last `seq` the app has, or 0. Its pushes have no gaps and no repeats, through every
   * reconnect.
   */
  watchSession(session: string, after: Seq, onItem: (item: WatchItem<SessionPush>) => void): Watch {
    return this.#watch<SessionPush>(onItem, (give) => ({ call: "watchSession", session, after, give }));
  }

  /** Watches the session rows. After a reconnect the whole list comes again, with `reset`. */
  watchSessions(filter: WatchSessionsArgs, onItem: (item: WatchItem<SessionsChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchSessions", push: "sessionsChanged", args: { ...filter }, give }));
  }

  /** Watches the person's organizations and projects. */
  watchAccount(onItem: (item: WatchItem<AccountChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchAccount", push: "accountChanged", args: {}, give }));
  }

  /** Watches the projects, archived ones too, and on an engine the clones that become projects. */
  watchProjects(onItem: (item: WatchItem<ProjectsChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchProjects", push: "projectsChanged", args: {}, give }));
  }

  /** Watches the person's cloud machines. Only on a server with the `machines` feature. */
  watchMachines(onItem: (item: WatchItem<MachinesChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchMachines", push: "machinesChanged", args: {}, give }));
  }

  /**
   * Watches the pull requests of every session, and what is new on them. After a reconnect the whole list comes again,
   * with `reset`, and old news does not. Only on a server with the `pullRequestWatch` feature.
   */
  watchPullRequests(onItem: (item: WatchItem<PullRequestPush>) => void): Watch {
    return this.#watch<PullRequestPush>(onItem, (give) => ({ call: "watchPullRequests", args: {}, give }));
  }

  /** Watches the scheduled sessions of the engine's computer. */
  watchSchedules(onItem: (item: WatchItem<SchedulesChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchSchedules", push: "schedulesChanged", args: {}, give }));
  }

  /** Watches the coding agents of a server. Each push brings them all. */
  watchAgents(args: WatchAgentsArgs, onItem: (item: WatchItem<AgentsChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchAgents", push: "agentsChanged", args: { ...args }, give }));
  }

  /**
   * Watches the notes that the person's agents share, and whether shared memory is on. After a reconnect they all come
   * again, with `reset`. Only on an engine with the `sharedMemory` feature.
   */
  watchSharedMemory(onItem: (item: WatchItem<SharedMemoryChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchSharedMemory", push: "sharedMemoryChanged", args: {}, give }));
  }

  /**
   * Watches what an update of the engine waits for. Each push brings all of it. Only on an engine with the
   * `engineUpdate` feature.
   */
  watchEngineUpdate(onItem: (item: WatchItem<EngineUpdateChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchEngineUpdate", push: "engineUpdateChanged", args: {}, give }));
  }

  /** Watches the files a session changed. Each change brings the whole list again, in pages, with `reset` on the first. */
  watchSessionChanges(args: WatchSessionChangesArgs, onItem: (item: WatchItem<SessionChanges>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchSessionChanges", push: "sessionChanges", args: { ...args }, give }));
  }

  /**
   * Watches the list of a session's terminals. After a reconnect the whole list comes again, with `reset`. Only on a
   * server with the `terminalList` feature.
   */
  watchTerminals(session: string, onItem: (item: WatchItem<TerminalsChanged>) => void): Watch {
    return this.#watch(onItem, (give) => ({ call: "watchTerminals", push: "terminalsChanged", args: { session }, give }));
  }

  /**
   * Watches a terminal from the cursor after the last byte the app has, or 0. No byte is lost or comes twice, through
   * every reconnect. Output with `truncated` starts later than that: clear the screen first. No item comes after
   * `terminalExit`.
   */
  watchTerminal(session: string, terminal: string, after: Bytes, onItem: (item: WatchItem<TerminalPush>) => void): Watch {
    return this.#watch<TerminalPush>(onItem, (give) => ({ call: "watchTerminal", session, terminal, after, give }));
  }

  status(): Status {
    return this.#status;
  }

  /** Calls `listener` with the state now, then with each change. The answer stops it. */
  statusChanges(listener: (status: Status) => void): () => void {
    let on = true;
    const tell = (status: Status) => {
      if (on) listener(status);
    };
    this.#do(() => {
      const status = this.#status;
      this.#notices.push(() => tell(status));
      if (status.kind !== "closed") this.#listeners.add(tell);
    });
    return () => {
      on = false;
      this.#listeners.delete(tell);
    };
  }

  /** The server's last hello: its features and limits. Undefined before the first one. */
  hello(): ServerHello | undefined {
    return this.#hello;
  }

  /**
   * Connects now instead of after the wait, or again after `stopped`. Call it when the computer wakes, the network
   * returns, the app comes to the front or the person signs in. A connection that looks up may be dead by then: it gets
   * a `ping` at once, and counts as dropped when nothing comes back in 1.5 seconds.
   */
  reconnect(): void {
    if (this.#status.kind === "closed") return;
    this.#do(() => {
      const link = this.#attempt?.link;
      if (link) {
        const ping = link.check(this.#runtime.now());
        if (ping) this.#ping(link, ping);
        return;
      }
      // It connects already.
      if (this.#attempt) return;
      this.#reconnect.startOver();
      this.#connect();
    });
  }

  /** Closes the connection and ends every subscription. Calls that wait fail with `notConnected`. */
  close(): void {
    if (this.#status.kind === "closed") return;
    this.#do(() => {
      const socket = this.#attempt?.socket;
      this.#attempt = undefined;
      this.#retryAt = Infinity;
      this.#watches.clear();
      this.#calls.fail();
      this.#calls.down(false);
      socket?.close();
      this.#set({ kind: "closed" });
      this.#listeners.clear();
    });
  }

  /** Nothing connects until the app says so. */
  get #idle(): boolean {
    return this.#status.kind === "stopped" || this.#status.kind === "closed";
  }

  #watch<P>(onItem: (item: WatchItem<P>) => void, subject: (give: (item: WatchItem<P>) => void) => Subject): Watch {
    let on = this.#status.kind !== "closed";
    let stop: (() => void) | undefined;
    const give = (item: WatchItem<P>) => {
      this.#notices.push(() => {
        if (on && this.#status.kind !== "closed") onItem(item);
      });
    };
    if (on) this.#do(() => { stop = this.#watches.add(subject(give)); });
    return {
      end: () => {
        if (!on) return;
        on = false;
        this.#do(() => stop?.());
      },
    };
  }

  /** Changes the client's state, then tells the app and sets the timer. */
  #do(work: () => void): void {
    work();
    // A listener called the client: the loop below tells what came of it, in order.
    if (this.#telling) return;
    this.#telling = true;
    for (let notice = this.#notices.shift(); notice; notice = this.#notices.shift()) {
      try {
        notice();
      } catch (error) {
        // The app's error goes to its own handler for uncaught errors, and does not stop the client.
        queueMicrotask(() => {
          throw error;
        });
      }
    }
    this.#telling = false;
    this.#arm();
  }

  #set(status: Status): void {
    this.#status = status;
    for (const tell of this.#listeners) this.#notices.push(() => tell(status));
  }

  #connect(): void {
    const attempt: Attempt = { deadline: this.#runtime.now() + this.#timings.connectMs };
    this.#attempt = attempt;
    this.#retryAt = Infinity;
    this.#set({ kind: "connecting" });
    this.#token(this.#reconnect.freshToken).then(
      (token) => this.#during(attempt, () => this.#open(attempt, token)),
      // The reason stays out of the state and the logs: it can hold the token.
      () => this.#during(attempt, () => this.#dropped({})),
    );
  }

  async #token(fresh: boolean): Promise<string | undefined> {
    // Not in the caller's own turn: the function is the app's, and it may call the client.
    await undefined;
    const { tokens } = this.#config;
    return typeof tokens === "function" ? tokens(fresh) : tokens;
  }

  /** Does `work` if `attempt` is still the connection. */
  #during(attempt: Attempt, work: () => void): void {
    if (this.#attempt === attempt) this.#do(work);
  }

  #open(attempt: Attempt, token: string | undefined): void {
    const { client, screenWork = {} } = this.#config;
    const hello: ClientHello = { protocol: PROTOCOL_VERSION, token, client, features: Object.keys(screenWork) };
    try {
      attempt.socket = this.#transport.open({
        open: () => this.#during(attempt, () => attempt.socket?.send(JSON.stringify({ hello }))),
        text: (text) => this.#during(attempt, () => this.#text(attempt, text)),
        closed: (code) => this.#during(attempt, () => this.#dropped({ code, error: attempt.refusal })),
      });
    } catch {
      this.#dropped({});
    }
  }

  #text(attempt: Attempt, text: string): void {
    const now = this.#runtime.now();
    attempt.link?.heard(now);
    const frame = readFrame(text);
    if (!frame) return this.#dropped({});
    if (!attempt.link) {
      if (frame.kind === "hello") this.#up(attempt, frame.hello, now);
      // The server closes after its error: the close code comes next.
      else if (frame.kind === "error") attempt.refusal = frame.error;
      else this.#dropped({});
      return;
    }
    switch (frame.kind) {
      case "ok":
        return this.#calls.answered(frame.id, { ok: frame.ok });
      case "error":
        // An error about no call: the close that follows says what to do.
        if (frame.id !== undefined) this.#calls.answered(frame.id, { refused: frame.error });
        return;
      case "unreadable":
        return this.#calls.answered(frame.id, { unreadable: true });
      case "push":
        // The one push that belongs to no subscription.
        if (frame.event === "uiRequest") return this.#requested(frame.payload);
        return this.#watches.pushed(frame.event, frame.sub, frame.payload);
    }
  }

  #requested(request: unknown): void {
    if (!isObject(request) || typeof request.id !== "string" || typeof request.feature !== "string") return;
    const { screenWork = {} } = this.#config;
    const work = Object.hasOwn(screenWork, request.feature) ? screenWork[request.feature] : undefined;
    if (!work) return;
    this.#notices.push(() => {
      if (this.#status.kind !== "closed") work(request as unknown as UiRequest);
    });
  }

  #up(attempt: Attempt, hello: ServerHello, now: number): void {
    const link = new Link(hello, now, this.#timings.refreshBeforeMs, this.#patient);
    this.#patient = false;
    if (this.#config.tokens === undefined) link.refreshAt = Infinity;
    attempt.link = link;
    attempt.deadline = Infinity;
    this.#reconnect.accepted(link.limits);
    this.#hello = hello;
    this.#set({ kind: "up" });
    this.#calls.up({
      send: (text) => attempt.socket?.send(text),
      asked: (length, first) => link.sent(this.#runtime.now(), length, first),
      frameBytes: link.limits.frameBytes ?? Infinity,
    });
    this.#watches.up();
  }

  /** The connection ended, or did not open. */
  #dropped(end: End): void {
    const { socket, link } = this.#attempt ?? {};
    this.#attempt = undefined;
    socket?.close();
    if (link) this.#reconnect.wasUp(this.#runtime.now() - link.since);
    this.#calls.down(end.code === 1009);
    this.#watches.down();
    const wait = this.#reconnect.after(end, this.#runtime.jitter());
    if (wait === undefined) {
      this.#calls.fail();
      return this.#set({ kind: "stopped", code: end.code, error: end.error });
    }
    if (wait === 0) return this.#connect();
    this.#retryAt = this.#runtime.now() + wait;
    this.#set({ kind: "waiting", code: end.code, retryInMs: wait });
  }

  #ping(link: Link, ping: Ping): void {
    this.#calls.ask("ping", {}, {
      deadline: ping.deadline,
      ping: true,
      reply: (answer) => {
        // The server is there, whatever it said.
        if ("ok" in answer || answer.error.kind === "refused" || answer.error.kind === "unreadable") link.answered(ping);
      },
    });
  }

  #refresh(attempt: Attempt, link: Link): void {
    link.refreshAt = Infinity;
    this.#token(true).then(
      (token) =>
        this.#during(attempt, () => {
          this.#calls.ask("refreshAuth", { token }, {
            deadline: this.#runtime.now() + this.#timings.answerMs,
            reply: (answer) => {
              if (!("ok" in answer)) return;
              const { expiresAt } = answer.ok;
              if (typeof expiresAt === "string") link.expires(expiresAt, this.#runtime.now());
            },
          });
        }),
      // Without a new token the server closes with 4001 when the old one ends, and the client asks again.
      () => {},
    );
  }

  /** Does what is due. */
  #tick(): void {
    const now = this.#runtime.now();
    if (this.#retryAt <= now) this.#connect();
    this.#calls.timeOut(now);
    const attempt = this.#attempt;
    if (!attempt) return;
    const { link } = attempt;
    const quiet = link?.due(now, this.#calls.waiting);
    if (quiet === "dead") this.#patient = link?.hurried ?? false;
    if (attempt.deadline <= now || quiet === "dead") return this.#dropped({ error: attempt.refusal });
    if (!link) return;
    this.#watches.retry(now);
    if (quiet === "ping") this.#ping(link, link.ping(now, this.#calls.waiting));
    if (link.refreshAt <= now) this.#refresh(attempt, link);
  }

  /** One timer, for the first thing that is due. */
  #arm(): void {
    const { link, deadline = Infinity } = this.#attempt ?? {};
    const at = Math.min(
      this.#retryAt,
      deadline,
      this.#calls.deadline(),
      this.#watches.deadline(),
      link ? Math.min(link.dueAt(this.#calls.waiting), link.refreshAt) : Infinity,
    );
    // A timer that fires early is harmless, and keeps a busy stream from making one timer per frame.
    if (this.#timer && at !== Infinity && this.#timer.at <= at) return;
    this.#timer?.cancel();
    this.#timer = undefined;
    if (at === Infinity) return;
    const cancel = this.#runtime.sleep(Math.max(at - this.#runtime.now(), 0), () => {
      this.#timer = undefined;
      this.#do(() => this.#tick());
    });
    this.#timer = { at, cancel };
  }
}
