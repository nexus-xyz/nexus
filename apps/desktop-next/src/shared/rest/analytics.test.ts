import { describe, expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import analytics, { type AgentUsage, type CloudUsage, type PlanUsage } from './analytics'

const span = { from: '2026-12-01', to: '2026-12-24' }
const read = <T>(name: string, answer: object | (() => Promise<never>)) => analytics[name]!(span, { get: async () => (typeof answer === 'function' ? answer() : answer) } as unknown as Rest) as Promise<T | null>
const refuse = (status: number, code: string) => () => Promise.reject(new GatewayError('no', status, code, null))

describe('how much was used', () => {
  it('is nothing at all where this Gateway does not count it, and an error stays an error', async () => {
    for (const name of ['analytics.agents', 'analytics.people', 'analytics.ownPlans', 'analytics.cloud', 'analytics.artifacts']) {
      expect(await read(name, refuse(404, 'not_found'))).toBeNull()
      expect(await read(name, refuse(405, 'method_not_allowed'))).toBeNull()
      await expect(read(name, refuse(403, 'role_required'))).rejects.toThrow('no')
    }
  })
  it('never makes a 0 of a day or a rate that was not counted', async () => {
    const usage = await read<AgentUsage>('analytics.agents', { scope: 'org', totals: { started: 3, successRate: null }, groups: [], series: [{ day: '2026-12-01', started: null }, { day: '2026-12-02', started: 0 }] })
    expect(usage).toMatchObject({ own: false, success: null, medianMs: null, people: null, days: [{ count: null }, { count: 0 }] })
  })
  it('counts active people by day, and nothing where an older server only lists names', async () => {
    const day = { day: '2026-12-01', people: [], subscription: [], engineers: 3, gatewayEngineers: 2, subscriptionEngineers: null, products: [{ product: 'agents', engineers: 3 }] }
    expect(await read('analytics.people', { scope: 'org', days: [day] })).toEqual({ own: false, days: [{ date: '2026-12-01', people: 3, nexus: 2, ownPlan: null, products: { agents: 3 } }] })
    expect(await read('analytics.people', { scope: 'org', days: [{ day: '2026-12-01', people: [{}] }] })).toBeNull()
  })
  it('counts the cache as input, and leaves an estimate out when nothing has a price', async () => {
    const plans = await read<PlanUsage>('analytics.ownPlans', { totals: { calls: 12, inputTokens: 10, cacheReadTokens: 200, cacheCreationTokens: 5, outputTokens: 7, estimatedCostUsdDecimal: null, unpricedCalls: 12 }, groups: [] })
    expect(plans).toMatchObject({ inputTokens: 215, outputTokens: 7, estimateUsd: null, unpriced: 12 })
    expect(await read('analytics.ownPlans', { totals: { calls: null } })).toMatchObject({ calls: 0, inputTokens: null })
  })
  it('shows plan hours only when the plan has them, and says when they could not be read', async () => {
    const plan = async (allowanceStatus: string) => (await read<CloudUsage>('analytics.cloud', { totals: {}, allowance: { usedHours: 4, includedHours: 20, resetAt: 'x' }, allowanceStatus }))!.plan
    expect(await plan('included')).toEqual({ used: 4, included: 20, resetsAt: 'x' })
    expect(await plan('unavailable')).toBe('unavailable')
    expect(await plan('no_hours')).toBeNull()
  })
})
