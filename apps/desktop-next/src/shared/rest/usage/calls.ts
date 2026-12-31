import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { bool, list, num, obj, type Obj, query, seg, str } from '../read'
import type { Call, Report } from '../usage'

/** A figure's exact decimal twin when Gateway sends it, so this app and the website say the same cent. */
const amount = (o: Obj, name: string) => num(o[`${name}Decimal`]) ?? num(o[name])

const money = (usd: string | null) => (usd === null ? { monthlyUsd: null } : { monthlyUsdDecimal: usd })

const callOf = (c: Obj): Call => ({
  id: str(c.id),
  at: str(c.at),
  status: str(c.status) || 'settled',
  level: str(c.overspendLevel),
  model: str(c.model),
  userId: str(c.userId),
  provider: str(c.provider),
  product: str(c.product),
  capability: str(c.capability),
  teamId: str(c.teamId),
  agentSessionId: str(c.agentSessionId),
  chatSessionId: str(c.chatSessionId),
  reservedUsd: str(c.reservedUsd),
  fundedBy: str(c.fundedBy),
  inputTokens: num(c.inputTokens) ?? null,
  outputTokens: num(c.outputTokens) ?? null,
  costUsd: str(c.costUsd) || '0',
  why: { reason: str(c.reason), limitUsd: str(c.overspendLimitUsd), askedUsd: str(c.overspendAmountUsd), overUsd: str(c.overspendOverUsd), period: str(c.overspendPeriod) },
})

const groupOf = (g: Obj): Report['groups'][number] => ({
  key: str(g.key),
  label: str(g.label) || str(g.key),
  calls: num(g.calls) ?? 0,
  spentUsd: amount(g, 'spentUsd') ?? 0,
  share: num(g.share) ?? 0,
  inputTokens: num(g.inputTokens) ?? 0,
  outputTokens: num(g.outputTokens) ?? 0,
  failed: num(obj(g.callsByStatus).failed) ?? 0,
  errorRate: num(g.errorRate) ?? null,
  ...(str(g.slug) && { slug: str(g.slug) }),
  ...(str(g.level) && { level: str(g.level) }),
  ...(g.deleted === true ? { gone: 'Deleted' as const } : g.revoked === true && { gone: 'Revoked' as const }),
  ...(g.hasChildren === true && { hasChildren: true }),
  ...(g.direct === true && { direct: true }),
})

/** The team a report is under, with those over it. */
const underOf = (u: Obj) => ({ name: str(u.name) || str(u.slug), path: list(u.path).map((one) => ({ slug: str(one.slug), name: str(one.name) || str(one.slug) })) })

export default defineRest<'usage'>({
  'usage.spend': async (_p, rest) => {
    const a = obj(await rest.shared('/v1/spend'))
    return { budgetUsd: num(a.budgetUsd) ?? null, spentUsd: num(a.periodSpentUsd) ?? num(a.spentUsd) ?? 0, reservedUsd: num(a.reservedUsd) ?? 0, remainingUsd: num(a.remainingUsd) ?? null, period: a.budgetPeriod === 'day' || a.budgetPeriod === 'week' ? a.budgetPeriod : 'month', resetsAt: str(a.resetsAt) || undefined }
  },
  'usage.report': async (params, rest) => {
    const a = obj(await rest.get(`/v1/analytics/usage${query(params)}`))
    const totals = obj(a.totals)
    const status = obj(totals.callsByStatus)
    return {
      spentUsd: amount(totals, 'spentUsd') ?? 0,
      calls: num(totals.calls) ?? 0,
      failed: num(status.failed) ?? 0,
      refused: num(status.refused) ?? 0,
      inputTokens: num(totals.inputTokens) ?? 0,
      outputTokens: num(totals.outputTokens) ?? 0,
      stoppedUsd: amount(obj(totals.overspendPrevented), 'amountUsd') ?? 0,
      ...(str(a.product) && { product: str(a.product) }),
      ...(str(obj(a.under).slug) && { under: underOf(obj(a.under)) }),
      groups: list(a.groups).map(groupOf),
      days: list(a.series).map((d) => {
        const by = Object.fromEntries(Object.entries({ ...obj(d.groups), ...obj(d.groupsDecimal) }).map(([key, value]) => [key, num(value) ?? 0]))
        return { date: str(d.date) || str(d.day), calls: num(d.calls) ?? 0, spentUsd: amount(d, 'spentUsd') ?? Object.values(by).reduce((sum, value) => sum + value, 0), ...(Object.keys(by).length > 0 && { by }) }
      }),
    }
  },
  'usage.calls': async (params, rest) => {
    const a = obj(await rest.get(`/v1/spend/calls${query({ limit: 50, ...params })}`))
    return {
      nextCursor: str(a.nextCursor),
      calls: list(a.calls).map(callOf),
    }
  },
  'usage.call': async ({ id }, rest) => {
    try {
      const answer = obj(await rest.get(`/v1/spend/calls/${seg(id)}`))
      return callOf(answer.call ? obj(answer.call) : answer)
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
  },
  'usage.budgets': async (_p, rest) => {
    const a = obj(await rest.get('/v1/budgets'))
    return {
      canManage: bool(a.canManage),
      canGrant: bool(a.canGrant),
      scope: str(a.scope) || 'own',
      personDefaultUsd: num(obj(a.personDefault).monthlyUsd) ?? null,
      people: list(a.people).map((p) => ({ userId: str(p.userId), name: str(p.name) || str(p.email) || 'Someone', email: str(p.email), remainingUsd: amount(p, 'remainingUsd') ?? null, limitUsd: amount(p, 'limitUsd') ?? null, spentUsd: num(p.spentByRecordDateUsd) ?? amount(p, 'spentUsd') ?? 0, usedUsd: num(p.budgetUsedUsd) ?? amount(p, 'spentUsd') ?? 0, atLimit: bool(p.atLimit), reservedUsd: amount(p, 'reservedUsd') ?? 0, source: str(p.source) || 'none', role: str(p.role) || 'member', limitManager: bool(p.limitManager) })),
    }
  },
  'usage.setOrgBudget': async ({ usd, period }, rest) => void (await rest.post('/v1/orgs/budget', { budgetUsdDecimal: usd, ...(period && { period }) })),
  'usage.setDefaultBudget': async ({ usd }, rest) => void (await rest.put('/v1/budgets/person-default', money(usd))),
  'usage.setPersonBudget': async ({ userId, usd }, rest) => void (await rest.put(`/v1/people/${seg(userId)}/budget`, money(usd))),
  'usage.setLimitManager': async ({ userId, allowed }, rest) => void (await (allowed ? rest.put : rest.delete)(`/v1/budgets/limit-managers/${seg(userId)}`)),
})
