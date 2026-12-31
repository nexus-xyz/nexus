import { useEffect } from 'react'
import type { PullRequest } from '@shared/nexus-kit/protocol/types'
import { isOlder, useIsOlder } from '@/models/older'
import { usePullFacts } from '@/models/pullFacts'
import { knownSession, useSessionRow } from '@/models/sessions'
import { useGit } from '@/models/workbench/changes'
import { offers } from '@/models/workbench/server'
import { useTold } from './follow'

// Who tells of a session's pull requests. A cloud session's machine does it through its server (`pullRequests`). For any
// other the app asks the GitHub CLI on the session's computer.

export type Source = 'core' | 'gh'

/** The calls about a pull request: a machine that lacks one of them lacks them all. */
export const PULL_CALLS = ['getPullRequest', 'changePullRequest', 'mergePullRequest']

const isCloud = (session: string) => knownSession(session)?.row.where.kind === 'cloud'

export function sourceOf(session: string): Source | undefined {
  if (isCloud(session) && offers(session, 'pullRequests')) return isOlder(session, ...PULL_CALLS) ? undefined : 'core'
  return offers(session, 'sharedCommands') ? 'gh' : undefined
}

export function useSource(session: string): Source | undefined {
  useIsOlder(session, ...PULL_CALLS)
  return sourceOf(session)
}

/**
 * The session's pull requests. Git was read a while ago and may not know a new one yet, and a cloud session's git names
 * none: the session's row has their addresses, and the engine's watch says the rest.
 */
export function usePulls(session: string): PullRequest[] {
  const read = useGit(session)
  const git = read.data?.pullRequests ?? NONE
  const urls = useSessionRow(session)?.details?.pullRequests
  const told = useTold(session)
  // The state is the newest read's (models/pullFacts.ts), so this agrees with the sidebar. Git's read is one of them.
  const facts = usePullFacts((s) => s[session])
  useEffect(() => {
    const at = read.dataUpdatedAt
    // Loaded when a read comes, not with the page.
    if (git.length) void import('@/models/pullNote').then((m) => m.notePulls(session, Object.fromEntries(git.map((one) => [one.url, { number: one.number, state: one.state, at, only: 'state' as const }]))))
  }, [session, git, read.dataUpdatedAt])
  const now = (one: PullRequest) => (facts?.[one.url] && facts[one.url]!.state !== one.state ? { ...one, state: facts[one.url]!.state } : one)
  if (!urls || (isCloud(session) && (git.length || !offers(session, 'pullRequests')))) return git.map(now)
  const more = urls.flatMap((url) => {
    const number = /\/pull\/(\d+)\/?$/.exec(url)?.[1]
    if (!number || git.some((one) => one.url === url)) return []
    const heard = told?.find((one) => one.url === url)
    return [{ number: Number(number), title: heard?.title ?? '', url, state: heard?.state ?? '' }]
  })
  return [...git, ...more].map(now)
}
const NONE: PullRequest[] = []
