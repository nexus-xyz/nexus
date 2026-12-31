import type { Watch } from '@shared/nexus-kit/protocol/client'
import type { PullRequestNews, SessionRow, WatchChange, WatchedPullRequests } from '@shared/nexus-kit/protocol/types'
import { ask } from '@/models/change'
import { useWatches } from '@/models/pullWatch'
import { codeOf } from '@/models/workbench/server'
import { core } from '@/services/core'
import { platform } from '@/services/platform'
import { readAgain } from '@/services/query'
import { asked, facts, isOpen, urlsOf, useFollowed } from './follow'

// What the app asks of the engine's watch, and what the watch tells (./follow.ts keeps it). Only ./watch.ts uses this,
// after the page opened.

const RECENT = 3 * 86_400_000

/** Whether the app looks at a session by itself: one with a pull request that was used in the last 3 days. */
export const looksAt = (session: string, row: SessionRow) =>
  !row.archived && row.where.kind === 'local' && urlsOf(row).length > 0 && !useWatches.getState()[session]?.off && Date.now() - Date.parse(row.updatedAt) <= RECENT

/** Tells the engine what the person wants of a session. The agent gets the news only where they turned that on. */
export function arrange(session: string, row: SessionRow) {
  const { on, sessions } = useFollowed.getState()
  if (!on || row.where.kind !== 'local') return
  const state = sessions[session]
  const urls = urlsOf(row)
  // The engine ends the watch of one that merged or closed. A new pull request is a reason to ask again.
  const over = urls.every((url) => state?.pullRequests.some((pull) => pull.url === url && !isOpen(pull)))
  const watch = useWatches.getState()[session]
  if (!over) change(session, 'tellAgent', !!watch?.send && !watch.off, state?.asked.tellsAgent, urls)
  if (!over) change(session, 'person', looksAt(session, row), state?.asked.byPerson, urls)
}

function change(session: string, kind: 'person' | 'tellAgent', on: boolean, is: boolean | undefined, urls: readonly string[]) {
  const id = `${kind} ${session}`
  const what = `${on} ${urls.join(' ')}`
  if (on === (is ?? false) || asked.get(id)?.what === what) return
  const mine = { what, at: Date.now() }
  asked.set(id, mine)
  ask('local', 'changePullRequestWatch', { session, change: { kind, on } satisfies WatchChange }).catch((error: unknown) => {
    // Refused, or no answer: the app asks `gh` for this one until the engine connects again.
    mine.at = 0
    if (codeOf(error) === 'watch_elsewhere') useFollowed.setState({ on: false })
  })
}

/** Follows the engine's watch from now on. `changed`: it told something. `read`: what a session's read at `at` said. */
export function follow(changed: () => void, news: (news: PullRequestNews) => void, read?: (state: WatchedPullRequests, at: number) => void) {
  if (!platform().has.localEngine) return
  const client = core('local')
  const outdated = (session: string) => void readAgain({ queryKey: ['workbench', session, 'pull'] })
  let watch: Watch | undefined
  client.statusChanges(({ kind }) => {
    // An engine that was updated has it only now.
    if (kind !== 'up' || watch || !client.hello()?.features?.includes('pullRequestWatch')) return
    watch = client.watchPullRequests((item) => {
      if (item.kind === 'ended') {
        watch = undefined
        useFollowed.setState({ on: false })
      } else if (item.kind === 'started') {
        asked.clear()
        useFollowed.setState({ on: true, sessions: {} })
      } else if (item.kind === 'push' && item.push.event === 'pullRequestNews') {
        // A comment is not in what it tells of the pull request.
        if (item.push.payload.news.some((one) => one.kind === 'commented')) outdated(item.push.payload.session)
        news(item.push.payload)
      } else if (item.kind === 'push' && item.push.event === 'pullRequestsChanged') {
        const { sessions = [], removed = [] } = item.push.payload
        const next = { ...useFollowed.getState().sessions }
        for (const id of removed) delete next[id]
        for (const state of sessions) {
          next[state.session] = state
          const at = Date.parse(state.readAt ?? '')
          if (at) read?.(state, at)
          const now = JSON.stringify(state.pullRequests)
          const was = facts.get(state.session)
          facts.set(state.session, now)
          if (was !== undefined && was !== now) outdated(state.session)
        }
        useFollowed.setState({ sessions: next })
        changed()
      }
    })
  })
}
