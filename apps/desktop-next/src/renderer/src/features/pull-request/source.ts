import type { PullRequest } from '@shared/nexus-kit/protocol/types'
import { isOlder, useIsOlder } from '@/models/older'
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
  const git = useGit(session).data?.pullRequests ?? []
  const urls = useSessionRow(session)?.details?.pullRequests
  const told = useTold(session)
  if (!urls || (isCloud(session) && (git.length || !offers(session, 'pullRequests')))) return git
  const more = urls.flatMap((url) => {
    const number = /\/pull\/(\d+)\/?$/.exec(url)?.[1]
    if (!number || git.some((one) => one.url === url)) return []
    const facts = told?.find((one) => one.url === url)
    return [{ number: Number(number), title: facts?.title ?? '', url, state: facts?.state ?? '' }]
  })
  return more.length ? [...git, ...more] : git
}
