import { describe, expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import analytics, { type AgentUsage, type CloudUsage, type ExportedFile, type PlanUsage } from './analytics'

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

describe('a file', () => {
  const file = (text: string, format: 'csv' | 'jsonl', audit: () => Promise<object> = async () => ({})) =>
    analytics['analytics.export']!({ what: 'spend/calls', format, ...span }, { get: async (path: string) => (path.startsWith('/v1/audit') ? audit() : text) } as unknown as Rest) as Promise<ExportedFile>
  const cut = { family: 'spend_calls', format: 'csv', complete: false, nextCursor: 'c2', range: span }
  const long = 'x\n'.repeat(100_001)

  it('says in its last line what asks for the rest', async () => {
    expect((await file(`{"id":1}\n${JSON.stringify({ manifest: cut })}\n`, 'jsonl')).next).toEqual({ cursor: 'c2', ...span })
    expect(await file(`{"manifest":{"complete":true,"nextCursor":null}}\n`, 'jsonl')).not.toHaveProperty('next')
  })
  it('of CSV is whole below the row limit, and the audit log says it above', async () => {
    const never = () => Promise.reject(new Error('not asked'))
    expect(await file('id\n1\n', 'csv', never)).toEqual({ text: 'id\n1\n' })
    const log = async () => ({ events: [{ metadata: { manifest: { ...cut, family: 'usage' } } }, { metadata: { manifest: cut } }] })
    expect((await file(long, 'csv', log)).next?.cursor).toBe('c2')
  })
  it('is not called whole when nothing says so', async () => {
    expect((await file(long, 'csv', () => Promise.reject(new Error('no')))).unsure).toBe(true)
    expect((await file('{"id":1}\n', 'jsonl')).unsure).toBe(true)
  })
})
