import { useLayoutEffect } from 'react'
import { deviceStore } from '@/models/scope'
import type { Wave } from './World'

interface OnStage {
  /** The step whose view the place behind shows: 0 is signing in. */
  at: number
  /** The mark breathes: something elsewhere is to happen. */
  waits: boolean
  /** What is connected, by its mark, in the order it came. */
  joined: readonly string[]
  wave: Wave
}
export const useStage = deviceStore<OnStage>(() => ({ at: 0, waits: false, joined: [], wave: { count: 0, x: 0, y: 0 } }))

export function useView(at: number, waits = false) {
  useLayoutEffect(() => useStage.setState({ at, waits }), [at, waits])
}
/** What stands around the mark. Each keeps its place. */
export function useJoined(now: readonly string[]) {
  const all = now.join(' ')
  useLayoutEffect(() => {
    const [marks, { joined }] = [all.split(' ').filter(Boolean), useStage.getState()]
    const next = [...joined.filter((one) => marks.includes(one)), ...marks.filter((one) => !joined.includes(one))]
    if (next.join(' ') !== joined.join(' ')) useStage.setState({ joined: next })
  }, [all])
}
/** The place answers from where something joined. */
export function waveFrom(element: Element) {
  const { left, top, width, height } = element.getBoundingClientRect()
  const { count } = useStage.getState().wave
  useStage.setState({ wave: { count: count + 1, x: (left + width / 2 - innerWidth / 2) / innerHeight, y: (top + height / 2) / innerHeight - 0.5 } })
}
