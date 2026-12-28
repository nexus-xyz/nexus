import type { CreateSessionArgs } from '@shared/nexus-kit/protocol/types'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import type { PlanStart } from '@shared/rest/planStart'
import { unanswered } from '@/services/unanswered'
import { kept } from '../kept'
import { byWindow } from './leavingStarts'

// Stop, pressed before the server has answered the start: there is no session to delete yet, and the start goes on
// there. What was sent is kept with its key, so that the same start asked again names the session, and that one is then
// deleted (features/cloud-machines/early.ts).

/** A cloud start as it left this device. `notes`: the repository whose notes went along (./cloudNotes.ts). `runsOn`: the
 *  account that the person picked. The server hears only that this app gives a login, not which one.
 *  Undefined: kept by an app from before that. */
export type Sent = { by: 'core'; args: CreateSessionArgs; notes?: string } | { by: 'plan'; args: PlanStart; runsOn?: string }
export const keyOf = ({ by, args }: Sent) => (by === 'plan' ? args.key : args.idempotencyKey)

/** Whether a session may have come of a start that failed so. `first`: it is the answer to the start itself. A repeat can
 *  be refused for what is so now, such as too many calls or a sign-in that ended, and that says nothing of the first. */
export function mayRun({ by }: Sent, error: unknown, first = false): boolean {
  const { status } = error as { status?: number }
  if (by === 'core' && error instanceof CallError) return unanswered(error) || (!first && error.error?.type !== 'invalid_request_error')
  return status === undefined || status === 0 || status >= 500 || (!first && [401, 403, 408, 429].includes(status))
}

/** By the start's key. */
export const useEarlyStops = kept<{ sent: Sent; by: string; at: number }>('stops-early', { words: true })
export const keepEarlyStop = (sent: Sent) => useEarlyStops.put(keyOf(sent), { sent, ...byWindow() })
export const dropEarlyStop = (key: string) => useEarlyStops.put(key, undefined)
