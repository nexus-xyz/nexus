// The timings a server states in its hello, made safe to use.
import type { Limits } from "../types";

export interface ServerTimings {
  /** How often the server pings, which is also how long the answer to our `ping` may take. */
  pingMs: number;
  /** The first reconnect waits a random time up to this. The cap doubles for each later one. */
  baseMs: number;
  /** The last cap. A connection that stays up this long starts the waits over. */
  maxMs: number;
}

/** No server timing counts for more: a wrong value must not keep an app offline, or on a dead connection, for days. */
export const LONGEST_MS = 600_000;

const clamp = (value: unknown, fallback: number, least: number) =>
  Math.min(Math.max(typeof value === "number" && value >= 0 ? value : fallback, least), LONGEST_MS);

/** Without a hello, or without a field in it, these are the spec's example values. */
export function serverTimings(limits?: Partial<Limits>): ServerTimings {
  // A server that says 0 does not get reconnects or pings without a pause.
  const baseMs = clamp(limits?.reconnectBaseMs, 1_000, 100);
  return { pingMs: clamp(limits?.pingIntervalMs, 20_000, 1_000), baseMs, maxMs: clamp(limits?.reconnectMaxMs, 30_000, baseMs) };
}
