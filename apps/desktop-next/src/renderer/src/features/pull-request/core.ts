import type { PullRequestFacts, PullRequestPage } from '@shared/nexus-kit/protocol/types'
import type { MergeAction, Talk } from './details'
import type { Check, MergeMethod, Note, Pull } from './gh'

// A pull request as the core protocol tells of it, in the shape that the views have from `gh`.

const CHECKS: Record<string, Check['state']> = { passed: 'passed', failed: 'failed', skipped: 'skipped' }
const DID: Record<string, string> = { approved: 'approved', changesRequested: 'requested changes', commented: 'commented', dismissed: 'was dismissed' }
const DECISIONS: Record<string, string> = { approved: 'APPROVED', changesRequested: 'CHANGES_REQUESTED', required: 'REVIEW_REQUIRED' }
const ACTIONS: Record<string, MergeAction> = { now: 'merge', automatic: 'auto', queue: 'queue' }
export const HOW: Record<MergeAction, string> = { merge: 'now', auto: 'automatic', queue: 'queue' }
const METHODS: readonly string[] = ['squash', 'merge', 'rebase'] satisfies MergeMethod[]
const isMethod = (method: string | null | undefined): method is MergeMethod => !!method && METHODS.includes(method)

export function pullOf({ pullRequest: facts, head, comments, threads, merge }: PullRequestPage): Pull {
  const methods = merge.methods.filter(isMethod)
  const action = merge.how && methods.length ? ACTIONS[merge.how] : undefined
  // A way to merge that this app does not know is never offered as one that it does.
  const unknown = !!merge.how && !action
  const talk: Talk = {
    offer: {
      head,
      action,
      blocked: unknown ? [...merge.blocked, 'Merge it on GitHub.'] : merge.blocked,
      methods,
      method: isMethod(merge.method) ? merge.method : methods[0],
      automatic: merge.automatic ? { method: isMethod(merge.automatic.method) ? merge.automatic.method : 'merge', by: merge.automatic.by } : undefined,
      queued: merge.queued === true,
      position: merge.position ?? undefined,
    },
    required: facts.checks.filter((check) => check.required).map((check) => check.name),
    threads: threads.map(({ path, line, canResolve, comments: said, ...thread }) => ({
      ...thread,
      path: path ?? undefined,
      line: line ?? undefined,
      canResolve,
      canUnresolve: canResolve,
      comments: said.map(({ at, url, ...one }) => ({ ...one, at: at ?? undefined, url: url ?? undefined })),
    })),
  }
  return { ...factsOf(facts), headOid: head, comments: comments.map(({ author, body, at }) => ({ author, body, at: at ?? undefined, from })), talk }
}

// The protocol does not say whether an author belongs to the repository.
const from: Note['from'] = 'unknown'

/** What the watch tells of one: no commit, no comments, and nothing to merge it with. */
export function factsOf(facts: PullRequestFacts): Pull {
  return {
    number: facts.number,
    title: facts.title,
    url: facts.url,
    state: facts.state as Pull['state'],
    body: '',
    base: facts.base ?? '',
    head: facts.branch ?? '',
    headOid: '',
    conflicts: facts.conflicts === true,
    unknown: facts.conflicts == null,
    decision: DECISIONS[facts.review ?? ''] ?? '',
    checks: facts.checks.map(({ name, state, url }) => ({ name, state: CHECKS[state] ?? 'running', url: url ?? undefined })),
    reviews: facts.reviews.filter(({ state }) => DID[state]).map(({ author, body, at, state }) => ({ author, body, at: at ?? undefined, did: DID[state], from })),
    comments: [],
  }
}
