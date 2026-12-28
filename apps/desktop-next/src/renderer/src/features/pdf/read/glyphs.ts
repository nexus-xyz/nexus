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

const isRun = (item: TextItem | TextMarkedContent): item is TextItem => 'str' in item
const split = typeof Intl === 'object' && 'Segmenter' in Intl ? new Intl.Segmenter(undefined, { granularity: 'grapheme' }) : undefined
/** The letters of a run as a reader sees them: an accent stays with its letter. */
// eslint-disable-next-line no-control-regex
const letters = (text: string) => (/^[\x00-\x7f]*$/.test(text) ? [...text] : split ? Array.from(split.segment(text), (one) => one.segment) : [...text])

/** `transform` puts the PDF's own space on the page as drawn, at one pixel a point (pdf.js's viewport at scale 1). */
export function pageText(content: TextContent, viewport: { width: number; height: number; transform: number[] }, measure: Measure): PageText {
  const glyphs: Glyph[] = []
  const runs: PageText['runs'] = []
  const [a, b, c, d, e, f] = viewport.transform as [number, number, number, number, number, number]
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
      run.offsets.push(offset)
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
      glyphs.push({ text: part, box: [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)], em })
    }
    runs.push(run)
  }
  return { glyphs, runs, width: viewport.width, height: viewport.height }
}

/** The glyph at `offset` in run `run`: the last one that starts at or before it. */
export function glyphAtOffset(page: PageText, run: number, offset: number): number {
  const at = page.runs[run]
  if (!at) return page.glyphs.length
  let n = 0
  while (n < at.offsets.length && at.offsets[n]! < offset) n++
  return at.first + n
}
