// The open connection's own timers: when to ping, when it counts as dead, and when to get a new token.
import type { Limits, ServerHello } from "../types";
import { serverTimings } from "./limits";

/** How long the server has to answer when the app asks whether the connection still works. */
const CHECK_MS = 5_000;

/** A `ping` that waits for its answer. */
export interface Ping {
  sent: number;
  deadline: number;
}

export class Link {
  readonly limits: Partial<Limits>;
  /** When to get a new token. */
  refreshAt = Infinity;
  /** When the last frame came. */
  #heard: number;
  #ping?: Ping;
  readonly #pingMs: number;
  readonly #clock: number;

  constructor(
    hello: ServerHello,
    readonly since: number,
    private readonly refreshBeforeMs: number,
  ) {
    this.limits = hello.limits ?? {};
    this.#pingMs = serverTimings(this.limits).pingMs;
    this.#heard = since;
    this.#clock = Date.parse(hello.now) - since;
    // Only Gateway takes `refreshAuth`.
    if (hello.server?.kind === "gateway") this.expires(hello.auth?.expiresAt, since);
  }

  heard(now: number): void {
    this.#heard = now;
  }

  /** When `tick` has something to do: a quarter past the server's own ping, or when our `ping`'s time is up. */
  get dueAt(): number {
    return this.#ping ? this.#ping.deadline : this.#heard + this.#pingMs * 1.25;
  }

  /**
   * What a quiet connection needs. No answer to a `ping` and nothing else since: it is dead. A server that sends a
   * long backlog answers late, but it is there, so it gets another `ping`.
   */
  due(now: number): "ping" | "dead" | undefined {
    if (this.dueAt > now) return undefined;
    return this.#ping && this.#heard <= this.#ping.sent ? "dead" : "ping";
  }

  /** A `ping` goes out now. */
  ping(now: number): Ping {
    this.#ping = { sent: now, deadline: now + this.#pingMs };
    return this.#ping;
  }

  answered(ping: Ping): void {
    if (this.#ping === ping) this.#ping = undefined;
  }

  /** The app thinks the connection may be dead: find out soon. Gives the `ping` to send, if none waits already. */
  check(now: number): Ping | undefined {
    const ping = this.#ping ? undefined : this.ping(now);
    if (this.#ping) this.#ping.deadline = Math.min(this.#ping.deadline, now + CHECK_MS);
    return ping;
  }

  /** The token ends at `at`, on the server's clock. Refresh it before, or halfway for a short-lived one. */
  expires(at: string | null | undefined, now: number): void {
    const left = Date.parse(at ?? "") - this.#clock - now;
    this.refreshAt = left > 0 ? now + Math.max(left - this.refreshBeforeMs, left / 2) : Infinity;
  }
}
