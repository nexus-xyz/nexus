// The pointer walking through a pixel scene's grass (shader.ts, `trail`): a mark each time it has gone a few canvas
// pixels, with how fast it went sideways. The grass at each mark leans that way at first, then swings back past upright
// and settles: a slow, damped swing, grass and not a spring.

/** The marks the shader reads: `uniform vec4 trail[MARKS]`. */
export const MARKS = 20
/** Canvas pixels the pointer goes between two marks. */
const STEP = 12
/** Seconds a mark lives at the most. */
const LIFE = 6

/**
 * How far the grass at a mark leans `age` seconds after it was made, for a push of -1 to 1 (signed: the way the pointer
 * went). It leans in with the stroke (eased over 0.4 s), then swings back and dies away. 0 once it has settled.
 */
export function lean(push: number, age: number): number {
  if (age < 0 || age > LIFE) return 0
  const into = Math.min(1, age / 0.4)
  const now = push * into * into * (3 - 2 * into) * Math.exp(-age / 1.4) * Math.cos(age * 2.6)
  return age > 0.4 && Math.abs(now) < 0.01 ? 0 : now
}

interface Mark {
  x: number
  y: number
  push: number
  born: number
}

/** The pointer's path over a canvas `width` canvas pixels wide; times in ms. */
export class Trail {
  readonly #marks: Mark[] = []
  #last: { x: number; y: number; t: number } | null = null
  readonly packed = new Float32Array(MARKS * 4)

  /** The pointer is at `x`, `y` (canvas pixels from the top left) at `t`. */
  move(x: number, y: number, t: number, width: number): void {
    const last = this.#last
    if (!last) return void (this.#last = { x, y, t })
    if (Math.hypot(x - last.x, y - last.y) < STEP) return
    // Sideways speed in canvas widths per second, gently capped: a slow stroke bends a little, a fast one more.
    const speed = (x - last.x) / Math.max(1, width) / Math.max(0.008, (t - last.t) / 1000)
    this.#marks.push({ x, y, push: Math.tanh(speed * 1.6), born: t })
    if (this.#marks.length > MARKS) this.#marks.shift()
    this.#last = { x, y, t }
  }

  /** The pointer left the window: its next move starts a new path. */
  leave(): void {
    this.#last = null
  }

  /** Forgets every mark: the scene stands still. */
  clear(): void {
    this.#marks.length = 0
    this.#last = null
    this.packed.fill(0)
  }

  /** The marks at `now` as the shader reads them: (x, y, lean, 0) each, zero where there is none. */
  pack(now: number): Float32Array {
    this.packed.fill(0)
    this.#marks.forEach((mark, at) => {
      const z = lean(mark.push, (now - mark.born) / 1000)
      if (z) this.packed.set([mark.x, mark.y, z, 0], at * 4)
    })
    return this.packed
  }
}
