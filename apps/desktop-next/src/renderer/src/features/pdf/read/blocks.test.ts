import { expect, it } from 'vitest'
import { Blocks, boxesOf, spanBoxes } from './blocks'
import type { Glyph } from './glyphs'
import { typeset } from './sample'
import { glyphAt, lineBoxes, type Mark, NO_PAGE, ordered, type Page, runningLines, runsOn, textAcross } from './text'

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
  // The least of five runs: a busy CI runner can stall any one of them.
  let elapsed = Number.POSITIVE_INFINITY
  let b = Blocks.NONE
  for (let run = 0; run < 5; run++) {
    const start = performance.now()
    b = Blocks.of(g)
    elapsed = Math.min(elapsed, performance.now() - start)
  }
  expect(b.blocks).toHaveLength(60)
  expect(b.glyphAt(50)).toBe(100)
  expect(b.glyphAt(450)).toBe(50)
  expect(b.glyphAt(900)).toBe(900)
  expect(elapsed).toBeLessThan(30)
})

const PARA = ['Alpha one begins the paragraph and runs on', 'alpha two keeps going across the column', 'alpha three goes on with more of the words', 'alpha four ends the paragraph.']
const NOTE = ['Notebook 5.1', 'Least squares', 'loss']
const NEXT = ['Beta one starts a second paragraph', 'beta two ends it.']
// The PDF draws the note after the first line of the paragraph.
const marginPage = (): Glyph[] => [
  ...typeset([PARA[0]!], 150),
  ...typeset(NOTE.map((text, n): [string, number, number] => [text, 102 + n * 10, 8]), 40),
  ...typeset([[PARA[1]!, 112], ...PARA.slice(2)], 150),
  ...typeset([[NEXT[0]!, 160], NEXT[1]!], 150)
]
const LEFT = ['Left one opens the first column here.', 'Left two goes on in the first column.', 'Left three is the middle of column one.', 'Left four goes on in column one.', 'Left five ends column one.']
const RIGHT = ['Right one opens the second column.', 'Right two goes on in column two.', 'Right three is the middle of it.', 'Right four goes on in column two.', 'Right five ends column two.']
const at = (g: readonly Glyph[], word: string) => g.map((one) => one.text).join('').indexOf(word)
const leaf = (glyphs: Glyph[], blocks = true): Page => ({ glyphs, height: 800, blocks: blocks ? Blocks.of(glyphs) : undefined })
const marks = (g: Glyph[], first: string, last: string): [Mark, Mark] => [{ page: 0, glyph: at(g, first) }, { page: 0, glyph: at(g, last) + last.length - 1 }]
const copied = (page: Page, a: Mark, b: Mark) => textAcross(a, b, (n) => (n === 0 ? page : NO_PAGE))

it('a drag over a paragraph leaves out the margin note beside it', () => {
  const g = marginPage()
  const [a, b] = marks(g, 'Alpha', PARA[3]!)
  expect(copied(leaf(g, false), a, b)).toContain('Notebook')
  expect(copied(leaf(g), a, b)).toBe(PARA.join(' '))
  expect(copied(leaf(g), b, a)).toBe(PARA.join(' '))
  const page = leaf(g)
  const [from, to] = ordered(a, b, () => page)
  const lines = boxesOf(g, runsOn(from, to, 0, page))
  expect(lines).toHaveLength(4)
  expect(lines.every((box) => box[0] >= 149)).toBe(true)
})
it('a drag from a paragraph into the next skips the note, and one into the note takes it', () => {
  const g = marginPage()
  const copy = (first: string, last: string) => copied(leaf(g), ...marks(g, first, last))
  expect(copy('Alpha', NEXT[1]!)).toBe([...PARA, ...NEXT].join(' '))
  expect(copy('Alpha', 'squares')).toBe([...PARA, ...NOTE.slice(0, 2)].join(' '))
  expect(copy('Notebook', 'loss')).toBe(NOTE.join(' '))
})
it('a drag down the first column flows into the top of the second, whichever column is drawn first', () => {
  for (const g of [[...typeset(LEFT, 72), ...typeset(RIGHT, 322)], [...typeset(RIGHT, 322), ...typeset(LEFT, 72)]]) {
    const [a, b] = marks(g, 'Left three', RIGHT[1]!)
    const expected = [...LEFT.slice(2), ...RIGHT.slice(0, 2)].join(' ')
    expect(copied(leaf(g), a, b)).toBe(expected)
    expect(copied(leaf(g), b, a)).toBe(expected)
  }
})

function columnsWithCaption() {
  const head = typeset([['Journal issue 3', 25]], 322)
  const caption = typeset([['FIG. 2. Measurements over time.', 160], 'The solid line shows the mean.'], 322)
  const glyphs = [...typeset(LEFT, 72), ...head, ...caption, ...typeset([[RIGHT[0]!, 220], ...RIGHT.slice(1)], 322)]
  const page = leaf(glyphs)
  const neighbor = leaf(typeset([['Journal issue 4', 25]], 322))
  const book = (n: number) => n === 0 ? page : n === 1 ? neighbor : NO_PAGE
  return { glyphs, page, book }
}

it('a two-column drag skips the running head and the column-width caption between the columns', () => {
  const { glyphs, page, book } = columnsWithCaption()
  const [a, b] = marks(glyphs, LEFT[4]!, RIGHT[0]!)
  expect(textAcross(a, b, book)).toBe(LEFT[4] + ' ' + RIGHT[0])
  expect(textAcross(b, a, book)).toBe(LEFT[4] + ' ' + RIGHT[0])
  expect(boxesOf(glyphs, runsOn(a, b, 0, page, runningLines(0, book)))).toHaveLength(2)
})

it('a drag that starts inside a caption keeps the caption', () => {
  const { glyphs, book } = columnsWithCaption()
  const [a, b] = marks(glyphs, 'Measurements', RIGHT[0]!)
  expect(textAcross(a, b, book)).toBe('Measurements over time. The solid line shows the mean. ' + RIGHT[0])
})

it('a drag that starts inside a running head keeps that head', () => {
  const { glyphs, book } = columnsWithCaption()
  const [a, b] = marks(glyphs, 'issue', RIGHT[0]!)
  expect(textAcross(a, b, book)).toBe('issue 3 ' + RIGHT[0])
})

it('a repeated footer beside body text drops only the matching lines', () => {
  const glyphs = typeset([['The last paragraph', 720], 'Journal 3'])
  const page = leaf(glyphs)
  const neighbor = leaf(typeset([['Journal 4', 732]]))
  const book = (n: number) => n === 0 ? page : n === 1 ? neighbor : NO_PAGE
  expect(page.blocks?.blocks).toHaveLength(1)
  expect(textAcross({ page: 0, glyph: 0 }, { page: 0, glyph: Infinity }, book)).toBe('The last paragraph')
})

it('a copy over a page break leaves out the foot it ends in, with blocks or without', () => {
  for (const blocks of [true, false]) {
    const pages = [3, 4].map((n) => leaf(typeset([['The first paragraph', 300], 'goes on here', [`Journal ${n}`, 720]]), blocks))
    const book = (n: number) => pages[n] ?? NO_PAGE
    const last = pages[1]!.glyphs.length - 1
    expect(textAcross({ page: 0, glyph: 0 }, { page: 1, glyph: last }, book)).toBe('The first paragraph goes on here The first paragraph goes on here')
  }
})

it('a Roman numeral table label marks a caption', () => {
  expect(Blocks.of(typeset(['TABLE IV. Results'])).blocks[0]?.kind).toBe('caption')
})
