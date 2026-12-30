import { expect, it } from 'vitest'
import { Blocks } from './blocks'
import { findOn, MOST } from './find'
import type { Glyph } from './glyphs'
import { foldedRange, foldedStart, glyphsIn, indexFromBytes, indexPage, indexToBytes } from './pageIndex'
import { typeset } from './sample'

const at = (glyphs: Glyph[], word: string) => glyphs.map((glyph) => glyph.text).join('').indexOf(word)
const margin = (note = 'model', end = 'alpha three ends it.') => [
  ...typeset([['Alpha one begins the paragraph and is sim-', 100]], 150),
  ...typeset([[note, 102, 8]], 40),
  ...typeset([['ilar to the next line of the column', 112], [end, 124]], 150),
]
const columns = () => [
  ...typeset(['alize right one opens the second column.', 'Right two carries on across the page.', 'Right three ends the second column.'], 322),
  ...typeset(['Left one opens the first column.', 'Left two continues the paragraph.', 'Left three continues here.', 'Left four follows it.', 'Left five ends column gener-'], 72),
]

it('the find text reads a margin note after its paragraph and joins a word the note cut', () => {
  const g = margin()
  expect(indexPage(g, Blocks.NONE).folded).toContain('sim-model ilar')
  expect(indexPage(g).folded).toBe('alpha one begins the paragraph and is similar to the next line of the column alpha three ends it. model')
})

it('find gives the reading-order ends of a hit', () => {
  const g = margin()
  const index = indexPage(g)
  const first = at(g, 'sim-')
  const last = at(g, 'ilar') + 3
  expect(findOn(0, index, 'similar', MOST)).toMatchObject([{ first, last, found: 'similar' }])
  const start = index.folded.indexOf('similar')
  expect(glyphsIn(index, start, start + 'similar'.length)).toEqual([first, last])
  expect(foldedStart(index, at(g, 'model'))).toBeGreaterThan(foldedStart(index, at(g, 'alpha three')))
})

it('two columns drawn right first read left then right and join a word broken between them', () => {
  const index = indexPage(columns())
  expect(index.folded).toMatch(/^left one .*generalize right one .*right three ends the second column\.$/)
  const hits = findOn(0, index, 'generalize', MOST)
  expect(hits).toMatchObject([{ found: 'generalize' }])
  expect(hits[0]!.first).toBeGreaterThan(hits[0]!.last)
})

it("a hyphen at a paragraph's end does not join the margin note after it", () => {
  const g = margin('known facts', 'alpha three ends with well-')
  expect(indexPage(g).folded).toContain('well- known facts')
})

it('foldedRange takes either order', () => {
  const g = columns()
  const index = indexPage(g)
  const a = at(g, 'Left three')
  const b = at(g, 'Right two') + 2
  const range = foldedRange(index, a, b)
  expect(range).toEqual(foldedRange(index, b, a))
  expect(index.folded.slice(...range)).toBe('left three continues here. left four follows it. left five ends column generalize right one opens the second column. rig')
})

it('a page that reads in draw order keeps no order', () => {
  const index = indexPage(typeset([['First paragraph.', 100], ['Second paragraph.', 160], ['Third paragraph.', 220]]))
  expect(index.order).toBeUndefined()
  expect(index.rank).toBeUndefined()
})

it('a margin note already drawn last stays separate from a broken word', () => {
  const g = [
    ...typeset(['Alpha one begins the paragraph and runs on', 'alpha two continues the paragraph', 'alpha three ends with well-'], 150),
    ...typeset([['known facts', 102, 8]], 40),
  ]
  const index = indexPage(g)
  expect(index.order).toBeUndefined()
  expect(index.folded).toContain('well- known facts')
})

it('restores glyph positions, reading order and page leads from cached bytes', () => {
  const pages = [[], typeset(['École ﬃ']), typeset(['lower case']), typeset(['12', 'continued']), columns(), margin(), [{ ...typeset(['a'])[0]!, text: 'a'.repeat(300) }, ...typeset(['b'])]].map((glyphs) => indexPage(glyphs))
  expect(pages.slice(0, 4).map((page) => page.lead)).toEqual([{ kind: 'nothing' }, { kind: 'new' }, { kind: 'word', word: 'lower', first: true }, { kind: 'word', word: 'continued', first: false }])
  const entries = [...pages, undefined]
  expect(indexFromBytes(indexToBytes(entries))).toStrictEqual(entries)
})

it('rejects damaged, incomplete and obsolete index bytes', () => {
  const bytes = indexToBytes([indexPage(columns())])
  expect(indexFromBytes(bytes.subarray(0, -1))).toBeNull()
  expect(indexFromBytes(bytes.with(4, 0))).toBeNull()
  expect(indexFromBytes(bytes.with(0, 0))).toBeNull()
  expect(indexFromBytes(bytes.with(13, 255).with(16, 255))).toBeNull()
})

it('discards a cache that split the sideways word Oak into three letters', () => {
  const old = Uint8Array.of(80, 68, 73, 88, 1, 0, 0, 0, 1, 0, 0, 0, 1, 5, 0, 0, 0, 79, 32, 97, 32, 107, 5, 0, 0, 0, 111, 32, 97, 32, 107, 3, 0, 0, 0, 0, 2, 2, 0, 2, 2, 1)
  expect(indexFromBytes(old)).toBeNull()
  expect(indexFromBytes(old.with(4, 2))).toBeNull()
  expect(indexFromBytes(old.with(4, 3))).toBeNull()
})
