// What the pull request page needs beyond `gh pr view`: which methods the repository allows, auto-merge, the merge
// queue, the required checks and the review comments. The desktop app asks GitHub's GraphQL the same (nexus-pull-requests
// pull_page.rs).

import type { MergeMethod, Pull } from './gh'

export interface ThreadComment {
  id: string
  author: string
  body: string
  at?: string
  url?: string
}
export interface Thread {
  id: string
  path?: string
  line?: number
  resolved: boolean
  outdated: boolean
  canReply: boolean
  canResolve: boolean
  canUnresolve: boolean
  comments: ThreadComment[]
}
export interface Details {
  head: string
  mergeState: string
  methods: MergeMethod[]
  defaultMethod?: MergeMethod
  autoAllowed: boolean
  autoMerge?: { method: MergeMethod; by: string }
  queue: boolean
  inQueue: boolean
  position?: number
  required: string[]
  threads: Thread[]
}

const QUERY =
  'query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed autoMergeAllowed viewerDefaultMergeMethod pullRequest(number:$number){headRefOid mergeStateStatus isMergeQueueEnabled isInMergeQueue mergeQueueEntry{position} autoMergeRequest{mergeMethod enabledBy{login}} commits(last:1){nodes{commit{statusCheckRollup{contexts(first:100){nodes{__typename ... on CheckRun{name isRequired(pullRequestNumber:$number)} ... on StatusContext{context isRequired(pullRequestNumber:$number)}}}}}}} reviewThreads(first:100){nodes{id isResolved isOutdated path line originalLine viewerCanReply viewerCanResolve viewerCanUnresolve comments(first:50){nodes{id author{login} body createdAt url}}}}}}}'
const MUTATIONS = {
  reply: 'mutation($thread:ID!,$body:String!){addPullRequestReviewThreadReply(input:{pullRequestReviewThreadId:$thread,body:$body}){comment{id}}}',
  resolve: 'mutation($thread:ID!){resolveReviewThread(input:{threadId:$thread}){thread{isResolved}}}',
  reopen: 'mutation($thread:ID!){unresolveReviewThread(input:{threadId:$thread}){thread{isResolved}}}',
}

const GH = 'GH_PAGER=cat NO_COLOR=1 CLICOLOR=0 gh api graphql'

/** The repository of a pull request's link. Its parts go into a shell command, so nothing else gets through. */
function place(url: string) {
  const [, host, owner, name, number] = /^https:\/\/([\w.-]+)\/([\w.-]+)\/([\w.-]+)\/pull\/(\d{1,9})$/.exec(url) ?? []
  if (!number) throw new Error("This pull request isn't one of GitHub's.")
  return { host: host!, owner: owner!, name: name!, number }
}

export function detailsCommand(url: string): string {
  const { host, owner, name, number } = place(url)
  return `${GH} --hostname ${host} -f query='${QUERY}' -f owner=${owner} -f name=${name} -F number=${number}`
}

/** Replies to, resolves or reopens a review thread. The words go as base64: a typed line has no safe way for them. */
export function threadCommand(url: string, thread: string, what: keyof typeof MUTATIONS, body = ''): string {
  if (!/^[\w=-]+$/.test(thread)) throw new Error("That isn't a review thread.")
  const command = `${GH} --hostname ${place(url).host} -f query='${MUTATIONS[what]}' -f thread=${thread}`
  if (what !== 'reply') return command
  const words = btoa(String.fromCharCode(...new TextEncoder().encode(body)))
  return `${command} -f body="$(printf %s ${words} | base64 -d)"`
}

// GitHub’s answer, checked where it is used.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Raw = Record<string, any>
const nodes = (v: unknown): Raw[] => ((v as Raw | undefined)?.nodes ?? []) as Raw[]
const methodOf = (v: unknown) => String(v).toLowerCase() as MergeMethod

export function parseDetails(output: string): Details {
  const start = output.indexOf('{')
  const end = output.lastIndexOf('}')
  if (start < 0 || end < start) throw new Error(output)
  const repo = (JSON.parse(output.slice(start, end + 1)) as Raw).data?.repository as Raw | undefined
  const pull = repo?.pullRequest as Raw | undefined
  if (!pull?.headRefOid) throw new Error("GitHub didn't report the pull request's head commit.")
  const methods = (['squash', 'merge', 'rebase'] as const).filter((m) => repo![m === 'merge' ? 'mergeCommitAllowed' : `${m}MergeAllowed`] === true)
  const preferred = methodOf(repo!.viewerDefaultMergeMethod)
  return {
    head: pull.headRefOid,
    mergeState: pull.mergeStateStatus ?? 'UNKNOWN',
    methods,
    defaultMethod: methods.includes(preferred) ? preferred : methods[0],
    autoAllowed: repo!.autoMergeAllowed === true,
    autoMerge: pull.autoMergeRequest ? { method: methodOf(pull.autoMergeRequest.mergeMethod), by: pull.autoMergeRequest.enabledBy?.login ?? 'someone' } : undefined,
    queue: pull.isMergeQueueEnabled === true,
    inQueue: pull.isInMergeQueue === true,
    position: pull.mergeQueueEntry?.position,
    required: nodes(pull.commits?.nodes?.[0]?.commit?.statusCheckRollup?.contexts)
      .filter((c) => c.isRequired)
      .map((c) => c.name ?? c.context),
    threads: nodes(pull.reviewThreads).map((t) => ({
      id: t.id,
      path: t.path ?? undefined,
      line: t.line ?? t.originalLine ?? undefined,
      resolved: !!t.isResolved,
      outdated: !!t.isOutdated,
      canReply: !!t.viewerCanReply,
      canResolve: !!t.viewerCanResolve,
      canUnresolve: !!t.viewerCanUnresolve,
      comments: nodes(t.comments).map((c) => ({ id: c.id, author: c.author?.login ?? 'someone', body: String(c.body ?? '').trim(), at: c.createdAt ?? undefined, url: c.url ?? undefined })),
    })),
  }
}

export type MergeAction = 'merge' | 'auto' | 'queue'

/** What the merge button does now, or why it cannot. */
export interface Offer {
  /** The commit that the person sees. A merge names it. */
  head: string
  action?: MergeAction
  blocked: string[]
  methods: MergeMethod[]
  /** The one to offer first. */
  method?: MergeMethod
  /** It merges by itself once its checks pass. */
  automatic?: { method: MergeMethod; by: string }
  /** It waits in the merge queue. */
  queued: boolean
  position?: number
}
export interface Talk {
  offer: Offer
  required: string[]
  threads: Thread[]
}

export const offerOf = (pull: Pull, details: Details): Offer => ({
  head: details.head,
  ...plan(pull, details),
  methods: details.methods,
  method: details.defaultMethod,
  automatic: details.autoMerge,
  queued: details.inQueue,
  position: details.position,
})

/** What the merge button does, or why it cannot. */
export function plan(pull: Pull, details: Details): { action?: MergeAction; blocked: string[] } {
  if ((pull.state !== 'open' && pull.state !== 'draft') || details.inQueue) return { blocked: [] }
  const required = pull.checks.filter((c) => details.required.includes(c.name))
  const failed = required.filter((c) => c.state === 'failed')
  const running = required.some((c) => c.state === 'running')
  const blocked = [
    pull.state === 'draft' && 'It is a draft. Mark it ready for review first.',
    pull.conflicts && 'The branch has conflicts with its base branch.',
    pull.decision === 'CHANGES_REQUESTED' && 'A reviewer requested changes.',
    pull.decision === 'REVIEW_REQUIRED' && 'It needs an approving review.',
    failed.length === 1 && `The required check “${failed[0]!.name}” failed.`,
    failed.length > 1 && `${failed.length} required checks failed.`,
    !details.methods.length && 'The repository allows no merge method.',
    !details.queue && details.mergeState === 'BEHIND' && 'The branch is behind its base branch. Update it first.',
  ].filter((why): why is string => !!why)
  if (!blocked.length && pull.unknown) blocked.push('GitHub is still checking whether it can merge. Try again in a moment.')
  if (blocked.length || details.autoMerge) return { blocked }
  // BLOCKED with no reason above: a required check has not reported yet, or a rule waits on one.
  const waiting = running || details.mergeState === 'BLOCKED'
  if (details.queue) return { action: 'queue', blocked }
  if (!waiting) return { action: 'merge', blocked }
  if (details.autoAllowed) return { action: 'auto', blocked }
  return { blocked: [running ? "Required checks are still running, and the repository doesn't allow auto-merge." : "GitHub's branch rules block the merge."] }
}
