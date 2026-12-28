import { PARTS } from '@/services/microphone'

// How the voice looks while the person dictates: gray dots while the microphone starts, solid ones the moment they can
// speak, and bars that move with the voice. The newest sound is on the right.

export const BARS = 25
export const DOT = 2.4
const TALLEST = 22
/** How long one part of a piece lasts, and how many of them one bar takes: the row shows the last second or so. */
const PART = 100 / PARTS
const PER_BAR = 2
const KEPT = (BARS + 2) * PER_BAR + PARTS
const TURNS_SOLID = 180

/** The last second of the voice. Pieces of 100 ms come, and it flows between them: what shows is one piece late. */
export class Wave {
  #levels: number[] = []
  #last = 0

  push(levels: readonly number[], now: number) {
    this.#levels = [...this.#levels, ...levels].slice(-KEPT)
    this.#last = now
  }
  clear() {
    this.#levels = []
  }
  /** How loud it was where this bar stands, 0 to 1. Bar 0 is the oldest. */
  at(bar: number, now: number): number {
    const newest = this.#levels.length - 1 - PARTS + Math.min(PARTS, Math.max(0, now - this.#last) / PART)
    const place = newest - (BARS - 1 - bar) * PER_BAR
    const under = Math.floor(place)
    const one = this.#levels[under] ?? 0
    return one + ((this.#levels[under + 1] ?? 0) - one) * (place - under)
  }
}

/** One bar: how tall, in pixels, and how solid. `ready`: for how long the person can speak, if they can. */
export function look(bar: number, voice: number, now: number, ready: number | undefined, still: boolean): { height: number; solid: number } {
  // The oldest ones fade out.
  const edge = Math.min(1, (bar + 1) / 6)
  const waits = still ? 0.24 : 0.22 + 0.08 * Math.sin(now / 200)
  if (ready === undefined) return { height: DOT, solid: waits * edge }
  const turned = still ? 1 : Math.min(1, ready / TURNS_SOLID)
  // What is quiet still shows: the eye hears in steps, not in power.
  return { height: DOT + Math.min(1, voice * 1.8) ** 0.85 * (TALLEST - DOT) * turned, solid: (waits + (0.92 - waits) * turned) * edge }
}
