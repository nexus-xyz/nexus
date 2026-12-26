// Subscriptions: started on each connection, and again when the app falls behind.
import type { Bytes, ErrorObject, Pushes, Seq, StoredEvent } from "../types";
import type { Answer, Calls } from "./calls";
import { passes, retryAfter } from "./errors";
import { LONGEST_MS } from "./limits";
import { type Fields, isObject, readError } from "./frames";
import type { Waits } from "./reconnect";

/** What a subscription gives. `P` is the push's type. */
export type WatchItem<P> =
  /**
   * The server took the watch, the first time or again after a drop. A session goes on after `after`, up to `head` for
   * its stored events. A list starts from its first page. A terminal's numbers are its byte cursors.
   */
  | { kind: "started"; after: Seq; head: Seq }
  | { kind: "push"; push: P }
  /**
   * The server has fewer events than the app (`seq_ahead`), or fewer bytes of a terminal. Drop the copy of the session,
   * or clear the terminal: it starts from 0.
   */
  | { kind: "restarted"; error: ErrorObject }
  /** The last item: the server refused the watch or ended it. Do not watch again unless the person asks. */
  | { kind: "ended"; error: ErrorObject };

type SessionPushName = "sessionEvents" | "sessionLive" | "sessionDelta" | "sessionQueue" | "sessionRequests" | "lagged";

type TerminalPushName = "terminalOutput" | "terminalExit" | "lagged";

type Named<Names extends keyof Pushes> = { [Name in Names]: { event: Name; payload: Pushes[Name] } }[Names];

/** What `watchSession` pushes. The end comes as the `ended` item. */
export type SessionPush = Named<SessionPushName>;

/** What `watchTerminal` pushes. `terminalExit` is the last item. */
export type TerminalPush = Named<TerminalPushName>;

/**
 * What `watchPullRequests` pushes. After a reconnect the whole list comes again in `pullRequestsChanged`, and old news
 * does not.
 */
export type PullRequestPush = Named<"pullRequestsChanged" | "pullRequestNews">;

/** A live subscription. It goes on through reconnects until the app ends it. */
export interface Watch {
  /** Ends it: no item comes after this, and the client tells the server. */
  end(): void;
}

/** What a subscription watches. */
export type Subject =
  | { call: "watchSession"; session: string; after: Seq; give(item: WatchItem<SessionPush>): void }
  | { call: "watchTerminal"; session: string; terminal: string; after: Bytes; give(item: WatchItem<TerminalPush>): void }
  | { call: "watchSessionChanges"; push: "sessionChanges"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchSessions"; push: "sessionsChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchProjects"; push: "projectsChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchMachines"; push: "machinesChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchPullRequests"; args: Fields; give(item: WatchItem<PullRequestPush>): void }
  | { call: "watchTerminals"; push: "terminalsChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchSchedules"; push: "schedulesChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchAccount"; push: "accountChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchAgents"; push: "agentsChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchEngineUpdate"; push: "engineUpdateChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchSharedMemory"; push: "sharedMemoryChanged"; args: Fields; give(item: WatchItem<never>): void };

interface Watched {
  subject: Subject;
  /** The server's number for it on this connection. */
  sub?: number;
  /** Starts in a row that brought nothing new. */
  tries: number;
  retryAt?: number;
}

/** The waits for the engine's sign-in grow no more after this many tries: up to 4 s with the usual limits. */
const SIGN_IN_TRIES = 3;

/** What a push means for its subscription. `new`: it brought something the app did not have. */
interface Then {
  new?: boolean;
  /** Watch again from the last event, or drop it. */
  next?: "watchAgain" | "remove";
  /** The server still sends on the old subscription. */
  unwatch?: boolean;
}

interface Deps {
  calls: Calls;
  now(): number;
  /** The waits between tries of a subscription, as long as those between connections. */
  waits(): Waits;
  answerMs: number;
}

/** The server sent something this client cannot read, or the client could not ask. The codes are the client's own. */
const own = (code: string, message: string): ErrorObject => ({ type: "invalid_request_error", code, message });
const unreadable = () => own("unreadable_push", "The server sent something this app cannot read.");

export class Watches {
  #all = new Set<Watched>();
  #subs = new Map<number, Watched>();
  #up = false;

  constructor(private readonly deps: Deps) {}

  add(subject: Subject): () => void {
    const watched: Watched = { subject, tries: 0 };
    this.#all.add(watched);
    this.#start(watched);
    return () => {
      // With its call still out, the answer brings the number to end: see #answered.
      if (this.#all.delete(watched) && watched.sub !== undefined) this.#unwatch(watched.sub);
    };
  }

  up(): void {
    this.#up = true;
    for (const watched of [...this.#all]) this.#start(watched);
  }

  down(): void {
    this.#up = false;
    this.#subs.clear();
    for (const watched of this.#all) {
      watched.sub = watched.retryAt = undefined;
      watched.tries = 0;
    }
  }

  clear(): void {
    this.down();
    this.#all.clear();
  }

  retry(now: number): void {
    for (const watched of [...this.#all]) {
      if (watched.retryAt !== undefined && watched.retryAt <= now) this.#start(watched);
    }
  }

  deadline(): number {
    let first = Infinity;
    for (const { retryAt } of this.#all) first = Math.min(first, retryAt ?? Infinity);
    return first;
  }

  pushed(event: string, sub: number | undefined, payload: unknown): void {
    const watched = sub === undefined ? undefined : this.#subs.get(sub);
    // Without one, the server sent it before it read our `unwatch`.
    if (sub === undefined || !watched) return;
    const then = push(watched.subject, event, payload);
    if (then.new) watched.tries = 0;
    if (!then.next) return;
    this.#subs.delete(sub);
    if (then.unwatch) this.#unwatch(sub);
    if (then.next === "remove") this.#all.delete(watched);
    else this.#later(watched);
  }

  #start(watched: Watched): void {
    if (!this.#up) return;
    watched.retryAt = undefined;
    const { subject } = watched;
    this.deps.calls.ask(subject.call, argsOf(subject), {
      deadline: this.deps.now() + this.deps.answerMs,
      reply: (answer) => this.#answered(watched, answer),
      // The client watches again after the deadline, so nobody reads the subscription that a late answer brings.
      late: (ok) => this.#drop(ok),
    });
  }

  #answered(watched: Watched, answer: Answer): void {
    if (!this.#all.has(watched)) {
      // The app ended it while the call was out.
      if ("ok" in answer) this.#drop(answer.ok);
      return;
    }
    if ("error" in answer) return this.#failed(watched, answer.error);
    const { sub, head } = answer.ok;
    const { subject } = watched;
    // A session and a terminal go on from a place. A list starts over.
    const place = "after" in subject;
    if (typeof sub !== "number" || (place && typeof head !== "number")) {
      this.#drop(answer.ok);
      return this.#end(watched, unreadable());
    }
    watched.sub = sub;
    this.#subs.set(sub, watched);
    subject.give({ kind: "started", after: place ? subject.after : 0, head: place ? Number(head) : 0 });
  }

  #failed(watched: Watched, error: Extract<Answer, { error: unknown }>["error"]): void {
    if (error.kind === "timedOut") return this.#later(watched);
    // The next connection starts it again.
    if (error.kind === "lost" || error.kind === "notConnected") return;
    const refusal = error.error;
    if (!refusal) return this.#end(watched, error.kind === "tooLarge" ? own("call_too_large", error.message) : unreadable());
    const { subject } = watched;
    if ("after" in subject && subject.after > 0 && isPastTheEnd(subject, refusal)) {
      subject.after = 0;
      subject.give({ kind: "restarted", error: refusal });
      return this.#start(watched);
    }
    if (passes(refusal)) return this.#later(watched, Math.min(retryAfter(refusal) ?? this.deps.waits().base, LONGEST_MS));
    if (refusal.code === "engine_signed_out") {
      // The engine does not know yet whose sessions it shows. It says nothing when it does, so ask often.
      watched.tries = Math.min(watched.tries, SIGN_IN_TRIES);
      return this.#later(watched, this.deps.waits().base);
    }
    this.#end(watched, refusal);
  }

  /** Starts it again: at once the first time, then after waits that grow until something new arrives. */
  #later(watched: Watched, atLeast = 0): void {
    const tries = watched.tries++;
    const grown = tries === 0 && atLeast === 0 ? 0 : this.deps.waits().cap(Math.max(tries - 1, 0));
    const wait = Math.max(grown, atLeast);
    watched.sub = undefined;
    if (wait === 0) this.#start(watched);
    else watched.retryAt = this.deps.now() + wait;
  }

  #end(watched: Watched, error: ErrorObject): void {
    this.#all.delete(watched);
    watched.subject.give({ kind: "ended", error });
  }

  /** Ends the subscription of a `watch…` answer that nobody waits for. */
  #drop(ok: Fields): void {
    if (typeof ok.sub === "number") this.#unwatch(ok.sub);
  }

  #unwatch(sub: number): void {
    this.#subs.delete(sub);
    this.deps.calls.ask("unwatch", { sub }, { deadline: this.deps.now() + this.deps.answerMs, reply: () => {} });
  }
}

function argsOf(subject: Subject): Fields {
  switch (subject.call) {
    case "watchSession":
      return { session: subject.session, after: subject.after };
    case "watchTerminal":
      return { session: subject.session, terminal: subject.terminal, after: subject.after };
    default:
      return subject.args;
  }
}

/** Whether the app asked from a place that the server does not have. */
const isPastTheEnd = ({ call }: Subject, { code, param }: ErrorObject) =>
  call === "watchTerminal" ? param === "after" : code === "seq_ahead";

/** Passes a push on to the app. */
function push(subject: Subject, event: string, payload: unknown): Then {
  if (event === "subscriptionEnded") {
    subject.give({ kind: "ended", error: (isObject(payload) && readError(payload.error)) || unreadable() });
    return { next: "remove" };
  }
  if (subject.call === "watchSession") return sessionPush(subject, event, payload);
  if (subject.call === "watchTerminal") return terminalPush(subject, event, payload);
  if (event === "lagged") return { next: "watchAgain" };
  if (subject.call === "watchPullRequests") {
    if (event !== "pullRequestsChanged" && event !== "pullRequestNews") return {};
    if (!isObject(payload)) return broken(subject);
    subject.give({ kind: "push", push: { event, payload } as unknown as PullRequestPush });
    return { new: payload.more !== true };
  }
  if (event !== subject.push) return {};
  if (!isObject(payload)) return broken(subject);
  subject.give({ kind: "push", push: payload as never });
  // Each watch starts from the first page, so a list that never gets to its last page got nowhere.
  return { new: payload.more !== true };
}

function sessionPush(subject: Extract<Subject, { call: "watchSession" }>, event: string, payload: unknown): Then {
  switch (event) {
    case "sessionEvents": {
      const events = isObject(payload) ? payload.events : undefined;
      if (!isObject(payload) || !Array.isArray(events) || !events.every(isStored)) return broken(subject);
      const next = following(events, subject.after);
      if (next.length > 0) {
        subject.after += next.length;
        const page = { ...(payload as Pushes["sessionEvents"]), events: next };
        subject.give({ kind: "push", push: { event, payload: page } });
      }
      const gap = events.some(({ seq }) => seq > subject.after);
      return gap ? { new: next.length > 0, next: "watchAgain", unwatch: true } : { new: next.length > 0 };
    }
    case "sessionLive":
    case "sessionDelta":
    case "sessionQueue":
    case "sessionRequests":
    case "lagged":
      if (!isObject(payload)) return broken(subject);
      subject.give({ kind: "push", push: { event, payload } as unknown as SessionPush });
      return event === "lagged" ? { next: "watchAgain" } : {};
    default:
      return {};
  }
}

/** Passes output on only when it goes on from `after`, or from a later byte that the server says is its first. */
function terminalPush(subject: Extract<Subject, { call: "watchTerminal" }>, event: string, payload: unknown): Then {
  if (event !== "terminalOutput" && event !== "terminalExit" && event !== "lagged") return {};
  if (!isObject(payload)) return broken(subject);
  if (event === "terminalOutput") {
    const { at, data, truncated } = payload;
    if (typeof at !== "number" || typeof data !== "string") return broken(subject);
    if (at !== subject.after && !(truncated === true && at > subject.after)) return { next: "watchAgain", unwatch: true };
    subject.after = at + bytesIn(data);
  }
  subject.give({ kind: "push", push: { event, payload } as unknown as TerminalPush });
  if (event === "terminalExit") return { new: true, next: "remove" };
  return event === "lagged" ? { next: "watchAgain" } : { new: true };
}

/** How many bytes a base64 text holds. */
const bytesIn = (base64: string) => Math.floor((base64.replace(/=+$/, "").length * 3) / 4);

const isStored = (event: unknown): event is StoredEvent => isObject(event) && typeof event.seq === "number";

/** The events that follow `after` one by one, without those the app has and without those after a gap. */
function following(events: StoredEvent[], after: Seq): StoredEvent[] {
  const next: StoredEvent[] = [];
  for (const event of events) if (event.seq === after + next.length + 1) next.push(event);
  return next;
}

function broken(subject: Subject): Then {
  subject.give({ kind: "ended", error: unreadable() });
  return { next: "remove", unwatch: true };
}
