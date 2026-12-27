import { notifyManager, QueryClient, type QueryFilters } from '@tanstack/react-query'

/** When a failed read goes once more: as late as the server said and never sooner, and with a spread, so that the tabs
 *  that failed together don't ask together. */
export const retryAfter = (error: unknown, random = Math.random()) => ((error as { retryAfterMs?: number } | null)?.retryAfterMs ?? 1_000) * (1 + random)

// Data from Gateway's REST API lives in TanStack Query. A feature keeps its keys and queries in its api.ts.
// Sessions, files, changes, git and terminals are not here: they come over the core protocol (models/sessions).

// Who waits for a read goes on once the page has its answer. The library tells the page in a timer, which can come after
// that, and a button that is free again then shows beside the old value for a moment.
notifyManager.setScheduler(queueMicrotask)

export const queryClient = new QueryClient({
  defaultOptions: {
    // Without a network the computer's own engine still answers, so nothing waits for one. What failed is read again
    // when the network is back.
    queries: { staleTime: 30_000, refetchOnWindowFocus: false,
      // A long wait is not sat out behind a skeleton: the words say it.
      retry: (failed, error) => failed < 1 && ((error as { retryAfterMs?: number }).retryAfterMs ?? 0) <= 10_000,
      retryDelay: (_failed, error) => retryAfter(error), networkMode: 'always', refetchOnReconnect: true },
    mutations: { networkMode: 'always' },
  },
})

/** What is read by the clock stops while the window is hidden. Back on screen, it is read at once. */
export const askAgain = () => void queryClient.refetchQueries({ type: 'active', stale: true, predicate: ({ observers }) => observers.some(({ options }) => !!options.refetchInterval) })

/**
 * Reads again what may have changed. The library lets a first read that is on its way count as the new one, but that
 * one can carry what was there before the change: once it is in, it is read again.
 */
export async function readAgain(filters: QueryFilters): Promise<void> {
  const first = queryClient.getQueryCache().findAll(filters).filter(({ state }) => state.fetchStatus === 'fetching' && state.data === undefined)
  await queryClient.invalidateQueries(filters)
  if (first.length) await queryClient.invalidateQueries({ predicate: (query) => first.includes(query) })
}
