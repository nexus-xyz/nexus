import { describe, expect, it } from 'vitest'
import { arrange, type Group, joined, nextGroup, scoped } from './rows'

const item = (id: string, label: string, words?: string) => ({ id, label, words, run: () => {} })
const groups: Group[] = [
  { head: 'Sessions', first: 1, items: [item('a', 'Fix the theme'), item('b', 'Dark theme'), item('c', 'Release')] },
  { head: 'Settings', typed: true, items: [item('s', 'Appearance', 'theme dark light')] },
]
const ids = (list: Group[]) => list.map((group) => group.items.map(({ id }) => id))

describe('the palette', () => {
  it('shows the first rows of each group before typing, and leaves out what only a search finds', () => expect(ids(arrange(groups, ''))).toEqual([['a']]))
  it('ranks the matches of each group, and finds a row by its words', () => expect(ids(arrange(groups, 'dark'))).toEqual([['b'], ['s']]))
  it('caps a group, and keeps the newer of two equal matches', () => expect(ids(arrange(groups, 'theme', 1))).toEqual([['a'], ['s']]))
  it('reads the scope from the first character', () => expect([scoped('> new'), scoped('/in'), scoped(' plain ')]).toEqual([{ scope: 'actions', words: 'new' }, { scope: 'pages', words: 'in' }, { scope: 'all', words: 'plain' }]))
  it('adds what Gateway found, but not what is listed already', () =>
    expect(ids(joined(groups.slice(0, 1), [{ head: 'Sessions', items: [item('a', 'Fix the theme'), item('z', 'Old')] }, { head: 'People', items: [item('p', 'Ana')] }]))).toEqual([['a', 'b', 'c', 'z'], ['p']]))
  it('takes Tab to the next group and round', () => expect([nextGroup([2, 3], 1), nextGroup([2, 3], 3), nextGroup([2, 3], 0, true)]).toEqual([2, 0, 2]))
})
