import { expect, it } from 'vitest'
import { countWords, findOn, MOST, noMatches, onPage, query, stepped, withPages } from './find'
import { indexPage } from './pageIndex'
import { typeset } from './sample'

// The rules are of nexus #2541, #2919.

const page = (...lines: string[]) => indexPage(typeset(lines))
const find = (index: ReturnType<typeof page>, words: string, at = 0) => findOn(at, index, query(words)!, MOST)

it('finds words in any case, without their accents, and across a line break', () => {
  const index = page('Le modèle de', 'Diffusion apprend')
  expect(find(index, 'MODELE')).toHaveLength(1)
  expect(find(index, 'de  diffusion')[0]).toMatchObject({ first: 10, last: 20, found: 'de Diffusion' })
})
it('finds a word whole that a hyphen broke at a line end, and does not join a name', () => {
  expect(find(page('the net-', 'work learns'), 'network')).toHaveLength(1)
  expect(find(page('by Jean-', 'Paul'), 'jeanpaul')).toHaveLength(0)
})
it('finds a word with its hyphen where a line end took it, and only there', () => {
  const index = page('naked self-', 'interest and self-interest, selfinterest')
  expect(find(index, 'self-interest').map(({ found }) => found)).toEqual(['selfinterest', 'self-interest'])
  expect(find(index, 'naked self-interest')).toHaveLength(1)
  expect(find(page('a selfinterest'), 'self-interest')).toHaveLength(0)
})
it('says what is around a match, cut at words', () => {
  const [hit] = find(page(`${'word '.repeat(20)}target ${'word '.repeat(20)}`), 'target')
  expect(hit!.found).toBe('target')
  expect(hit!.before).toMatch(/^…word .*word $/)
  expect(hit!.after).toMatch(/^ word .*word…$/)
})
it('searches from two letters on', () => {
  expect(query(' a ')).toBeUndefined()
  expect(query(' ab ')).toBe('ab')
})

const pages = [page('loss one'), page('none'), page('loss two'), page('loss three', 'and loss')]
const read = (matches: ReturnType<typeof noMatches>, ...some: number[]) => withPages(matches, some.map((at) => ({ page: at, hits: find(pages[at]!, 'loss', at) })))

it('keeps page order whatever comes first, and shows none before the pages ahead of it are read', () => {
  let matches = noMatches(4, 1)
  expect(countWords(matches)).toBe('Searching…')
  matches = read(matches, 2)
  expect(matches.current).toBe(-1)
  matches = read(matches, 1)
  expect([matches.current, countWords(matches)]).toEqual([0, '1 of 1…'])
  // Ones found ahead of it later do not move the one shown.
  matches = read(matches, 0, 3)
  expect(matches.hits.map((hit) => hit.page)).toEqual([0, 2, 3, 3])
  expect(countWords(matches)).toBe('2 of 4')
  expect(onPage(matches, 3)).toMatchObject({ from: 2, hits: [{ page: 3 }, { page: 3 }] })
})
it('starts over at the first one when none is after the page', () => expect(read(noMatches(4, 3), 0, 1, 2).current).toBe(-1))
it('goes round at both ends', () => {
  const matches = read(noMatches(4, 0), 0, 1, 2, 3)
  expect(stepped(matches, -1).current).toBe(3)
  expect(stepped(stepped(matches, -1), 1).current).toBe(0)
})
it('keeps the first of a very common word, and says that there are more', () => {
  const hits = Array.from({ length: MOST + 1 }, (_, n) => ({ page: 0, first: n, last: n, before: '', found: 'a', after: '' }))
  const matches = withPages(noMatches(1, 0), [{ page: 0, hits }])
  expect(matches.hits).toHaveLength(MOST)
  expect(countWords(matches)).toBe('1 of 5,000+')
})
it('says that there is none', () => expect(countWords(withPages(noMatches(1, 0), [{ page: 0, hits: [] }]))).toBe('No matches'))
