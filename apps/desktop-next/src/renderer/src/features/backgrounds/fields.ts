import type { Art } from './choice'

// The pictures, drawn dot by dot. The first six come from the fields that GPUI's `backdrop_live.rs` draws them from (there
// after Nexus's own `assets/backgrounds/make`), with time in them. Meadow is this app's own:
//
// - Eclipse: the light slides along the planet's edge, the corona's rays turn, and the stars twinkle.
// - Lattice: the sphere turns on its axis.
// - Orbits: the planets go round the sun, the inner ones faster, and the sun breathes.
// - Convergence: light runs along the threads into the beam, and down the beam.
// - Moiré: one set of rings goes out and the other in, so what they make together sweeps.
// - Horizon: the floor's grid rolls toward the viewer, and the stars twinkle.
// - Meadow: waves of wind run through the grass, and clouds drift over a soft sky. Quiet enough to lie under frosted glass.
//   Coloured, its sky, clouds, hills and grass each have a colour of their own (`--color-meadow-*`), not the ink.
//
// The dots stay in their places, each a whole number of the screen's pixels, and each one fades with the field under it.
// A field has one value for each cell: 0 the ground, 1 the ink. What does not move is worked out once for a window.

/** The art's own size, and its dot cell in that. */
const W = 2400
const H = 1500
const CELL = 4
const TAU = Math.PI * 2
const { abs, atan2, ceil, cos, exp, floor, max, min, PI, round, sin, sqrt } = Math

export interface Grid {
  /** A cell's side and a dot's, in the screen's pixels. */
  cell: number
  dot: number
  cols: number
  rows: number
  /** The art's pixel at the grid's corner, and its pixels in a cell. */
  x: number
  y: number
  step: number
}

/** The dots over a room of `width` by `height`, in the screen's own pixels. The art covers the room, from its middle. */
export function gridOf(width: number, height: number): Grid {
  const cover = max(width / W, height / H, 1e-3)
  const cell = max(2, round(CELL * cover))
  return {
    cell,
    dot: max(1, min(cell - 1, round(cell * 0.75))),
    cols: ceil(width / cell),
    rows: ceil(height / cell),
    x: (W - width / cover) / 2,
    y: (H - height / cover) / 2,
    step: cell / cover,
  }
}

const clamp = (value: number, from = 0, to = 1) => (value < from ? from : value > to ? to : value)
const smoothstep = (from: number, to: number, value: number) => {
  const t = clamp((value - from) / (to - from))
  return t * t * (3 - 2 * t)
}
/** A cosine from a table, for what is asked of each dot in each frame: a third of the time, and nobody sees the rest. */
const TURN = 8192
const WAVE = Float32Array.from({ length: TURN }, (_, i) => cos((i / TURN) * TAU))
const PER = TURN / TAU
const wave = (angle: number) => WAVE[(angle * PER) & (TURN - 1)]!
/** `Math.hypot` is many times slower. */
const far = (x: number, y: number) => sqrt(x * x + y * y)
const bell = (value: number) => exp(-value * value)
/** Across and down from the art's middle, in art heights. */
const across = (x: number) => (x - W / 2) / H
const down = (y: number) => (y - H / 2) / H

/** A number from 0 to 1 for `index`, the same every time. */
function unit(index: number, salt: number): number {
  let x = Math.imul(index, 0x9e3779b9) ^ Math.imul(salt, 0x85ebca6b)
  x ^= x >>> 16
  x = Math.imul(x, 0x7feb352d)
  x ^= x >>> 15
  x = Math.imul(x, 0x846ca68b)
  x ^= x >>> 16
  return (x >>> 0) / 0xffffffff
}
const grain = (index: number) => (unit(index, 11) + unit(index, 12) + unit(index, 13) + unit(index, 14) - 2) * sqrt(3) * 0.035

/** The 8 by 8 thresholds of an ordered dither. */
export const BAYER = (() => {
  let all = [
    [0, 2],
    [3, 1],
  ]
  while (all.length < 8) all = [...all.map((row) => [...row.map((v) => 4 * v), ...row.map((v) => 4 * v + 2)]), ...all.map((row) => [...row.map((v) => 4 * v + 3), ...row.map((v) => 4 * v + 1)])]
  return Float32Array.from(all.flat(), (v) => (v + 0.5) / 64)
})()

function seeded(seed: bigint) {
  const all = 0xffffffffffffffffn
  let at = seed
  const next = () => {
    at = (at + 0x9e3779b97f4a7c15n) & all
    let z = at
    z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & all
    z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & all
    return Number((z ^ (z >> 31n)) >> 40n) / (1 << 24)
  }
  return {
    next,
    range: (from: number, to: number) => from + (to - from) * next(),
    normal(spread: number) {
      const a = max(next(), 1e-7)
      return sqrt(-2 * Math.log(a)) * cos(TAU * next()) * spread
    },
  }
}

type Field = (x: number, y: number) => number

function perCell(grid: Grid, field: Field): Float32Array {
  const out = new Float32Array(grid.cols * grid.rows)
  for (let row = 0, i = 0; row < grid.rows; row++) for (let col = 0; col < grid.cols; col++, i++) out[i] = field(grid.x + (col + 0.5) * grid.step, grid.y + (row + 0.5) * grid.step)
  return out
}
/** The mean of four points in a cell: a thin line does not fall between the middles. */
const mean = (grid: Grid, field: Field): Field => {
  const q = grid.step / 4
  return (x, y) => (field(x - q, y - q) + field(x + q, y - q) + field(x - q, y + q) + field(x + q, y + q)) / 4
}
/** The cells where `values` is over nothing, so that a frame leaves out the rest. */
const where = (values: (i: number) => boolean, count: number) => {
  const out: number[] = []
  for (let i = 0; i < count; i++) if (values(i)) out.push(i)
  return Uint32Array.from(out)
}
const cellAt = (grid: Grid, x: number, y: number) => {
  const col = floor((x - grid.x) / grid.step)
  const row = floor((y - grid.y) / grid.step)
  return col >= 0 && row >= 0 && col < grid.cols && row < grid.rows ? row * grid.cols + col : -1
}

/** Adds what moves to `out`, which holds the fixed part already. */
type Move = (t: number, out: Float32Array) => void
interface Parts {
  base: Float32Array
  move: Move
  /** Stars: about one cell in 1 / `chance`, where the sky is. */
  stars?: { chance: number; sky: (x: number, y: number) => boolean }
  /** What of the scene each cell shows, as an index into the art's colours. `move` writes it each frame. */
  parts?: Uint8Array
}

/** The parts of Meadow that its coloured version paints each in a colour of its own, in this order. */
export const MEADOW_PARTS = ['sky', 'cloud', 'hills', 'grass'] as const
const [SKY, CLOUD, HILLS, GRASS] = [0, 1, 2, 3]

function eclipse(grid: Grid): Parts {
  const [cx, cy, r0] = [0.55, 0.95, 0.95]
  const radius = (x: number, y: number) => far(across(x) - cx, down(y) - cy)
  const base = perCell(grid, (x, y) => {
    const r = radius(x, y)
    return r < r0 ? clamp(0.1 * exp(-(r0 - r) / 0.08)) - (r < r0 - 0.01 ? 0.2 : 0) : 0
  })
  const limb = perCell(grid, mean(grid, (x, y) => bell((radius(x, y) - r0) / 0.006)))
  const corona = perCell(grid, (x, y) => {
    const r = radius(x, y)
    return r > r0 ? exp(-(r - r0) / 0.22) * 0.7 : 0
  })
  const angle = perCell(grid, (x, y) => atan2(down(y) - cy, across(x) - cx))
  const lit = where((i) => limb[i]! >= 1e-3 || corona[i]! >= 1e-3, base.length)
  return {
    base,
    stars: { chance: 0.004, sky: (x, y) => radius(x, y) > r0 },
    move(t, out) {
      const sway = 2.2 + 0.55 * sin((TAU * t) / 22)
      for (const i of lit) {
        const a = angle[i]!
        const d = max(0, wave(a + sway))
        const light = d * sqrt(d)
        out[i]! += limb[i]! * light * 1.2 + corona[i]! * (0.3 + 0.7 * light) * (1 + 0.22 * wave(a * 11 - 0.35 * t - PI / 2))
      }
    },
  }
}

function lattice(grid: Grid): Parts {
  const [cx, cy, r0] = [0.42, 0.08, 0.62]
  const [turned, tilt] = [0.5, 0.45]
  const sphere = (x: number, y: number) => {
    const dx = (across(x) - cx) / r0
    const dy = (down(y) - cy) / r0
    const rr = dx * dx + dy * dy
    const z = sqrt(max(0, 1 - rr))
    const bx = dx * cos(turned) + z * sin(turned)
    const bz = -dx * sin(turned) + z * cos(turned)
    return { rr, lat: Math.asin(clamp(dy * cos(tilt) - bz * sin(tilt), -1, 1)), lon: atan2(bx, dy * sin(tilt) + bz * cos(tilt)), light: 0.25 + 0.75 * clamp(-0.5 * dx - 0.6 * dy + 0.6 * z) }
  }
  const rim = mean(grid, (x, y) => bell((sqrt(sphere(x, y).rr) - 1) / 0.01))
  const base = perCell(grid, (x, y) => {
    const { rr, light } = sphere(x, y)
    return rim(x, y) * 0.7 + (rr < 1 ? 0.05 * light : 0)
  })
  const circles = perCell(grid, mean(grid, (x, y) => {
    const { rr, lat } = sphere(x, y)
    return rr < 1 ? exp(-(sin(lat * 9) ** 2) / 0.004) : 0
  }))
  const lon = perCell(grid, (x, y) => sphere(x, y).lon)
  const width = perCell(grid, (x, y) => cos(sphere(x, y).lat) ** 2 / 0.006)
  const shade = perCell(grid, (x, y) => {
    const { rr, light } = sphere(x, y)
    return rr < 1 ? light : 0
  })
  const lit = where((i) => shade[i]! > 0, base.length)
  return {
    base,
    move(t, out) {
      // One turn in two minutes.
      const turn = (TAU * t) / 120
      for (const i of lit) {
        const s = wave((lon[i]! - turn) * 9 - PI / 2)
        const off = s * s * width[i]!
        out[i]! += max(circles[i]!, off > 7 ? 0 : exp(-off)) * shade[i]! * 0.95
      }
    },
  }
}

function orbits(grid: Grid): Parts {
  const [cx, cy] = [0.35, 0.25]
  const rings = [0.25, 0.42, 0.62, 0.86, 1.15, 1.5]
  const lines = mean(grid, (x, y) => {
    let sum = 0
    for (const [i, a] of rings.entries()) sum += bell((far((across(x) - cx) / a, (down(y) - cy) / (a * 0.32)) - 1) / (0.004 / a)) * (0.9 - 0.1 * i)
    return sum
  })
  const base = perCell(grid, (x, y) => lines(x, y) + exp(-((across(x) - cx) ** 2 + (down(y) - cy) ** 2) / 0.05) * 0.25)
  const blob = (out: Float32Array, u0: number, v0: number, spread: number, bright: number) => {
    const [x0, y0, reach] = [W / 2 + u0 * H, H / 2 + v0 * H, 3 * sqrt(spread) * H]
    const span = (at: number, start: number, count: number) => [max(0, floor((at - reach - start) / grid.step)), min(count, ceil((at + reach - start) / grid.step))] as const
    const [left, right] = span(x0, grid.x, grid.cols)
    const [top, bottom] = span(y0, grid.y, grid.rows)
    for (let row = top; row < bottom; row++)
      for (let col = left; col < right; col++) {
        const u = across(grid.x + (col + 0.5) * grid.step) - u0
        const v = down(grid.y + (row + 0.5) * grid.step) - v0
        out[row * grid.cols + col]! += bright * exp(-(u * u + v * v) / spread)
      }
  }
  return {
    base,
    stars: { chance: 0.003, sky: () => true },
    move(t, out) {
      blob(out, cx, cy, 0.004, 1 + 0.15 * sin((TAU * t) / 6))
      for (const [i, a] of rings.entries()) {
        // Kepler's third law: the innermost goes round in 30 seconds.
        const at = i * 1.3 + 0.6 + (TAU * t) / (30 * (a / rings[0]!) ** 1.5)
        blob(out, cx + a * cos(at), cy + a * 0.32 * sin(at), 0.0004 + 0.0002 * i, 1.2)
      }
    },
  }
}

function convergence(grid: Grid): Parts {
  const [gw, gh] = [600, 375]
  const [fx, fy] = [gw * 0.8, gh * 0.5]
  const count = grid.cols * grid.rows
  const random = seeded(11n)
  const drawn = new Float32Array(count)
  const last = new Int32Array(count).fill(-1)
  interface Thread {
    at(t: number): readonly [number, number]
    period: number
    offset: number
  }
  const threads: Thread[] = []
  for (let i = 0; i < 420; i++) {
    const x0 = random.range(-0.1, 0.3) * gw
    const y0 = fy + clamp(random.normal(0.55), -1.4, 1.4) * gh
    const bend = random.range(2.4, 3.4)
    const [often, phase, much] = [random.range(1, 3), random.range(0, 6.3), random.normal(0.012)]
    const at = (t: number) => {
      const wave = sin(t * PI * often + phase) * much * gh * (1 - t)
      return [(x0 + (fx - x0) * t) * CELL + CELL / 2, (y0 + (fy - y0) * (1 - (1 - t) ** bend) + wave) * CELL + CELL / 2] as const
    }
    const thread = { at, period: 6 + 5 * random.next(), offset: random.next() }
    for (let step = 0; step < 2400; step++) {
      const [x, y] = at(step / 2399)
      const cell = cellAt(grid, x, y)
      if (cell < 0 || last[cell] === i) continue
      last[cell] = i
      drawn[cell]! += 0.55 + 0.45 * clamp(x / CELL / gw)
    }
    // A few of them carry light.
    if (i % 4 === 0) threads.push(thread)
  }
  const beam: [cell: number, strength: number, along: number][] = []
  let i = 0
  const base = perCell(grid, (x, y) => {
    const cell = i++
    const [xx, yy] = [x / CELL - 0.5, y / CELL - 0.5]
    const right = 1 / (1 + exp(clamp(-(xx - fx) / 3, -50, 50)))
    const line = abs(yy - fy) < 0.6 ? right : 0
    const glow = bell((yy - fy) / 4) * right * 0.35
    if (right > 0.05 && abs(yy - fy) < 3) beam.push([cell, min(1, line + glow), xx])
    return clamp((1 - exp(-drawn[cell]! * 0.9)) * 0.75 + line + glow + exp(-(((xx - fx) / 55) ** 2 + ((yy - fy) / 22) ** 2)) * 0.6) * clamp(0.1 + xx / (gw * 0.45))
  })
  const light = new Float32Array(count)
  return {
    base,
    move(t, out) {
      light.fill(0)
      for (const { at, period, offset } of threads) {
        const head = (t / period + offset) % 1
        for (let j = 0; j < 80; j++) {
          const place = head - j * 0.0014
          if (place < 0) break
          const [x, y] = at(place)
          const cell = cellAt(grid, x, y)
          if (cell >= 0) light[cell] = max(light[cell]!, exp(-j / 22) * clamp(0.45 + x / CELL / (gw * 0.45)))
        }
      }
      for (const [cell, strength, along] of beam) light[cell] = max(light[cell]!, 0.35 * strength * max(0, sin((along - 30 * t) / 5)) ** 6)
      for (let cell = 0; cell < count; cell++) out[cell] = min(1, out[cell]! + light[cell]!)
    },
  }
}

function moire(grid: Grid): Parts {
  const env = perCell(grid, (x, y) => exp(-((x - W * 0.74) ** 2 + (y - H * 0.33) ** 2) / (2 * (W * 0.33) ** 2)) * 1.1)
  const one = perCell(grid, (x, y) => far(x - W * 0.7, y - H * 0.3) / 9)
  const two = perCell(grid, (x, y) => far(x - W * 0.78, y - H * 0.36) / 9)
  const lit = where((i) => env[i]! > 0.003, env.length)
  return {
    base: new Float32Array(env.length),
    move(t, out) {
      for (const i of lit) out[i] = (0.5 + 0.5 * wave(one[i]! - 0.8 * t)) * (0.5 + 0.5 * wave(two[i]! + 0.55 * t)) * env[i]!
    },
  }
}

function horizon(grid: Grid): Parts {
  const [line, middle] = [H * 0.6, W / 2]
  const base = perCell(grid, mean(grid, (x, y) => {
    const off = abs(y - line)
    return (bell((y - line) / 3.5) + exp(-off / 90) * 0.3 + exp(-off / 300) * 0.12) * bell((x - middle) / (W * 0.42))
  }))
  // The lines that run to the vanishing point stay put.
  const floorLines = perCell(grid, mean(grid, (x, y) => {
    if (y <= line) return 0
    const spacing = 4 + (296 * (y - line)) / (H * 1.6 - line)
    return 0.86 * bell(abs(x - middle - clamp(round((x - middle) / spacing), -40, 40) * spacing) / 2.4)
  }))
  const fade = perCell(grid, (_, y) => (y > line ? clamp((y - line) / (H * 0.25)) ** 1.2 : 0))
  return {
    base,
    stars: { chance: 0.0035, sky: (_, y) => y < line },
    move(t, out) {
      const breath = 1 + 0.08 * sin((TAU * t) / 7)
      // The cross lines come toward the viewer, one spacing every 2.5 seconds. A new one fades in at the horizon.
      const shift = (t / 2.5) % 1
      for (let row = 0, i = 0; row < grid.rows; row++) {
        const y = grid.y + (row + 0.5) * grid.step
        let cross = 0
        if (y > line + 0.5) {
          const k = (660 / (y - line) - 0.1) / 0.9 + shift
          const n = round(k)
          cross = 0.9 * bell((abs(k - n) * 0.9) / (660 / (y - line) ** 2) / 3.2) * smoothstep(10.8, 9.6, (n - shift) * 0.9)
        }
        for (let col = 0; col < grid.cols; col++, i++) out[i] = out[i]! * breath + max(floorLines[i]!, cross) * fade[i]! * 0.9
      }
    },
  }
}

function meadow(grid: Grid, coloured = false): Parts {
  const { cols, rows, step } = grid
  // The near edge of the far hills, and the far edge of the grass.
  const hills = (x: number) => H * 0.53 + 34 * sin(x / 760 + 2.4) + 16 * sin(x / 330)
  const edge = (x: number) => H * 0.6 + 22 * sin(x / 520 + 0.8) + 12 * sin(x / 230 + 2.1)
  // The sky is deepest overhead and clears toward the hills. Under the blades, a light ground. Coloured, the sky and the
  // hills have more dots, and the clouds more than the sky round them: in one ink they are shades of it, in colour they
  // must be seen as sky, clouds and hills.
  const [sky, clears, far, puffed] = coloured ? [0.19, 0.08, 0.3, 0.26] : [0.09, 0.07, 0.07, 0.15]
  const base = perCell(grid, (x, y) => (y < hills(x) ? sky - clears * smoothstep(H * 0.05, H * 0.5, y) : y < edge(x) ? far : 0.11))
  const ground = Uint8Array.from(perCell(grid, (x, y) => (y < hills(x) ? SKY : y < edge(x) ? HILLS : GRASS)))
  const parts = new Uint8Array(ground.length)

  // Clouds: heaps of puffs with flat feet, on a band that repeats every `PERIOD` and drifts by.
  const PERIOD = 3000
  const random = seeded(23n)
  const puffs: [x: number, y: number, r: number, foot: number][] = []
  for (let c = 0; c < 5; c++) {
    const [x0, foot, size] = [(c + random.range(-0.2, 0.2)) * (PERIOD / 5), random.range(H * 0.14, H * 0.4), random.range(0.6, 1.15)]
    // Taller in the middle of the heap, as a cumulus is.
    for (let p = 0; p < 8; p++) {
      const off = random.range(-1, 1)
      const r = (40 + 50 * (1 - abs(off))) * size * random.range(0.8, 1.2)
      puffs.push([x0 + off * 170 * size, foot - r * (0.4 + 0.9 * (1 - abs(off))), r, foot])
    }
  }
  const cloud = (x: number, y: number) => {
    let sum = 0
    for (const [px, py, r, foot] of puffs) {
      const dx = x - px - PERIOD * round((x - px) / PERIOD)
      const dy = y - py
      if (abs(dx) < 3 * r && abs(dy) < 3 * r) sum += exp(-(dx * dx + dy * dy) / (r * r)) * smoothstep(foot + 10, foot - 25, y)
    }
    return smoothstep(0.35, 0.8, sum) * puffed
  }
  const span = ceil(PERIOD / step)
  const pitch = PERIOD / span
  const skyRows = clamp(ceil((H * 0.45 - grid.y) / step), 0, rows)
  const band = new Float32Array(skyRows * span)
  for (let row = 0, i = 0; row < skyRows; row++) for (let c = 0; c < span; c++, i++) band[i] = cloud(c * pitch, grid.y + (row + 0.5) * step)

  // Blades of grass, rooted from the far edge to below the window: small and many far off, tall near. In cells.
  const blades: [col: number, row: number, height: number, width: number, lean: number, flex: number, phase: number, ink: number, x: number][] = []
  const grow = seeded(7n)
  // In tufts: a few blades from one root, fanned out.
  for (let tuft = 0; tuft < 480; tuft++) {
    const [x0, z] = [grow.range(-120, W + 120), grow.next() ** 1.25]
    const y = edge(x0) + (H + 30 - edge(x0)) * z
    const [tall, many] = [10 + 260 * z ** 1.5, 2 + floor(grow.next() * 4)]
    for (let b = 0; b < many; b++) {
      const x = x0 + grow.normal(4 + 10 * z)
      const height = tall * grow.range(0.5, 1.1)
      const [lean, flex, phase, ink] = [((b + 0.5) / many - 0.5) * 0.9 + grow.normal(0.08), grow.range(0.7, 1.2), grow.range(0, TAU), (0.5 + 0.2 * z) * grow.range(0.85, 1.1)]
      const [col, row] = [(x - grid.x) / step, (y - grid.y) / step]
      if (col < -height / step || col > cols + height / step || row - height / step > rows) continue
      blades.push([col, row, height / step, max(0.5, (2 + 7 * z) / step), lean, flex, phase, ink, x])
    }
  }

  // The wind: two waves that run to the right, one each four seconds or so, one slower.
  const [k1, w1, k2, w2] = [TAU / 1100, (TAU / 1100) * 260, TAU / 2300, (TAU / 2300) * 170]
  return {
    base,
    parts,
    move(t, out) {
      parts.set(ground)
      const drift = t * 7
      for (let row = 0, i = 0; row < skyRows; row++) {
        const line = row * span
        let u = (grid.x + 0.5 * step - drift) / pitch
        u -= span * floor(u / span)
        for (let col = 0; col < cols; col++, i++) {
          const c = u | 0
          const a = band[line + c]!
          const puff = a + (band[line + (c + 1 === span ? 0 : c + 1)]! - a) * (u - c)
          out[i]! += puff
          // Where the cloud is more than the sky under it.
          if (puff > 0.03) parts[i] = CLOUD
          u += step / pitch
          if (u >= span) u -= span
        }
      }
      for (const [col, root, height, width, lean, flex, phase, ink, x] of blades) {
        const g = 0.5 + 0.325 * wave(x * k1 - t * w1) + 0.175 * wave(x * k2 - t * w2 + 1)
        const gust = g * g
        const bend = lean + flex * (0.08 + 0.4 * gust) + 0.03 * wave(1.9 * t + phase)
        const tall = height * (1 - 0.3 * bend * bend)
        const sheen = ink * (0.85 + 0.3 * gust)
        const high = max(0, floor(root - tall))
        const reach = bend * height
        for (let row = min(rows - 1, floor(root)); row >= high; row--) {
          // From the root up: it tapers, pales a little toward its tip, and bends more there.
          const s = clamp((root - row - 0.5) / tall)
          const middle = col + reach * s * s
          const half = 0.5 * width * (1 - s) + 0.25
          const value = sheen * (1 - 0.35 * s)
          const right = min(cols - 1, floor(middle + half))
          for (let c = max(0, floor(middle - half)), i = row * cols + c; c <= right; c++, i++)
            if (out[i]! < value) {
              out[i] = value
              parts[i] = GRASS
            }
        }
      }
    },
  }
}

const ARTS: Record<Art, (grid: Grid, coloured: boolean) => Parts> = { eclipse, lattice, orbits, convergence, moire, horizon, meadow }

/** How much ink each dot has at `seconds`, 0 to 255, and for an art with colours, which of them (`parts`, of the same frame). */
export type Levels = ((seconds: number) => Uint8Array) & { parts?: Uint8Array }

/** Draws `art` over `grid`, `coloured` if it has colours. The answer is written over by the next. */
export function drawer(art: Art, grid: Grid, coloured = false): Levels {
  if (!Object.hasOwn(ARTS, art)) throw new Error('There is no such picture.')
  const { base, move, stars, parts } = ARTS[art](grid, coloured)
  const count = base.length
  const field = new Float32Array(count)
  const grains = new Float32Array(count)
  const thresholds = new Float32Array(count)
  const levels = new Uint8Array(count)
  const sky: [cell: number, bright: number, phase: number][] = []
  for (let row = 0, i = 0; row < grid.rows; row++)
    for (let col = 0; col < grid.cols; col++, i++) {
      grains[i] = grain(i)
      thresholds[i] = BAYER[(row % 8) * 8 + (col % 8)]!
      if (stars && unit(i, 1) < stars.chance && stars.sky(grid.x + (col + 0.5) * grid.step, grid.y + (row + 0.5) * grid.step)) sky.push([i, 0.3 + 0.6 * unit(i, 2), TAU * unit(i, 3)])
    }
  const levelsAt = (seconds: number) => {
    field.set(base)
    move(seconds, field)
    for (const [cell, bright, phase] of sky) field[cell]! += bright * (0.55 + 0.45 * sin(1.3 * seconds + phase))
    for (let i = 0; i < count; i++) {
      const value = clamp(field[i]! + grains[i]!)
      // A dot lights where the field passes its threshold, over a narrow soft band: a shape moves smoothly through them.
      const t = clamp((value - thresholds[i]!) / 0.09 + 0.5)
      levels[i] = t === 0 ? 0 : t * t * (3 - 2 * t) * (0.35 + 0.65 * value) * 255
    }
    return levels
  }
  return Object.assign(levelsAt, { parts })
}
