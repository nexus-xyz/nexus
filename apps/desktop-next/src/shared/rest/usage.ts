import { defineLater } from './api'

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
  /** Failed and blocked calls, of those that ended either way. Null: none did. */
  errorRate: number | null
  /** A team: its level, such as `department`. */
  level?: string
  /** A team or an API key that is gone: what it spent stays. */
  gone?: 'Deleted' | 'Revoked'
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
  /** The team that the report by team is under, and the teams over it, the highest first. */
  under?: { name: string; path: { slug: string; name: string }[] }
  groups: Group[]
  /** `by`: the day's spend of each group, by its key. */
  days: { date: string; spentUsd: number; calls: number; by?: Record<string, number> }[]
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
  email: string
  limitUsd: number | null
  /** This month's spend as Usage counts it: by the day a call was recorded. */
  spentUsd: number
  /** What their limit counts as used: the calls that started this month. One that began last month is only in `spentUsd`. */
  usedUsd: number
  atLimit: boolean
  /** What is left before their own limit stops a call. Null: no limit. */
  remainingUsd: number | null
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
  provider?: string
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
    'usage.report': { params: { from: string; to: string; groupBy: 'team' | 'person' | 'model' | 'provider' | 'product' | 'key'; team?: string; under?: string; depth?: 1; /** Only the caller's own calls. */ person?: 'me'; product?: string }; result: Report }
    /** Gateway's CSV of the report or of the calls, whole (100,000 rows at most). */
    'usage.calls': { params: { cursor?: string; limit?: number } & CallsOf; result: { calls: Call[]; nextCursor: string } }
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

export default defineLater<'usage'>({
  'usage.spend': true,
  'usage.report': true,
  'usage.calls': true,
  'usage.call': true,
  'usage.budgets': true,
  'usage.setOrgBudget': true,
  'usage.setDefaultBudget': true,
  'usage.setPersonBudget': true,
  'usage.setLimitManager': true,
}, async () => (await import('./usage/calls')).default)
