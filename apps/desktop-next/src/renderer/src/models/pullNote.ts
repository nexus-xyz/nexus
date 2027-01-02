import { isOpen, type PullFact, type PullFacts, type Told, usePullFacts } from './pullFacts'

// How a read of the host comes into ./pullFacts.ts. Apart from it: the sidebar draws from the facts at once, and this
// is needed only once a read comes.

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

const same = (a: PullFact, b: PullFact) =>
  a.number === b.number && a.state === b.state && !a.failed === !b.failed && !a.changes === !b.changes && a.conflicts === b.conflicts && a.at === b.at

/** Takes in what a read of the host told of a session's pull requests. */
export function notePulls(session: string, told: Readonly<Record<string, Told>>) {
  const next = mergeFacts(usePullFacts.getState()[session], told)
  if (next) usePullFacts.put(session, next)
}
