import type { Box, Glyph } from './glyphs'
import { parted } from './text'

// A link to the top of a figure or table shows down through its caption.
// Include a table caption just above the landing, too. A link to a figure caption shows the drawing above it.

const BAND = 0.4
const FIGURE = 0.6
/** How far down a figure's band its caption is. */
const CAPTION = 0.7

const ABOVE = 6
const AROUND = 8
const CAPTION_LINES = 12
const SIZE_TOLERANCE = 0.05
const LINE_GAP_EM = 0.8
const ROW_TOP = 3
const ROW_GAP_EM = 1.5
const LANDS_ABOVE = 4
const LANDS_BELOW = 24
const OVER_GAP = 12
const TABLE_GAP_PITCHES = 1.5

// Short labels and small table cells can sit between the landing and the caption.
const PROSE_GLYPHS = 30
const PROSE_WIDTH = 0.35
const PROSE_EM = 0.9
const PROSE_ROWS = 2

type CaptionKind = 'figure' | 'table'
interface Caption { top: number; kind: CaptionKind; landed: boolean }
interface Row { box: [number, number, number, number]; em: number; glyphs: number; text: string }
const sound = ({ box }: Glyph) => box[0] < box[2] && box[1] < box[3] && box.every(Number.isFinite)

/** The page's text rows: glyphs whose tops are within ROW_TOP, split at a gutter; by top, then left. */
export function rowsOf(glyphs: readonly Glyph[]): Row[] {
  const sorted = glyphs.filter((glyph) => sound(glyph) && glyph.text.trim()).sort((a, b) => a.box[1] - b.box[1] || a.box[0] - b.box[0])
  const rows: Row[] = []
  for (let start = 0; start < sorted.length; ) {
    let end = start
    while (end < sorted.length && sorted[end]!.box[1] - sorted[start]!.box[1] < ROW_TOP) end++
    const line = sorted.slice(start, end).sort((a, b) => a.box[0] - b.box[0])
    start = end
    let row: Row | undefined
    let previous: Glyph | undefined
    for (const glyph of line) {
      if (row && previous && glyph.box[0] - previous.box[2] <= ROW_GAP_EM * Math.max(previous.em, glyph.em, 1)) {
        if (parted(previous, glyph)) row.text += ' '
        row.text += glyph.text
        row.box[1] = Math.min(row.box[1], glyph.box[1])
        row.box[2] = Math.max(row.box[2], glyph.box[2])
        row.box[3] = Math.max(row.box[3], glyph.box[3])
        row.em = Math.max(row.em, glyph.em)
        row.glyphs++
      } else {
        row = { box: [...glyph.box], em: glyph.em, glyphs: 1, text: glyph.text }
        rows.push(row)
      }
      previous = glyph
    }
  }
  return rows.sort((a, b) => a.box[1] - b.box[1] || a.box[0] - b.box[0])
}

/** "Figure 3:", "Fig.3", "FIG. 1.", "Table 2", "TABLE IV.": a numbered figure or table label at the row's start. */
export function captionKind(text: string): CaptionKind | undefined {
  const words = text.trimStart()
  const label = /^[A-Za-z]*/.exec(words)![0]
  const kind = /^(figure|fig)$/i.test(label) ? 'figure' : /^table$/i.test(label) ? 'table' : undefined
  if (!kind) return
  const number = words.slice(label.length).replace(/^\.+/, '').trim().split(/\s+/)[0]?.replace(/[.:)]+$/, '') ?? ''
  return /^[0-9]/.test(number) || /^[IVXLC]{1,6}$/.test(number) ? kind : undefined
}

const prose = (row: Row, captionEm: number, textWidth: number) => row.glyphs >= PROSE_GLYPHS && row.box[2] - row.box[0] >= PROSE_WIDTH * textWidth && row.em >= PROSE_EM * captionEm

/** A table caption that ends just above where the link lands (the caption over the table, the anchor after it). */
function captionOver(rows: readonly Row[], lands: number) {
  const last = rows.findLastIndex((row) => row.box[3] <= lands + LANDS_ABOVE && lands - row.box[3] <= OVER_GAP)
  for (let at = last, lines = 0; at >= 0 && lines < CAPTION_LINES; lines++) {
    const current = rows[at]!
    const kind = captionKind(current.text)
    if (kind) return kind === 'table' ? { first: current, last } : undefined
    const [left, top, right] = current.box
    const below = at
    at = rows.findLastIndex((row, n) =>
      n < below && row.box[3] <= top + 1 && top - row.box[3] <= LINE_GAP_EM * current.em &&
      Math.abs(row.em - current.em) <= SIZE_TOLERANCE * current.em && row.box[0] < right && row.box[2] > left
    )
  }
}

/** Measure the mean pitch between distinct rows. Cells across a gutter share a row. */
function tableEnd(rows: readonly Row[], lastCaption: number, captionEm: number, textWidth: number): number {
  const caption = rows[lastCaption]!
  let bottom = caption.box[3]
  let previous = caption.box[1]
  let first = 0
  let count = 0
  for (let i = lastCaption + 1; i < rows.length; i++) {
    const row = rows[i]!
    const [, top, , end] = row.box
    const gap = top - previous
    if (gap >= ROW_TOP) {
      const pitch = count > 1 ? (previous - first) / (count - 1) : undefined
      if (prose(row, captionEm, textWidth) || (pitch !== undefined && gap > TABLE_GAP_PITCHES * pitch)) {
        return Math.max(bottom, Math.min(bottom + AROUND, top))
      }
      if (!count) first = top
      previous = top
      count++
    }
    bottom = Math.max(bottom, end)
  }
  return bottom + AROUND
}

/** The caption at the landing, or below it with fewer than PROSE_ROWS rows of prose between (a float anchored at its top). */
function captionAt(rows: readonly Row[], lands: number, textWidth: number): Caption | undefined {
  const start = lands - LANDS_ABOVE
  const below = rows.filter((row) => row.box[1] >= start)
  const first = below[0]?.box[1]
  if (first === undefined) return
  for (const [index, row] of below.entries()) {
    const kind = captionKind(row.text)
    if (!kind) continue
    const [left, top, right] = row.box
    const landed = first <= lands + LANDS_BELOW && top - first < ROW_TOP
    if (!landed) {
      const between = below.slice(0, index).filter((other) => {
        const [l, t, r] = other.box
        return t > start && t < top && prose(other, row.em, textWidth) && Math.min(right, r) - Math.max(left, l) >= Math.min(right - left, r - l) * 0.5
      })
      if (between.length >= PROSE_ROWS) continue
    }
    return { top, kind, landed }
  }
}

/** Follow consecutive lines in the caption's type size. Tall glyphs can overlap the next line. */
function captionEnd(glyphs: readonly Glyph[], caption: number): number {
  const em = glyphs.find(({ box }) => Math.abs(box[1] - caption) < ROW_TOP)?.em ?? 10
  const matching = glyphs
    .filter((glyph) => glyph.box[1] >= caption - ROW_TOP && Math.abs(glyph.em - em) <= em * SIZE_TOLERANCE)
    .sort((a, b) => a.box[1] - b.box[1])
  let line = caption
  let end = caption
  let lines = 1
  for (const { box: [, top, , bottom] } of matching) {
    if (top < line + em * 0.6) {
      end = Math.max(end, bottom)
      continue
    }
    if (top - end > em * LINE_GAP_EM || lines >= CAPTION_LINES) break
    line = top
    end = bottom
    lines++
  }
  return end
}

export function band({ width, height, glyphs }: { width: number; height: number; glyphs: readonly Glyph[] }, lands?: number): Box {
  let [left, top, right, bottom] = [0, 0, width, height]
  let textWidth = width
  const inked = glyphs.filter(sound)
  if (inked.length) {
    const edge = (side: 0 | 1 | 2 | 3, pick: (a: number, b: number) => number) => inked.reduce((best, { box }) => pick(best, box[side]), inked[0]!.box[side])
    textWidth = edge(2, Math.max) - edge(0, Math.min)
    left = Math.max(edge(0, Math.min) - AROUND, 0)
    top = Math.max(edge(1, Math.min) - AROUND, 0)
    right = Math.min(edge(2, Math.max) + AROUND, width)
    bottom = Math.min(edge(3, Math.max) + AROUND, height)
    if (right - left < width * 0.6) [left, right] = [0, width]
  }
  const tall = (share: number) => Math.min((height * share * (right - left)) / width, bottom - top)
  const bounds = (from: number, to: number): Box => {
    const at = Math.min(Math.max(from, 0), Math.max(height - 1, 0))
    return [left, at, right, Math.min(Math.max(to, at + 1), height)]
  }
  const tableBand = (caption: number) => {
    const from = Math.max(caption - ABOVE, top)
    return bounds(from, Math.max(Math.min(from + tall(FIGURE), bottom), captionEnd(inked, caption) + AROUND))
  }
  if (lands !== undefined) {
    const rows = rowsOf(glyphs)
    const over = captionOver(rows, lands)
    if (over) return bounds(Math.max(over.first.box[1] - ABOVE, top), tableEnd(rows, over.last, over.first.em, textWidth))
    const caption = captionAt(rows, lands, textWidth)
    if (caption && !caption.landed) return bounds(Math.max(lands - ABOVE, top), captionEnd(inked, caption.top) + AROUND)
    if (caption?.kind === 'table') return tableBand(caption.top)
    if (caption) {
      const high = tall(FIGURE)
      const from = Math.min(Math.max(lands - high * CAPTION, top), Math.max(bottom - high, top))
      return bounds(from, from + high)
    }
  }
  const high = tall(BAND)
  const from = Math.min(Math.max(lands === undefined ? top : lands - ABOVE, top), Math.max(bottom - high, top))
  return bounds(from, from + high)
}

/** Cut in the middle, where an address says least. */
export function middleCut(address: string, most: number): string {
  const letters = [...address]
  if (letters.length <= most) return address
  const head = Math.ceil((most - 1) / 2)
  return `${letters.slice(0, head).join('')}…${letters.slice(letters.length - (most - 1 - head)).join('')}`
}
