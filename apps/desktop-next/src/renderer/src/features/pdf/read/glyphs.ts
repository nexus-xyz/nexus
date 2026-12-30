import type { TextContent, TextItem, TextMarkedContent } from 'pdfjs-dist/types/src/display/api'

// A page's letters, each with its box in points from the page's top left as drawn. Everything that reads or marks
// text works on these: the selection, find, notes. They hold at any zoom, layout and page theme.

export type Box = readonly [left: number, top: number, right: number, bottom: number]

export interface Glyph {
  text: string
  box: Box
  /** The size of its type, in points. */
  em: number
}

export interface PageText {
  /** The same letters before a clockwise page rotation, when that rotation made the main text run down the page. */
  forFind?: PageText
  glyphs: Glyph[]
  /** The glyph that each run of pdf.js starts at, and where in the run each of its glyphs starts. A run is one span of the text layer. */
  runs: { first: number; offsets: number[] }[]
  width: number
  height: number
}

/** How wide a letter is in `family`, in any one unit. Only shares of it count: a run knows its whole width. */
export type Measure = (letter: string, family: string) => number

// An accent's own ink must not lift the line's band above its neighbours, so a letter's box is a fixed share of its
// size above and below its baseline.
const BAND_ABOVE = 0.74
const BAND_BELOW = 0.22

// Allow a space drawn over a glyph to extend this many ems past its right edge.
const SWALLOWED_EM = 0.05
// These ligatures rarely end a word. Keep spaces after ﬀ, as in “staﬀ meeting”.
const MID_LIGATURE = /[ﬁ-ﬄ]$/u

/** A separate run preserves the position of a space drawn over the preceding glyph.
 * Inside a run, pdf.js loses that position, so look for a ligature followed by a lowercase letter. */
export function swallowed(previous: Glyph | undefined, box: Box, where: 'run' | 'apart', next: string | undefined): boolean {
  if (!previous?.text.trim()) return false
  if (where === 'run') return MID_LIGATURE.test(previous.text) && /^\p{Ll}/u.test(next ?? '')
  const [left, top, right, bottom] = previous.box
  const overlap = Math.min(bottom, box[3]) - Math.max(top, box[1])
  return overlap >= 0.5 * Math.min(bottom - top, box[3] - box[1]) && box[0] >= left - 0.01 && box[2] <= right + SWALLOWED_EM * Math.max(previous.em, 1)
}

// TeX fonts can map a separate accent to a spacing character. Leave ASCII ^ and ~ alone in math and code.
const COMBINING: Record<string, string> = {
  '¨': '\u0308', '´': '\u0301', '`': '\u0300', 'ˆ': '\u0302', '˜': '\u0303', '¯': '\u0304',
  '˘': '\u0306', '˙': '\u0307', '˚': '\u030a', '¸': '\u0327', '˛': '\u0328', 'ˇ': '\u030c', '˝': '\u030b'
}
// Require this share of the narrower box to overlap horizontally.
const ACCENT_OVERLAP = 0.5

/** TeX draws the accent first, so prefer the next letter. Keep the accent's slot for text layer offsets. */
export function composeAccents(glyphs: Glyph[]) {
  for (const [k, accent] of glyphs.entries()) {
    const mark = COMBINING[accent.text]
    if (!mark) continue
    for (const j of [k + 1, k - 1]) {
      const base = glyphs[j]
      if (!base || !/^\p{L}$/u.test(base.text)) continue
      const [a, b] = [accent.box, base.box]
      if (Math.min(a[3], b[3]) <= Math.max(a[1], b[1])) continue
      const across = Math.min(a[2], b[2]) - Math.max(a[0], b[0])
      if (across < ACCENT_OVERLAP * Math.min(a[2] - a[0], b[2] - b[0])) continue
      const letter = base.text === 'ı' ? 'i' : base.text === 'ȷ' ? 'j' : base.text
      glyphs[j] = { ...base, text: (letter + mark).normalize('NFC') }
      glyphs[k] = { ...accent, text: '' }
      break
    }
  }
}

const isRun = (item: TextItem | TextMarkedContent): item is TextItem => 'str' in item
const split = typeof Intl === 'object' && 'Segmenter' in Intl ? new Intl.Segmenter(undefined, { granularity: 'grapheme' }) : undefined
/** The letters of a run as a reader sees them: an accent stays with its letter. */
// eslint-disable-next-line no-control-regex
export const letters = (text: string) => (/^[\x00-\x7f]*$/.test(text) ? [...text] : split ? Array.from(split.segment(text), (one) => one.segment) : [...text])

/** `transform` puts the PDF's own space on the page as drawn, at one pixel a point (pdf.js's viewport at scale 1). */
export function pageText(content: TextContent, viewport: { width: number; height: number; transform: number[] }, measure: Measure): PageText {
  const glyphs: Glyph[] = []
  const runs: PageText['runs'] = []
  const [a, b, c, d, e, f] = viewport.transform as [number, number, number, number, number, number]
  let sideways = 0
  for (const item of content.items) {
    // One without words, such as a line's end, has no span in the text layer either.
    if (!isRun(item) || !item.str) continue
    const t = item.transform as number[]
    const [ux, uy] = [a * t[0]! + c * t[1]!, b * t[0]! + d * t[1]!]
    const [vx, vy] = [a * t[2]! + c * t[3]!, b * t[2]! + d * t[3]!]
    const [x, y] = [a * t[4]! + c * t[5]! + e, b * t[4]! + d * t[5]! + f]
    const em = Math.hypot(vx, vy)
    const style = content.styles[item.fontName]
    // Along the line, and up from it. A vertical script runs down.
    let along: [number, number] = [ux, uy]
    if (style?.vertical) along = [-vx, -vy]
    const long = Math.hypot(...along) || 1
    const [ax, ay] = [along[0] / long, along[1] / long]
    const tall = em || 1
    const [px, py] = style?.vertical ? [ay, -ax] : [vx / tall, vy / tall]
    const family = style?.fontFamily ?? 'sans-serif'
    const parts = letters(item.str)
    const widths = parts.map((part) => measure(part, family))
    const total = widths.reduce((sum, width) => sum + width, 0)
    const length = style?.vertical ? item.height || em : item.width
    const run = { first: glyphs.length, offsets: [] as number[] }
    let offset = 0
    let end = 0
    for (const [n, part] of parts.entries()) {
      const at = offset
      offset += part.length
      const start = end
      end += (total > 0 ? widths[n]! / total : 1 / parts.length) * length
      const xs: number[] = []
      const ys: number[] = []
      for (const s of [start, end])
        for (const h of [em * BAND_ABOVE, -em * BAND_BELOW]) {
          xs.push(x + ax * s + px * h)
          ys.push(y + ay * s + py * h)
        }
      const box: Box = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)]
      const before = glyphs.at(-1)
      if (before && !part.trim() && swallowed(before, box, n > 0 ? 'run' : 'apart', parts[n + 1])) {
        // Give the ligature the space's share of this run so the gap cannot split the word again.
        if (n > 0) {
          const [left, top, right, bottom] = before.box
          before.box = [Math.min(left, box[0]), Math.min(top, box[1]), Math.max(right, box[2]), Math.max(bottom, box[3])]
        }
        continue
      }
      run.offsets.push(at)
      glyphs.push({ text: part, box, em })
    }
    // A landscape table can have its own text rotation that already puts the words upright.
    if (a === 0 && b > 0 && !style?.vertical && ay > Math.abs(ax)) sideways += run.offsets.length
    runs.push(run)
  }
  composeAccents(glyphs)
  const { width, height } = viewport
  const page: PageText = { glyphs, runs, width, height }
  // A turned header or a stamp in the margin must not change the direction of the body.
  if (sideways > glyphs.length / 2) {
    const upright = glyphs.map(({ text, em, box: [l, t, r, b] }): Glyph => ({ text, em, box: [t, width - r, b, width - l] }))
    page.forFind = { glyphs: upright, runs, width: height, height: width }
  }
  return page
}

/** The glyph at `offset` in run `run`: the first one that starts at or after it. */
export function glyphAtOffset(page: PageText, run: number, offset: number): number {
  const at = page.runs[run]
  if (!at) return page.glyphs.length
  let n = 0
  while (n < at.offsets.length && at.offsets[n]! < offset) n++
  return at.first + n
}
