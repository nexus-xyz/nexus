import { expect, it } from 'vitest'
import { rowSaying } from './saying'
import type { Row } from './timeline'

const rows: Row[] = [
  { kind: 'user', key: 'user:1', text: 'Plan the\n\n  offsite in   Lisbon', images: [] },
  { kind: 'text', key: 'item:a', text: 'Lisbon in May is best.' },
  { kind: 'thinking', key: 'item:b', text: 'Only thought: Lisbon' },
  { kind: 'user', key: 'user:9', text: 'And in May?', images: [] },
]

it('finds the message a part was cut from, whatever its white space', () => {
  expect(rowSaying(rows, '…the offsite in Lisbon')).toBe('user:1')
  expect(rowSaying(rows, '… Lisbon in May is…')).toBe('item:a')
  expect(rowSaying(rows, 'in May')).toBe('user:9')
})
it('finds an earlier one of messages that say the same', () => {
  expect(rowSaying(rows, 'in May', 1)).toBe('item:a')
  expect(rowSaying(rows, 'in May', 2)).toBeUndefined()
})
it('finds nothing for a part that no message has', () => {
  expect(rowSaying(rows, 'Only thought')).toBeUndefined()
  expect(rowSaying(rows, '…')).toBeUndefined()
  expect(rowSaying([], 'Lisbon')).toBeUndefined()
})
