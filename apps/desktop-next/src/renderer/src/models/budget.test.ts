import { expect, test, vi } from 'vitest'

vi.mock('@/services/platform', () => ({ call: vi.fn(), platform: vi.fn() }))
const { budgetOf } = await import('./budget')

const spend = { budgetUsd: 30, spentUsd: 20.97, reservedUsd: 0, remainingUsd: 9.03, period: 'month' as const }
const own = { userId: 'u', name: 'Ada', email: '', remainingUsd: null, limitUsd: 50 as number | null, spentUsd: 12.5, usedUsd: 12.5, atLimit: false, reservedUsd: 0, source: 'own', role: 'owner', limitManager: false }
const now = new Date('2026-12-12T10:00:00Z')

test('an owner sees their own month, never the organization’s', () => {
  expect(budgetOf(spend, own, now)).toEqual({ figure: '$12.50', rest: 'used of your $50', used: 25, caption: 'Your budget · resets Jan 1', resets: 'Jan 1' })
  expect(budgetOf(spend, { ...own, limitUsd: null }, now)).toEqual({ figure: '$12.50', rest: 'spent this month', caption: 'No personal limit · resets Jan 1' })
  // Their month is not read yet: no number of somebody else in its place.
  expect(budgetOf(spend, undefined, now)).toBeUndefined()
  expect(budgetOf(undefined, own, now)).toBeUndefined()
})

test('a member sees what they spent', () => {
  expect(budgetOf({ ...spend, budgetUsd: null, remainingUsd: 1.25, resetsAt: '2026-12-01T00:00:00Z' }, undefined, now)).toEqual({ figure: '$20.97', rest: 'spent this month', caption: 'Your budget · resets Dec 1', resets: 'Dec 1' })
})

test('a budget with nothing left says so', () => {
  expect(budgetOf(spend, { ...own, usedUsd: 49, reservedUsd: 1 }, now)?.spent).toBe(true)
  expect(budgetOf({ ...spend, budgetUsd: null, remainingUsd: 0 }, undefined, now)?.spent).toBe(true)
  expect(budgetOf(spend, own, now)?.spent).toBeUndefined()
})

test('spend under a cent is exact, and a limit stays short', () => {
  expect(budgetOf({ ...spend, budgetUsd: null, remainingUsd: null, spentUsd: 0.002814 }, undefined, now)).toEqual({ figure: '$0.002814', rest: 'spent this month', caption: 'No personal limit' })
  expect(budgetOf({ ...spend, budgetUsd: null, remainingUsd: null, spentUsd: 0.3114 - 0.308586 }, undefined, now)?.figure).toBe('$0.002814')
  expect(budgetOf(spend, { ...own, limitUsd: null, spentUsd: 0.01 }, now)).toEqual({ figure: '$0.01', rest: 'spent this month', caption: 'No personal limit · resets Jan 1' })
  expect(budgetOf(spend, { ...own, limitUsd: 50, usedUsd: 0, reservedUsd: 0 }, now)).toMatchObject({ figure: '$0', rest: 'used of your $50', used: 0 })
  expect(budgetOf(spend, { ...own, limitUsd: 10, usedUsd: 0.002814, reservedUsd: 0 }, now)?.figure).toBe('$0.002814')
  expect(budgetOf(spend, { ...own, limitUsd: 50, usedUsd: 49, reservedUsd: 1 }, now)).toMatchObject({ figure: '$50', used: 100 })
})

test('a limit counts the calls that began this month, not one from last month that was recorded in this one', () => {
  expect(budgetOf(spend, { ...own, spentUsd: 14, usedUsd: 12.5 }, now)).toMatchObject({ figure: '$12.50', used: 25 })
  expect(budgetOf(spend, { ...own, limitUsd: null, spentUsd: 14, usedUsd: 12.5 }, now)).toMatchObject({ figure: '$14.00', rest: 'spent this month' })
})
