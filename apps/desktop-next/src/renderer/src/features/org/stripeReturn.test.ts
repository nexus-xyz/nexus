import { expect, test } from 'vitest'
import type { Billing } from '@shared/rest/billing'
import { leftForStripe, rereadMs, returnWords } from './stripeReturn'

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

test('a person who is back is told only about a trip of theirs, and nothing about money from the address', () => {
  // Another person or organization on this device has no trip here.
  expect(returnWords('done', false, true)).toBeUndefined()
  expect(returnWords('left', true, false)).toBe('You left Stripe before finishing.')
  expect(returnWords('done', true, false)).toBeUndefined()
  expect(returnWords('done', true, true)).toContain('Not confirmed yet')
  expect(returnWords(undefined, true, true)).toBeUndefined()
})
