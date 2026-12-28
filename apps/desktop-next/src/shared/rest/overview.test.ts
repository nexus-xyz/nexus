import { expect, it } from 'vitest'
import type { Rest } from './api'
import overview, { type AgentRun } from './overview'

it("counts yesterday without today, and leaves a rate out when nothing was called", async () => {
  const ask = (today: object, both: object) => overview['overview.today']!({ today: '2026-12-25', yesterday: '2026-12-24' }, { get: async (path: string) => ({ totals: path.includes('from=2026-12-24') ? both : today }) } as unknown as Rest)
  expect(await ask({ calls: 40, callsByStatus: { failed: 2, refused: 1 } }, { calls: 90 })).toEqual({ calls: 40, yesterday: 50, failed: 2, refused: 1, errorRate: 0.05 })
  expect(await ask({}, {})).toMatchObject({ calls: 0, yesterday: 0, errorRate: null })
})

it('keeps charged spend separate from estimates on a personal plan', async () => {
  const usage = { calls: 2, estimatedCostUsd: 4 }
  const spend = { usd: 1, usdDecimal: '1.000003' }
  const sessions = [{ via: 'subscription', usage, spend }, { via: 'nexus', usage, spend }, { via: 'subscription', usage: { ...usage, unpricedCalls: 2 } }]
  const result = (await overview['overview.runs']!(undefined, { get: async () => ({ sessions }) } as unknown as Rest)) as { runs: AgentRun[] }
  expect(result.runs.map(({ billed, estimate }) => [billed, estimate])).toEqual([[undefined, 4], [1.000003, undefined], [undefined, undefined]])
})
