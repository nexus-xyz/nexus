// The open connection's own timers: when to ping, when it counts as dead, and when to get a new token.
import type { Limits, ServerHello } from "../types";

/** A token with less time left than this is not refreshed: the server's close with 4001 brings the next one. */
const SHORTEST_REFRESH_MS = 1_000;

export class Link {
  readonly limits: Partial<Limits>;
  /** When to get a new token. */
  refreshAt = Infinity;
  /** When the last frame came. */
  #heard: number;
  /** When the server must have said something, after a ping. */
  #deadAt = Infinity;
  #probed = false;
  readonly #clock: number;

  constructor(
    hello: ServerHello,
    readonly since: number,
    private readonly timings: { pongMs: number; probeMs: number; refreshBeforeMs: number },
  ) {
    this.limits = hello.limits ?? {};
    this.#heard = since;
    this.#clock = Date.parse(hello.now) - since;
    // Only Gateway takes `refreshAuth`.
    if (hello.server?.kind === "gateway") this.expires(hello.auth?.expiresAt, since);
  }

  /** The app asked whether the connection still works, and it did not. */
  get probed(): boolean {
    return this.#probed;
  }

  heard(now: number): void {
    this.#heard = now;
    this.#deadAt = Infinity;
    this.#probed = false;
  }

  /** When to call `ping`: a quarter past the server's own ping interval. Not while one waits. */
  get pingAt(): number {
    if (this.#deadAt !== Infinity) return Infinity;
    // A server that says 0 does not get a ping without end.
    return this.#heard + Math.max(this.limits.pingIntervalMs ?? 20_000, 1_000) * 1.25;
  }

  get deadAt(): number {
    return this.#deadAt;
  }

  /** A `ping` went out. Any frame answers it: a slow link that still brings frames is not dead. */
  pinged(now: number, probe: boolean): void {
    this.#probed ||= probe;
    this.#deadAt = Math.min(this.#deadAt, now + (probe ? this.timings.probeMs : this.timings.pongMs));
  }

  /** The token ends at `at`, on the server's clock. Refresh it before, or halfway for a short-lived one. */
  expires(at: string | null | undefined, now: number): void {
    const left = Date.parse(at ?? "") - this.#clock - now;
    const wait = Math.max(left - this.timings.refreshBeforeMs, left / 2);
    this.refreshAt = wait >= SHORTEST_REFRESH_MS ? now + wait : Infinity;
  }
}
