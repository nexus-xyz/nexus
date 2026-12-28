import { expect, it } from 'vitest'
import { Blocks, spanBoxes } from './blocks'
import type { Glyph } from './glyphs'
import { glyphAt, lineBoxes } from './text'

/** `n` words of one line from `x` to `right`, 4 points apart, `em` tall from `top` (pdf_blocks_tests' `line`). */
const line = (top: number, x: number, right: number, n: number, em: number): Glyph[] => {
  const width = (right - x + 4) / n
  return Array.from({ length: n }, (_, i) => ({ text: 'word', em, box: [x + i * width, top, x + i * width + width - 4, top + em] as const }))
}
const paragraph = (top: number, lines: number) => Array.from({ length: lines }, (_, i) => line(top + 12 * i, 150, 450, 6, 10)).flat()
const hanging = () => [...paragraph(0, 5), ...line(0, 125, 137, 2, 10), ...line(24, 40, 95, 3, 8), ...line(34, 40, 95, 3, 8)]

it('a page without text has no blocks and selects as before', () => {
  const b = Blocks.of([])
  expect(b.empty).toBe(true)
  expect(b.runs(2, 7, 10)).toEqual([[2, 7]])
  expect(b.runs(7, 2, 10)).toEqual([[2, 7]])
  expect(b.runs(undefined, undefined, 0)).toEqual([])
})
it('rotated or scattered glyphs give no blocks', () => {
  expect(Blocks.of(Array.from({ length: 30 }, (_, i) => line(i * 30, i * 30, i * 30 + 10, 1, 10)).flat()).empty).toBe(true)
})
it('a single-column page selects exactly as the page draws', () => {
  const g = [0, 1, 2].flatMap((i) => paragraph(i * 76, 4))
  const b = Blocks.of(g)
  expect(b.blocks).toHaveLength(3)
  for (let x = 0; x < g.length; x += 3) for (let y = 0; y < g.length; y += 3) expect(b.runs(x, y, g.length)).toEqual([[Math.min(x, y), Math.max(x, y)]])
})
it('a small run inside a paragraph belongs to it, and a narrow symbol in a column is body text', () => {
  const g = [...paragraph(0, 4), ...line(21, 200, 204, 1, 6)]
  const b = Blocks.of(g)
  expect(b.blockOf(g.length - 1)).toBe(b.blockOf(0))
  const h = [...paragraph(0, 4), ...line(80, 200, 203, 1, 6)]
  const c = Blocks.of(h)
  expect(c.blocks[c.blockOf(h.length - 1)!]!.kind).toBe('body')
})
it('a heading number hanging in the margin stays in the text; a note there is a margin note', () => {
  const b = Blocks.of(hanging())
  expect(b.blocks[b.blockOf(30)!]!.kind).toBe('body')
  expect(b.blocks[b.blockOf(32)!]!.kind).toBe('margin')
})
it('the end of a drag enters a margin note only when the pointer is on it', () => {
  const g = hanging()
  const b = Blocks.of(g)
  expect(glyphAt(g, 120, 29)).toBe(34)
  expect(b.focusAt(g, 0, 120, 29)).toBe(12)
  expect(b.focusAt(g, 0, 41, 29)).toBe(32)
  expect(b.focusAt(g, 0, 96, 29)).toBe(34)
  expect(b.focusAt(g, 32, 151, 29)).toBe(12)
})

it("dragEnd keeps the browser's end unless it is in a note the pointer has not reached", () => {
  const g = hanging()
  const b = Blocks.of(g)
  expect(b.dragEnd(g, 0, 35, 120, 29)).toBe(13)
  expect(b.dragEnd(g, 0, 33, 41, 29)).toBe(33)
  expect(b.dragEnd(g, 0, 14, 160, 29)).toBe(14)
  expect(Blocks.NONE.dragEnd(g, 0, 35, 120, 29)).toBe(35)
})

it('spanBoxes goes through the blocks', () => {
  const g = hanging()
  const b = Blocks.of(g)
  const body = lineBoxes(g, 0, 29)
  expect(body).toHaveLength(5)
  expect(spanBoxes(g, b, 0, 29)).toEqual(body)
  expect(spanBoxes(g, b, 29, 0)).toEqual(body)
  expect(spanBoxes(g, b, 0, 33)).toEqual([...body, ...lineBoxes(g, 32, 33)])
  expect(spanBoxes(g, Blocks.NONE, 0, 33)).toEqual(lineBoxes(g, 0, 33))
  expect(spanBoxes([], b, 0, 3)).toEqual([])
})

it('is quick on a dense page', () => {
  const g = Array.from({ length: 200 }, (_, row) => {
    const top = 140 * Math.floor(row / 10) + 12 * (row % 10)
    if (row % 10 === 9) return line(top + 8, 50, 600, 100, 10)
    return [...line(top, 50, 300, 50, 10), ...line(top, 350, 600, 50, 10)]
  }).flat()
  const start = performance.now()
  const b = Blocks.of(g)
  const elapsed = performance.now() - start
  expect(b.blocks).toHaveLength(60)
  expect(b.glyphAt(50)).toBe(100)
  expect(b.glyphAt(450)).toBe(50)
  expect(b.glyphAt(900)).toBe(900)
  expect(elapsed).toBeLessThan(30)
})
