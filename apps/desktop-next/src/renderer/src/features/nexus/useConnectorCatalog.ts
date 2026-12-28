import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'

/** The connectors, and whether the person may use each. `known`: whether it could be read is settled. */
export function useConnectorCatalog() {
  const { data, isPending } = useQuery({ queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog'), retry: false })
  return { catalog: data, known: !isPending }
}
