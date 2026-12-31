import { useInfiniteQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef } from 'react'
import { call } from '@/services/platform'
import { useNewest } from './data'

/** What was only put away on another device can wait: it changes nothing that is unread. */
const ALL = 300_000

/** The notifications of the person, the newest first. They are read again when `NEWEST` says that something is new. */
export function useInbox() {
  const client = useQueryClient()
  const newest = useNewest((page) => page.items)
  const seen = useRef(newest)
  useEffect(() => {
    if (seen.current && newest !== seen.current) void client.invalidateQueries({ queryKey: ['inbox', 'all'] })
    seen.current = newest
  }, [newest, client])
  return useInfiniteQuery({
    queryKey: ['inbox', 'all'],
    queryFn: ({ pageParam }) => call('inbox.list', { cursor: pageParam || undefined }),
    initialPageParam: '',
    getNextPageParam: (last) => last.nextCursor || undefined,
    refetchInterval: ALL,
  })
}
