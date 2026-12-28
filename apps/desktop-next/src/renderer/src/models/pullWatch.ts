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

const WORDS: Record<string, string> = { check: 'a check failed', review: 'changes requested', conflict: 'merge conflicts' }
/** What was wrong with the session's pull requests at the last read, in words. Empty: nothing, or nobody read them yet. */
export function troubleOf(watch: Watch | undefined): string {
  const kinds = new Set(Object.values(watch?.off ? {} : (watch?.seen ?? {})).flatMap((keys) => keys.map((key) => key.split(':')[0]!)))
  return Object.keys(WORDS).flatMap((kind) => (kinds.has(kind) ? [WORDS[kind]!] : [])).join(', ')
}
