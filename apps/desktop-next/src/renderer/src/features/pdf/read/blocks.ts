import type { Box, Glyph } from './glyphs'
import { captionKind } from './preview'
import { glyphAt, lineBoxes, parted, type Span } from './text'

// A page's text in blocks: nearby lines of a like size. Columns read left to right between full-width blocks, a margin
// note after the text beside it, and a drag takes a note or a caption only at one of its ends (pdf_blocks.rs).

/** A main column spans this share of the widest column. */
const MAIN_SHARE = 0.6
/** Groups of fewer lines (an author line) make no column. */
const COLUMN_LINES = 3
/** How far, in em, a block may overlap a column's edge and still be beside it. */
const MARGIN_TOL_EM = 0.5
/** A one-line block this close left of body text is its hanging number, not a margin note. */
const HANGING_EM = 1.5
/** A drag enters an aside when the pointer is this near it, in its em. */
const ENTER_PAD_EM = 0.3
/** A group lying this much inside a larger one (a script, an accent) joins it. */
const CONTAIN = 0.8
/** Fewer inked glyphs than this a line: scattered or turned text, no blocks. */
const MIN_GLYPHS_PER_RUN = 1.7
const MAX_GLYPHS = 20_000
const MAX_CONTAIN = 1500
/** A column gutter is wider than the gaps within a line; a paragraph's leading is under this; sizes alike within this. */
export const RUN_GAP_EM = 1.2
export const LINE_GAP_EM = 0.9
export const SAME_SIZE = 1.35
const ALGORITHM = /^Algorithm\.*\s+\d/

export type Kind = 'body' | 'margin' | 'caption' | 'running'
export const aside = (kind: Kind) => kind !== 'body'
export interface Block {
  box: Box
  kind: Kind
  /** Its positions in the reading order, `start` to `end` (not included). */
  start: number
  end: number
  em: number
}
type Rect = [number, number, number, number]
const union = (a: Box, b: Box): Rect => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])]
const across = (a: Box, b: Box) => Math.min(a[2], b[2]) - Math.max(a[0], b[0])
const down = (a: Box, b: Box) => Math.min(a[3], b[3]) - Math.max(a[1], b[1])
const area = (r: Box) => (r[2] - r[0]) * (r[3] - r[1])
const middle = (r: Box) => (r[1] + r[3]) / 2
const aligned = (a: Box, b: Box) => across(a, b) >= 0.5 * Math.min(a[2] - a[0], b[2] - b[0])
const similar = (a: number, b: number) => b / a >= 1 / SAME_SIZE && b / a <= SAME_SIZE
export const joins = (a: Box, em: number, b: Box, size: number) => similar(em, size) && aligned(a, b) && down(a, b) >= -LINE_GAP_EM * em
const topLeft = (a: Box, b: Box) => a[1] - b[1] || a[0] - b[0]

export interface LineRun {
  box: Rect
  em: number
  glyphs: number[]
}
const sameLine = (run: LineRun, r: Box, em: number) => down(run.box, r) >= 0.6 * Math.min(run.box[3] - run.box[1], r[3] - r[1]) && across(run.box, r) >= -RUN_GAP_EM * Math.min(run.em, em)

/** The page's lines: glyphs in a row, a gutter apart at most; a line drawn in pieces out of order is one. */
export function lineRuns(glyphs: readonly Glyph[]): LineRun[] {
  const pieces: LineRun[] = []
  glyphs.forEach(({ text, box, em: size }, n) => {
    const [l, t, r, b] = box
    if (!text.trim() || !box.every(Number.isFinite) || r <= l || b <= t) return
    const em = Number.isFinite(size) && size > 0 ? size : b - t
    const last = pieces.at(-1)
    if (last && sameLine(last, box, em)) {
      last.box = union(last.box, box)
      last.em = Math.max(last.em, em)
      last.glyphs.push(n)
    } else pieces.push({ box: [...box], em, glyphs: [n] })
  })
  const runs: LineRun[] = []
  for (const piece of pieces) {
    const run = runs.find((one) => sameLine(one, piece.box, piece.em))
    if (run) {
      run.box = union(run.box, piece.box)
      run.em = Math.max(run.em, piece.em)
      run.glyphs.push(...piece.glyphs)
    } else runs.push(piece)
  }
  return runs
}

interface Group {
  box: Rect
  em: number
  lines: number[]
  kind: Kind
}
function groupsOf(runs: readonly LineRun[]): Group[] {
  const parents = runs.map((_, n) => n)
  const root = (i: number): number => {
    while (parents[i] !== i) i = parents[i] = parents[parents[i]!]!
    return i
  }
  const sorted = runs.map((_, n) => n).sort((i, j) => topLeft(runs[i]!.box, runs[j]!.box))
  const reach = LINE_GAP_EM * Math.max(0, ...runs.map((run) => run.em))
  sorted.forEach((i, at) => {
    const a = runs[i]!
    for (let next = at + 1; next < sorted.length; next++) {
      const j = sorted[next]!
      const b = runs[j]!
      if (b.box[1] > a.box[3] + reach) break
      if (joins(a.box, a.em, b.box, b.em) || joins(b.box, b.em, a.box, a.em)) parents[root(j)] = root(i)
    }
  })
  const ids = new Map<number, number>()
  const groups: Group[] = []
  for (const i of sorted) {
    const run = runs[i]!
    let id = ids.get(root(i))
    if (id === undefined) {
      ids.set(root(i), (id = groups.length))
      groups.push({ box: [...run.box], em: run.em, lines: [], kind: 'body' })
    }
    const group = groups[id]!
    group.box = union(group.box, run.box)
    group.lines.push(i)
  }
  for (const group of groups) group.em = runs[group.lines.reduce((a, b) => (runs[b]!.glyphs.length > runs[a]!.glyphs.length ? b : a))]!.em
  if (groups.length <= MAX_CONTAIN) mergeContained(groups)
  return groups.filter((group) => group.lines.length)
}
function mergeContained(groups: Group[]) {
  const ids = groups.map((_, n) => n).sort((i, j) => area(groups[i]!.box) - area(groups[j]!.box))
  ids.forEach((i, at) => {
    const a = groups[i]!.box
    let best: number | undefined
    let threshold = CONTAIN * area(a)
    for (let next = at + 1; next < ids.length; next++) {
      const j = ids[next]!
      const b = groups[j]!.box
      const common = Math.max(across(a, b), 0) * Math.max(down(a, b), 0)
      if (common >= threshold && area(b) > area(a)) [best, threshold] = [j, common]
    }
    if (best !== undefined) {
      groups[best]!.lines.push(...groups[i]!.lines)
      groups[i]!.lines = []
      groups[best]!.box = union(a, groups[best]!.box)
    }
  })
}
function runText(run: LineRun, glyphs: readonly Glyph[]) {
  let text = ''
  run.glyphs.forEach((n, at) => {
    if (at && parted(glyphs[run.glyphs[at - 1]!]!, glyphs[n]!)) text += ' '
    text += glyphs[n]!.text
  })
  return text
}
function columnsOf(groups: readonly Group[], em: number): Rect[] {
  const candidates = groups.filter((group) => group.kind === 'body' && group.lines.length >= COLUMN_LINES && similar(em, group.em)).map((group) => group.box)
  candidates.sort((a, b) => a[0] - b[0])
  const columns: Rect[] = []
  for (const box of candidates) {
    const at = columns.findIndex((column) => aligned(column, box))
    if (at >= 0) columns[at] = union(columns[at]!, box)
    else columns.push([...box])
  }
  const widest = Math.max(0, ...columns.map((column) => column[2] - column[0]))
  return columns.filter((column) => column[2] - column[0] >= MAIN_SHARE * widest)
}
function classify(groups: Group[], columns: readonly Rect[], em: number) {
  if (!columns.length) return
  // A narrow equation symbol can fit inside the overlap tolerance.
  const outside = (r: Box) => columns.every((column) => across(r, column) <= MARGIN_TOL_EM * em && !((r[0] + r[2]) / 2 >= column[0] && (r[0] + r[2]) / 2 <= column[2]))
  for (const group of groups) {
    if (group.kind !== 'body' || !outside(group.box)) continue
    const hanging = group.lines.length === 1 && groups.some((other) => other.box[0] - group.box[2] >= 0 && other.box[0] - group.box[2] <= HANGING_EM * em && middle(group.box) >= other.box[1] && middle(group.box) <= other.box[3] && !outside(other.box))
    if (!hanging) group.kind = 'margin'
  }
}
function columnOf(r: Box, columns: readonly Rect[]): number {
  let [best, most, nearest] = [0, 0, Infinity]
  columns.forEach((column, n) => {
    const width = across(r, column)
    const distance = Math.abs(r[0] + r[2] - column[0] - column[2])
    if (width > most || (most === 0 && distance < nearest)) [best, most, nearest] = [n, Math.max(width, 0), distance]
  })
  return best
}
/** A full-width item ends a band; each band reads one column at a time; a margin note follows the item beside it. */
function readOrder(groups: readonly Group[], columns: readonly Rect[], em: number): number[] {
  const box = (i: number) => groups[i]!.box
  let items = groups.flatMap((group, n) => (group.kind !== 'margin' ? [n] : []))
  const margins = groups.flatMap((group, n) => (group.kind === 'margin' ? [n] : []))
  items.sort((a, b) => topLeft(box(a), box(b)))
  if (columns.length >= 2) {
    const wide = items.filter((i) => columns.filter((column) => across(box(i), column) > MARGIN_TOL_EM * em).length >= 2)
    const key = (i: number): [number, number] => {
      const k = wide.indexOf(i)
      if (k >= 0) return [k, columns.length]
      return [wide.filter((j) => middle(box(j)) < middle(box(i))).length, columnOf(box(i), columns)]
    }
    const keys = new Map(items.map((i) => [i, key(i)]))
    items = [...items].sort((a, b) => keys.get(a)![0] - keys.get(b)![0] || keys.get(a)![1] - keys.get(b)![1])
  }
  if (!margins.length) return items
  margins.sort((a, b) => topLeft(box(a), box(b)))
  const order: number[] = []
  const after: number[][] = items.map(() => [])
  for (const i of margins) {
    const r = box(i)
    let [beside, above] = [-1, -1]
    let [best, gap, bottom] = [0, Infinity, -Infinity]
    items.forEach((j, k) => {
      const b = box(j)
      const height = down(r, b)
      const distance = Math.max(-across(r, b), 0)
      if (height > best || (height > 0 && height === best && distance < gap)) [beside, best, gap] = [k, height, distance]
      if (b[3] <= r[1] && b[3] > bottom) [above, bottom] = [k, b[3]]
    })
    const k = beside >= 0 ? beside : above
    if (k >= 0) after[k]!.push(i)
    else order.push(i)
  }
  items.forEach((i, k) => order.push(i, ...after[k]!))
  return order
}

export class Blocks {
  static readonly NONE = new Blocks([], [], [])
  private constructor(
    private readonly order: readonly number[],
    private readonly ranks: readonly number[],
    readonly blocks: readonly Block[],
  ) {}

  static of(glyphs: readonly Glyph[]): Blocks {
    const n = glyphs.length
    if (!n || n > MAX_GLYPHS) return Blocks.NONE
    const runs = lineRuns(glyphs)
    const sizes = runs.flatMap((run) => run.glyphs.map((i) => (Number.isFinite(glyphs[i]!.em) && glyphs[i]!.em > 0 ? glyphs[i]!.em : run.em)))
    if (!runs.length || sizes.length < MIN_GLYPHS_PER_RUN * runs.length) return Blocks.NONE
    const em = [...sizes].sort((a, b) => a - b)[sizes.length >> 1]!
    const groups = groupsOf(runs)
    for (const group of groups) {
      const first = group.lines.map((i) => runs[i]!).reduce((a, b) => (topLeft(b.box, a.box) < 0 ? b : a))
      const label = runText(first, glyphs)
      if (captionKind(label) || ALGORITHM.test(label)) group.kind = 'caption'
    }
    const columns = columnsOf(groups, em)
    classify(groups, columns, em)
    const ids = readOrder(groups, columns, em)
    const owner = new Array<number>(n).fill(-1)
    const blocks: Block[] = ids.map((i, k) => {
      const group = groups[i]!
      for (const line of group.lines) for (const j of runs[line]!.glyphs) owner[j] = k
      return { box: group.box, kind: group.kind, start: 0, end: 0, em: group.em }
    })
    // Spaces and unsound glyphs go with the ink before them; each block keeps draw order.
    let previous = owner.find((k) => k >= 0)!
    for (let i = 0; i < n; i++) {
      if (owner[i]! < 0) owner[i] = previous
      previous = owner[i]!
      blocks[previous]!.end++
    }
    let offset = 0
    for (const block of blocks) [block.start, block.end, offset] = [offset, offset, offset + block.end]
    const order = new Array<number>(n)
    const ranks = new Array<number>(n)
    owner.forEach((k, i) => {
      const block = blocks[k]!
      order[block.end] = i
      ranks[i] = block.end++
    })
    return new Blocks(order, ranks, blocks)
  }

  get empty() {
    return !this.blocks.length
  }
  /** Glyph `glyph`'s place in the reading order. */
  rank(glyph: number): number | undefined {
    return this.ranks[glyph]
  }
  blockOf(glyph: number): number | undefined {
    const at = this.ranks[glyph]
    if (at === undefined) return
    let [low, high] = [0, this.blocks.length]
    while (low < high) {
      const mid = (low + high) >> 1
      if (this.blocks[mid]!.end <= at) low = mid + 1
      else high = mid
    }
    return low
  }
  glyphsOf(block: number): readonly number[] {
    const { start, end } = this.blocks[block]!
    return this.order.slice(start, end)
  }
  /** The glyph at reading position `at`. */
  glyphAt(at: number): number {
    return this.order[at] ?? at
  }

  /** Running lines depend on nearby pages. Split only the matching parts of each cached block for this drag. */
  private selectionBlocks(running: readonly Span[]): readonly Pick<Block, 'start' | 'end' | 'kind'>[] {
    if (!running.length) return this.blocks
    const matched = new Uint8Array(this.order.length)
    for (const [first, last] of running) matched.fill(1, first, last + 1)
    const parts: Pick<Block, 'start' | 'end' | 'kind'>[] = []
    for (const block of this.blocks) {
      let start = block.start
      while (start < block.end) {
        const head = matched[this.order[start]!]
        let end = start + 1
        while (end < block.end && matched[this.order[end]!] === head) end++
        parts.push({ start, end, kind: head ? 'running' : block.kind })
        start = end
      }
    }
    return parts
  }

  /** What a selection from `from` to `to` covers on a page of `count` glyphs (an end left out goes on to the page's
   * start or end): draw-order spans, in reading order, without the asides that hold neither end. A running line is kept
   * only by a selection that stays on this page and has an end in it: one across pages never takes a head or a foot. */
  runs(from: number | undefined, to: number | undefined, count: number, running: readonly Span[] = []): Span[] {
    if (!count) return []
    const end = count - 1
    const a = Math.min(from ?? 0, end)
    const b = Math.min(to ?? end, end)
    if (this.ranks.length !== count) return [[Math.min(a, b), Math.max(a, b)]]
    const x = from === undefined ? 0 : (this.rank(a) ?? 0)
    const y = to === undefined ? end : (this.rank(b) ?? end)
    const onePage = from !== undefined && to !== undefined
    const out: [number, number][] = []
    for (const block of this.selectionBlocks(running)) {
      const holds = (at: number) => at >= block.start && at < block.end
      const head = block.kind === 'running'
      if (head && !onePage) continue
      // Infinity means through the page, without pointing at its footer.
      const endsHere = to !== undefined && holds(y) && (to < count || !head)
      if (aside(block.kind) && !(from !== undefined && holds(x)) && !endsHere) continue
      const [lo, hi] = [Math.max(block.start, Math.min(x, y)), Math.min(block.end, Math.max(x, y) + 1)]
      for (let at = lo; at < hi; at++) {
        const i = this.order[at]!
        const last = out.at(-1)
        if (last && last[1] + 1 === i) last[1] = i
        else out.push([i, i])
      }
    }
    return out
  }

  /** Where a drag ends at a point: the glyph there, without snapping across a gutter to an aside it has not reached. */
  focusAt(glyphs: readonly Glyph[], anchor: number | undefined, x: number, y: number): number | undefined {
    const nearest = glyphAt(glyphs, x, y)
    if (nearest === undefined) return
    const inside = ([l, t, r, b]: Box, pad: number) => x >= l - pad && x <= r + pad && y >= t - pad && y <= b + pad
    if (this.ranks.length !== glyphs.length || inside(glyphs[nearest]!.box, 0)) return nearest
    const target = this.blocks.reduce<number | undefined>((best, block, n) => (inside(block.box, ENTER_PAD_EM * block.em) && (best === undefined || area(block.box) < area(this.blocks[best]!.box)) ? n : best), undefined)
    const origin = anchor === undefined ? undefined : this.blockOf(anchor)
    const allowed = (n: number) => (target === undefined ? n === origin || !aside(this.blocks[n]!.kind) : n === target)
    const own = this.blockOf(nearest)
    if (own !== undefined && allowed(own)) return nearest
    const distance = (i: number) => {
      const [l, t, r, b] = glyphs[i]!.box
      return Math.max(l - x, x - r, 0) + 4 * Math.max(t - y, y - b, 0)
    }
    let best: number | undefined
    this.blocks.forEach((_, n) => {
      if (!allowed(n)) return
      for (const i of this.glyphsOf(n)) if (best === undefined || distance(i) < distance(best) || (distance(i) === distance(best) && i < best)) best = i
    })
    return best ?? nearest
  }

  /** Where a drag from glyph `anchor` ends, as a place before a letter, when the browser put its end before glyph `dom`
   * and the pointer is at (`x`, `y`): the browser's, unless it took the end into a note or caption the pointer has not
   * reached; then the letter `focusAt` gives, after it when the drag goes forward. */
  dragEnd(glyphs: readonly Glyph[], anchor: number, dom: number, x: number, y: number): number {
    const count = glyphs.length
    if (this.empty || !count || this.ranks.length !== count) return dom
    const focus = this.focusAt(glyphs, Math.min(anchor, count - 1), x, y)
    if (focus === undefined || this.blockOf(Math.min(dom, count - 1)) === this.blockOf(focus)) return dom
    return (this.rank(focus) ?? focus) >= (this.rank(Math.min(anchor, count - 1)) ?? anchor) ? focus + 1 : focus
  }
}

/** The boxes to tint for some spans of a page. */
export const boxesOf = (glyphs: readonly Glyph[], runs: readonly Span[]): Box[] => runs.flatMap(([a, b]) => lineBoxes(glyphs, a, b))

/** The boxes to tint from glyph `first` to glyph `last`, the reading-order ends of a find hit, a quote or a passage: through
 * the blocks when there are any (a note or a column drawn between the two is left out), else as the page draws. */
export function spanBoxes(glyphs: readonly Glyph[], blocks: Blocks | undefined, first: number, last: number): Box[] {
  if (!glyphs.length) return []
  const [a, b] = [Math.min(first, glyphs.length - 1), Math.min(last, glyphs.length - 1)]
  return blocks && !blocks.empty ? boxesOf(glyphs, blocks.runs(a, b, glyphs.length)) : lineBoxes(glyphs, a, b)
}
