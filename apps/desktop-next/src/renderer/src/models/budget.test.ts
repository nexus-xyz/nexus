import { expect, test, vi } from 'vitest'

vi.mock('@/services/platform', () => ({ call: vi.fn(), platform: vi.fn() }))
const { budgetOf } = await import('./budget')

const spend = { budgetUsd: 30, spentUsd: 20.97, reservedUsd: 0, remainingUsd: 9.03, period: 'month' as const }
const own = { userId: 'u', name: 'Ada', limitUsd: 50 as number | null, spentUsd: 12.5, atLimit: false, reservedUsd: 0, source: 'own', role: 'owner', limitManager: false }
const now = new Date('2026-12-12T10:00:00Z')

test('an owner sees their own month, never the organization’s', () => {
  expect(budgetOf(spend, own, now)).toEqual({ figure: '$37.50', rest: 'left of your $50', left: 75, caption: 'Your budget · resets Jan 1', resets: 'Jan 1' })
  expect(budgetOf(spend, { ...own, limitUsd: null }, now)).toEqual({ figure: '$12.50', rest: 'spent this month', caption: 'No personal limit · resets Jan 1' })
  // Their month is not read yet: no number of somebody else in its place.
  expect(budgetOf(spend, undefined, now)).toBeUndefined()
  expect(budgetOf(undefined, own, now)).toBeUndefined()
})

test('a member sees what is left for them', () => {
  expect(budgetOf({ ...spend, budgetUsd: null, remainingUsd: 1.25, resetsAt: '2026-12-01T00:00:00Z' }, undefined, now)).toEqual({ figure: '$1.25', rest: 'left for you', caption: 'Your budget · resets Dec 1', resets: 'Dec 1' })
})
