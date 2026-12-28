import { useInfiniteQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef } from 'react'
import { call } from '@/services/platform'
import { NEWEST, useNewest } from './data'

/** What was only put away on another device can wait: it changes nothing that is unread. */
const ALL = 300_000

/**
 * The Inbox's list. It asks for nothing that `NEWEST` has: the first unread page is that one, and all of them are read
 * again when it changes.
 */
export function useInbox(unread: boolean) {
  const client = useQueryClient()
  const newest = useNewest((page) => page.items)
  const seen = useRef(newest)
  const queryKey = ['inbox', unread ? 'unread' : 'all']
  useEffect(() => {
    if (seen.current && newest !== seen.current) void client.invalidateQueries({ queryKey: ['inbox', unread ? 'unread' : 'all'] })
    seen.current = newest
  }, [newest, unread, client])
  return useInfiniteQuery({
    queryKey,
    queryFn: ({ pageParam }) => (unread && !pageParam ? client.fetchQuery({ ...NEWEST, staleTime: 5_000 }) : call('inbox.list', { cursor: pageParam || undefined, unread })),
    initialPageParam: '',
    getNextPageParam: (last) => last.nextCursor || undefined,
    refetchInterval: unread ? undefined : ALL,
  })
}
