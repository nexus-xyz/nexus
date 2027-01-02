import { useQuery } from '@tanstack/react-query'
import { useSignedIn } from '@/models/account'
import type { OrgChoice } from '@/models/orgs'
import { call } from '@/services/platform'

// Only the organization menu reads these, so they come with it and stay out of the first load.

/** How often an open menu reads again how many agents work in each organization. */
export const LIVE_RUNS_MS = 5_000
/** How many of the person's agents work on this computer in each of their organizations, by its slug or id
 *  (`local.liveRuns`). Only for a menu that shows it: it reads while it is there. Another person's are never kept. */
export function useLiveRuns(): Record<string, number> | undefined {
  const account = useSignedIn()
  return useQuery({ queryKey: ['live-runs', account?.gateway, account?.user], queryFn: () => call('local.liveRuns'), enabled: !!account?.user, refetchInterval: LIVE_RUNS_MS, staleTime: 0, gcTime: 0 }).data
}
/** "2 running" beside an organization other than `here` where agents of the person work. */
export function runningIn(org: OrgChoice, runs: Record<string, number> | undefined, here: string | null | undefined): string | undefined {
  if (!runs || org.id === here) return undefined
  const count = (org.slug ? runs[org.slug] : undefined) ?? runs[org.id] ?? 0
  return count > 0 ? `${count} running` : undefined
}
