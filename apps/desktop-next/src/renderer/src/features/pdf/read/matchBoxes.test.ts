import { expect, it } from 'vitest'
import { Blocks } from './blocks'
import { noMatches } from './find'
import { matchBoxes } from './matchBoxes'

it('tints every line of one long search match', () => {
  const glyphs = Array.from({ length: 200_000 }, (_, n) => ({ text: 'a', em: 1, box: [0, n * 2, 1, n * 2 + 1] as const }))
  const hits = [{ page: 0, first: 0, last: glyphs.length - 1, before: '', found: 'a '.repeat(glyphs.length).trim(), after: '' }]
  const [others, current] = matchBoxes(glyphs, Blocks.of(glyphs), { ...noMatches(1, 0), hits, current: 0 }, 0)
  expect(others).toHaveLength(0)
  expect(current).toHaveLength(glyphs.length)
  expect(current.at(-1)).toEqual(glyphs.at(-1)!.box)
})
