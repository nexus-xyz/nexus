import { useMemo } from 'react'
import { bySession, kept } from '../kept'
import { liveNow, useLive } from './live'
import type { Lost } from './timeline'

// Messages that waited when the engine or the agent went. The engine drops them, and its log still has their words. They
// go on waiting here, in their order, until the person goes on, changes one or takes it away.

/** The dropped messages the person dealt with, by session. */
const settled = kept<number[]>('lost', { session: bySession })
/** An older one belongs to a conversation that went on without it. */
const OLD = 14 * 24 * 60 * 60_000

const waiting = (lost: readonly Lost[], done: readonly number[] | undefined) => (lost.length ? lost.filter(({ seq, at }) => !done?.includes(seq) && Date.now() - Date.parse(at ?? '') < OLD) : lost)
export const lostNow = (session: string): readonly Lost[] => waiting(liveNow(session)?.lost ?? [], settled.getState()[session])
export function useLost(session: string): readonly Lost[] {
  const lost = useLive(session, (s) => s.lost)
  const done = settled((all) => all[session])
  return useMemo(() => waiting(lost, done), [lost, done])
}
/** It waits no more: it was sent again, is in the message box, or was taken away. */
export const settleLost = (session: string, seq: number) => settled.put(session, [...(settled.getState()[session] ?? []), seq])
