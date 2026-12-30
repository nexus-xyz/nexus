import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useScopeEpoch } from '@/models/scope'
import { call } from '@/services/platform'

/** What Nexus does at set times. `routines` is undefined where the service has none of it, and until it said. */
export function useRoutines() {
  const client = useQueryClient()
  const queryKey = ['nexus', 'routines', useScopeEpoch()]
  const { data, isPending } = useQuery({ queryKey, queryFn: () => call('nexus.routines'), refetchOnWindowFocus: true, retry: false })
  // The list alone: the page of one that is gone has nothing to read again.
  return { routines: data?.routines, known: !isPending, refresh: () => client.invalidateQueries({ queryKey, exact: true }) }
}
