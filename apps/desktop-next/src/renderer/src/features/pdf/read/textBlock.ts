import type { Box, Glyph } from './glyphs'

// Smart zoom frames the paragraph at the pointer without growing over a callout, side note or adjacent column.
// See pdf_smart_zoom.rs (nexus #2967).

/** In sizes of the type: on a line, letters closer than this are one run; a gutter between columns is wider. */
const RUN_GAP = 1.2
/** A line's leading and a paragraph's, but not a heading's. */
const LINE_GAP = 0.9
const REACH = 2.5
const SAME_SIZE = 1.35
/** Ignore short labels and hanging numbers when checking for text beside the block. */
const BESIDE_EM = 3
/** How far adjacent text may overlap the edge, in em. */
const BESIDE_TOL_EM = 0.5

/** Where there is no text: 200%. */
const NO_TEXT = 2
/** A caption of one line does not fill the view. */
const MOST = 4
/** Pixels beside the block. */
const MARGIN = 12

interface Run {
  box: Box
  em: number
}
const around = (a: Box, b: Box): Box => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])]
const together = (a: Run, b: Run): Run => ({ box: around(a.box, b.box), em: Math.max(a.em, b.em) })
function sameLine({ box: a, em }: Run, { box: b, em: other }: Run): boolean {
  const across = Math.min(a[3], b[3]) - Math.max(a[1], b[1])
  return across >= 0.6 * Math.min(a[3] - a[1], b[3] - b[1]) && Math.max(b[0] - a[2], a[0] - b[2]) <= RUN_GAP * Math.min(em, other)
}
function runsOf(glyphs: readonly Glyph[]): Run[] {
  const next: Run[] = []
  for (const { text, box, em } of glyphs) {
    if (!text.trim() || !(box[2] > box[0] && box[3] > box[1])) continue
    const run = { box, em: em > 0 ? em : box[3] - box[1] }
    const last = next.at(-1)
    if (last && sameLine(last, run)) next[next.length - 1] = together(last, run)
    else next.push(run)
  }
  // A page that draws its words out of order leaves one line in pieces.
  const runs: Run[] = []
  for (const run of next) {
    const n = runs.findIndex((other) => sameLine(other, run))
    if (n < 0) runs.push(run)
    else runs[n] = together(runs[n]!, run)
  }
  return runs
}
function joins(block: Box, em: number, { box, em: own }: Run): boolean {
  if (own / em > SAME_SIZE || em / own > SAME_SIZE) return false
  if (Math.min(block[2], box[2]) - Math.max(block[0], box[0]) < 0.5 * Math.min(block[2] - block[0], box[2] - box[0])) return false
  return Math.max(box[1] - block[3], block[1] - box[3]) <= LINE_GAP * em
}

/** Whether growing to `grown` would take in text that stands beside the block or beside the run that grows it. */
function coversBeside(block: Box, run: Box, grown: Box, em: number, runs: readonly Run[], taken: readonly boolean[]): boolean {
  const tol = BESIDE_TOL_EM * em
  const apart = (a: Box, r: Box) => r[0] >= a[2] - tol || r[2] <= a[0] + tol
  return runs.some(({ box: r }, n) => {
    if (taken[n] || r[2] - r[0] < BESIDE_EM * em) return false
    if (!apart(block, r) && !apart(run, r)) return false
    return Math.max(r[0], grown[0]) < Math.min(r[2], grown[2]) && Math.max(r[1], grown[1]) < Math.min(r[3], grown[3])
  })
}

export function textBlock(glyphs: readonly Glyph[], x: number, y: number): Box | undefined {
  const away = ({ box: [l, t, r, b] }: Run) => Math.hypot(Math.max(l - x, x - r, 0), Math.max(t - y, y - b, 0))
  const runs = runsOf(glyphs)
  if (!runs.length) return
  const seed = runs.reduce((a, b) => (away(b) < away(a) ? b : a))
  if (away(seed) > REACH * seed.em) return
  let block = seed.box
  const taken = runs.map((run) => run === seed)
  const refused = runs.map(() => false)
  for (let grew = true; grew; ) {
    grew = false
    runs.forEach((run, n) => {
      if (taken[n] || refused[n] || !joins(block, seed.em, run)) return
      const grown = around(block, run.box)
      if (coversBeside(block, run.box, grown, seed.em, runs, taken)) {
        refused[n] = true
        return
      }
      taken[n] = true
      grew = true
      block = grown
    })
  }
  return block
}

/** A point of a page, in points, and where in the view it is, in pixels. */
export interface Pose {
  page: number
  scale: number
  at: readonly [x: number, y: number]
  shown: readonly [x: number, y: number]
}
/** The block across the view: in its middle if it fits, else with the line that was pointed at where it is. */
export function fitted(here: Pose, block: Box | undefined, [width, height]: readonly [number, number]): Pose {
  if (!block) return { ...here, scale: NO_TEXT }
  const scale = Math.min((width - 2 * MARGIN) / (block[2] - block[0]), MOST)
  const x = (block[0] + block[2]) / 2
  if ((block[3] - block[1]) * scale <= height - 2 * MARGIN) return { ...here, scale, at: [x, (block[1] + block[3]) / 2], shown: [width / 2, height / 2] }
  return { ...here, scale, at: [x, Math.min(Math.max(here.at[1], block[1]), block[3])], shown: [width / 2, Math.min(Math.max(here.shown[1], MARGIN), height - MARGIN)] }
}
/** Part of the way. The scale moves by ratio, so that it feels even. */
export function between(from: Pose, to: Pose, t: number): Pose {
  const mix = (a: readonly [number, number], b: readonly [number, number]) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] as const
  return { page: from.page, scale: from.scale * (to.scale / from.scale) ** t, at: mix(from.at, to.at), shown: mix(from.shown, to.shown) }
}
/** What one event of a wheel or a pinch multiplies the zoom by. A notch of a mouse is a tenth, a pinch follows the fingers. */
export const zoomOfWheel = ({ deltaY, deltaMode }: { deltaY: number; deltaMode: number }) => (deltaMode || Math.abs(deltaY) >= 50 ? 1.1 ** -Math.sign(deltaY) : Math.exp(-deltaY / 100))
