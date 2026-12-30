import { Refused, type Routes } from '../routes'
import type { World } from '../world'

// What Usage counts besides money. `rest.counts: false`: an older Gateway, which has none of it.

const isMember = (world: World) => (world.rest?.org as { id?: string } | undefined)?.id === 'org_beta'
const served = (world: World) => {
  if (world.rest?.counts === false) throw new Refused(404, 'not_found', 'No such address.')
}
export const ownersOnly = (world: World, permission: string) => {
  served(world)
  if (isMember(world)) throw new Refused(403, 'role_required', `only owners and admins can read this (${permission})`)
}
/** Each day from `from` to `to`. The first two were before Gateway counted. */
const series = (query: URLSearchParams, make: (at: number) => object) => {
  const days: object[] = []
  for (let at = Date.parse(query.get('from')!), n = 0; at <= Date.parse(query.get('to')!); at += 86_400_000, n++) days.push({ day: new Date(at).toISOString().slice(0, 10), ...make(n) })
  return days
}
const counts = (started: number, succeeded: number, failed: number, interrupted: number, lost: number, medianDurationMs: number) => ({ started, succeeded, failed, interrupted, lost, successRate: succeeded / (succeeded + failed + interrupted + lost), medianDurationMs, p90DurationMs: medianDurationMs * 4 })
const SESSIONS: Record<string, object[]> = {
  agent: [{ key: 'claude', ...counts(212, 171, 14, 19, 3, 720_000) }, { key: 'codex', ...counts(64, 49, 8, 6, 1, 380_000) }, { key: 'opencode', ...counts(3, 2, 0, 1, 0, 95_000) }],
  via: [{ key: 'nexus', ...counts(181, 146, 12, 17, 2, 700_000) }, { key: 'subscription', ...counts(98, 76, 10, 9, 2, 420_000) }],
}
const figures = (calls: number, inputTokens: number, outputTokens: number, usd: string | null, unpricedCalls: number) => ({ calls, inputTokens, outputTokens, cacheReadTokens: inputTokens * 9, cacheCreationTokens: inputTokens, estimatedCostUsdDecimal: usd, unpricedCalls })

export default {
  'GET /v1/analytics/agents/sessions': ({ world, query }) => {
    served(world)
    const own = isMember(world)
    return {
      scope: own ? 'member' : 'org',
      totals: { ...(own ? counts(18, 15, 1, 2, 0, 540_000) : counts(279, 222, 22, 26, 4, 610_000)), people: own ? 1 : 3 },
      groups: own ? [{ key: query.get('groupBy') === 'via' ? 'nexus' : 'claude', ...counts(18, 15, 1, 2, 0, 540_000) }] : SESSIONS[query.get('groupBy') ?? ''],
      measuredFrom: null,
      series: series(query, (n) => {
        const started = (n * 7) % 19
        const failed = Math.floor(started / 7)
        const interrupted = Math.floor(started / 6)
        const lost = n % 9 === 4 && started > 3 ? 1 : 0
        return n < 2 ? { started: null, succeeded: null, failed: null, interrupted: null, lost: null } : { started, failed, interrupted, lost, succeeded: started - failed - interrupted - lost }
      }),
    }
  },
  'GET /v1/analytics/agents': ({ world, query }) => {
    served(world)
    if (query.get('people') !== 'false') throw new Refused(400, 'fake_only', 'The app asks for counts only.')
    return {
      scope: isMember(world) ? 'member' : 'org',
      days: series(query, (n) => {
        const engineers = n % 7 > 4 ? n % 2 : 1 + (n % 3)
        return { people: [], subscription: [], engineers, gatewayEngineers: Math.ceil(engineers / 2), subscriptionEngineers: n < 2 ? null : Math.floor(engineers / 2), products: engineers ? [{ product: 'agents', engineers }, ...(engineers > 1 ? [{ product: 'chat', engineers: 1 }] : [])] : [] }
      }),
    }
  },
  'GET /v1/analytics/agents/pull-requests': ({ world }) => {
    ownersOnly(world, 'spend.read_all')
    const pulls = (pullRequests: number, merged: number, linesAdded: number | null, linesRemoved: number | null) => ({ pullRequests, merged, measured: Math.round(pullRequests * 0.9), linesAdded, linesRemoved })
    return { totals: pulls(48, 31, 12_840, 4_210), groups: [{ key: 'claude', ...pulls(39, 27, 11_300, 3_900) }, { key: 'codex', ...pulls(9, 4, 1_540, 310) }], series: [] }
  },
  'GET /v1/analytics/agents/subscription': ({ world }) => {
    served(world)
    return { totals: figures(1_840, 610_000, 402_000, '96.410000', 31), groups: [{ key: 'claude', ...figures(1_600, 520_000, 350_000, '88.120000', 0) }, { key: 'codex', ...figures(240, 90_000, 52_000, '8.290000', 31) }] }
  },
  'GET /v1/analytics/cloud': ({ world, query }) => {
    ownersOnly(world, 'spend.read_all')
    return {
      totals: { sessionsStarted: 41, machineHours: 63.45, planHours: 40 },
      groups: [{ userId: 'u_ana', sessionsStarted: 22, machineHours: 38.2, planHours: 20 }, { userId: 'u_sam', sessionsStarted: 17, machineHours: 25.2, planHours: 20 }, { userId: 'u_gone', sessionsStarted: 2, machineHours: 0.05, planHours: 0 }],
      series: series(query, (n) => ({ sessionsStarted: n % 4, machineHours: n < 2 ? null : ((n * 5) % 11) / 1.5 })),
      allowance: { resetAt: '2027-01-01T00:00:00Z', includedHours: 100, usedHours: 40, leftHours: 60 },
      allowanceStatus: 'included',
    }
  },
  'GET /v1/analytics/artifacts': ({ world, query }) => {
    ownersOnly(world, 'artifacts.manage_all')
    return {
      published: { pages: 24, chats: 3, sessions: 6 },
      byAudience: [['org', 19], ['teams', 7], ['people', 4], ['external', 2], ['public', 1]].map(([audience, count]) => ({ audience, count })),
      topAuthors: [{ userId: 'u_ana', count: 18 }, { userId: 'u_sam', count: 12 }, { userId: 'u_kim', count: 3 }],
      series: series(query, (n) => ({ published: (n * 3) % 5 })),
      pages: { created: 14, versionsWritten: 61 },
      views: { measuredFrom: null, series: series(query, (n) => (n < 2 ? { member: null, external: null, public: null } : { member: 4 + ((n * 5) % 17), external: n % 3, public: (n * 3) % 8 })) },
      external: { opens: 57, readers: 4, requests: 1, reports: 0 },
    }
  },
} satisfies Routes
