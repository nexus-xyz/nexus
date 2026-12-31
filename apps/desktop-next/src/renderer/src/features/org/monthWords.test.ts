import { expect, it } from 'vitest'
import { monthOf } from '@shared/rest/billing/calls'
import type { LivePlan, Plan } from '@shared/rest/billing'
import { monthWords } from './monthWords'

const base = { plan: 'v4_plus', planName: 'Plus', offer: null, cardUsed: false, startsFrom: null, endsAt: null, renews: false }
const offer = { kind: 'invitee', firstChargeAt: '2027-01-31T10:00:00Z', priceUsdCents: 2000, interval: 'month', terms: '' }
const plans: Plan[] = [{ key: 'plus', name: 'Plus', perSeat: false, minSeats: 1, includedHours: 0, prices: [{ interval: 'month', amountUsd: '20.00', includedUsd: '0' }] }]
const live: LivePlan = { plan: 'plus', interval: 'month', seats: 1, ends: '', renews: '', pending: null }
const say = (of: object) => monthWords(monthOf({ ...base, ...of })!, live, plans)

it('says what is charged, when, and how to pay nothing, before a card is given', () => {
  const { body, start } = say({ state: 'offered', offer })
  expect(body).toMatch(/^Free until .*2027\. Then \$20 a month plus any tax, until you cancel\. Cancel before that day and you pay nothing\.$/)
  expect(start).toBe('Add card and start')
  expect(say({ state: 'offered', offer: { ...offer, kind: 'keep' } }).title).toBe('Keep Plus after your free month')
})
it('says whether a month that runs renews', () => {
  const endsAt = '2027-01-31T10:00:00Z'
  expect(say({ state: 'running', endsAt, renews: true }).body).toContain('Then $20 a month')
  expect(say({ state: 'running', endsAt }).body).toContain('nothing is charged')
})
it('offers nothing without its terms, and shows no month that is over or was never there', () => {
  for (const of of [{ state: 'none' }, { state: 'used' }, { state: 'offered' }, { state: 'offered', offer: { ...offer, priceUsdCents: undefined } }, { state: 'running' }, { state: 'offered', offer, planName: '' }]) expect(monthOf({ ...base, ...of })).toBeNull()
})
