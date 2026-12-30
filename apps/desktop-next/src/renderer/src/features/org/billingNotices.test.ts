import { describe, expect, it } from 'vitest'
import type { Billing } from '@shared/rest/billing'
import { billingNotices } from './billingNotices'

const now = new Date(2026, 11, 25)
const base: Billing = {
  manages: true, testMode: false, credits: null, promotionalUsd: 0, freeStart: null, card: null, topup: null, after: null, trial: null, allowance: null, plan: '', live: null, pastDue: null,
  pricing: { minPurchaseUsd: 10, maxLimitUsd: 1000, minFinalUsd: 0.5 },
}
const topup = { enabled: false, belowUsd: 20, addUsd: 25, offReason: '' }
const after = { enabled: true, limitUsd: 200, monthSpentUsd: 200, phase: 'on', failed: '', pending: false, unpaidUsd: 0, chargeUsd: 0, thresholdUsd: 50, leftUsd: 0, refusedUsd: null }
const card = { brand: 'visa', last4: '4242', expMonth: 12, expYear: 2026 }
const said = (more: Partial<Billing>) => billingNotices({ ...base, ...more }, 'Acme', now)

describe('billing warnings', () => {
  it('says nothing when all is well', () => {
    expect(said({})).toEqual([])
    expect(said({ credits: { purchasedUsd: 50, remainingUsd: 30 }, topup, card: { ...card, expYear: 2028 }, after: { ...after, leftUsd: 90 } })).toEqual([])
  })
  it('warns of low credits, unless a top-up or the card takes over', () => {
    const credits = { purchasedUsd: 50, remainingUsd: 18.4 }
    expect(said({ credits, topup })).toEqual([{ id: 'low', text: "Acme's credits are under $20.00. Auto top-up is off.", action: 'credits' }])
    expect(said({ credits, topup: { ...topup, enabled: true } })).toEqual([])
    expect(said({ credits, topup, after: { ...after, leftUsd: 90 } })).toEqual([])
  })
  it('says why Nexus turned auto top-up off, once, with the way on', () => {
    const [only, ...rest] = said({ credits: { purchasedUsd: 50, remainingUsd: 4 }, topup: { ...topup, offReason: 'declined' } })
    expect(only).toEqual({ id: 'topup', text: 'Auto top-up is off: the card was declined. Credits are under $20.00. Update the card, then turn it on again.', action: 'card' })
    expect(rest).toEqual([])
    expect(said({ topup: { ...topup, offReason: 'disputed' } })[0]?.action).toBe('another')
    expect(said({ topup: { ...topup, offReason: 'closed' } })).toEqual([])
  })
  it('says that the free start is used up, not while something else pays', () => {
    const freeStart = { grantedUsd: 1, remainingUsd: 0 }
    expect(said({ freeStart })[0]?.text).toBe('Your free $1.00 is used up. Buy credits or pick a plan to keep going.')
    expect(said({ freeStart, promotionalUsd: 5 })).toEqual([])
    expect(said({ freeStart, after: { ...after, leftUsd: 90 } })).toEqual([])
  })
  it('tells a reached limit from one that a call would pass, and stays silent while a charge failed', () => {
    expect(said({ after })[0]?.text).toContain('Acme reached its $200.00 monthly limit.')
    expect(said({ after: { ...after, leftUsd: 1.239, refusedUsd: 2.001 } })[0]?.text).toContain('has $1.23 left of its $200.00 monthly limit, and a call that may cost $2.01 was refused')
    expect(said({ after: { ...after, phase: 'failed', failed: 'declined' } })).toEqual([])
  })
  it('tells a card that ends this month from one that has', () => {
    expect(said({ card })[0]?.text).toBe('The Visa ending 4242 expires this month.')
    expect(said({ card: { ...card, expMonth: 11 } })[0]?.text).toBe("The Visa ending 4242 has expired, so it can't be charged.")
    expect(said({ card: { ...card, expMonth: 0, expYear: 0 } })).toEqual([])
  })
})
