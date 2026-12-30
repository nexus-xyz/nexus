import { expect, it } from 'vitest'
import { every, lastRead, timesFor, usual, wordsOf } from './words'

it('says how often in the largest unit that fits', () => {
  expect([60, 300, 3_600, 21_600, 86_400, 5_400, 90].map(every)).toEqual(['Every minute', 'Every 5 minutes', 'Every hour', 'Every 6 hours', 'Every day', 'Every 90 minutes', 'Every 90 seconds'])
  expect(timesFor(5_400).map(({ value }) => value)).toEqual(['60', '300', '900', '3600', '5400', '21600', '86400'])
})

it('says when it was read, and to the owner how much', () => {
  const now = Date.parse('2026-12-30T12:00:00Z')
  const query = { name: 'a', params: [], refreshSeconds: 3_600 }
  expect(lastRead({ ...query, waits: true }, now)).toBe('')
  expect(lastRead(query, now)).toBe('Not read yet')
  expect(lastRead({ ...query, readAt: '2026-12-30T11:20:00Z' }, now)).toBe('Read 40m ago · every hour')
  expect(lastRead({ ...query, readAt: '2026-12-30T12:00:00Z', rowCount: 1 }, now)).toBe('Read just now · 1 row · every hour')
})

it('runs with what each parameter has, or leaves the values out', () => {
  expect(usual([{ name: 'since', type: 'date', default: '2026-11-01' }, { name: 'all', type: 'boolean', default: false }])).toEqual({ since: '2026-11-01', all: false })
  expect(usual([{ name: 'since', type: 'date', default: 1 }, { name: 'team', type: 'text' }])).toBeUndefined()
})

it('writes a cell of any kind', () => {
  expect([null, 0, false, { bytes: 12 }, { a: [1] }].map(wordsOf)).toEqual(['', '0', 'false', '12 bytes', '{"a":[1]}'])
})
