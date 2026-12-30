import { useQuery, useQueryClient, type UseQueryResult } from '@tanstack/react-query'
import { useState } from 'react'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'

export const useStatus = () => useQuery({ queryKey: ['meetings', 'status'], queryFn: () => call('meetings.status'), retry: false, refetchOnWindowFocus: true })
/** Meetings are there for this person. False too until the server said it. */
export const useMeetingsOn = () => useStatus().data?.enabled === true

/** A read in parts, as one: `Loaded` shows it by what the parts are together. */
export const whole = <T,>(query: { isError: boolean; error: Error | null; isFetching: boolean; refetch(): unknown }, data: T | undefined) => ({ ...query, data }) as UseQueryResult<T>

/** One press at a time. What came of it is read before the next: a refusal can mean that somebody else was faster. */
export function useAct() {
  const client = useQueryClient()
  const [busy, setBusy] = useState(false)
  const act = async (run: () => Promise<unknown>, problem: string, done?: string): Promise<boolean> => {
    if (busy) return false
    setBusy(true)
    try {
      await run()
      if (done) notify(done, { tone: 'success' })
      return true
    } catch (error) {
      failed(problem)(error)
      return false
    } finally {
      await client.invalidateQueries({ queryKey: ['meetings'] })
      setBusy(false)
    }
  }
  /** The same for a dialog, which shows the refusal itself. */
  const ask = async (run: () => Promise<unknown>) => {
    try {
      await run()
    } finally {
      await client.invalidateQueries({ queryKey: ['meetings'] })
    }
  }
  return { act, ask, busy }
}
