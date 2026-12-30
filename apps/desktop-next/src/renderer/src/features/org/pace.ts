import type { TeamBudget } from '@shared/rest/teams'
import { estimateOf, usd } from './format'

// Where a team's budget ends at the pace so far, as today's app works it out (usage_caps.rs).

const HOUR = 3_600_000
const DAY = 24 * HOUR

export interface Pace {
  /** `at`: used up. `over`: on its way past it. `near`: at four fifths or more of it. */
  state: 'at' | 'over' | 'near' | 'within'
  /** What it will have spent when the budget starts over. */
  expected: number
  /** Parts of the budget, 0 to 1. */
  spent: number
  end: number
}

function starts(period: TeamBudget['period'], end: number): number {
  if (period !== 'month') return end - (period === 'day' ? DAY : 7 * DAY)
  const at = new Date(end)
  return Date.UTC(at.getUTCFullYear(), at.getUTCMonth() - 1, 1)
}

export function paceOf(b: TeamBudget, now: number): Pace {
  const end = Date.parse(b.resetsAt)
  const start = starts(b.period, end)
  const length = Math.max(1, end - start)
  // The first moments say little: a day counts from its first hour, the rest from their first day.
  const past = Math.min(Math.max(now - start, b.period === 'day' ? HOUR : DAY), length)
  const expected = Math.round((Number.isFinite(past) ? (b.spentUsd / past) * length : b.spentUsd) * 100) / 100
  const used = b.spentUsd + b.reservedUsd
  const state = used >= b.limitUsd ? 'at' : expected > b.limitUsd ? 'over' : Math.max(expected, used) * 5 >= b.limitUsd * 4 ? 'near' : 'within'
  const part = (n: number) => (b.limitUsd > 0 ? Math.min(1, n / b.limitUsd) : 1)
  return { state, expected, spent: part(b.spentUsd), end: part(expected) }
}

const ORDER = ['at', 'over', 'near', 'within']
/** Those that need a look first, then the ones that used most of theirs. */
export function byNeed<T extends { budget: TeamBudget; name: string }>(teams: readonly T[], now: number): (T & { pace: Pace })[] {
  const used = ({ budget: b }: T) => (b.limitUsd > 0 ? (b.spentUsd + b.reservedUsd) / b.limitUsd : Infinity)
  return teams
    .map((team) => ({ ...team, pace: paceOf(team.budget, now) }))
    .sort((a, b) => ORDER.indexOf(a.pace.state) - ORDER.indexOf(b.pace.state) || (used(a) === used(b) ? a.name.localeCompare(b.name) : used(b) - used(a)))
}

const WINDOW = { day: 'today', week: 'this week', month: 'this month' }
export const spentWords = (b: TeamBudget) => `${usd(b.spentUsd)} of ${usd(b.limitUsd)} ${WINDOW[b.period]}${b.reservedUsd > 0 ? ` · ${usd(b.reservedUsd)} held for calls in progress` : ''}`

const short = (at: string) => new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' })
export function paceWords(b: TeamBudget, { state, expected }: Pace): string {
  if (state === 'at') {
    if (b.limitUsd === 0) return 'A $0 budget: all its calls are blocked.'
    if (b.spentUsd < b.limitUsd) return 'Calls in progress hold the rest. New calls are blocked until they end.'
    return `Its calls are blocked until ${short(b.resetsAt)}.`
  }
  return `About ${estimateOf(expected)} by ${short(b.resetsAt)} at this pace.${state === 'over' ? ` Calls stop at ${usd(b.limitUsd)}.` : ''}`
}
