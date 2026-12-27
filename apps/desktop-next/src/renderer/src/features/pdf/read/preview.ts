import type { Box, Glyph } from './glyphs'

// What the preview of a link shows of the page it goes to (nexus #2526): a band as wide as the text, from where the link
// lands. One that lands on a figure's caption shows what is above it too.

const BAND = 0.4
const FIGURE = 0.6
/** How far down a figure's band its caption is. */
const CAPTION = 0.7

/** The top of the line at `lands`, or just under it, when it starts with "Fig". */
function captionAt(glyphs: readonly Glyph[], lands: number): number | undefined {
  const line = Math.min(...glyphs.filter(({ box }) => box[1] >= lands - 4).map(({ box }) => box[1]))
  if (!(line <= lands + 24)) return
  const on = ({ box }: Glyph) => Math.abs(box[1] - line) < 3
  // Its runs may be in any order: the leftmost letter starts it.
  const start = glyphs.reduce((best, glyph, n) => (on(glyph) && (best < 0 || glyph.box[0] < glyphs[best]!.box[0]) ? n : best), -1)
  const words = glyphs.slice(Math.max(start, 0)).filter(on).slice(0, 8)
  return words.map(({ text }) => text).join('').trimStart().startsWith('Fig') ? line : undefined
}

export function band({ width, height, glyphs }: { width: number; height: number; glyphs: readonly Glyph[] }, lands?: number): Box {
  let [left, top, right, bottom] = [0, 0, width, height]
  if (glyphs.length) {
    const edge = (side: 0 | 1 | 2 | 3, pick: (a: number, b: number) => number) => glyphs.reduce((best, { box }) => pick(best, box[side]), glyphs[0]!.box[side])
    left = Math.max(edge(0, Math.min) - 8, 0)
    top = Math.max(edge(1, Math.min) - 8, 0)
    right = Math.min(edge(2, Math.max) + 8, width)
    bottom = Math.min(edge(3, Math.max) + 8, height)
    // A page of a few words is shown across.
    if (right - left < width * 0.6) [left, right] = [0, width]
  }
  const caption = lands === undefined ? undefined : captionAt(glyphs, lands)
  const tall = Math.min((height * (caption === undefined ? BAND : FIGURE) * (right - left)) / width, bottom - top)
  const from = lands === undefined ? top : caption === undefined ? lands - 6 : lands - tall * CAPTION
  const at = Math.min(Math.max(from, top), Math.max(bottom - tall, top))
  return [left, at, right, at + tall]
}

/** Cut in the middle, where an address says least. */
export function middleCut(address: string, most: number): string {
  const letters = [...address]
  if (letters.length <= most) return address
  const head = Math.ceil((most - 1) / 2)
  return `${letters.slice(0, head).join('')}…${letters.slice(letters.length - (most - 1 - head)).join('')}`
}
