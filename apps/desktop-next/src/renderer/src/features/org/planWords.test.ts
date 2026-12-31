import { describe, expect, it } from 'vitest'
import type { LivePlan, Plan } from '@shared/rest/billing'
import { topOf } from './BillingSpend'
import { costWords, priceWords, waiting } from './planWords'

const live = (of: Partial<LivePlan> = {}): LivePlan => ({ plan: 'pro', interval: 'month', seats: 3, ends: '', renews: '', pending: null, ...of })
const plan = (of: Partial<Plan> = {}): Plan => ({ key: 'pro', name: 'Pro', perSeat: true, minSeats: 1, includedHours: 40, prices: [{ interval: 'month', amountUsd: '25.00', includedUsd: '20' }, { interval: 'year', amountUsd: '250.00', includedUsd: '20' }], ...of })

describe('what a plan costs', () => {
  it('is the price of all seats, of the period that is paid', () => {
    expect(costWords(live(), [plan()])).toBe('$75.00 a month for 3 seats')
    expect(costWords(live({ interval: 'year', seats: 1 }), [plan()])).toBe('$250.00 a year for 1 seat')
    expect(costWords(live(), [plan({ perSeat: false })])).toBe('$25.00 a month')
  })
  it('names no amount that is not known', () => {
    expect(costWords(live(), [])).toBe('Billed monthly')
    expect(costWords(live({ interval: 'year' }), [plan({ prices: [{ interval: 'month', amountUsd: '25', includedUsd: '0' }] })])).toBe('Billed yearly')
    expect(costWords(live({ seats: 0 }), [plan()])).toBe('$25.00 a month for each seat')
  })
  it('has cents only where there are some', () => {
    expect(priceWords('1000.00')).toBe('$1,000')
    expect(priceWords('12.50')).toBe('$12.50')
  })
})

describe('what waits for the end of the period', () => {
  const pending = { plan: 'pro', at: '2027-01-15T12:00:00Z', interval: 'month', seats: 3 }
  it('says it', () => {
    expect(waiting(live(), [])).toBe('')
    expect(waiting(live({ ends: '2027-01-15T12:00:00Z' }), [])).toMatch(/^Your plan ends on /)
    expect(waiting(live({ pending: { ...pending, plan: 'max' } }), [plan({ key: 'max', name: 'Max' })])).toMatch(/^Your plan changes to Max on /)
    expect(waiting(live({ pending: { ...pending, interval: 'year' } }), [])).toMatch(/^Your plan is billed yearly from /)
    expect(waiting(live({ pending: { ...pending, seats: 1 } }), [])).toMatch(/^Your plan goes down to 1 seat on /)
  })
})

describe('what was spent', () => {
  const group = (key: string, spentUsd: number) => ({ key, label: key, spentUsd, calls: 1, share: 0, inputTokens: 0, outputTokens: 0, failed: 0, errorRate: null })
  it('adds up: the largest have a part each, and the others one', () => {
    const { top, rest } = topOf({ spentUsd: 21, groups: [group('a', 1), group('b', 10), group('c', 5), group('d', 3), group('e', 2)] })
    expect(top.map((one) => one.key)).toEqual(['b', 'c', 'd'])
    expect(rest).toBe(3)
  })
  it('leaves out what cost nothing, and a crumb of rounding', () => {
    const { top, rest } = topOf({ spentUsd: 3.001, groups: [group('a', 3), group('b', 0)] })
    expect([top.length, rest]).toEqual([1, 0])
  })
})
