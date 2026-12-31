import { isOpen, type PullFact, type PullFacts } from '@/models/pullFacts'

// Where a session's pull requests stand, as one mark: the sidebar row's icon, its words, and the state of each.
// What a read says of each is ./fact.ts.

const WORDS = [['failed', 'a check failed'], ['changes', 'changes requested'], ['conflicts', 'merge conflicts']] as const

/** What is wrong with an open one, in words. Empty: nothing, or it is merged or closed. */
export const troubleOf = (fact: PullFact | undefined) => (fact && isOpen(fact.state) ? WORDS.flatMap(([key, words]) => (fact[key] ? [words] : [])).join(', ') : '')

export interface PullMark {
  /** The state of the one that most needs the person. Empty: no read told it yet. */
  state: string
  /** What is wrong with it, in words. Empty when the person stopped watching. */
  trouble: string
  /** All of them, for a label. */
  words: string
}

// The one that needs the person most comes first: then an open one, a draft, one nobody read yet, and the finished ones.
const RANK: Record<string, number> = { open: 1, draft: 2, '': 3, merged: 4, closed: 5 }
const rankOf = (state: string, trouble: string) => (trouble ? 0 : (RANK[state] ?? 3))

/** The mark of a session's pull requests, by their addresses. `quiet`: the person stopped watching, so no trouble shows. */
export function markOf(urls: readonly string[], facts: PullFacts | undefined, quiet = false): PullMark | undefined {
  if (!urls.length) return undefined
  const each = urls.map((url) => {
    const fact = facts?.[url]
    const state = fact?.state ?? ''
    const trouble = quiet ? '' : troubleOf(fact)
    const number = fact?.number ?? /(\d+)\/?$/.exec(url)?.[1]
    return { state, trouble, rank: rankOf(state, trouble), line: `#${number ?? '?'}${state && ` ${state}`}${trouble && `: ${trouble}`}` }
  })
  const first = each.reduce((best, one) => (one.rank < best.rank ? one : best))
  const count = `${urls.length} pull request${urls.length > 1 ? 's' : ''}`
  return { state: first.state, trouble: first.trouble, words: `${count}: ${each.map((one) => one.line).join(', ')}` }
}
