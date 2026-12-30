import { expect, it } from 'vitest'
import { Blocks } from './blocks'
import { findOn, MOST, noMatches } from './find'
import { pageText } from './glyphs'
import { indexForReader } from './pageIndex'
import { matchBoxes } from './matchBoxes'

it('tints every line of one long search match', () => {
  const glyphs = Array.from({ length: 200_000 }, (_, n) => ({ text: 'a', em: 1, box: [0, n * 2, 1, n * 2 + 1] as const }))
  const hits = [{ page: 0, first: 0, last: glyphs.length - 1, before: '', found: 'a '.repeat(glyphs.length).trim(), after: '' }]
  const [others, current] = matchBoxes({ glyphs, runs: [], width: 1, height: 400_000 }, Blocks.of(glyphs), { ...noMatches(1, 0), hits, current: 0 }, 0)
  expect(others).toHaveLength(0)
  expect(current).toHaveLength(glyphs.length)
  expect(current.at(-1)).toEqual(glyphs.at(-1)!.box)
})

it('marks the words of a clockwise page in line order, including a match across two lines', () => {
  const items = ['Aster blooms', 'today Aster'].map((str, n) => ({
    str, dir: 'ltr', transform: [10, 0, 0, 10, 20, 120 - 12 * n], width: str.length * 5, height: 10, fontName: 'body', hasEOL: true,
  }))
  const page = pageText({ items, styles: {}, lang: null }, { width: 200, height: 100, transform: [0, 1, 1, 0, 0, 0] }, () => 1)
  const index = indexForReader(page)
  const find = (words: string) => findOn(0, index.forFind ?? index, words, MOST)
  expect(find('aster').map(({ first, last }) => [first, last])).toEqual([[0, 4], [18, 22]])
  const hits = find('blooms today')
  const blocks = Blocks.of((page.forFind ?? page).glyphs)
  const [, current] = matchBoxes(page, blocks, { ...noMatches(1, 0), hits, current: 0 }, 0)
  expect(current).toHaveLength(2)
  const covered = page.glyphs.flatMap(({ box: [l, t, r, b] }, n) =>
    current.some(([x, y, right, bottom]) => x < (l + r) / 2 && (l + r) / 2 < right && y < (t + b) / 2 && (t + b) / 2 < bottom) ? [n] : [])
  expect(covered).toEqual([6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16])
})
