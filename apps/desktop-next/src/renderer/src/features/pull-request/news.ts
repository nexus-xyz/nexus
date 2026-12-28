import type { Note, Pull } from './gh'

// What in a pull request is worth telling of: a failed check, a review that asks for changes, a new conflict.

export interface News {
  key: string
  words: string
  /** The failed check's name, or the review: what it is about. */
  check?: string
  review?: Note
}

/** A key is the same from `gh` and from the engine, so nothing is told twice. A check that runs again has another address. */
export function troubles(pull: Pull): News[] {
  if (pull.state === 'merged' || pull.state === 'closed') return []
  return [
    ...pull.checks.filter((check) => check.state === 'failed').map((check) => ({ key: `check:${check.url ?? pull.headOid}:${check.name}`, words: `Check failed: ${check.name}`, check: check.name })),
    ...pull.reviews.filter((review) => review.did === 'requested changes').map((review) => ({ key: `review:${review.author}:${Date.parse(review.at ?? '') || ''}`, words: `${review.author} requested changes`, review })),
    ...(pull.conflicts ? [{ key: 'conflict', words: 'The branch has merge conflicts' }] : []),
  ]
}

/** What `now` has that `before` did not. The first read only sets where things stand. */
export const newsSince = (before: readonly string[] | undefined, now: readonly News[]) => (before ? now.filter((one) => !before.includes(one.key)) : [])
