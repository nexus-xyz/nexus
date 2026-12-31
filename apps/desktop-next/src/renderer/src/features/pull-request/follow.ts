import type { SessionRow, WatchedPullRequests } from '@shared/nexus-kit/protocol/types'
import { onScopeReset, scopedStore } from '@/models/scope'

// The pull requests of this computer's sessions, as the engine tells of them (`pullRequestWatch`). It reads each one
// every 2 minutes and after a turn, for the sessions that this app asks it to. What it does not cover, the app asks
// `gh` for itself (./watch.ts): an engine without the word, one where an older app has the watch (`watch_elsewhere`), a
// session it stopped reading.

interface Followed {
  on: boolean
  sessions: Record<string, WatchedPullRequests | undefined>
}
// What the app asks of the engine, and what the engine tells, go through ./engine.ts: the page loads it with
// ./watch.ts, after it opened.
export const useFollowed = scopedStore<Followed>(() => ({ on: false, sessions: {} }))

/** Three reads of the engine. One that is silent for longer has stopped. */
const SILENT = 6 * 60_000

/** What this window asked of the engine on this connection, and when. The engine ends a watch by itself: it is not asked for again. */
export const asked = new Map<string, { what: string; at: number }>()
/** What was last told of a session's pull requests, to know when an open page is out of date. */
export const facts = new Map<string, string>()
onScopeReset(() => {
  asked.clear()
  facts.clear()
})

export const urlsOf = (row: SessionRow) => row.details?.pullRequests ?? (row.details?.pullRequest ? [row.details.pullRequest] : [])
export const isOpen = ({ state }: { state: string }) => state !== 'merged' && state !== 'closed'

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
