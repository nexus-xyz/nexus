import { describe, expect, it } from 'vitest'
import type { Rest } from './api'
import usage, { type Spend } from './usage'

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
