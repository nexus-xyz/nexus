import type { Watch } from '@shared/nexus-kit/protocol/client'
import type { PullRequestNews, SessionRow, WatchChange, WatchedPullRequests } from '@shared/nexus-kit/protocol/types'
import { ask } from '@/models/change'
import { notePulls } from '@/models/pullFacts'
import { useWatches } from '@/models/pullWatch'
import { onScopeReset, scopedStore } from '@/models/scope'
import { codeOf } from '@/models/workbench/server'
import { core } from '@/services/core'
import { platform } from '@/services/platform'
import { readAgain } from '@/services/query'
import { factsOf } from './core'
import { factOf } from './mark'

// The pull requests of this computer's sessions, as the engine tells of them (`pullRequestWatch`). It reads each one
// every 2 minutes and after a turn, for the sessions that this app asks it to. What it does not cover, the app asks
// `gh` for itself (./watch.ts): an engine without the word, one where an older app has the watch (`watch_elsewhere`), a
// session it stopped reading.

interface Followed {
  on: boolean
  sessions: Record<string, WatchedPullRequests | undefined>
}
const useFollowed = scopedStore<Followed>(() => ({ on: false, sessions: {} }))

/** Three reads of the engine. One that is silent for longer has stopped. */
const SILENT = 6 * 60_000
const RECENT = 3 * 86_400_000

/** What this window asked of the engine on this connection, and when. The engine ends a watch by itself: it is not asked for again. */
const asked = new Map<string, { what: string; at: number }>()
/** What was last told of a session's pull requests, to know when an open page is out of date. */
const facts = new Map<string, string>()
onScopeReset(() => {
  asked.clear()
  facts.clear()
})

export const urlsOf = (row: SessionRow) => row.details?.pullRequests ?? (row.details?.pullRequest ? [row.details.pullRequest] : [])
const isOpen = ({ state }: { state: string }) => state !== 'merged' && state !== 'closed'

/** Whether the engine tells of this session's pull requests, so that nobody has to ask. */
export function covers(session: string, { on, sessions } = useFollowed.getState()): boolean {
  if (!on) return false
  const state = sessions[session]
  if (state?.readAt && (state.problem || !state.pullRequests.some(isOpen))) return true
  const at = state?.watching && state.readAt ? Date.parse(state.readAt) : asked.get(`person ${session}`)?.at
  return at !== undefined && Date.now() - at < SILENT
}
export const useCovers = (session: string) => useFollowed((followed) => covers(session, followed))
/** What the engine last told of the session's pull requests. */
export const useTold = (session: string) => useFollowed(({ sessions }) => sessions[session]?.pullRequests)
/** All of it: which one to show, when it was read, and why the last read failed. */
export const useWatched = (session: string) => useFollowed(({ sessions }) => sessions[session])
export const followed = () => Object.values(useFollowed.getState().sessions).flatMap((state) => state ?? [])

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

/** Follows the engine's watch from now on. `changed`: it told something. */
export function follow(changed: () => void, news: (news: PullRequestNews) => void) {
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
          if (at) notePulls(state.session, Object.fromEntries(state.pullRequests.map((one) => [one.url, factOf(factsOf(one), at)])))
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
