import type { PullFact } from '@/models/pullFacts'
import type { Pull } from './gh'
import { troubles } from './news'

// Apart from ./mark.ts, which the sidebar loads at once: only the reads of the host (./read.ts, ./watch.ts) need this.

/** What a full read of the host says of one pull request. */
export function factOf(pull: Pull, at: number): PullFact {
  const kinds = new Set(troubles(pull).map(({ key }) => key.split(':')[0]))
  return { number: pull.number, state: pull.state, failed: kinds.has('check'), changes: kinds.has('review'), conflicts: pull.unknown ? undefined : pull.conflicts, at }
}
