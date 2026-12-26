// What to do after a connection ends: the close codes and the waits of docs/protocol, "Connections".
import type { ErrorObject, Limits } from "../types";
import { retryAfter } from "./errors";
import { LONGEST_MS, serverTimings } from "./limits";

/** Why a connection ended, or did not open. */
export interface End {
  /** The close code, when the server sent one. */
  code?: number;
  /** The error that refused the hello. */
  error?: ErrorObject;
}

/** How long reconnects may wait, from the limits of a server's hello. */
export class Waits {
  readonly base: number;
  readonly max: number;

  constructor(limits?: Partial<Limits>) {
    const { baseMs, maxMs } = serverTimings(limits);
    this.base = baseMs;
    this.max = maxMs;
  }

  /** The longest wait before try number `tries`, from 0: doubled each time up to the maximum. */
  cap(tries: number): number {
    return Math.min(this.base * 2 ** tries, this.max);
  }
}

/** The waits so far, and whether the next hello needs a new token. */
export class Reconnect {
  freshToken = false;
  #waits = new Waits();
  #tries = 0;
  /** The server already refused a fresh token. */
  #refusedFresh = false;

  /** The server took the hello. */
  accepted(limits?: Partial<Limits>): void {
    this.#waits = new Waits(limits);
    this.freshToken = false;
    this.#refusedFresh = false;
  }

  /** The connection was up for `ms`. Long enough starts the waits over. */
  wasUp(ms: number): void {
    if (ms >= this.#waits.max) this.#tries = 0;
  }

  /** The app asked to try again now. */
  startOver(): void {
    this.#tries = 0;
    this.#refusedFresh = false;
  }

  /**
   * How long to wait after `end`, or `undefined` to stop until the app says so. `jitter`, from 0 to 1, picks the
   * wait between nothing and the cap, so apps spread out after a server restart.
   */
  after(end: End, jitter: number): number | undefined {
    if (end.error) {
      switch (end.error.type) {
        case "authentication_error":
          if (this.#refusedFresh) return undefined;
          this.#refusedFresh = true;
          this.freshToken = true;
          return 0;
        case "rate_limit_error":
        case "server_error":
          // On top of the server's own wait, so the apps it told the same do not come back together.
          return Math.min(retryAfter(end.error) ?? 0, LONGEST_MS) + this.#wait(jitter);
        default:
          return undefined;
      }
    }
    if (end.code === 1000 || end.code === 1008) return undefined;
    if (end.code === 4001) {
      this.freshToken = true;
      const first = this.#tries === 0;
      const wait = this.#wait(jitter);
      return first ? 0 : wait;
    }
    return this.#wait(jitter);
  }

  #wait(jitter: number): number {
    return this.#waits.cap(this.#tries++) * jitter;
  }
}
