import { defineRest } from '../api'
import { list, num, obj, query, str } from '../read'

export default defineRest<'overview'>({
  'overview.runs': async (_p, rest) => {
    const answer = obj(await rest.get('/v1/agents/sessions'))
    const runs = list(answer.sessions).map((s) => {
      const spend = obj(s.spend)
      const usage = obj(s.usage)
      const priced = (num(usage.calls) ?? 0) > (num(usage.unpricedCalls) ?? 0)
      return {
        gateway: s.via === 'nexus',
        billed: s.via === 'nexus' ? num(spend.usdDecimal) ?? num(spend.usd) : undefined,
        estimate: s.via === 'subscription' && priced ? num(usage.estimatedCostUsdDecimal) ?? num(usage.estimatedCostUsd) : undefined,
        id: str(s.id), agent: str(s.agent), model: str(s.model), person: str(s.person) || 'Someone', status: str(s.status) || 'interrupted', startedAt: str(s.startedAt), tookMs: num(s.durationMs) ?? null, access: s.via === 'subscription' ? 'subscription' : str(s.access),
      }
    })
    return { runs, running: num(answer.running) ?? runs.filter((one) => one.status === 'running').length }
  },
  'overview.today': async ({ today, yesterday }, rest) => {
    const read = (from: string) => rest.get(`/v1/analytics/usage${query({ groupBy: 'model', from, to: today })}`).then(obj)
    const [both, now] = await Promise.all([read(yesterday), read(today)])
    const totals = obj(now.totals)
    const status = obj(totals.callsByStatus)
    const calls = num(totals.calls) ?? 0
    const failed = num(status.failed) ?? 0
    return { calls, yesterday: Math.max(0, (num(obj(both.totals).calls) ?? 0) - calls), failed, refused: num(status.refused) ?? 0, errorRate: calls ? failed / calls : null }
  },
})
