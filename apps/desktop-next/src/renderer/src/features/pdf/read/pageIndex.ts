import type { Glyph } from './glyphs'
import { broken, newLine, parted, resumes, type Span, startsLower } from './text'

// One page's text as find and notes compare it. The GPUI app's `PageIndex` (nexus #2541, #2796): a note's place counts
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
  /** As a selection of the whole page copies it. */
  text: string
  folded: string
  /** Where each glyph starts, in `folded` and in `text`. */
  starts: Uint32Array
  textStarts: Uint32Array
  lead: Lead
}

export function indexPage(glyphs: readonly Glyph[]): PageIndex {
  let text = ''
  let folded = ''
  const starts = new Uint32Array(glyphs.length)
  const textStarts = new Uint32Array(glyphs.length)
  const space = () => {
    if (!text || text.endsWith(' ')) return
    text += ' '
    folded += ' '
  }
  /** The glyph before this one that is no space: a run of pdf.js may end its line on one. */
  let before: Glyph | undefined
  for (let n = 0; n < glyphs.length; n++) {
    const glyph = glyphs[n]!
    const blank = !glyph.text.trim()
    if (before && !blank) {
      if (newLine(before, glyph) && startsLower(glyph.text) && broken(text.trimEnd())) {
        const cut = text.length - text.trimEnd().length + 1
        text = text.slice(0, -cut)
        folded = folded.slice(0, -cut)
      } else if (parted(before, glyph)) space()
    }
    starts[n] = folded.length
    textStarts[n] = text.length
    glyph.text.split(/\s/).forEach((part, at) => {
      if (at) space()
      text += part
      folded += fold(part)
    })
    if (!blank) before = glyph
  }
  // A joined word is shorter than what the glyph before it was told.
  for (let n = glyphs.length - 1; n > 0; n--) {
    if (starts[n - 1]! > starts[n]!) starts[n - 1] = starts[n]!
    if (textStarts[n - 1]! > textStarts[n]!) textStarts[n - 1] = textStarts[n]!
  }
  const resume = resumes(glyphs)
  const lead: Lead =
    resume.kind === 'word' ? { kind: 'word', word: fold(glyphs.slice(resume.span[0], resume.span[1] + 1).map((glyph) => glyph.text).join('')), first: resume.span[0] === 0 } : { kind: resume.kind }
  return { text, folded, starts, textStarts, lead }
}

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

/** The glyphs that cover `from` to `to` of the folded text. */
export function glyphsIn({ starts }: PageIndex, from: number, to: number): Span | undefined {
  if (from >= to || !starts.length) return
  const first = Math.max(upTo(starts, from) - 1, 0)
  return [first, Math.max(upTo(starts, to - 1) - 1, first)]
}

/** Where glyph `glyph` starts in the folded text; past the last, the text's end. */
export const foldedStart = (index: PageIndex, glyph: number) => index.starts[glyph] ?? index.folded.length
