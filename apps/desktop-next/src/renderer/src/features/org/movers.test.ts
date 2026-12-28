import { expect, it } from 'vitest'
import type { Report } from '@shared/rest/usage'
import { movers } from './movers'

const report = (spent: Record<string, number>) => ({ groups: Object.entries(spent).map(([key, spentUsd]) => ({ key, label: key, spentUsd })) }) as unknown as Report
const moved = (now: Record<string, number>, before: Record<string, number>) => movers([['Team', report(now), report(before)]]).map(({ label, change }) => `${label} ${change}`)

it('shows a rise or a fall of one cent, and nothing under it', () => {
  expect(moved({ a: 0.03 }, { a: 0.02 })).toEqual(['a 0.01'])
  expect(moved({ a: 0.02 }, { a: 0.03 })).toEqual(['a -0.01'])
  expect(moved({ a: 1.14 }, { a: 1.13 })).toEqual(['a 0.01'])
  expect(moved({ a: 0.029 }, { a: 0.02 })).toEqual([])
})
it('takes the five largest, what is new or gone included', () => {
  expect(moved({ a: 1, b: 2, c: 3, d: 4, e: 5, unassigned: 90 }, { f: 9, others: 80 })).toEqual(['f -9', 'e 5', 'd 4', 'c 3', 'b 2'])
})
