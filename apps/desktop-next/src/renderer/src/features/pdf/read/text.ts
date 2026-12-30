import type { Blocks } from './blocks'
import type { Box, Glyph } from './glyphs'

// What a selection covers and how it reads: on a page and across pages, without the running headers and footers in
// between, and with a word that a hyphen broke made whole. The rules are the desktop app's (nexus #2515, #2523, #2919).

/** One end of a selection: a page, from 0, and a glyph on it. */
export interface Mark {
  page: number
  glyph: number
}
export type Span = readonly [first: number, last: number]
export interface Page {
  glyphs: readonly Glyph[]
  height: number
  /** Its blocks in reading order, when they are known: a selection then reads them in that order and leaves out the
   * notes and captions that hold neither of its ends. */
  blocks?: Blocks
}
export const NO_PAGE: Page = { glyphs: [], height: 0 }

export const inOrder = (a: Mark, b: Mark): [Mark, Mark] => (a.page < b.page || (a.page === b.page && a.glyph <= b.glyph) ? [a, b] : [b, a])

const tall = ({ box }: Glyph) => Math.max(box[3] - box[1], 1)
const isLetter = (c: string | undefined) => !!c && /\p{L}/u.test(c)
export const startsLower = (text: string) => /^\p{Ll}/u.test(text)
const HYPHEN = /[-\u2010\u00ad]$/

/** `next` starts below the middle of `glyph`. */
export const newLine = (glyph: Glyph, next: Glyph) => next.box[1] > glyph.box[1] + tall(glyph) * 0.5 || next.box[3] < glyph.box[1]
/** A new line, or a gap between words: over 0.15 em. A space is about a third, the gap in a word under a tenth. */
export const parted = (glyph: Glyph, next: Glyph) => newLine(glyph, next) || next.box[0] - glyph.box[2] > Math.max(glyph.em, 1) * 0.15

const ends = (glyphs: readonly Glyph[], a: number, b: number): Span => [Math.min(a, b), Math.min(Math.max(a, b), glyphs.length - 1)]

/** The glyph under a point, else the nearest on its line, else the nearest. */
export function glyphAt(glyphs: readonly Glyph[], x: number, y: number): number | undefined {
  let best: number | undefined
  let least = Infinity
  for (let n = 0; n < glyphs.length; n++) {
    const [l, t, r, b] = glyphs[n]!.box
    const far = Math.max(l - x, x - r, 0) + Math.max(t - y, y - b, 0) * 4
    if (far < least) [best, least] = [n, far]
    if (far === 0) break
  }
  return best
}

export function textBetween(glyphs: readonly Glyph[], a: number, b: number): string {
  const [from, to] = ends(glyphs, a, b)
  let out = ''
  for (let n = from; n <= to; n++) {
    if (n > from && parted(glyphs[n - 1]!, glyphs[n]!)) out += ' '
    out += glyphs[n]!.text
  }
  return out.split(/\s+/).filter(Boolean).join(' ')
}

/** One box for each line of a passage. */
export function lineBoxes(glyphs: readonly Glyph[], a: number, b: number): Box[] {
  const [from, to] = ends(glyphs, a, b)
  const boxes: [number, number, number, number][] = []
  let last: Glyph | undefined
  for (let n = from; n <= to; n++) {
    const glyph = glyphs[n]!
    // A space at a line's end has no ink, and would lengthen the tint.
    if (!glyph.text.trim() && (n === to || newLine(glyph, glyphs[n + 1]!))) continue
    const line = boxes.at(-1)
    const middle = (glyph.box[1] + glyph.box[3]) / 2
    // An accent drawn by itself lies in the line it marks.
    const within = line && middle > line[1] && middle < line[3] && glyph.box[0] < line[2]
    if (line && last && (!newLine(last, glyph) || within)) {
      line[0] = Math.min(line[0], glyph.box[0])
      line[1] = Math.min(line[1], glyph.box[1])
      line[2] = Math.max(line[2], glyph.box[2])
      line[3] = Math.max(line[3], glyph.box[3])
    } else boxes.push([...glyph.box])
    last = glyph
  }
  return boxes
}

/** What the selection covers on `page`, which has `count` glyphs. */
export function spanOn(a: Mark, b: Mark, page: number, count: number): Span | undefined {
  const [from, to] = inOrder(a, b)
  if (!count || page < from.page || page > to.page) return
  return [Math.min(page === from.page ? from.glyph : 0, count - 1), Math.min(page === to.page ? to.glyph : count - 1, count - 1)]
}

/** The lines of a page, in the order it draws them. */
export function lines(glyphs: readonly Glyph[]): Span[] {
  const out: Span[] = []
  let start = 0
  for (let n = 1; n <= glyphs.length; n++)
    if (n === glyphs.length || newLine(glyphs[n - 1]!, glyphs[n]!)) {
      out.push([start, n - 1])
      start = n
    }
  return out
}

/** How far from a page's edge a running header or footer sits, as a share of its height. */
const BAND = 0.15
/** A book's left and right pages carry different ones, so two pages either side are looked at. */
export const AROUND = 2

/** A gap wider than this many ems parts two pieces of one line (a word space is a third of one). */
const PIECE_GAP_EM = 1.5
/** A glyph this many ems left of the one before starts a piece of its own (drawn out of order). */
const BACK_EM = 0.5
/** A line with this many letters is distinctive enough to match a twin anywhere along the same edge. */
const LONG_LETTERS = 12

interface Piece {
  span: Span
  text: string
  middle: number
  tall: number
  left: number
  right: number
  bottom: boolean
}

function piece(glyphs: readonly Glyph[], span: Span, bottom: boolean): Piece | undefined {
  const boxes = lineBoxes(glyphs, ...span)
  if (!boxes.length) return
  const left = Math.min(...boxes.map((box) => box[0]))
  const top = Math.min(...boxes.map((box) => box[1]))
  const right = Math.max(...boxes.map((box) => box[2]))
  const base = Math.max(...boxes.map((box) => box[3]))
  // Heads that differ only in their numbers read the same.
  const text = textBetween(glyphs, ...span).replace(/\d+/g, '#')
  return text ? { span, text, middle: (top + base) / 2, tall: Math.max(base - top, 1), left, right, bottom } : undefined
}

const parts = (glyph: Glyph, next: Glyph) => {
  const em = Math.max(glyph.em, 1)
  return next.box[0] - glyph.box[2] > PIECE_GAP_EM * em || next.box[0] < glyph.box[0] - BACK_EM * em
}

function pieces(glyphs: readonly Glyph[], [first, last]: Span, bottom: boolean): Piece[] {
  const out: Piece[] = []
  let start = first
  for (let n = first + 1; n <= last + 1; n++)
    if (n > last || parts(glyphs[n - 1]!, glyphs[n]!)) {
      const one = piece(glyphs, [start, n - 1], bottom)
      if (one) out.push(one)
      start = n
    }
  return out
}

function banded(page: Page): { whole: Piece; pieces: Piece[] }[] {
  if (page.height <= 0) return []
  return lines(page.glyphs).flatMap((span) => {
    const whole = piece(page.glyphs, span, false)
    if (!whole || (whole.middle > page.height * BAND && whole.middle < page.height * (1 - BAND))) return []
    const bottom = whole.middle > page.height / 2
    return [{ whole: { ...whole, bottom }, pieces: pieces(page.glyphs, span, bottom) }]
  })
}

const sameLine = (a: Piece, b: Piece) => a.text === b.text && Math.abs(a.middle - b.middle) <= Math.max(a.tall, b.tall)
/** A trailing id such as a table's `.t#` or a figure's `.g#` reads the same. */
const stem = (text: string) => text.replace(/([./_-])[A-Za-z]{1,3}#$/, '$1*#')
const long = ({ text }: Piece) => (text.match(/\p{L}/gu) ?? []).length >= LONG_LETTERS
/** A float's stamp follows its figure or table, so its height changes from page to page. */
const alike = (a: Piece, b: Piece) => sameLine(a, b) || (a.bottom === b.bottom && long(a) && long(b) && stem(a.text) === stem(b.text))
const samePiece = (a: Piece, b: Piece) => alike(a, b) && a.left < b.right && b.left < a.right

/** Merge adjacent matches so `resumes` can skip a whole header. */
function coalesced(spans: readonly Span[]): Span[] {
  const out: [number, number][] = []
  for (const [first, last] of [...spans].sort((a, b) => a[0] - b[0])) {
    const end = out.at(-1)
    if (end && first <= end[1] + 1) end[1] = Math.max(end[1], last)
    else out.push([first, last])
  }
  return out
}

/** Match whole lines near a page edge first. Individual pieces must also overlap horizontally. */
export function runningLines(at: number, page: (page: number) => Page): Span[] {
  const own = banded(page(at))
  if (!own.length) return []
  const around = [-2, -1, 1, 2].flatMap((by) => (at + by < 0 ? [] : banded(page(at + by))))
  const spans: Span[] = []
  for (const line of own) {
    if (around.some((other) => alike(line.whole, other.whole))) {
      spans.push(line.whole.span)
      continue
    }
    for (const part of line.pieces) {
      if (around.some((other) => other.pieces.some((theirs) => samePiece(part, theirs)))) spans.push(part.span)
    }
  }
  return coalesced(spans)
}

/** What a page says of a word that the page before broke with a hyphen. */
export type Resume = { kind: 'word'; span: Span } | { kind: 'new' } | { kind: 'nothing' }

const CAPTION = /^(?:Figure|Fig|Table|Algorithm)\.*\s+\d/
/** How far a caption's next line may differ in size from its first and still be the caption's. */
const CAPTION_SIZE = 0.08

/** Where the text goes on from the page before: past a running head, a caption, and lines that start or end with a number. */
export function resumes(glyphs: readonly Glyph[], running: readonly Span[] = []): Resume {
  let caption: number | undefined
  for (const [first, last] of lines(glyphs)) {
    if (running.some(([from, to]) => first >= from && last <= to)) continue
    const text = textBetween(glyphs, first, last)
    if (!text) continue
    const { em } = glyphs[first]!
    if (CAPTION.test(text)) {
      caption = em
      continue
    }
    if (caption !== undefined) {
      if (Math.abs(em - caption) <= caption * CAPTION_SIZE) continue
      caption = undefined
    }
    if (!startsLower(text)) {
      if (/^\d|\d$/.test(text)) continue
      return { kind: 'new' }
    }
    let start = first
    while (start < last && !glyphs[start]!.text.trim()) start++
    let end = start
    while (end < last && !parted(glyphs[end]!, glyphs[end + 1]!) && !/^\s/.test(glyphs[end + 1]!.text)) end++
    return { kind: 'word', span: [start, end] }
  }
  return { kind: 'nothing' }
}

/** The text ends on a word that a hyphen broke. */
export const broken = (text: string) => HYPHEN.test(text) && isLetter([...text.slice(-3)].at(-2))

function without([first, last]: Span, dropped: readonly Span[]): Span[] {
  const parts: Span[] = []
  let start = first
  for (const [from, to] of dropped) {
    if (to < start || from > last) continue
    if (from > start) parts.push([start, from - 1])
    start = to + 1
  }
  if (start <= last) parts.push([start, last])
  return parts
}

/** The ends of a selection in reading order: by page, and on one page by its blocks' order when it has blocks. */
export function ordered(a: Mark, b: Mark, page: (page: number) => Page): [Mark, Mark] {
  const blocks = a.page === b.page ? page(a.page).blocks : undefined
  const [x, y] = [blocks?.rank(a.glyph), blocks?.rank(b.glyph)]
  if (x !== undefined && y !== undefined) return x <= y ? [a, b] : [b, a]
  return inOrder(a, b)
}

/** What a selection from `from` to `to` (in order) covers on page `at`: its glyphs' spans in reading order. Through the
 * blocks when the page has them (notes and captions that hold neither end left out), else all between the two ends. */
export function runsOn(from: Mark, to: Mark, at: number, { glyphs, blocks }: Page, running: readonly Span[] = []): Span[] {
  if (at < from.page || at > to.page) return []
  if (blocks && !blocks.empty) return blocks.runs(at === from.page ? from.glyph : undefined, at === to.page ? to.glyph : undefined, glyphs.length, running)
  const span = spanOn(from, to, at, glyphs.length)
  if (!span) return []
  const holds = (mark: Mark, [first, last]: Span) => from.page === to.page && mark.glyph >= first && mark.glyph <= last
  return without(span, running.filter((line) => !holds(from, line) && !holds(to, line)))
}

/** The selection's text in reading order. Pages join with a space; a word broken between them joins whole. */
export function textAcross(a: Mark, b: Mark, page: (page: number) => Page): string {
  const [from, to] = ordered(a, b, page)
  let out = ''
  /** Where in `out` a broken word's hyphen is, while the pages after it have nothing to go on at. */
  let open: number | undefined
  const read = (glyphs: readonly Glyph[], runs: readonly Span[], dropped: readonly Span[] = []) =>
    runs
      .flatMap((run) => without(run, dropped))
      .map((run) => textBetween(glyphs, ...run))
      .filter(Boolean)
      .join(' ')
  for (let at = from.page; at <= to.page; at++) {
    const leaf = page(at)
    const { glyphs } = leaf
    const running = runningLines(at, page)
    const runs = runsOn(from, to, at, leaf, running)
    if (!runs.length) continue
    const hyphen = open ?? (broken(out) ? out.length - 1 : undefined)
    open = undefined
    const resume = hyphen === undefined ? undefined : resumes(glyphs, running)
    if (hyphen !== undefined && resume?.kind === 'word' && runs.some(([first, last]) => resume.span[0] >= first && resume.span[1] <= last)) {
      const rest = read(glyphs, runs, [resume.span])
      out = out.slice(0, hyphen) + textBetween(glyphs, ...resume.span) + out.slice(hyphen + 1) + (rest && ` ${rest}`)
      continue
    }
    const text = read(glyphs, runs)
    if (!text) {
      open = hyphen
      continue
    }
    out += (out && ' ') + text
    if (resume?.kind === 'nothing') open = hyphen
  }
  return out
}
