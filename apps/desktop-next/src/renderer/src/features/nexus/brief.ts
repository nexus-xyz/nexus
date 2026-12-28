import { useQuery } from '@tanstack/react-query'
import { useScopeEpoch } from '@/models/scope'
import { call } from '@/services/platform'

/** What Nexus wrote this morning. `known`: whether there is one is settled. One that was read before midnight is yesterday's by now. */
export function useBrief() {
  const { data, dataUpdatedAt, isPending } = useQuery({ queryKey: ['nexus', 'brief', useScopeEpoch()], queryFn: () => call('nexus.brief'), staleTime: 3_600_000, refetchOnWindowFocus: true, retry: false })
  return { brief: data && new Date(dataUpdatedAt).toDateString() === new Date().toDateString() ? data : undefined, known: !isPending }
}
