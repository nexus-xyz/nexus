import { expect, test } from 'vitest'
import { payNotice } from './words'

const now = Date.parse('2026-12-23T12:00:00Z')

test('says nothing while billed to Nexus credits and nothing is near its end, or without nexusPays', () => {
  expect(payNotice({}, now)).toBeUndefined()
  expect(payNotice({ nexusPays: { pays: true, payer: 'card', limitUsedPercent: 79 } }, now)).toBeUndefined()
  expect(payNotice({ nexusPays: { pays: true, payer: 'free_start' }, subsidy: { grantedUsdDecimal: '1.000000', remainingUsdDecimal: '0.500000' } }, now)).toBeUndefined()
})

test('one quiet line near the end of the free start or the month', () => {
  expect(payNotice({ nexusPays: { pays: true, payer: 'free_start', changesAt: '2026-12-26T12:00:00Z' }, subsidy: { grantedUsdDecimal: '1.000000', remainingUsdDecimal: '0.150000' } }, now)).toEqual({ kind: 'line', text: 'Free $1 · 85% used · expires in 3 days', share: 85 })
  expect(payNotice({ nexusPays: { pays: true, payer: 'card', limitUsedPercent: 85 } }, now)).toEqual({ kind: 'line', text: 'Usage limit · 85% used · resets on 1 Jan, 00:00 UTC', share: 85 })
})

test('a refusal says what stops, until when, what keeps working, and the one action', () => {
  expect(payNotice({ nexusPays: { pays: false, reason: 'usage_limit_reached', changesAt: '2027-01-01T00:00:00Z' } }, now)).toMatchObject({
    title: "This month's usage limit is used up",
    body: 'Resets 1 Jan, 00:00 UTC.',
    action: 'Change limit',
    block: 'usage_limit',
  })
  expect(payNotice({ nexusPays: { pays: false, reason: 'something_new' } }, now)).toMatchObject({ title: "Model calls can't be billed right now", action: 'Open billing' })
})
