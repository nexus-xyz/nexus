import { useMemo } from 'react'
import type { QueuedMessage } from '@shared/nexus-kit/protocol/types'
import { bySession, flushKept, kept } from '../kept'
import { useCloudStarts } from './cloudStarts'

// Messages that wait on a cloud server for their turn. When their session ends first, the server tells them no more, and
// soon forgets their words. So this device keeps what was sent from here until its turn starts. One that leaves the
// queue is asked about: the server knows whether it ever ran, and only one that never did is given back.

export interface Waited {
  turn: string
  text: string
  /** The names of its files. The server has them for that session only. */
  files?: readonly string[]
  /** The server says that it never ran, and that nothing will run it. */
  never?: true
  /** The server still has it, and the person is done with it here: moved or removed. */
  done?: true
}

export const useWaited = kept<readonly Waited[]>('waited', { words: true, session: bySession })
export const put = (session: string, all: readonly Waited[]) => useWaited.put(session, all.length ? all : undefined)
export const of = (session: string) => useWaited.getState()[session] ?? []

export function keepWaited(session: string, one: Waited) {
  put(session, [...of(session).filter(({ turn }) => turn !== one.turn), one])
  flushKept()
}
/** What a session that ended did not take: `never`, and what its server still has in the queue. Nothing sends it there any
 *  more, so it is only to read, or to go on elsewhere. */
export function unsentIn(all: readonly Waited[], queue: readonly Pick<QueuedMessage, 'turn' | 'text'>[]): readonly Waited[] {
  const known = new Map(all.map((one) => [one.turn, one]))
  const there = queue.filter(({ turn }) => !known.get(turn)?.done).map(({ turn, text }) => ({ turn, text, files: known.get(turn)?.files }))
  const now = new Set(there.map(({ turn }) => turn))
  return [...all.filter(({ turn, never }) => never && !now.has(turn)), ...there]
}
/** The person is done with it. While the server has it, that is kept, so it does not come back. */
export const endWaited = (session: string, turn: string, there: boolean) =>
  there ? put(session, [...of(session).filter((one) => one.turn !== turn), { turn, text: '', done: true }]) : dropWaited(session, turn)
/** Its turn started, or the person took it away. */
export const dropWaited = (session: string, turn: string) => of(session).some((one) => one.turn === turn) && put(session, of(session).filter((one) => one.turn !== turn))

const NONE: readonly Waited[] = []
const NO_QUEUE: readonly QueuedMessage[] = []
/** What the agent never got, in its order. While a start is kept with its words, that says it (./cloudStarts.ts). `queue`:
 *  what the server still has of a session that ended. */
export function useNeverRan(session: string, queue: readonly QueuedMessage[] = NO_QUEUE): readonly Waited[] {
  const starts = useCloudStarts((all) => !!all[session])
  const all = useWaited((all) => all[session]) ?? NONE
  return useMemo(() => (starts ? NONE : unsentIn(all, queue)), [starts, all, queue])
}

/** The messages in each queue, as the server told last. */
const queues = new Map<string, ReadonlySet<string>>()
export const left = (session: string) => of(session).filter(({ turn, never, done }) => !never && !done && !queues.get(session)?.has(turn))

/** The queue as the server has it now. */
export function seesQueue(session: string, queue: readonly Pick<QueuedMessage, 'turn' | 'text'>[]) {
  const all = of(session)
  if (all.length === 0) return
  const now = new Map(queue.map(({ turn, text }) => [turn, text]))
  // It has them again, or another device changed one.
  const next = all.map((one) => (now.has(one.turn) && !one.done && (one.never || now.get(one.turn) !== one.text) ? { turn: one.turn, text: now.get(one.turn)!, files: one.files } : one))
  if (next.some((one, at) => one !== all[at])) put(session, next)
  queues.set(session, new Set(now.keys()))
  // Most sessions end no message, so what asks is not in the first load.
  if (left(session).length) void import('./waitedFate').then((m) => m.check(session), () => {})
}
