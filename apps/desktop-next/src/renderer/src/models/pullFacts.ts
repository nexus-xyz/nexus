import { bySession, kept } from './kept'

// What this device last knew of each pull request of a session: its state, what was wrong, and when the host said so.
// Every read writes here: the engine's watch, `gh`, the session's git and the pull request's page. The newest read wins,
// so the sidebar, the hover card and the top bar show the same state. It keeps no titles and no words.
// The reads write through ./pullNote.ts, which the page loads when one comes.

export interface PullFact {
  number: number
  /** `open`, `draft`, `merged` or `closed`, as the host says. */
  state: string
  /** A check failed. */
  failed?: boolean
  /** A reviewer asked for changes. */
  changes?: boolean
  /** Conflicts with its base branch. Absent: the host still works it out. */
  conflicts?: boolean
  /** When the host was read, in ms. */
  at: number
}
/** By the pull request's address. */
export type PullFacts = Readonly<Record<string, PullFact>>

/** A read that told only the state, such as the session's git: what was wrong stays from the read before. */
export type Told = PullFact & { only?: 'state' }

export const isOpen = (state: string) => state === 'open' || state === 'draft'

export const usePullFacts = kept<PullFacts>('pull-facts', { session: bySession })
