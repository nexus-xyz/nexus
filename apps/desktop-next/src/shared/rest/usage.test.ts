import { describe, expect, it } from 'vitest'
import type { Rest } from './api'
import usage, { type Budgets, type Spend } from './usage'

const spend = (answer: object) => usage['usage.spend']!(undefined, { shared: async () => answer } as unknown as Rest) as Promise<Spend>

describe('spend', () => {
  it('keeps the budget’s own period, a month when Gateway says none', async () => {
    expect((await spend({ budgetPeriod: 'week' })).period).toBe('week')
    expect((await spend({})).period).toBe('month')
  })

  it('tells a member what is left, and nothing left apart from no cap', async () => {
    expect(await spend({ remainingUsd: 12.5 })).toMatchObject({ budgetUsd: null, remainingUsd: 12.5 })
    expect((await spend({ remainingUsd: 0 })).remainingUsd).toBe(0)
    expect((await spend({})).remainingUsd).toBeNull()
  })
})

describe('a person’s budget', () => {
  const people = async (one: object) => (await (usage['usage.budgets']!(undefined, { get: async () => ({ people: [{ userId: 'u', ...one }] }) } as unknown as Rest) as Promise<Budgets>)).people[0]!

  it('keeps what the limit counts apart from what was spent', async () => {
    expect(await people({ spentUsd: 90, limitUsd: 100, limitUsdDecimal: '100.000000', budgetUsedUsd: '88.100000', spentByRecordDateUsd: '91.250000' })).toMatchObject({ usedUsd: 88.1, spentUsd: 91.25, limitUsd: 100 })
  })
  it('uses the one figure of a server that says only that', async () => {
    expect(await people({ spentUsd: 90, spentUsdDecimal: '90.120000', limitUsd: 100 })).toMatchObject({ usedUsd: 90.12, spentUsd: 90.12 })
    expect(await people({ spentUsd: 5, budgetUsedUsd: null })).toMatchObject({ usedUsd: 5, limitUsd: null })
  })
})
