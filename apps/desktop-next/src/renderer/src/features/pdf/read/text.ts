import type { Box, Glyph } from './glyphs'

// What a selection covers and how it reads: on a page and across pages, without the running headers and footers in
// between, and with a word that a hyphen broke made whole. The rules are the GPUI app's (nexus #2515, #2523, #2919).

/** One end of a selection: a page, from 0, and a glyph on it. */
export interface Mark {
  page: number
  glyph: number
}
export type Span = readonly [first: number, last: number]
export interface Page {
  glyphs: readonly Glyph[]
  height: number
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

function banded(page: Page) {
  if (page.height <= 0) return []
  return lines(page.glyphs).flatMap((span) => {
    const boxes = lineBoxes(page.glyphs, ...span)
    if (!boxes.length) return []
    const top = Math.min(...boxes.map((box) => box[1]))
    const bottom = Math.max(...boxes.map((box) => box[3]))
    const middle = (top + bottom) / 2
    if (middle > page.height * BAND && middle < page.height * (1 - BAND)) return []
    // Heads that differ only in their numbers read the same.
    const text = textBetween(page.glyphs, ...span).replace(/\d+/g, '#')
    return text ? [{ span, text, middle, tall: Math.max(bottom - top, 1) }] : []
  })
}

/** The running headers and footers of page `at`: a line near its edge that a page around has too, numbers aside. */
export function runningLines(at: number, page: (page: number) => Page): Span[] {
  const own = banded(page(at))
  if (!own.length) return []
  const around = [-2, -1, 1, 2].flatMap((by) => (at + by < 0 ? [] : banded(page(at + by))))
  return own.filter((line) => around.some((other) => other.text === line.text && Math.abs(other.middle - line.middle) <= Math.max(line.tall, other.tall))).map((line) => line.span)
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

function textWithout(glyphs: readonly Glyph[], [first, last]: Span, dropped: readonly Span[]): string {
  const parts: string[] = []
  let start = first
  for (const [from, to] of dropped) {
    if (to < start || from > last) continue
    if (from > start) parts.push(textBetween(glyphs, start, from - 1))
    start = to + 1
  }
  if (start <= last) parts.push(textBetween(glyphs, start, last))
  return parts.filter(Boolean).join(' ')
}

/** The selection's text in reading order. Pages join with a space; a word broken between them joins whole. */
export function textAcross(a: Mark, b: Mark, page: (page: number) => Page): string {
  const [from, to] = inOrder(a, b)
  let out = ''
  /** Where in `out` a broken word's hyphen is, while the pages after it have nothing to go on at. */
  let open: number | undefined
  for (let at = from.page; at <= to.page; at++) {
    const { glyphs } = page(at)
    const span = spanOn(from, to, at, glyphs.length)
    if (!span) continue
    const dropped = from.page === to.page ? [] : runningLines(at, page)
    const hyphen = open ?? (broken(out) ? out.length - 1 : undefined)
    open = undefined
    const resume = hyphen === undefined ? undefined : resumes(glyphs, dropped)
    if (hyphen !== undefined && resume?.kind === 'word' && resume.span[0] >= span[0] && resume.span[1] <= span[1]) {
      const rest = textWithout(glyphs, span, [...dropped, resume.span].sort((x, y) => x[0] - y[0]))
      out = out.slice(0, hyphen) + textBetween(glyphs, ...resume.span) + out.slice(hyphen + 1) + (rest && ` ${rest}`)
      continue
    }
    const text = textWithout(glyphs, span, dropped)
    if (!text) {
      open = hyphen
      continue
    }
    out += (out && ' ') + text
    if (resume?.kind === 'nothing') open = hyphen
  }
  return out
}
