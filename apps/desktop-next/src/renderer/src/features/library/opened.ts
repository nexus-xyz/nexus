import { kept } from '@/models/kept'
import type { Units } from './exports'

// What this person opened, on this device and in this organization. Gateway does not know it, so
// another computer does not either. Only ids and times: no title, no address.

export type Canvas = 'slides' | 'design'
export interface Opened {
  at: number
  /** What the page said that it is. The lists do not know. */
  canvas?: Canvas
}
/** By page, or by share for a session. */
export const useOpened = kept<Opened>('opened')

const MOST = 100

export function noteOpened(page: string, at = Date.now()) {
  const all = useOpened.getState()
  const old = Object.entries(all)
    .filter(([id]) => id !== page)
    .sort((a, b) => (b[1]?.at ?? 0) - (a[1]?.at ?? 0))
    .slice(MOST - 1)
  useOpened.putAll({ ...Object.fromEntries(old.map(([id]) => [id, undefined])), [page]: { ...all[page], at } })
}
export function noteCanvas(page: string, { kind }: Units) {
  const was = useOpened.getState()[page]
  const canvas = kind === 'slides' ? 'slides' : 'design'
  if (was && was.canvas !== canvas) useOpened.put(page, { ...was, canvas })
}
export const dropOpened = (page: string) => useOpened.getState()[page] && useOpened.put(page, undefined)
