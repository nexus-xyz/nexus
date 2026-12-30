import { expect, test } from 'vitest'
import type { Billing, LivePlan } from '@shared/rest/billing'
import { canCancel } from './cancelPlan'

const live: LivePlan = { plan: 'teams_pro_v4', interval: 'month', seats: 3, ends: '', renews: '', pending: null }
const billing = (more: Partial<Billing>) => ({ cancels: 'company', live, ...more }) as Billing

test('Cancel plan shows only for a plan that Nexus can cancel and that still renews', () => {
  expect(canCancel(billing({}))).toBe(true)
  expect(canCancel(billing({ cancels: undefined }))).toBe(false) // under contract
  expect(canCancel(billing({ live: null }))).toBe(false)
  expect(canCancel(billing({ live: { ...live, ends: '2027-01-01' } }))).toBe(false)
  expect(canCancel(billing({ live: { ...live, pending: { plan: 'free', at: '2027-01-01', interval: 'month', seats: 0 } } }))).toBe(false)
})
