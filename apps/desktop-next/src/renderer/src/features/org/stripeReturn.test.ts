import { expect, test } from 'vitest'
import type { Billing } from '@shared/rest/billing'
import { leftForStripe, rereadMs } from './stripeReturn'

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
