// A picture that is pixel art drawn bigger (each art pixel a block of screen pixels) rebuilt at its own resolution, as
// a theme's background keeps it (backgrounds/pixel/scene.ts). The blocks need not be whole: art upscaled by 5.5, or
// made by a model that drew it on a slightly uneven grid, has blocks 5 and 6 pixels wide. The grid is where the colour
// changes most: the period and phase whose lines fall on the strongest edges, the same for both axes.

/** RGBA, 8 bits a sample, row by row. */
export interface Picture {
  width: number
  height: number
  data: Uint8ClampedArray
}

export interface Grid {
  /** Picture pixels to one art pixel. */
  period: number
  /** Where the first line is, in picture pixels (an edge between pixel `x` and `x + 1` is at `x`). */
  x: number
  y: number
}

/** The art's bounds, in art pixels: `size` in the theme rules. */
export const SIZE = { minimum: 64, width: 512, height: 288 } as const
const PERIODS = { low: 2, high: 16, step: 0.01 }
/** A grid's lines on each axis are at least this clear (the mean edge on them over the mean of all, less one)… */
const CLEAR = 0.8
/** …and hold at least this share of what a perfect grid of their period would. */
const SHARE = 0.4
/** Fewest lines an axis has for its score to count. */
const LINES = 6

/** How much the colour changes between each pair of neighbouring columns (`across`) or rows. */
function edges({ width, height, data }: Picture, across: boolean): Float64Array {
  const n = (across ? width : height) - 1
  const out = new Float64Array(Math.max(0, n))
  for (let y = 0; y < height - (across ? 0 : 1); y++)
    for (let x = 0; x < width - (across ? 1 : 0); x++) {
      const [a, b] = [(y * width + x) * 4, across ? (y * width + x + 1) * 4 : ((y + 1) * width + x) * 4]
      out[across ? x : y]! += Math.abs(data[a]! - data[b]!) + Math.abs(data[a + 1]! - data[b + 1]!) + Math.abs(data[a + 2]! - data[b + 2]!)
    }
  return out
}

/** The lines of a grid of `period` from `phase` over `n` edges. */
function lines(n: number, period: number, phase: number): number[] {
  const out: number[] = []
  for (let k = 0; ; k++) {
    const at = Math.round(phase + k * period)
    if (at >= n) return out
    if (at >= 0) out.push(at)
  }
}

/**
 * The best phase for `period` over `signal` (each edge over the mean): how clear its lines are (their mean, less one)
 * and the share of all the change that lies on them.
 */
function bestPhase(signal: Float64Array, period: number): { phase: number; score: number; share: number } {
  let best = { phase: 0, score: -Infinity, share: 0 }
  for (let phase = 0; phase < period; phase += 0.25) {
    const on = lines(signal.length, period, phase)
    if (on.length < LINES) continue
    let sum = 0
    for (const at of on) sum += signal[at]!
    const score = sum / on.length - 1
    if (score > best.score) best = { phase, score, share: sum / signal.length }
  }
  return best
}

const normal = (signal: Float64Array) => {
  const mean = signal.reduce((sum, value) => sum + value, 0) / Math.max(1, signal.length)
  return mean > 0 ? signal.map((value) => value / mean) : null
}

/**
 * The grid of a `period` the person gave, for a picture whose grid is too uneven or too soft to be found: lines where the
 * edges are strongest for that period, or from the corner when there are none.
 */
export function gridAt(picture: Picture, period: number): Grid {
  const phase = (signal: Float64Array | null) => {
    const best = signal && bestPhase(signal, period)
    return best && Number.isFinite(best.score) ? best.phase : period - 1
  }
  return { period, x: phase(normal(edges(picture, true))), y: phase(normal(edges(picture, false))) }
}

/** The art's pixel grid in `picture`, or null when it is no pixel art drawn bigger. */
export function findGrid(picture: Picture): Grid | null {
  const [across, down] = [normal(edges(picture, true)), normal(edges(picture, false))]
  if (!across || !down) return null
  const scored: { period: number; x: number; y: number; share: number }[] = []
  const high = Math.min(PERIODS.high, Math.min(across.length, down.length) / LINES)
  for (let period = PERIODS.low; period <= high; period = Math.round((period + PERIODS.step) * 100) / 100) {
    const [x, y] = [bestPhase(across, period), bestPhase(down, period)]
    // On a true grid nearly all the change is on its lines: their mean is up to `period` times the mean of all. A
    // grid that holds less than a share of it on both axes is chance.
    const least = Math.max(CLEAR, SHARE * (period - 1))
    if (x.score >= least && y.score >= least) scored.push({ period, x: x.phase, y: y.phase, share: (x.share + y.share) / 2 })
  }
  if (!scored.length) return null
  // The true grid's lines hold nearly all the change, and so do those of half its period, which has every line of it
  // and more; twice its period has only every other one. So the largest period whose lines hold nearly as much as the
  // best wins, at its own best within a few percent.
  const most = Math.max(...scored.map(({ share }) => share))
  const largest = scored.findLast(({ share }) => share >= most * 0.85)!
  const near = scored.filter(({ period }) => Math.abs(period - largest.period) <= largest.period * 0.06)
  const best = near.reduce((a, b) => (b.share > a.share ? b : a))
  return { period: best.period, x: best.x, y: best.y }
}

/** The art pixels' spans along one axis: [first, last] picture pixels, a part at either end only when it is almost whole. */
function spans(n: number, period: number, phase: number): [number, number][] {
  const cuts = lines(n - 1, period, phase)
  const out: [number, number][] = []
  const keep = (from: number, to: number) => to - from + 1 >= period * 0.75 && out.push([from, to])
  keep(0, cuts[0]!)
  for (let k = 1; k < cuts.length; k++) out.push([cuts[k - 1]! + 1, cuts[k]!])
  keep(cuts.at(-1)! + 1, n - 1)
  return out
}

/** The middle half of a span: what the art pixel is, away from blurred or uneven edges. */
const middle = ([from, to]: [number, number]): [number, number] => {
  const margin = Math.floor((to - from + 1) * 0.25)
  return [from + margin, Math.max(from + margin, to - margin)]
}

/** `picture` at its art's own resolution: each art pixel takes the most common colour of the middle of its block. */
export function rebuild(picture: Picture, grid: Grid): Picture {
  const [columns, rows] = [spans(picture.width, grid.period, grid.x), spans(picture.height, grid.period, grid.y)]
  const out: Picture = { width: columns.length, height: rows.length, data: new Uint8ClampedArray(columns.length * rows.length * 4) }
  const counts = new Map<number, { n: number; r: number; g: number; b: number }>()
  rows.forEach((row, j) => {
    const [y0, y1] = middle(row)
    columns.forEach((column, i) => {
      const [x0, x1] = middle(column)
      counts.clear()
      for (let y = y0; y <= y1; y++)
        for (let x = x0; x <= x1; x++) {
          const at = (y * picture.width + x) * 4
          const [r, g, b] = [picture.data[at]!, picture.data[at + 1]!, picture.data[at + 2]!]
          // Near-equal shades count as one colour.
          const key = ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3)
          const one = counts.get(key) ?? { n: 0, r: 0, g: 0, b: 0 }
          counts.set(key, { n: one.n + 1, r: one.r + r, g: one.g + g, b: one.b + b })
        }
      let top = { n: 0, r: 0, g: 0, b: 0 }
      for (const one of counts.values()) if (one.n > top.n) top = one
      out.data.set([Math.round(top.r / top.n), Math.round(top.g / top.n), Math.round(top.b / top.n), 255], (j * out.width + i) * 4)
    })
  })
  return out
}

/** Whether `width` by `height` art pixels are within the bounds a background keeps. */
export const fits = (width: number, height: number) => width >= SIZE.minimum && height >= SIZE.minimum && width <= SIZE.width && height <= SIZE.height

/** How many art pixels wide a picture with no grid to find is rebuilt: what pixel art of a window's background has. */
export const GUESSED_WIDTH = 256

/**
 * The art of a picture the person chose: rebuilt on its grid when it is pixel art drawn bigger, else as it is when it
 * is within a background's bounds. A larger picture whose grid can't be found (one a model drew on an uneven grid, or
 * soft) is rebuilt on cells of its width over `GUESSED_WIDTH`, or larger if it is tall, so that it fits: the person is
 * never asked for a pixel size. Throws in words when the art does not end within the bounds.
 */
export function artOf(picture: Picture): { art: Picture; period: number | null; guessed: boolean } {
  const found = findGrid(picture)
  const guessed = !found && (picture.width > SIZE.width || picture.height > SIZE.height)
    ? gridAt(picture, Math.max(picture.width / GUESSED_WIDTH, picture.height / SIZE.height))
    : null
  const grid = found ?? guessed
  const art = grid ? rebuild(picture, grid) : picture
  if (fits(art.width, art.height)) return { art, period: grid?.period ?? null, guessed: !!guessed }
  const rebuilt = grid ? ` once rebuilt on a ${Math.round(grid.period * 100) / 100}-pixel grid` : ''
  const want = art.width < SIZE.minimum || art.height < SIZE.minimum ? `at least ${SIZE.minimum}×${SIZE.minimum}` : `at most ${SIZE.width}×${SIZE.height}`
  throw new Error(`This picture is ${art.width}×${art.height} art pixels${rebuilt}. A background is ${want}: choose another picture.`)
}
