import { GatewayError } from '../gateway'
import { defineRest } from './api'
import { bool, list, num, obj, type Obj, query, seg, str } from './read'

export interface Spend {
  budgetUsd: number | null
  spentUsd: number
  reservedUsd: number
  /** What is left before a call is refused: the tightest of the caps on this person. Null: nothing caps them. */
  remainingUsd: number | null
  /** What the organization's budget and `spentUsd` cover. */
  period: 'day' | 'week' | 'month'
  /** When the budget starts over, when Gateway says it. */
  resetsAt?: string
}
export interface Group {
  key: string
  label: string
  calls: number
  spentUsd: number
  share: number
  inputTokens: number
  outputTokens: number
  failed: number
  /** A team: what its `team` filter takes, whether teams are under it, and whether this is its own spend beside theirs. */
  slug?: string
  hasChildren?: boolean
  direct?: boolean
}
export interface Report {
  spentUsd: number
  calls: number
  failed: number
  refused: number
  inputTokens: number
  outputTokens: number
  /** What the calls that a limit stopped had asked to hold. */
  stoppedUsd: number
  /** The product the report was held to. An older Gateway ignores the parameter and names none. */
  product?: string
  groups: Group[]
  days: { date: string; spentUsd: number }[]
}
export interface Call {
  id: string
  at: string
  status: string
  /** For a refused call: whose limit stopped it (`person`, `team`, …). */
  level: string
  model: string
  /** Gateway names no one on a call: the person's name comes from the budgets. */
  userId: string
  provider: string
  product: string
  capability: string
  teamId: string
  agentSessionId: string
  chatSessionId: string
  reservedUsd: string
  fundedBy: string
  inputTokens: number | null
  outputTokens: number | null
  costUsd: string
  /** Of a call that did not go as asked: what Gateway says of it, by name. */
  why: { reason: string; limitUsd: string; askedUsd: string; overUsd: string; period: string }
}
export interface PersonBudget {
  userId: string
  name: string
  limitUsd: number | null
  spentUsd: number
  atLimit: boolean
  /** Held for calls in flight. */
  reservedUsd: number
  /** `own`, `default` or `none`: where the limit comes from. */
  source: string
  role: string
  /** An admin the owner lets change limits. */
  limitManager: boolean
}
export interface Budgets {
  people: PersonBudget[]
  personDefaultUsd: number | null
  canManage: boolean
  /** The owner, who says which admins change limits. */
  canGrant: boolean
  /** `own`: a member, who is answered with their own limit only. */
  scope: string
}

/** Which calls. `team`: its slug, or `unassigned`. `session`: a coding agent's. */
export interface CallsOf {
  status?: string
  model?: string
  person?: string
  product?: string
  team?: string
  session?: string
  from?: string
  to?: string
}

declare module './api' {
  interface RestApi {
    'usage.spend': { params: void; result: Spend }
    'usage.report': { params: { from: string; to: string; groupBy: 'team' | 'person' | 'model' | 'product' | 'key'; team?: string; under?: string; depth?: 1; product?: string }; result: Report }
    /** Gateway's CSV of the report or of the calls, whole (100,000 rows at most). */
    'usage.calls': { params: { cursor?: string } & CallsOf; result: { calls: Call[]; nextCursor: string } }
    /** null: no call has this id. */
    'usage.call': { params: { id: string }; result: Call | null }
    'usage.budgets': { params: void; result: Budgets }
    /** `null` removes the budget. Amounts are decimal dollar strings. */
    'usage.setOrgBudget': { params: { usd: string | null; period?: 'day' | 'week' | 'month' }; result: void }
    'usage.setDefaultBudget': { params: { usd: string | null }; result: void }
    'usage.setPersonBudget': { params: { userId: string; usd: string | null }; result: void }
    'usage.setLimitManager': { params: { userId: string; allowed: boolean }; result: void }
  }
}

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
      groups: list(a.groups).map((g) => ({ key: str(g.key), label: str(g.label) || str(g.key), calls: num(g.calls) ?? 0, spentUsd: amount(g, 'spentUsd') ?? 0, share: num(g.share) ?? 0, inputTokens: num(g.inputTokens) ?? 0, outputTokens: num(g.outputTokens) ?? 0, failed: num(obj(g.callsByStatus).failed) ?? 0, ...(str(g.slug) && { slug: str(g.slug) }), ...(g.hasChildren === true && { hasChildren: true }), ...(g.direct === true && { direct: true }) })),
      days: list(a.series).map((d) => ({ date: str(d.date) || str(d.day), spentUsd: amount(d, 'spentUsd') ?? Object.values({ ...obj(d.groups), ...obj(d.groupsDecimal) }).reduce<number>((sum, v) => sum + (num(v) ?? 0), 0) })),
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
      people: list(a.people).map((p) => ({ userId: str(p.userId), name: str(p.name) || str(p.email) || 'Someone', limitUsd: num(p.limitUsd) ?? null, spentUsd: num(p.spentUsd) ?? 0, atLimit: bool(p.atLimit), reservedUsd: num(p.reservedUsd) ?? 0, source: str(p.source) || 'none', role: str(p.role) || 'member', limitManager: bool(p.limitManager) })),
    }
  },
  'usage.setOrgBudget': async ({ usd, period }, rest) => void (await rest.post('/v1/orgs/budget', { budgetUsdDecimal: usd, ...(period && { period }) })),
  'usage.setDefaultBudget': async ({ usd }, rest) => void (await rest.put('/v1/budgets/person-default', money(usd))),
  'usage.setPersonBudget': async ({ userId, usd }, rest) => void (await rest.put(`/v1/people/${seg(userId)}/budget`, money(usd))),
  'usage.setLimitManager': async ({ userId, allowed }, rest) => void (await (allowed ? rest.put : rest.delete)(`/v1/budgets/limit-managers/${seg(userId)}`)),
})
