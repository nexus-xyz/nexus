import { bySession, kept } from './kept'

// What this device keeps of the watch on a session's pull requests (features/pull-request/watch.ts reads them).

export interface Watch {
  /** The person said "Stop watching". */
  off?: boolean
  /** Each new failure goes to the agent by itself. */
  send?: boolean
  /** What was wrong at the last read, by pull request number. */
  seen?: Record<string, string[]>
}
export const useWatches = kept<Watch>('pull', { session: bySession })
export const setWatch = (session: string, change: Watch) => useWatches.put(session, { ...useWatches.getState()[session], ...change })
