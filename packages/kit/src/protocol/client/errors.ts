// Why a call has no answer the app can use.
import type { ErrorObject } from "../types";

export type CallErrorKind =
  /** The server answered with an error: see `error`. */
  | "refused"
  /** The connection dropped before the answer, and the call was not safe to send again. The server may have done it. */
  | "lost"
  /** No answer in time. The server may have done it. */
  | "timedOut"
  /** Larger than the server's `limits.frameBytes`. It was not sent. */
  | "tooLarge"
  /** The client does not connect now: see the `stopped` and `closed` states. */
  | "notConnected"
  /** The arguments or the answer do not fit the protocol. */
  | "unreadable";

const RETRY_MS = 1_000;

/** `nexus.retryAfterMs`. */
export function retryAfter(error: ErrorObject): number | undefined {
  const ms = error.nexus?.retryAfterMs;
  return typeof ms === "number" && ms >= 0 ? ms : undefined;
}

/** Whether the same request can work later. */
export function passes(error: ErrorObject): boolean {
  return error.type === "rate_limit_error" || error.type === "server_error" || error.code === "host_offline";
}

export class CallError extends Error {
  override readonly name = "CallError";

  constructor(
    readonly kind: CallErrorKind,
    message: string,
    /** The server's error, for `refused`. */
    readonly error?: ErrorObject,
  ) {
    super(message);
  }

  /** The server's error code, such as `prompt_not_open`. */
  get code(): string | undefined {
    return this.error?.code;
  }

  /**
   * How long to wait before the same call goes out again, or `undefined` when it must not.
   * `safe`: a read, or a call that keeps its `idempotencyKey`.
   */
  retryAfterMs(safe: boolean): number | undefined {
    if (this.error) {
      if (!passes(this.error) || (!safe && this.error.type !== "rate_limit_error")) return undefined;
      return retryAfter(this.error) ?? RETRY_MS;
    }
    return safe && (this.kind === "lost" || this.kind === "timedOut") ? 0 : undefined;
  }
}
