// The place of the first run: the inside of the Nexus mark, as deep as anybody goes. The mark is one outline in another,
// each turned and smaller than the one around it. Here the same outlines go on without an end, and each is a ledge with a
// light on it. A step of the first run is a move of the camera: further in, a turn, and the light from another side.
//
// It is one field with a value for each dot, drawn as our other arts are (backgrounds/fields.ts). It has no clock: what
// is on screen depends on where the camera stands and on the wave that runs, so at rest there is nothing to work out.

export interface Camera {
  /** How many ledges in. A whole one looks like the last, from a little further. */
  depth: number
  /** The room's turn. */
  turn: number
  /** Where the light comes from. */
  light: number
  /** Where the middle is, from the window's middle, in window heights. */
  x: number
  y: number
}

const { PI, atan2, ceil, cos, exp, floor, log, max, round, sin, sqrt } = Math

/** Where the camera stands at each step: signing in, subscriptions, GitHub, and one more. */
export const PLACES: readonly Camera[] = [
  { depth: 0, turn: 0, light: -0.9, x: 0, y: -0.2 },
  { depth: 1.35, turn: 0.55, light: 0.5, x: -0.16, y: 0.1 },
  { depth: 2.7, turn: 1.1, light: 2.1, x: 0.17, y: -0.06 },
  { depth: 4.05, turn: 1.65, light: 3.9, x: -0.05, y: -0.14 },
]

export interface Grid {
  /** A cell's side and a dot's, in the screen's pixels. */
  cell: number
  dot: number
  cols: number
  rows: number
}
/** Dots of a size that the eye takes for a texture, the same on every screen. */
export function gridOf(width: number, height: number, density: number): Grid {
  const cell = max(3, round(3.4 * density))
  return { cell, dot: max(1, round(cell * 0.7)), cols: ceil(width / cell), rows: ceil(height / cell) }
}

/** How much smaller each ledge is, and how far it is turned against the one around it. */
const SMALLER = 0.68
const TWIST = 0.3
const SECTOR = PI / 3
const LN = -log(SMALLER)

const BAYER = (() => {
  let all = [
    [0, 2],
    [3, 1],
  ]
  while (all.length < 8) all = [...all.map((row) => [...row.map((v) => 4 * v), ...row.map((v) => 4 * v + 2)]), ...all.map((row) => [...row.map((v) => 4 * v + 3), ...row.map((v) => 4 * v + 1)])]
  return Float32Array.from(all.flat(), (v) => (v + 0.5) / 64)
})()

/** A ring of light: how far it has gone, 0 to 1, and where it began, as the camera has its middle. */
export interface Wave {
  share: number
  x: number
  y: number
}
const REACH = 1.5

/** Draws the place over `grid`: how much ink each dot has, 0 to 255. The answer is written over by the next. */
export function drawer(grid: Grid): (at: Camera, wave?: Wave) => Uint8Array {
  const { cols, rows } = grid
  const levels = new Uint8Array(cols * rows)
  return ({ depth, turn, light, x, y }, wave) => {
    const [mx, my] = [cols / 2 + x * rows, rows / 2 + y * rows]
    const [wx, wy, front, left] = wave ? [cols / 2 + wave.x * rows, rows / 2 + wave.y * rows, wave.share * REACH, 1 - wave.share] : [0, 0, 0, 0]
    for (let row = 0, i = 0; row < rows; row++) {
      const dy = (row + 0.5 - my) / rows
      for (let col = 0; col < cols; col++, i++) {
        const dx = (col + 0.5 - mx) / rows
        const r = sqrt(dx * dx + dy * dy) + 1e-4
        const angle = atan2(dy, dx)
        const u = log(r) / LN
        // The side of the outline that this dot is on: a straight one, bowed a little toward the circle.
        let within = (angle + turn - (u + depth) * TWIST) % SECTOR
        if (within < 0) within += SECTOR
        const side = cos(PI / 6) / cos(within - PI / 6)
        const v = u - log(side + (1 - side) * 0.25) / LN - depth
        const ledge = floor(v)
        const on = v - ledge
        // Bright where a ledge begins and out at its end, and less the further it is from the light.
        const facing = 0.5 + 0.5 * cos(angle - light + ledge * 0.55)
        const lit = facing * facing
        let value = (1 - on) * sqrt(1 - on) * (0.1 + 0.9 * lit) * 0.86 + exp(-(on * on) / 0.002) * (0.06 + 0.4 * lit)
        // The middle is deep, and dark.
        value *= max(0, 1 - exp(-(r * r) / 0.09))
        if (wave) {
          const [fx, fy] = [(col + 0.5 - wx) / rows, (row + 0.5 - wy) / rows]
          // Sharp in front, with a tail, and brightest on the ledges that it runs over.
          const off = sqrt(fx * fx + fy * fy) - front
          if (off < 0.06 && off > -0.4) value += (off > 0 ? exp(-(off * off) / 0.0006) : exp(off / 0.09)) * left * (0.35 + 0.65 * (1 - on))
        }
        const t = (value - BAYER[(row & 7) * 8 + (col & 7)]!) / 0.12 + 0.5
        levels[i] = t <= 0 ? 0 : (t >= 1 ? 1 : t * t * (3 - 2 * t)) * (0.3 + 0.7 * (value > 1 ? 1 : value)) * 255
      }
    }
    return levels
  }
}

/** Between two places. `share` from 0 to 1. */
export const between = (a: Camera, b: Camera, share: number): Camera => {
  const mix = (from: number, to: number) => from + (to - from) * share
  // On the way it swings out a little: a straight line looks like a slide.
  const swing = sin(share * PI) * 0.03
  return { depth: mix(a.depth, b.depth), turn: mix(a.turn, b.turn), light: mix(a.light, b.light), x: mix(a.x, b.x), y: mix(a.y, b.y) + swing }
}
