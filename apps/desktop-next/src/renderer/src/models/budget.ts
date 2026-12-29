import { useQuery } from '@tanstack/react-query'
import { dollarsOf } from '@/lib/format'
import { call } from '@/services/platform'
import type { PersonBudget, Spend } from '@shared/rest/usage'
import { useAccess } from './access'

// The person's own Nexus budget in words, as GPUI's `nexus_budget.rs` says it: never the organization's, which owners
// and admins read in Usage.

export interface Budget {
  /** "$37.50" */
  figure: string
  /** "left of your $50" */
  rest: string
  /** The share that is left, 0 to 100. Undefined: there is no limit to take a share of. */
  left?: number
  caption: string
  /** Nothing is left: every call is refused. */
  spent?: true
  /** "Jan 1", of a budget with a limit. */
  resets?: string
}

const day = (at: string | Date) => new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric', timeZone: 'UTC' }).format(new Date(at))
/** "$50", and "$12.50". */
const limitText = (usd: number) => (Number.isInteger(usd) ? `$${usd}` : dollarsOf(usd))

/** Undefined while a part of it is still read: it never says a number it does not have. */
export function budgetOf(spend: Spend | undefined, own: PersonBudget | undefined, now = new Date()): Budget | undefined {
  if (!spend) return undefined
  // A member is told only what is left for them.
  if (spend.budgetUsd === null) {
    if (spend.remainingUsd === null) return { figure: dollarsOf(spend.spentUsd), rest: 'spent this month', caption: 'No personal limit' }
    return { figure: limitText(Math.max(0, spend.remainingUsd)), rest: 'left for you', ...(spend.remainingUsd <= 0 && { spent: true as const }), caption: `Your budget${spend.resetsAt ? ` · resets ${day(spend.resetsAt)}` : ''}`, ...(spend.resetsAt && { resets: day(spend.resetsAt) }) }
  }
  if (!own) return undefined
  const next = day(new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1, 1)))
  const resets = `resets ${next}`
  if (own.limitUsd === null) return { figure: dollarsOf(own.spentUsd), rest: 'spent this month', caption: `No personal limit · ${resets}` }
  const left = Math.max(0, own.limitUsd - own.spentUsd - own.reservedUsd)
  return {
    figure: limitText(left),
    rest: `left of your ${limitText(own.limitUsd)}`,
    ...(left === 0 && { spent: true as const }),
    left: own.limitUsd > 0 ? Math.round((left / own.limitUsd) * 100) : 0,
    caption: `Your budget · ${resets}`,
    resets: next,
  }
}

/** The person's own Nexus budget. Undefined: it is still read, or nobody says it. */
export function useBudget(enabled = true): Budget | undefined {
  const { signedIn, userId: me } = useAccess()
  const month = useQuery({ queryKey: ['usage', 'spend'], queryFn: () => call('usage.spend'), enabled: signedIn && enabled, staleTime: 60_000, retry: false })
  const spend = month.data
  // Only who has the organization's budget needs their own month beside it.
  const people = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets'), enabled: !!spend && spend.budgetUsd !== null, staleTime: 60_000, retry: false })
  return budgetOf(spend, people.data?.people.find(({ userId }) => userId === me))
}
