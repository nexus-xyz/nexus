/**
 * One session as an app holds it: its stored events, the text that streams, the open prompts, the turns and the
 * messages that wait. It is the twin of the Rust store (crates/nexus-session-store), for apps that cannot run
 * WebAssembly. Both play the same fixtures.
 *
 * Give it each item of `Client.watchSession`. It does no I/O and knows no UI toolkit.
 */
import type { SessionPush, WatchItem } from "./client";
import { Partials, type Partial } from "./store/partials";
import { promptOf } from "./store/prompts";
import { Turns, type TurnSpan } from "./store/turns";
import type { Delta, ErrorObject, OpenPrompt, QueuedMessage, Seq, SessionAction, SessionLive, SessionRequest, SessionRequests, StoredEvent, Turn } from "./types";

export { AccountList, SessionList } from "./store/lists";
export type { Partial } from "./store/partials";
export type { TurnSpan } from "./store/turns";

/** Where the store stands with its subscription. */
export type Phase =
  /** Stored events arrive. What the store shows can be old. */
  | { kind: "catchingUp" }
  /** Up to date: each new event and delta arrives as the engine makes it. */
  | { kind: "live" }
  /** The server ended the subscription. The store is empty. Do not watch again unless the person asks. */
  | { kind: "ended"; error: ErrorObject };

/** What a push did. `watchAgain`: the store cannot go on. The client then watches again from `after` by itself. */
export type Applied = "unchanged" | "changed" | "watchAgain";

export class SessionStore {
  #events: StoredEvent[] = [];
  #partials = new Partials();
  #prompts: readonly OpenPrompt[] = [];
  #turns = new Turns();
  #queue?: readonly QueuedMessage[];
  #requests?: readonly SessionRequest[];
  #actions: readonly SessionAction[] = [];
  #phase: Phase = { kind: "catchingUp" };

  /** The last `seq` before the store's first event. */
  #start: Seq;

  /**
   * An empty store for one session. Watch it from `after`, which is `start`. An app that keeps its older events
   * elsewhere starts after them: the open prompts and the current turn still come whole, and `turns` starts there too.
   */
  constructor(readonly session: string, start: Seq = 0) {
    this.#start = start;
  }

  /**
   * How many of the session's events come before the first one here. An app that searches or counts says that these are
   * missing, or reads them first (`takeEarlier`). 0: the store has them all.
   */
  get start(): Seq {
    return this.#start;
  }

  /** The stored events after `start`, with no gaps. It is the same array after each change. */
  get events(): readonly StoredEvent[] {
    return this.#events;
  }

  /** The last `seq` the store has: where to watch from. */
  get after(): Seq {
    return this.#events.at(-1)?.seq ?? this.#start;
  }

  /** The text that streams now, in the order the items started. */
  get partials(): readonly Partial[] {
    return this.#partials.items;
  }

  /** The prompts that wait on a person, in the order they opened. */
  get prompts(): readonly OpenPrompt[] {
    return this.#prompts;
  }

  /** Every turn the events tell of, in order. */
  get turns(): readonly TurnSpan[] {
    return this.#turns.spans;
  }

  /** The turn that runs now. */
  get currentTurn(): Turn | undefined {
    return this.#turns.current;
  }

  /** The messages that wait for their turn, the next one first. Undefined: the server does not say. */
  get queue(): readonly QueuedMessage[] | undefined {
    return this.#queue;
  }

  /** What the agent asks the person for beside its prompts, the oldest first. Undefined: the server does not say. */
  get requests(): readonly SessionRequest[] | undefined {
    return this.#requests;
  }

  /** What the agent changed in the app that can still be undone, the oldest first. An undo is gone after its `until`. */
  get actions(): readonly SessionAction[] {
    return this.#actions;
  }

  get phase(): Phase {
    return this.#phase;
  }

  /** Takes one item of the session's watch. Answers whether something that a view shows changed. */
  take(item: WatchItem<SessionPush>): boolean {
    switch (item.kind) {
      case "started":
        this.started(item.after);
        return true;
      case "push":
        return this.apply(item.push) !== "unchanged";
      case "restarted":
        this.reset();
        return true;
      case "ended":
        this.end(item.error);
        return true;
    }
  }

  /** The app watches the session again from `after`. What the store shows stays until `sessionLive` replaces it. */
  watchAgain(): void {
    this.#phase = { kind: "catchingUp" };
  }

  /**
   * The server took the watch, and sends the events after `after`. A store with no event then starts there: a watch that
   * asked for the last part learns only now where it is.
   */
  started(after: Seq): void {
    if (this.#events.length === 0) this.#start = after;
    this.watchAgain();
  }

  /**
   * Puts older events before the store's own, as `listSessionEvents` gives them with `before` after `start`. False: they
   * do not end where the store starts, so nothing changed.
   */
  takeEarlier(events: readonly StoredEvent[]): boolean {
    const earlier = events.filter(({ seq }) => seq <= this.#start);
    const start = this.#start - earlier.length;
    if (earlier.length === 0 || start < 0 || earlier.some(({ seq }, at) => seq !== start + at + 1)) return false;
    this.#start = start;
    this.#events.unshift(...earlier);
    // The prompts, the text and the turn under way are the session's now, not what they were then.
    this.#turns.readAgain(this.#events);
    return true;
  }

  /** Drops the copy of the session: the server has fewer events, or the person opened an ended session again. */
  reset(): void {
    this.#start = 0;
    this.#events = [];
    this.#partials = new Partials();
    this.#prompts = [];
    this.#turns = new Turns();
    this.#queue = undefined;
    this.#requests = undefined;
    this.#actions = [];
    this.#phase = { kind: "catchingUp" };
  }

  /** The server ended the subscription. */
  end(error: ErrorObject): void {
    this.reset();
    this.#phase = { kind: "ended", error };
  }

  /** Applies one push of the session's subscription. A push that names another session changes nothing. */
  apply({ event, payload }: SessionPush): Applied {
    if (this.#phase.kind === "ended" || (payload.session ?? this.session) !== this.session) return "unchanged";
    switch (event) {
      case "sessionEvents":
        return this.#store(payload.events);
      case "sessionLive":
        return this.#live(payload);
      case "sessionDelta":
        return this.#delta(payload.delta);
      case "sessionQueue":
        return this.#waits(payload.queue);
      case "sessionRequests":
        return this.#asks(payload);
      case "lagged":
        this.watchAgain();
        return "watchAgain";
    }
  }

  #store(events: readonly StoredEvent[]): Applied {
    let applied: Applied = "unchanged";
    for (const event of events) {
      const next = this.after + 1;
      if (event.seq < next) continue;
      if (event.seq > next) {
        this.watchAgain();
        return "watchAgain";
      }
      this.#read(event);
      this.#events.push(event);
      applied = "changed";
    }
    return applied;
  }

  #live({ partials, prompts, turn, queue, requests, actions }: SessionLive): Applied {
    this.#partials.replace(partials);
    this.#prompts = prompts;
    this.#turns.current = turn ?? undefined;
    this.#queue = queue ?? undefined;
    this.#requests = requests ?? undefined;
    this.#actions = actions ?? [];
    this.#phase = { kind: "live" };
    return "changed";
  }

  #delta(delta: Delta): Applied {
    // Before `sessionLive` a delta has nothing to follow: `partials` will carry its text.
    return this.#phase.kind === "live" && this.#partials.apply(delta) ? "changed" : "unchanged";
  }

  #waits(queue: readonly QueuedMessage[]): Applied {
    if (this.#phase.kind !== "live" || JSON.stringify(queue) === JSON.stringify(this.#queue)) return "unchanged";
    this.#queue = queue;
    return "changed";
  }

  #asks({ requests, actions }: SessionRequests): Applied {
    const same = JSON.stringify([requests, actions]) === JSON.stringify([this.#requests, this.#actions]);
    if (this.#phase.kind !== "live" || same) return "unchanged";
    this.#requests = requests;
    this.#actions = actions;
    return "changed";
  }

  /**
   * What one new event says about the streaming text, the prompts and the turns. It reads only the field that names
   * the item, so an event with something new in it still ends what it ends.
   */
  #read(stored: StoredEvent): void {
    const { event } = stored;
    const { id, requestId, turnId } = event;
    switch (event.kind) {
      case "text":
      case "thinking":
        if (typeof id === "string") this.#partials.finish(id);
        return;
      case "approval":
        // `sessionLive` can list the prompt before its event arrives. Its options are the server's own.
        if (typeof requestId !== "string" || this.#prompts.some((prompt) => prompt.requestId === requestId)) return;
        this.#prompts = [...this.#prompts, promptOf(requestId, event)];
        return;
      case "approvalResolved":
        this.#prompts = this.#prompts.filter((prompt) => prompt.requestId !== requestId);
        return;
      case "turnStart":
        if (typeof turnId !== "string") return;
        this.#turns.start(turnId, stored);
        // Its message is in the events now. `sessionQueue` can say so a moment later.
        this.#queue = this.#queue?.filter(({ turn }) => turn !== turnId);
        return;
      case "turnEnd":
        if (typeof turnId === "string") this.#turns.end(turnId, event, stored);
        this.#partials.endTurn();
    }
  }
}
