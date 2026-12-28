/** The clock and the timers the client uses. A test gives its own. */
export interface Runtime {
  /** Milliseconds that only go up. */
  now(): number;
  /** Runs `run` once after `ms`. The answer cancels it. */
  sleep(ms: number, run: () => void): () => void;
  /** From 0 to 1, for the waits. */
  jitter(): number;
}

/** A longer `setTimeout` fires at once. */
const LONGEST_MS = 2 ** 31 - 1;

export const systemRuntime: Runtime = {
  now: () => performance.now(),
  sleep(ms, run) {
    const timer = setTimeout(run, Math.min(Math.ceil(ms), LONGEST_MS));
    return () => clearTimeout(timer);
  },
  jitter: () => Math.random(),
};
