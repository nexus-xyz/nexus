import type { TextContent, TextItem } from 'pdfjs-dist/types/src/display/api'
import { expect, it } from 'vitest'
import { composeAccents, glyphAtOffset, pageText, swallowed, type Glyph } from './glyphs'
import { DocText } from './anchor'
import { glyphsIn, indexForReader, indexPage, indexToBytes } from './pageIndex'
import { textBetween } from './text'

const g = (text: string, left: number, right: number, top = 700): Glyph => ({ text, box: [left, top, right, top + 10], em: 10 })
const view = { width: 600, height: 800, transform: [1, 0, 0, -1, 0, 800] }
const item = (str: string, x: number, width: number): TextItem => ({
  str, dir: 'ltr', transform: [10, 0, 0, 10, x, 100], width, height: 10, fontName: 'f', hasEOL: false
})
const content = (...items: TextItem[]): TextContent => ({
  items, styles: { f: { fontFamily: 'serif', ascent: 0.8, descent: -0.2, vertical: false } }, lang: null
})
const even = () => 1

it('a space under the tail of a ligature is no word space', () => {
  const fi = g('ﬁ', 100, 106)
  expect(swallowed(fi, [103, 700, 106, 710], 'apart', 'n')).toBe(true)
  expect(swallowed(fi, [103, 700, 106.4, 710], 'apart', 'n')).toBe(true)
  expect(swallowed(g('i', 100, 102.2), [102.2, 700, 104.7, 710], 'apart', 'n')).toBe(false)
  expect(swallowed(g(' ', 100, 106), [103, 700, 106, 710], 'apart', 'n')).toBe(false)
  expect(swallowed(g('i', 100, 104), [102, 720, 104, 730], 'apart', 'n')).toBe(false)
  expect(swallowed(fi, [106, 700, 109, 710], 'run', 'c')).toBe(true)
  expect(swallowed(fi, [106, 700, 109, 710], 'run', 'C')).toBe(false)
  expect(swallowed(g('ﬀ', 100, 106), [106, 700, 109, 710], 'run', 'm')).toBe(false)

  const page = pageText(content(item('ﬁ', 100, 6), item(' ', 103, 3), item('nd', 106, 10)), view, even)
  expect(textBetween(page.glyphs, 0, Infinity)).toBe('ﬁnd')
  expect(page.glyphs[glyphAtOffset(page, 1, 0)]?.text).toBe('n')
})

it('a run with a space after a ligature reads as one word, and its offsets still find their letters', () => {
  const page = pageText(content(item('signiﬁ cant', 100, 60)), view, even)
  expect(textBetween(page.glyphs, 0, Infinity)).toBe('signiﬁcant')
  expect(indexPage(page.glyphs).folded).toBe('significant')
  expect(page.glyphs).toHaveLength(10)
  expect(page.runs[0]?.offsets).toEqual([0, 1, 2, 3, 4, 5, 7, 8, 9, 10])
  expect(page.glyphs[glyphAtOffset(page, 0, 6)]?.text).toBe('c')

  const staff = pageText(content(item('staﬀ met', 100, 40)), view, even)
  expect(textBetween(staff.glyphs, 0, Infinity)).toBe('staﬀ met')
})

it('an accent drawn before its letter joins it', () => {
  const glyphs = [g('B', 100, 106.7), g('j', 106.7, 108.9), g('¨', 108.9, 112.2), g('o', 108.9, 114.5), g('r', 114.5, 117.8)]
  composeAccents(glyphs)
  expect(glyphs.map(glyph => glyph.text)).toEqual(['B', 'j', '', 'ö', 'r'])
  expect(textBetween(glyphs, 0, Infinity)).toBe('Björ')
  expect(indexPage(glyphs).folded).toBe('bjor')
})

it('an accent drawn after its letter joins it, and a dotless i takes it', () => {
  const glyphs = [g('e', 100, 105.6), g('´', 101.1, 104.4), g('c', 105.6, 110.6)]
  composeAccents(glyphs)
  expect(glyphs.map(glyph => glyph.text)).toEqual(['é', '', 'c'])
  const dotless = [g('ı', 100, 102.8), g('´', 100, 103.3)]
  composeAccents(dotless)
  expect(dotless.map(glyph => glyph.text)).toEqual(['í', ''])
})

it('an accent beside letters or on another line stays', () => {
  for (const glyphs of [
    [g('a', 90, 95), g('¨', 100, 103.3), g('b', 110, 115)],
    [g('¨', 100, 103.3, 720), g('o', 100, 105.6)],
    [g(' ', 90, 95), g('`', 95, 98), g(' ', 98, 103)],
    [g('¨', 100, 104), g('o', 103, 108)]
  ]) {
    const original = glyphs.map(glyph => glyph.text)
    composeAccents(glyphs)
    expect(glyphs.map(glyph => glyph.text)).toEqual(original)
  }
})

it('pdf.js runs of a TeX accent read as one word', () => {
  const page = pageText(content(item('Bj¨', 100, 15), item('orck', 110, 20)), view, even)
  expect(textBetween(page.glyphs, 0, Infinity)).toBe('Björck')
  expect(page.runs.map(run => run.first)).toEqual([0, 3])
  expect(page.glyphs[glyphAtOffset(page, 1, 1)]?.text).toBe('r')
})

const clockwise = { width: 800, height: 600, transform: [0, 1, 1, 0, 0, 0] }
const upright = item('Revenue per year', 100, 80)
const turned = { ...upright, transform: [0, 10, -10, 0, 100, 100] }
const vertical = content(item('日本語', 100, 30))
vertical.styles.f!.vertical = true

it.each<[string, typeof view, TextContent]>([
  ['a landscape table the page rotation puts upright', clockwise, content(turned)],
  ['a turned table heading', clockwise, content(turned, item('Year', 40, 20))],
  ['an arXiv stamp in the margin', view, content(upright, { ...turned, str: 'arXiv' })],
  ['vertical writing', clockwise, vertical],
  ['a half turn', { ...view, transform: [-1, 0, 0, 1, 600, 0] }, content(upright)],
  ['a counterclockwise turn', { ...clockwise, transform: [0, -1, -1, 0, 800, 600] }, content(upright)],
])('keeps the same index for %s', (_, viewport, words) => {
  const page = pageText(words, viewport, even)
  expect(indexToBytes([indexForReader(page)])).toEqual(indexToBytes([indexPage(page.glyphs)]))
})

it.each([
  [view, 'aster', 'orchid cobalt ', ' continue turn-0-light.pdf', 14],
  [clockwise, 'a s t e r', 'o r c h i d c o b a l t ', ' c o n t i n u e t u r n - 9 0 -', 24],
] as const)('keeps a saved passage on its letters and copies the same text for %s', (viewport, exact, prefix, suffix, start) => {
  const words = ['Orchid', 'Cobalt', 'Aster', 'Continue', viewport === view ? 'turn-0-light.pdf' : 'turn-90-light.pdf']
  const items = words.map((word, n) => ({
    ...item(word, 120, word.length * 10), transform: [20, 0, 0, 20, n === 4 ? 70 : 120, [590, 490, 405, 275, 90][n]!],
  }))
  const page = pageText(content(...items), viewport, even)
  const index = indexForReader(page)
  const doc = new DocText([{ text: index.folded, lead: index.lead }], 1)
  const anchor = { quote: { exact, prefix, suffix }, position: { page: 1, start } }
  const found = doc.locate(anchor, 'position')!
  expect(glyphsIn(index, found.start[1], found.end[1])).toEqual([12, 16])
  expect(doc.anchor(found.start, found.end)).toEqual(anchor)
  expect(textBetween(page.glyphs, 12, 16).toLowerCase()).toBe(exact)
})
