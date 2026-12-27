import type { CreateSessionArgs, QueuedMessage } from '@shared/nexus-kit/protocol/types'
import type { PlanStart } from '@shared/rest/planStart'
import { flushKept, kept } from '../kept'
import { useLeaving } from './leavingStarts'

// A cloud session that this device started, until its agent runs. That takes minutes, and all that time the server
// tells nothing of the first message. When the start fails it tells nothing of the messages that waited either. So the
// person's words are kept here, from the moment there is a session until its log has them.

/** `notes`: the repository whose notes go along (./cloudNotes.ts). */
export type StartArgs = { by: 'core'; args: Omit<CreateSessionArgs, 'idempotencyKey'>; notes?: string } | { by: 'plan'; args: Omit<PlanStart, 'key'> & { login: string } }

export interface Waited {
  turn: string
  text: string
}
export interface CloudStart {
  /** What it was started with: the first message, and who pays. */
  start: StartArgs
  /** What the server took for after the first message, in its order. */
  waiting?: readonly Waited[]
}

/** Whose words these are. One that is on its way out is gone soon, and its words are not. */
const about = (session: string) => (useLeaving.getState()[session] ? undefined : session)
export const useCloudStarts = kept<CloudStart>('starting', { words: true, session: about })
/** The message box, so to say, that holds the files of a start's first message until its agent runs. */
export const startFiles = (session: string) => `start:${session}`
export const filesOfStart = (box: string) => (box.startsWith('start:') ? about(box.slice(6)) : box)
export const cloudStart = (session: string) => useCloudStarts.getState()[session]

export function keepStart(session: string, start: StartArgs) {
  useCloudStarts.put(session, { start })
  flushKept()
}
/** Its log has the first message, or the words went elsewhere. */
export const dropStart = (session: string) => cloudStart(session) && useCloudStarts.put(session, undefined)

/** The server's list of what waits. One that is missing in it may have left with the start that failed, so only the
 *  person takes one away (`unwait`). */
export function waits(session: string, queue: readonly Pick<QueuedMessage, 'turn' | 'text'>[]) {
  const one = cloudStart(session)
  if (!one || queue.length === 0) return
  const next = merged(one.waiting ?? [], queue)
  if (JSON.stringify(next) !== JSON.stringify(one.waiting)) useCloudStarts.put(session, { ...one, waiting: next })
}
export function merged(had: readonly Waited[], queue: readonly Waited[]): Waited[] {
  const now = new Set(queue.map(({ turn }) => turn))
  return [...queue.map(({ turn, text }) => ({ turn, text })), ...had.filter(({ turn }) => !now.has(turn))]
}
export function unwait(session: string, turn: string) {
  const one = cloudStart(session)
  if (one?.waiting) useCloudStarts.put(session, { ...one, waiting: one.waiting.filter((waited) => waited.turn !== turn) })
}
