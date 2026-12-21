// What to do after a connection ends: the close codes and the waits of docs/protocol, "Connections".
import type { ErrorObject, Limits } from "../types";
import { retryAfter } from "./errors";

/** Why a connection ended, or did not open. */
export interface End {
  /** The close code, when the server sent one. */
  code?: number;
  /** The error that refused the hello. */
  error?: ErrorObject;
}

/** Each wait gets up to this much of itself on top, so apps spread out after a server restart. */
const JITTER = 0.25;
/** A connection that stays up this long starts the waits over. */
const RESET_AFTER_MS = 60_000;

/** How long reconnects wait: `base`, doubled each time up to `max`. */
export class Waits {
  readonly base: number;
  readonly max: number;

  /** Before the first hello there are no limits: 1 s, up to 30 s. */
  constructor(limits?: Partial<Limits>) {
    // A server that says 0 does not make its apps reconnect without a pause.
    this.base = Math.max(limits?.reconnectBaseMs ?? 1_000, 100);
    this.max = Math.max(limits?.reconnectMaxMs ?? 30_000, this.base);
  }

  /** The wait before try number `tries`, from 0, without its jitter. */
  after(tries: number): number {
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

  wasUp(ms: number): void {
    if (ms >= RESET_AFTER_MS) this.#tries = 0;
  }

  /** The app asked to try again now. */
  startOver(): void {
    this.#tries = 0;
    this.#refusedFresh = false;
  }

  /** How long to wait after `end`, or `undefined` to stop until the app says so. `random` is from 0 to 1. */
  after(end: End, random: number): number | undefined {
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
          return (retryAfter(end.error) ?? 0) + this.#wait(random);
        default:
          return undefined;
      }
    }
    if (end.code === 1000 || end.code === 1008) return undefined;
    if (end.code === 4001) {
      this.freshToken = true;
      const first = this.#tries === 0;
      const wait = this.#wait(random);
      return first ? 0 : wait;
    }
    return this.#wait(random);
  }

  #wait(random: number): number {
    return this.#waits.after(this.#tries++) * (1 + JITTER * random);
  }
}
