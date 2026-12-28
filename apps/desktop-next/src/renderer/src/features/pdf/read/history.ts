import type { Spot } from './outline'

// The places a person left by a jump: a link, a page typed, a row of the contents. Scrolling is no jump (nexus #2508).

const KEPT = 100

export interface Trail {
  back: readonly Spot[]
  forward: readonly Spot[]
}
export const NO_TRAIL: Trail = { back: [], forward: [] }

/** A jump from `from`. The way forward is gone. */
export const jumped = ({ back }: Trail, from: Spot): Trail => ({ back: [...back, from].slice(-KEPT), forward: [] })

/** Goes `way` from `here`: where to, and what is left. */
export function travelled(trail: Trail, way: 'back' | 'forward', here: Spot): { to: Spot; trail: Trail } | undefined {
  const to = trail[way].at(-1)
  if (!to) return
  const rest = trail[way].slice(0, -1)
  return { to, trail: way === 'back' ? { back: rest, forward: [...trail.forward, here] } : { back: [...trail.back, here], forward: rest } }
}
