import { aside, Blocks } from './blocks'
import type { Glyph, PageText } from './glyphs'
import { broken, newLine, parted, resumes, type Span, startsLower } from './text'

// One page's text as find and notes compare it. The desktop app's `PageIndex` (nexus #2541, #2796): a note's place counts
// in this text, so what it does to a page may not change without losing the notes that were made.

const LIGATURES: Record<string, string> = { '\ufb00': 'ff', '\ufb01': 'fi', '\ufb02': 'fl', '\ufb03': 'ffi', '\ufb04': 'ffl', '\ufb05': 'st', '\ufb06': 'st', '\u2018': "'", '\u2019': "'", '\u201c': '"', '\u201d': '"' }

/** Lower case, without accents, ligatures or curly quotes. */
export const fold = (text: string) =>
  text
    .replace(/[\ufb00-\ufb06\u2018\u2019\u201c\u201d]/g, (c) => LIGATURES[c]!)
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()

export type Lead = { kind: 'word'; word: string; first: boolean } | { kind: 'new' } | { kind: 'nothing' }

export interface PageIndex {
  /** A picture still waiting for recognition. Never serialized. */
  scan?: { width: number; height: number }
  /** Only Find reads this order. Saved passages still count from the original folded text. */
  forFind?: PageIndex
  /** As a selection of the whole page copies it. */
  text: string
  folded: string
  /** Where each glyph starts, in `folded` and in `text`, by its place in the reading order (`order`). */
  starts: Uint32Array
  textStarts: Uint32Array
  lead: Lead
  /** The glyph at each place of the reading order, and the place of each glyph; undefined when the page reads as it draws. */
  order?: Uint32Array
  rank?: Uint32Array
}

/** The reading order of a page's glyphs from its blocks, or undefined when it is the order they are drawn in. */
function readingOrder(count: number, blocks: Blocks): Uint32Array | undefined {
  if (blocks.empty) return
  const order = new Uint32Array(count)
  let moved = false
  for (let at = 0; at < count; at++) {
    order[at] = blocks.glyphAt(at)
    if (order[at] !== at) moved = true
  }
  return moved ? order : undefined
}

export function indexForReader(page: PageText): PageIndex {
  const index = indexPage(page.glyphs)
  if (page.forFind) index.forFind = indexPage(page.forFind.glyphs)
  return index
}

export function indexPage(glyphs: readonly Glyph[], blocks: Blocks = Blocks.of(glyphs)): PageIndex {
  let text = ''
  let folded = ''
  const starts = new Uint32Array(glyphs.length)
  const textStarts = new Uint32Array(glyphs.length)
  if (blocks.blocks.at(-1)?.end !== glyphs.length) blocks = Blocks.NONE
  const order = readingOrder(glyphs.length, blocks)
  const space = () => {
    if (!text || text.endsWith(' ')) return
    text += ' '
    folded += ' '
  }
  /** The glyph before this one that is no space: a run of pdf.js may end its line on one. */
  let before: Glyph | undefined
  let block = 0
  let previousBlock = blocks.blocks[block]
  for (let at = 0; at < glyphs.length; at++) {
    while (blocks.blocks[block]?.end === at) block++
    const current = blocks.blocks[block]
    const glyph = glyphs[order?.[at] ?? at]!
    const blank = !glyph.text.trim()
    if (before && !blank) {
      // A broken word can cross a block boundary only between two body blocks.
      const apart = current !== previousBlock
      const joinable = !apart || (current && previousBlock && !aside(current.kind) && !aside(previousBlock.kind))
      if ((apart || newLine(before, glyph)) && joinable && startsLower(glyph.text) && broken(text.trimEnd())) {
        const cut = text.length - text.trimEnd().length + 1
        text = text.slice(0, -cut)
        folded = folded.slice(0, -cut)
      } else if (apart || parted(before, glyph)) space()
    }
    starts[at] = folded.length
    textStarts[at] = text.length
    glyph.text.split(/\s/).forEach((part, k) => {
      if (k) space()
      text += part
      folded += fold(part)
    })
    if (!blank) {
      before = glyph
      previousBlock = current
    }
  }
  // A joined word is shorter than what the glyph before it was told.
  for (let n = glyphs.length - 1; n > 0; n--) {
    if (starts[n - 1]! > starts[n]!) starts[n - 1] = starts[n]!
    if (textStarts[n - 1]! > textStarts[n]!) textStarts[n - 1] = textStarts[n]!
  }
  const resume = resumes(glyphs)
  const lead: Lead =
    resume.kind === 'word' ? { kind: 'word', word: fold(glyphs.slice(resume.span[0], resume.span[1] + 1).map((glyph) => glyph.text).join('')), first: resume.span[0] === 0 } : { kind: resume.kind }
  if (!order) return { text, folded, starts, textStarts, lead }
  const rank = new Uint32Array(glyphs.length)
  order.forEach((glyph, at) => (rank[glyph] = at))
  return { text, folded, starts, textStarts, lead, order, rank }
}

/** The glyph at place `at` of the reading order. */
export const glyphAtPlace = (index: PageIndex, at: number) => index.order?.[at] ?? at
/** Glyph `glyph`'s place in the reading order. */
export const placeOf = (index: PageIndex, glyph: number) => index.rank?.[glyph] ?? glyph

/** How many of `starts` are at most `at`. */
function upTo(starts: Uint32Array, at: number): number {
  let [low, high] = [0, starts.length]
  while (low < high) {
    const middle = (low + high) >> 1
    if (starts[middle]! <= at) low = middle + 1
    else high = middle
  }
  return low
}

/** A word was joined there: its hyphen is drawn, and has no letter of its own in the text. */
export function brokenAt({ starts }: PageIndex, at: number): boolean {
  const next = upTo(starts, at)
  return next > 1 && starts[next - 1] === at && starts[next - 2] === at
}

/** The places in the reading order that cover `from` to `to` of the folded text. */
export function placesIn({ starts }: PageIndex, from: number, to: number): Span | undefined {
  if (from >= to || !starts.length) return
  const first = Math.max(upTo(starts, from) - 1, 0)
  return [first, Math.max(upTo(starts, to - 1) - 1, first)]
}

/** The glyphs that cover `from` to `to` of the folded text: the first and last in reading order (on a page read out of
 * its drawing order the first may be drawn after the last). */
export function glyphsIn(index: PageIndex, from: number, to: number): Span | undefined {
  const places = placesIn(index, from, to)
  return places && [glyphAtPlace(index, places[0]), glyphAtPlace(index, places[1])]
}

/** Where glyph `glyph` starts in the folded text; past the last, the text's end. */
export const foldedStart = (index: PageIndex, glyph: number) => (glyph < index.starts.length ? index.starts[placeOf(index, glyph)]! : index.folded.length)

/** The folded text from glyph `a` to glyph `b` (either order), in reading order, without the space after it. */
export function foldedRange(index: PageIndex, a: number, b: number): [number, number] {
  const count = index.starts.length
  if (!count) return [0, 0]
  const [x, y] = [placeOf(index, Math.min(a, count - 1)), placeOf(index, Math.min(b, count - 1))]
  const start = index.starts[Math.min(x, y)]!
  let end = index.starts[Math.max(x, y) + 1] ?? index.folded.length
  while (end > start && index.folded[end - 1] === ' ') end--
  return [start, end]
}

export { INDEX_FORMAT, indexFromBytes, indexToBytes } from './indexBytes'
