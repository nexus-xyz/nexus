import { expect, test } from 'vitest'
import { backOf } from './stripeBack'

test('each way back from Stripe says what happened, and waits only for what is on its way', () => {
  expect(backOf({ checkout: 'credits', session_id: 'cs_1' })).toMatchObject({ row: 'balance', waits: true })
  expect(backOf({ checkout: 'credits_cancelled' })?.waits).toBeUndefined()
  expect(backOf({ checkout: 'constructor' })).toEqual({})
})

test('a bank that said no is not told as a payment on its way', () => {
  expect(backOf({ confirmed: '1', redirect_status: 'failed' })).toMatchObject({ bad: true })
  expect(backOf({ confirmed: '1', redirect_status: 'processing' })).toMatchObject({ waits: true })
  expect(backOf({ confirmed: '1' })?.waits).toBe(true)
})

test('a link to a row opens it, and what Stripe added always leaves the address', () => {
  expect(backOf({ topup: '1', from: '/usage' })).toEqual({ row: 'buy' })
  expect(backOf({ payment_intent_client_secret: 'x' })).toEqual({})
  expect(backOf({})).toBeUndefined()
})
