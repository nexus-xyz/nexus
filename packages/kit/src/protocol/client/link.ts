// The open connection's own timers: when to ping, when it counts as dead, and when to get a new token.
import type { Limits, ServerHello } from "../types";
import { serverTimings } from "./limits";

/** The app says that the computer woke or the network changed: how long the server then has for a sign of life. */
const CHECK_MS = 1_500;
/** A call waits and nothing comes: when to ask for a sign of life. Doubled each time the server gives one. */
const PATIENCE_MS = 2_000;
/** How long it has for that one. On the internet one lost packet can hold a good connection for a second or more. */
const ANSWER_MS = 3_000;
/** A larger frame takes time to leave. Until it left, at this slow rate, nothing can answer. */
const LARGE = 16 * 1024;
const LEAVES_PER_MS = 32;
/** A timer this late means that the computer or the page stood still, and what came meanwhile is not read yet. */
const LATE_MS = 1_000;

/** A `ping` that waits for its answer. */
export interface Ping {
  sent: number;
  deadline: number;
  /** Since when the client is in a hurry: a call waits, or the app asked. Then anything that comes answers it. */
  hurry?: number;
}

/**
 * A quiet connection is no dead one: an agent thinks, a large page is on its way. So the client asks, and counts only
 * an answer that does not come. It asks soon when a call waits, and else after the server's own ping is overdue.
 *
 * On a slow line a large frame can take longer than the wait for an answer. That costs one reconnect: the next
 * connection is `patient` until a call was answered, and each one learns how long its line needs.
 */
export class Link {
  readonly limits: Partial<Limits>;
  /** When to get a new token. */
  refreshAt = Infinity;
  /** When the last frame came. */
  #heard: number;
  /** When the first of the calls that wait went out. */
  #asked: number;
  /** When the large frames that went out have left. */
  #left: number;
  #patience = PATIENCE_MS;
  /** The longest that a `ping` in a hurry waited and something still came. */
  #slowest = 0;
  #ping?: Ping;
  readonly #pingMs: number;
  readonly #clock: number;

  constructor(
    hello: ServerHello,
    readonly since: number,
    private readonly refreshBeforeMs: number,
    /** A hurry ended the last connection, maybe for nothing. */
    private patient = false,
  ) {
    this.limits = hello.limits ?? {};
    this.#pingMs = serverTimings(this.limits).pingMs;
    this.#heard = this.#asked = this.#left = since;
    this.#clock = Date.parse(hello.now) - since;
    // Only Gateway takes `refreshAuth`.
    if (hello.server?.kind === "gateway") this.expires(hello.auth?.expiresAt, since);
  }

  heard(now: number): void {
    this.#heard = now;
    if (this.#ping?.hurry === undefined) return;
    this.#slowest = Math.max(this.#slowest, now - this.#ping.hurry);
    this.patient = false;
    this.#ping = undefined;
  }

  /** A call goes out. `first`: no other one waits. */
  sent(now: number, bytes: number, first: boolean): void {
    if (first) {
      // The calls before it have their answers.
      if (this.#heard > this.since) this.patient = false;
      this.#asked = now;
    }
    this.#patience = PATIENCE_MS;
    if (bytes >= LARGE) this.#left = Math.max(this.#left, now) + bytes / LEAVES_PER_MS;
    if (this.#ping && this.#ping.hurry === undefined) this.#hurry(this.#ping, Math.max(now, this.#left) + PATIENCE_MS, ANSWER_MS);
  }

  /** When `due` has something to say. `waiting`: a call waits for its answer. */
  dueAt(waiting: boolean): number {
    if (this.#ping) return this.#ping.deadline;
    const overdue = this.#heard + this.#pingMs * 1.25;
    return waiting ? Math.min(overdue, Math.max(this.#heard, this.#asked, this.#left) + this.#patience) : overdue;
  }

  /** What a quiet connection needs. No answer to a `ping` and nothing else since: it is dead. */
  due(now: number, waiting: boolean): "ping" | "dead" | undefined {
    const late = now - this.dueAt(waiting);
    if (late < 0) return undefined;
    return this.#ping && this.#heard <= this.#ping.sent && late < LATE_MS ? "dead" : "ping";
  }

  /** A `ping` goes out now. */
  ping(now: number, waiting: boolean): Ping {
    const stoodStill = now - this.dueAt(waiting) >= LATE_MS;
    this.#ping = { sent: now, deadline: now + this.#pingMs };
    if (waiting) this.#patience *= 2;
    if (waiting) this.#hurry(this.#ping, now, ANSWER_MS);
    else if (stoodStill) this.#hurry(this.#ping, now, CHECK_MS);
    return this.#ping;
  }

  answered(ping: Ping): void {
    if (this.#ping === ping) this.#ping = undefined;
  }

  /** The app thinks the connection may be dead: find out soon. Gives the `ping` to send, if none waits already. */
  check(now: number): Ping | undefined {
    const ping = this.#ping ? undefined : this.ping(now, false);
    if (this.#ping) this.#hurry(this.#ping, now, CHECK_MS);
    return ping;
  }

  /** Whether the connection counts as dead because of a hurry. */
  get hurried(): boolean {
    return this.#ping?.hurry !== undefined;
  }

  #hurry(ping: Ping, from: number, ms: number): void {
    const wait = this.patient ? this.#pingMs : Math.min(Math.max(ms, 2 * this.#slowest), this.#pingMs);
    ping.hurry ??= from;
    ping.deadline = Math.min(ping.deadline, from + wait);
  }

  /** The token ends at `at`, on the server's clock. Refresh it before, or halfway for a short-lived one. */
  expires(at: string | null | undefined, now: number): void {
    const left = Date.parse(at ?? "") - this.#clock - now;
    this.refreshAt = left > 0 ? now + Math.max(left - this.refreshBeforeMs, left / 2) : Infinity;
  }
}
