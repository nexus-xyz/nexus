import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { useMemo } from 'react'
import type { LibraryData, LibraryList } from '@shared/rest/library'
import { call } from '@/services/platform'
import { hasNone, threadsOf } from './threads'

export const useLibrary = () => useQuery({ queryKey: ['library'], queryFn: () => call('library.lists') })

/** Of each list, at the most. */
const PARTS = 10
const LISTS = ['pages', 'withMe', 'byMe'] as const

/** All of it, for the page that searches and sorts: the first part of each list at once, and the rest as it comes. */
export function useWholeLibrary() {
  const first = useLibrary()
  const from = first.data && LISTS.map((list) => first.data[list].next)
  const rest = useQuery({
    queryKey: ['library', 'rest', from],
    enabled: !!from?.some(Boolean),
    staleTime: Infinity,
    placeholderData: keepPreviousData,
    queryFn: async ({ signal }) => {
      const parts = await Promise.all(
        LISTS.map(async (list, at) => {
          const all: LibraryList = { rows: [], next: from![at]! }
          for (let n = 1; all.next && n < PARTS && !signal.aborted; n++) {
            const part = await call('library.more', { list, next: all.next })
            all.rows.push(...part.rows)
            // One that names itself again would never end.
            all.next = part.next === all.next ? '' : part.next
          }
          return all
        }),
      )
      return Object.fromEntries(LISTS.map((list, at) => [list, parts[at]])) as unknown as LibraryData
    },
  })
  const more = from?.some(Boolean) ? rest.data : undefined
  const data = useMemo(() => first.data && (more ? (Object.fromEntries(LISTS.map((list) => [list, { rows: [...first.data[list].rows, ...more[list].rows], next: more[list].next }])) as unknown as LibraryData) : first.data), [first.data, more])
  return { data, isPending: first.isPending, error: first.error, refetch: first.refetch, /** Older ones are on their way. */ reading: !!from?.some(Boolean) && rest.isPending, /** They did not come. */ short: rest.isError, again: rest.refetch, capped: !!more && LISTS.some((list) => more[list].next) }
}

/** A share that an address names and no list has: a colleague's link for people outside, or one of long ago. */
export const useShare = (id: string | undefined) => useQuery({ queryKey: ['library', 'share', id], queryFn: () => call('library.share', { id: id! }), enabled: !!id })

/** What a page is now: its title and its latest version. `since`: read again when this changes. */
export const usePage = (id: string | undefined, since = '') =>
  useQuery({ queryKey: ['library', 'page', id, since], queryFn: () => call('pages.page', { id: id! }), enabled: !!id, placeholderData: (was, query) => (query?.queryKey[2] === id ? keepPreviousData(was) : undefined) })

/** A page's comments, read again every 15 s: Gateway tells of no new ones. */
export function useThreads(page: string | undefined) {
  const comments = useQuery({ queryKey: ['library', 'comments', page], queryFn: () => call('pages.comments', { id: page! }), enabled: !!page, refetchInterval: ({ state }) => (hasNone(state.error) ? false : 15_000), retry: (count, error) => !hasNone(error) && count < 3 })
  const threads = useMemo(() => threadsOf(comments.data?.comments ?? []), [comments.data])
  return { threads, owner: comments.data?.owner === true, none: !page || hasNone(comments.error), pending: comments.isPending, error: comments.data ? null : comments.error, again: () => void comments.refetch() }
}
