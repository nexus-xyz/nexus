import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'

export const queriesKey = (page: string | undefined) => ['library', 'queries', page]
/** The queries of a page. `usePageNews` reads them again when one has new rows. */
export const useQueries = (page: string | undefined) => useQuery({ queryKey: queriesKey(page), queryFn: () => call('pageData.queries', { id: page! }), enabled: !!page })
