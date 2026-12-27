import { expect, test } from 'vitest'
import { firstToOpen } from './first'

const directory = { channels: ['general', 'releases'], rooms: [{ path: 'dm/kit', members: [] }] }

test('opens what is unread, else the first as the list shows them', () => {
  expect(firstToOpen(directory, [], ['dm/kit'])).toBe('dm/kit')
  expect(firstToOpen(directory, [], [])).toBe('general')
  expect(firstToOpen(directory, [{ paths: ['general'] }], [])).toBe('releases')
  expect(firstToOpen({ channels: [], rooms: null }, [], [])).toBeUndefined()
})
