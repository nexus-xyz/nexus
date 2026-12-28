import type { TextContent, TextItem } from 'pdfjs-dist/types/src/display/api'
import { expect, it } from 'vitest'
import { glyphAtOffset, pageText, swallowed, type Glyph } from './glyphs'
import { indexPage } from './pageIndex'
import { textBetween } from './text'

const g = (text: string, left: number, right: number): Glyph => ({ text, box: [left, 700, right, 710], em: 10 })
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
