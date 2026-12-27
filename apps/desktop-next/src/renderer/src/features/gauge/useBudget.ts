import { useQuery } from '@tanstack/react-query'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { type Budget, budgetOf } from './budget'

/** The person's own Nexus budget. `none`: it was asked for, and nobody says it. With neither it is still read. */
export function useBudget(enabled = true): { budget?: Budget; none: boolean } {
  const { signedIn, userId: me } = useAccess()
  const month = useQuery({ queryKey: ['usage', 'spend'], queryFn: () => call('usage.spend'), enabled: signedIn && enabled, staleTime: 60_000, retry: false })
  const spend = month.data
  // Only who has the organization's budget needs their own month beside it.
  const people = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets'), enabled: !!spend && spend.budgetUsd !== null, staleTime: 60_000, retry: false })
  const budget = budgetOf(spend, people.data?.people.find(({ userId }) => userId === me))
  return { budget, none: !budget && (month.isError || (!!spend && !people.isPending) || people.isError) }
}
