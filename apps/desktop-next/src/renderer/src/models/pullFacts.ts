import { bySession, kept } from './kept'

// What this device last knew of each pull request of a session: its state, what was wrong, and when the host said so.
// Every read writes here: the engine's watch, `gh`, the session's git and the pull request's page. The newest read wins,
// so the sidebar, the hover card and the top bar show the same state. It keeps no titles and no words.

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

/** `was` with what `told` says, newest first. Undefined: nothing changes. */
export function mergeFacts(was: PullFacts | undefined, told: Readonly<Record<string, Told>>): PullFacts | undefined {
  let next: Record<string, PullFact> | undefined
  for (const [url, { only, ...fact }] of Object.entries(told)) {
    const old = was?.[url]
    // An older read, such as an engine's push that was on its way, never takes back what a newer one said.
    if (old && old.at > fact.at) continue
    // Git can name a pull request from a cache. Only a full read of the host reopens one that was merged or closed.
    if (only === 'state' && old && !isOpen(old.state) && isOpen(fact.state)) continue
    const one: PullFact = only === 'state' ? { ...old, number: fact.number, state: fact.state, at: fact.at } : { ...fact }
    // GitHub works the conflicts out again after each push. Until then the last answer stands.
    if (one.conflicts === undefined && old?.conflicts !== undefined && only !== 'state') one.conflicts = old.conflicts
    if (old && same(old, one)) continue
    next ??= { ...was }
    next[url] = one
  }
  return next
}

export const isOpen = (state: string) => state === 'open' || state === 'draft'

const same =(a: PullFact, b: PullFact) =>
  a.number === b.number && a.state === b.state && !a.failed === !b.failed && !a.changes === !b.changes && a.conflicts === b.conflicts && a.at === b.at

export const usePullFacts = kept<PullFacts>('pull-facts', { session: bySession })

/** Takes in what a read of the host told of a session's pull requests. */
export function notePulls(session: string, told: Readonly<Record<string, Told>>) {
  const next = mergeFacts(usePullFacts.getState()[session], told)
  if (next) usePullFacts.put(session, next)
}
