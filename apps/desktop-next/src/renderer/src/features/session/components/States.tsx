import { useConnection } from '@/models/connection'
import { useOwnAgentGone } from '@/models/ownAgents'
import { hasEnded, isStart, useCloudStarts, useLive, usePersonOnly, usePlanStopped, useReadOnly, useServerOf, useSessionRow } from '@/models/sessions'
import { canGoBack, whyClosed } from '../closed'

/** Why the composer is closed, when it is: the computer is away, another app holds the sessions, it ended, or it is archived. */
export const useClosed = (session: string) => whyClosed(useSessionRow(session), useHeld(), usePersonOnly(session), usePlanStopped(session), useReadOnly(session), useOwnAgentGone(useSessionRow(session)?.customAgent?.id), useEnded(session))
/** One whose agent never began can be started again, and keeps its box: what is typed there goes along (features/cloud-machines/StartOf.tsx). */
function useEnded(session: string): boolean {
  const over = hasEnded(useServerOf(session), useSessionRow(session)?.state)
  return useCloudStarts((all) => !all[session]) && !isStart(session) && over
}
const useHeld = () => useConnection((s) => s.state === 'held-by-gpui')

/** Whether a message can be asked again, changed or rewound to. */
export function useCanGoBack(session: string): boolean {
  const running = useLive(session, (s) => s.turn !== undefined)
  // What shows may be from before: nothing goes back to it until the server has answered.
  const then = useLive(session, (s) => !!s.kept)
  const can = canGoBack(useSessionRow(session), useHeld(), running, usePersonOnly(session), usePlanStopped(session), useReadOnly(session), useEnded(session))
  return can && !then
}

/** Whether a message can be changed: also while the agent works, which Send then stops first. */
export function useCanEdit(session: string): boolean {
  const then = useLive(session, (s) => !!s.kept)
  const can = canGoBack(useSessionRow(session), useHeld(), false, usePersonOnly(session), usePlanStopped(session), useReadOnly(session), useEnded(session))
  return can && !then
}
