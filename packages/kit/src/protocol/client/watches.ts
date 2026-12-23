// Subscriptions: started on each connection, and again when the app falls behind.
import type { ErrorObject, Pushes, Seq, StoredEvent } from "../types";
import type { Answer, Calls } from "./calls";
import { passes, retryAfter } from "./errors";
import { LONGEST_MS } from "./limits";
import { type Fields, isObject, readError } from "./frames";
import type { Waits } from "./reconnect";

/** What a subscription gives. `P` is the push's type. */
export type WatchItem<P> =
  /**
   * The server took the watch, the first time or again after a drop. A session goes on after `after`, up to `head` for
   * its stored events. A list starts from its first page.
   */
  | { kind: "started"; after: Seq; head: Seq }
  | { kind: "push"; push: P }
  /** The server has fewer events than the app (`seq_ahead`). Drop the copy of the session: it starts from 0. */
  | { kind: "restarted"; error: ErrorObject }
  /** The last item: the server refused the watch or ended it. Do not watch again unless the person asks. */
  | { kind: "ended"; error: ErrorObject };

type SessionPushName = "sessionEvents" | "sessionLive" | "sessionDelta" | "sessionQueue" | "lagged";

/** What `watchSession` pushes. The end comes as the `ended` item. */
export type SessionPush = { [Name in SessionPushName]: { event: Name; payload: Pushes[Name] } }[SessionPushName];

/** A live subscription. It goes on through reconnects until the app ends it. */
export interface Watch {
  /** Ends it: no item comes after this, and the client tells the server. */
  end(): void;
}

/** What a subscription watches. */
export type Subject =
  | { call: "watchSession"; session: string; after: Seq; give(item: WatchItem<SessionPush>): void }
  | { call: "watchSessions"; push: "sessionsChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchProjects"; push: "projectsChanged"; args: Fields; give(item: WatchItem<never>): void }
  | { call: "watchAccount"; push: "accountChanged"; args: Fields; give(item: WatchItem<never>): void };

interface Watched {
  subject: Subject;
  /** The server's number for it on this connection. */
  sub?: number;
  /** Starts in a row that brought nothing new. */
  tries: number;
  retryAt?: number;
}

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
    const args = subject.call === "watchSession" ? { session: subject.session, after: subject.after } : subject.args;
    this.deps.calls.ask(subject.call, args, {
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
    const session = subject.call === "watchSession";
    if (typeof sub !== "number" || (session && typeof head !== "number")) {
      this.#drop(answer.ok);
      return this.#end(watched, unreadable());
    }
    watched.sub = sub;
    this.#subs.set(sub, watched);
    subject.give({ kind: "started", after: session ? subject.after : 0, head: session ? Number(head) : 0 });
  }

  #failed(watched: Watched, error: Extract<Answer, { error: unknown }>["error"]): void {
    if (error.kind === "timedOut") return this.#later(watched);
    // The next connection starts it again.
    if (error.kind === "lost" || error.kind === "notConnected") return;
    const refusal = error.error;
    if (!refusal) return this.#end(watched, error.kind === "tooLarge" ? own("call_too_large", error.message) : unreadable());
    const { subject } = watched;
    if (refusal.code === "seq_ahead" && subject.call === "watchSession" && subject.after > 0) {
      subject.after = 0;
      subject.give({ kind: "restarted", error: refusal });
      return this.#start(watched);
    }
    if (passes(refusal)) return this.#later(watched, Math.min(retryAfter(refusal) ?? this.deps.waits().base, LONGEST_MS));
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

/** Passes a push on to the app. */
function push(subject: Subject, event: string, payload: unknown): Then {
  if (event === "subscriptionEnded") {
    subject.give({ kind: "ended", error: (isObject(payload) && readError(payload.error)) || unreadable() });
    return { next: "remove" };
  }
  if (subject.call === "watchSession") return sessionPush(subject, event, payload);
  if (event === "lagged") return { next: "watchAgain" };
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
    case "lagged":
      if (!isObject(payload)) return broken(subject);
      subject.give({ kind: "push", push: { event, payload } as unknown as SessionPush });
      return event === "lagged" ? { next: "watchAgain" } : {};
    default:
      return {};
  }
}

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
