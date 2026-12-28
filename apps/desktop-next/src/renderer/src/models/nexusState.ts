import { useEffect, useSyncExternalStore } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { PauseView } from '@shared/nexus-agent/settings'
import { statusOf } from '@shared/view-models/attention'
import { core } from '@/services/core'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { useSignedIn } from './account'
import { kept } from './kept'
import { failed } from './notices'
import { openOverlay } from './overlay'
import { useScopeEpoch } from './scope'
import { useLists } from './sessions'

// How Nexus, the person's own agent, stands: for its row under "Bots" and its page.
//
// It has one pause, the agent service's: it stops every answer, alert and message, also in Slack. Gateway can pause its
// own entry of Nexus among the bots too, which stops only runs of that entry. The app never does that and never shows
// it: two switches would disagree.

const kind = () => (platform().has.nexus ? core('nexus').status().kind : 'stopped')
const listen = (changed: () => void) => (platform().has.nexus ? core('nexus').statusChanges(changed) : () => {})
const useKept = kept<true>('nexus-there')
const AT = 'n'

/** Whether Nexus has a place in the window. A connection that drops takes it away no more than one that is still coming
 * up does, where it was there before: nothing in the sidebar comes and goes with the network. */
export function useNexusThere(): boolean {
  const signedIn = useSignedIn() !== null
  const now = useSyncExternalStore(listen, kind)
  const before = useKept((s) => !!s[AT])
  useEffect(() => {
    // For the next start. While nobody is signed in nothing is known.
    if (signedIn && now === 'up') useKept.put(AT, true)
    if (signedIn && now === 'stopped') useKept.put(AT, undefined)
  }, [signedIn, now])
  return signedIn && (now === 'up' || (before && now !== 'stopped'))
}
const QUIET = 120_000
const pauseKey = (epoch: number) => ['nexus', 'pause', epoch]
/** While it does not answer it is asked sooner. */
const AWAY = 15_000
function usePauseView() {
  const epoch = useScopeEpoch()
  const there = useNexusThere()
  return useQuery({ queryKey: pauseKey(epoch), queryFn: () => call('nexus.paused'), enabled: there, refetchInterval: ({ state }) => (state.errorUpdatedAt > state.dataUpdatedAt ? AWAY : QUIET), retry: false })
}
/** Undefined: not known, or this service cannot be paused. */
export const useNexusPaused = (): boolean | undefined => usePauseView().data?.paused
/** Its service gave an error or no answer the last time. The connection does not tell: this computer holds one end of it. */
export function useNexusAway(): boolean {
  const { dataUpdatedAt, errorUpdatedAt } = usePauseView()
  return errorUpdatedAt > dataUpdatedAt
}

async function setPaused(paused: boolean) {
  const epoch = useScopeEpoch.getState()
  const now = await call('nexus.pause', { paused })
  if (useScopeEpoch.getState() !== epoch) return
  queryClient.setQueryData<PauseView | null>(pauseKey(epoch), now)
  await queryClient.invalidateQueries({ queryKey: ['nexus', 'privacy'] })
}
/** It stops everything at once, so it asks first. The same question wherever Pause is. */
export const askPauseNexus = () =>
  openOverlay('confirm', { ask: { title: 'Pause Nexus?', body: "Every task, alert and message stops at once. Nothing is deleted. Changes it already made aren't undone.", action: 'Pause Nexus', run: () => setPaused(true) } })
export const resumeNexus = () => setPaused(false).catch(failed("Couldn't resume Nexus"))

export type NexusStatus = 'idle' | 'running' | 'you' | 'paused'
/** What asks the most of its sessions, and first of all its pause. */
export function nexusStatus(rows: Iterable<SessionRow>, paused: boolean | undefined): NexusStatus {
  if (paused) return 'paused'
  let top: NexusStatus = 'idle'
  for (const row of rows) {
    if (row.archived) continue
    const status = statusOf(row)
    if (status === 'approval') return 'you'
    if (status === 'running' || status === 'starting') top = 'running'
  }
  return top
}
/** Its own sessions, those put away too, in no order. */
export const nexusSessions = ({ sessions }: Pick<ReturnType<typeof useLists.getState>, 'sessions'>): SessionRow[] => [...sessions.values()].flatMap(({ row, server }) => (server === 'nexus' ? [row] : []))
export function useNexusStatus(): NexusStatus {
  const paused = useNexusPaused()
  return useLists((s) => nexusStatus(nexusSessions(s), paused))
}
