import { newKey } from '@/services/core'
import { kept } from '../kept'

// A cloud start that the person stops, or starts again. The session and its machine go first, and only the server says
// that they are gone. Until then this says how far it is, on this device: a quit in the middle loses no words
// (features/cloud-machines/leave.ts).

export interface Leaving {
  /** What comes after: their words back in New session, or the same start on a new machine. */
  to: 'stop' | 'again'
  /** The window that asked, and when. */
  by: string
  at: number
  /** Why it is not done. `unsure`: the server did not say. */
  problem?: { words: string; unsure?: true }
}

export const useLeaving = kept<Leaving>('leaving')
const HERE = newKey()
export const byHere = ({ by }: { by: string }) => by === HERE
/** Which window asks, and when. */
export const byWindow = () => (stay(), { by: HERE, at: Date.now() })
export function leaves(session: string, to: Leaving['to']) {
  useLeaving.put(session, { to, ...byWindow() })
}

const locks = typeof navigator === 'undefined' ? undefined : (navigator.locks as LockManager | undefined)
const lock = (by: string) => `nexus.leaving.${by}`
let stays = false
/** The browser lets a window's lock go when the window goes, also after a crash. */
function stay() {
  if (stays || !locks) return
  stays = true
  void locks.request(lock(HERE), () => new Promise(() => {}))
}
/** Whether the window that asked is still open. Undefined: nobody can say. */
export async function windowThere({ by }: { by: string }): Promise<boolean | undefined> {
  if (!locks) return undefined
  const { held } = await locks.query()
  return !!held?.some(({ name }) => name === lock(by))
}

export const UNSURE = "Nexus hasn't confirmed that the machine is gone. It may still cost money."
/** How far it is. One that another window, or this app before a restart, asked for has no answer that anybody waits for. */
export const leavingNow = (one: Leaving | undefined): { to: Leaving['to']; problem?: Leaving['problem'] } | undefined =>
  one && { to: one.to, problem: one.problem ?? (byHere(one) ? undefined : { words: UNSURE, unsure: true }) }
