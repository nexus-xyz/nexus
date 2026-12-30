import type { PDFDocumentProxy, PageViewport } from 'pdfjs-dist'
import { type Hue, type Note, type Pair, PEN_WIDTH, snap } from '@shared/pdfNotes'
import type { Box, Glyph } from './glyphs'
import { shortHash } from './key'
import { parted } from './text'

// Highlights and notes that another app left in the file, to be made notes of this one. The file itself never changes
// (nexus #2971, pdf_import.rs).

/** A colour as a PDF has it, 0 to 255. */
export type Rgb = readonly [number, number, number]
export const RGB: Record<Hue, Rgb> = { apricot: [241, 173, 113], ice: [104, 204, 245], mint: [111, 213, 176], iris: [169, 184, 255], orchid: [220, 167, 236] }

interface Common {
  /** The same each time the file is read, in either app. */
  id: string
  /** pdf.js's name for it. */
  ref: string
  page: number
  hue: Hue
  words: string
  box: Box
  created?: number
  edited?: number
}
export type OtherMark = Common & ({ kind: 'highlight'; boxes: Box[] } | { kind: 'ink'; width: number; strokes: Pair[][] } | { kind: 'card'; icon: boolean })

export function nearest(colour: ArrayLike<number> | null | undefined): Hue {
  if (!colour || colour.length < 3) return 'apricot'
  const far = (hue: Hue) => RGB[hue].reduce((sum, own, n) => sum + (own - colour[n]!) ** 2, 0)
  return (Object.keys(RGB) as Hue[]).reduce((a, b) => (far(b) < far(a) ? b : a))
}

/** What pdf.js tells of a mark. */
interface Told {
  id: string
  subtype: string
  rect: number[]
  color?: ArrayLike<number> | null
  backgroundColor?: ArrayLike<number> | null
  contentsObj?: { str?: string }
  textContent?: string[]
  quadPoints?: ArrayLike<number> | null
  inkLists?: ArrayLike<number>[]
  borderStyle?: { width?: number }
  inReplyTo?: string
  hidden?: boolean
  creationDate?: string | null
  modificationDate?: string | null
}
const KINDS = ['Highlight', 'Underline', 'Ink', 'FreeText', 'Text']
/** Seconds since 1970 of "D:20260102030405Z". */
function secondsOf(date: string | null | undefined): number | undefined {
  const [, ...parts] = /^(?:D:)?(\d{4})(\d\d)(\d\d)(\d\d)(\d\d)(\d\d)/.exec(date ?? '') ?? []
  if (!parts.length) return
  const [year, month, day, hour, minute, second] = parts.map(Number) as [number, number, number, number, number, number]
  return Math.max(Date.UTC(year, month - 1, day, hour, minute, second) / 1000, 0)
}

export function markOf(told: Told, page: number, view: Pick<PageViewport, 'convertToViewportPoint'>): OtherMark | undefined {
  const at = (x: number, y: number) => view.convertToViewportPoint(x, y) as [number, number]
  const boxOf = (points: readonly (readonly [number, number])[]): Box => {
    const [xs, ys] = [points.map(([x]) => x), points.map(([, y]) => y)]
    return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)]
  }
  const box = boxOf([at(told.rect[0]!, told.rect[1]!), at(told.rect[2]!, told.rect[3]!)])
  const words = (told.contentsObj?.str || told.textContent?.join('\n') || '').replace(/\r\n?/g, '\n').trim()
  const common: Common = {
    id: `other-app-${shortHash([page, ...box.map((side) => Math.round(snap(side) * 64)), told.subtype].join(':'))}`,
    ref: told.id,
    page,
    hue: nearest(told.subtype === 'FreeText' ? (told.backgroundColor ?? told.color) : told.color),
    words,
    box,
    created: secondsOf(told.creationDate),
    edited: secondsOf(told.modificationDate),
  }
  const pairs = (flat: ArrayLike<number>) => Array.from({ length: flat.length >> 1 }, (_, n) => at(flat[n * 2]!, flat[n * 2 + 1]!))
  if (told.subtype === 'Highlight' || told.subtype === 'Underline') {
    const points = pairs(told.quadPoints ?? [])
    const boxes = Array.from({ length: points.length >> 2 }, (_, n) => boxOf(points.slice(n * 4, n * 4 + 4)))
    return boxes.length ? { ...common, kind: 'highlight', boxes } : undefined
  }
  if (told.subtype === 'Ink') {
    const strokes = (told.inkLists ?? []).map(pairs).filter((stroke) => stroke.length)
    return strokes.length ? { ...common, kind: 'ink', width: told.borderStyle?.width || PEN_WIDTH, strokes } : undefined
  }
  return words ? { ...common, kind: 'card', icon: told.subtype === 'Text' } : undefined
}

const PAGE_MARGIN = 2
const SCAN_BUDGET_MS = 8
const IDLE_TIMEOUT_MS = 5_000
const OPEN_DELAY_MS = 2_000
const PAINT_DELAY_MS = 1_000

export function marksIdle() {
  return new Promise<void>((done) => {
    if (typeof requestIdleCallback === 'function') requestIdleCallback(() => done(), { timeout: IDLE_TIMEOUT_MS })
    else setTimeout(done, 0)
  })
}

/** Protect both the start of opening and the first page of a slow file. */
export function afterFirstPaint(openedAt: number) {
  const delay = Math.max(PAINT_DELAY_MS, openedAt + OPEN_DELAY_MS - performance.now())
  return new Promise<void>((done) => setTimeout(done, delay))
}

/** Offer nearby marks before reading either side of the window. `rest`: what to wait for before each page. */
export async function* marksByWindow(pdf: PDFDocumentProxy, stop: () => boolean, pages: readonly number[], rest?: () => Promise<void> | undefined) {
  const from = Math.max(1, Math.min(...pages) - PAGE_MARGIN)
  const to = Math.min(pdf.numPages, Math.max(...pages) + PAGE_MARGIN)
  yield await marksIn(pdf, stop, { from, to, rest })
  for (const range of [{ from: 1, to: from - 1 }, { from: to + 1, to: pdf.numPages }]) {
    if (range.from > range.to || stop()) continue
    await marksIdle()
    yield await marksIn(pdf, stop, { ...range, rest })
  }
}

/** Page by page, with room for the window between. */
export async function marksIn(pdf: PDFDocumentProxy, stop = () => false, { from = 1, to = pdf.numPages, budgetMs = SCAN_BUDGET_MS, rest = undefined as (() => Promise<void> | undefined) | undefined } = {}): Promise<OtherMark[]> {
  const found = new Map<string, OtherMark>()
  let start = performance.now()
  for (let n = from; n <= to && !stop(); n++) {
    await rest?.()
    if (stop()) break
    const page = await pdf.getPage(n)
    if (stop()) break
    const view = page.getViewport({ scale: 1 })
    for (const told of (await page.getAnnotations()) as Told[]) {
      if (!KINDS.includes(told.subtype) || told.inReplyTo || told.hidden) continue
      const mark = markOf(told, n, view)
      if (mark && !found.has(mark.id)) found.set(mark.id, mark)
    }
    if (n < to && !stop() && performance.now() - start >= budgetMs) {
      await marksIdle()
      start = performance.now()
    }
  }
  return [...found.values()]
}

/** The largest fraction of a letter's width covered by one box through its vertical middle. */
function covered({ text, box: [l, t, r, b] }: Glyph, boxes: readonly Box[]): number {
  if (!text.trim()) return 0
  const y = (t + b) / 2
  let overlap = 0
  for (const [left, top, right, bottom] of boxes) {
    if (y >= top && y <= bottom) overlap = Math.max(overlap, Math.min(r, right) - Math.max(l, left))
  }
  return overlap / Math.max(r - l, 0.01)
}

/** A substitute font can put a letter's centre outside a highlight drawn over the original ink.
 * Start with letters at least half covered, then include touched letters up to the next word break. */
export function glyphsUnder(glyphs: readonly Glyph[], boxes: readonly Box[]): [first: number, last: number] | undefined {
  const halfCovered = (glyph: Glyph) => covered(glyph, boxes) >= 0.5
  let first = glyphs.findIndex(halfCovered)
  if (first < 0) return
  let last = glyphs.findLastIndex(halfCovered)
  const touched = (glyph: Glyph) => covered(glyph, boxes) > 0
  while (first > 0 && touched(glyphs[first - 1]!) && !parted(glyphs[first - 1]!, glyphs[first]!)) first--
  while (last + 1 < glyphs.length && touched(glyphs[last + 1]!) && !parted(glyphs[last]!, glyphs[last + 1]!)) last++
  return [first, last]
}

const near = (a: number, b: number) => Math.abs(a - b) < 2
/** A note that this app wrote into a copy itself: the same thing at the same place. */
export function sameNote({ kind, card }: Note, mark: OtherMark): boolean {
  if (mark.kind === 'ink') return kind.kind === 'ink' && kind.page === mark.page && kind.ink.strokes.some(([first]) => near(first![0], mark.strokes[0]![0]![0]) && near(first![1], mark.strokes[0]![0]![1]))
  if (kind.kind !== (mark.kind === 'card' ? 'spot' : 'passage') || kind.at.page !== mark.page) return false
  const [x, y] = mark.kind === 'highlight' ? mark.boxes[0]! : mark.box
  return near(kind.at.x, x) && near(kind.at.y, y) && (mark.kind === 'highlight' || card?.text.trim() === mark.words)
}
