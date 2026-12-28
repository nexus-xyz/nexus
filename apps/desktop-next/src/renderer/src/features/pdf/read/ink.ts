import { type Pair, snap } from '@shared/pdfNotes'

// A stroke of the pen: smoothed as it is drawn, in points of what it is on (nexus #2834). The filter is the one-euro
// filter (Casiez, Roussel and Vogel, 2012): a slow hand loses its shake, and a fast one is not held back.

/** Cutoffs in Hz: at rest, and of the speed itself. `OPENS`: how fast the first grows with speed. */
const REST = 1
const SPEED = 1
const OPENS = 0.02
/** Pixels that the pointer moves before it counts. */
export const LEAST_STEP = 0.5
/** Pixels from a stroke at which the eraser takes it. */
export const REACH = 6

const mix = (cutoff: number, seconds: number) => 1 / (1 + 1 / (2 * Math.PI * cutoff) / seconds)

export class Stroke {
  points: Pair[] = []
  private last?: { at: number; point: Pair; speed: Pair }

  /** `step`: the least move that counts, in points. `at`: seconds. */
  to(point: Pair, at: number, step: number): void {
    const { last } = this
    if (!last) {
      this.last = { at, point, speed: [0, 0] }
      this.points.push(point)
      return
    }
    const time = Math.max(at - last.at, 1e-4)
    const a = mix(SPEED, time)
    const speed: Pair = [last.speed[0] + a * ((point[0] - last.point[0]) / time - last.speed[0]), last.speed[1] + a * ((point[1] - last.point[1]) / time - last.speed[1])]
    const b = mix(REST + OPENS * Math.hypot(...speed), time)
    const smooth: Pair = [last.point[0] + b * (point[0] - last.point[0]), last.point[1] + b * (point[1] - last.point[1])]
    this.last = { at, point: smooth, speed }
    const end = this.points.at(-1)!
    if (Math.hypot(smooth[0] - end[0], smooth[1] - end[1]) >= step) this.points = [...this.points, smooth]
  }
  /** It ends where the pen was lifted. A press alone is a dot. */
  end(point: Pair): Pair[] {
    const end = this.points.at(-1)
    const all = !end || Math.hypot(point[0] - end[0], point[1] - end[1]) > 0.01 ? [...this.points, point] : this.points
    const kept = all.map(([x, y]): Pair => [snap(x), snap(y)])
    return kept.length > 1 ? kept : [kept[0]!, [kept[0]![0] + 1 / 64, kept[0]![1]]]
  }
}

/** Between two segments. */
function apart(a: Pair, b: Pair, c: Pair, d: Pair): number {
  const cross = (o: Pair, p: Pair, q: Pair) => (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
  if (cross(a, b, c) * cross(a, b, d) < 0 && cross(c, d, a) * cross(c, d, b) < 0) return 0
  const far = ([x, y]: Pair, [x1, y1]: Pair, [x2, y2]: Pair) => {
    const [dx, dy] = [x2 - x1, y2 - y1]
    const t = Math.min(Math.max(((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy || 1), 0), 1)
    return Math.hypot(x - x1 - t * dx, y - y1 - t * dy)
  }
  return Math.min(far(a, c, d), far(b, c, d), far(c, a, b), far(d, a, b))
}
/** Whether the eraser, on its way from `from` to `to`, comes within `reach` of a stroke. */
export const touches = (stroke: readonly Pair[], from: Pair, to: Pair, reach: number) => stroke.some((point, n) => apart(from, to, stroke[Math.max(n - 1, 0)]!, point) <= reach)

/** A soft line through points (Catmull-Rom), one curve from each to the next: two handles and where it ends. */
export const curvesOf = (points: readonly Pair[]): [Pair, Pair, Pair][] =>
  points.slice(1).map((to, n) => {
    const from = points[n]!
    const [before, after] = [points[n - 1] ?? from, points[n + 2] ?? to]
    return [[from[0] + (to[0] - before[0]) / 6, from[1] + (to[1] - before[1]) / 6], [to[0] - (after[0] - from[0]) / 6, to[1] - (after[1] - from[1]) / 6], to]
  })
/** The same for a picture. */
export const pathOf = (points: readonly Pair[]): string => {
  const at = ([x, y]: Pair) => `${x.toFixed(2)} ${y.toFixed(2)}`
  return points[0] ? `M${at(points[0])}${curvesOf(points).map((curve) => `C${curve.map(at).join(' ')}`).join('') || 'h0'}` : ''
}
