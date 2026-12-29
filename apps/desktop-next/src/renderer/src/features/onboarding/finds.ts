import { useQuery } from '@tanstack/react-query'
import { useScopeEpoch } from '@/models/scope'
import { useNexusThere } from '@/models/nexusState'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'

// Whether Nexus can look for work for this person. It is asked for while they are on the steps, so the end of the steps
// waits for nothing. Without an answer it is a no.

const keyOf = (epoch: number) => ['nexus', 'finds', epoch]
export function useFinds() {
  const epoch = useScopeEpoch()
  const there = useNexusThere()
  useQuery({ queryKey: keyOf(epoch), queryFn: () => call('nexus.finds'), enabled: there, staleTime: Infinity, retry: 1 })
}
export const nexusCanFind = () => queryClient.getQueryData<boolean>(keyOf(useScopeEpoch.getState())) === true
