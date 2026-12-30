import { expect, it } from 'vitest'
import { roomSessions } from './channelSessions'

it('removes a thread, a side chat, and a nested session regardless of arrival order', () => {
  const rows = [
    { id: 'mine', startedBy: 'person' },
    { id: 'nested', parent: 'side' },
    { id: 'side', parent: 'work' },
    { id: 'work', startedBy: { kind: 'room', id: 'message' } },
    { id: 'other', startedBy: 'room' },
    { id: 'archived', root: 'work' },
    { id: 'visible', parent: 'mine' },
  ]
  for (const order of [rows, rows.toReversed()]) {
    expect(roomSessions(order, new Set())).toEqual(new Set(['work', 'side', 'nested', 'archived', 'other']))
  }
})

it('remembers verified parents missing from later pages and handles cycles', () => {
  const known = new Set(['a'])
  const rows = [{ id: 'a', parent: 'b' }, { id: 'b', parent: 'a' }, { id: 'c', parent: 'c' }]
  expect(roomSessions(rows, known)).toEqual(new Set(['a', 'b']))
  expect(known).toEqual(new Set(['a']))
})
