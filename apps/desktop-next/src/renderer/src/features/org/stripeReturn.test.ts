import { expect, test } from 'vitest'
import type { Billing } from '@shared/rest/billing'
import { backFromStripe, leftForStripe, rereadMs } from './stripeReturn'

const data = (more: object = {}) => ({ card: null, credits: { purchasedUsd: 10, remainingUsd: 10 }, live: null, ...more }) as Billing
const card = { brand: 'visa', last4: '4242', expMonth: 1, expYear: 2030 }

test('billing is read again until what Stripe changes has changed, and not for usage', () => {
  expect(rereadMs(data(), 0)).toBe(false)
  leftForStripe(data(), 0)
  expect(rereadMs(data({ credits: { purchasedUsd: 10, remainingUsd: 3 } }), 1000)).toBeTruthy()
  expect(rereadMs(data({ card }), 2000)).toBe(false)
  expect(rereadMs(data(), 3000)).toBe(false)
})

test('the wait ends after ten minutes', () => {
  leftForStripe(data(), 0)
  expect(rereadMs(data(), 9 * 60_000)).toBeTruthy()
  expect(rereadMs(data(), 11 * 60_000)).toBe(false)
})

test('back from Stripe on a new page, billing is read again until something shows, for a minute', () => {
  backFromStripe(0)
  expect(rereadMs(undefined, 100)).toBeTruthy()
  expect(rereadMs(data(), 200)).toBeTruthy()
  expect(rereadMs(data({ card }), 5000)).toBe(false)
  backFromStripe(0)
  expect(rereadMs(data({ card }), 200)).toBeTruthy()
  expect(rereadMs(data({ card }), 61_000)).toBe(false)
})
