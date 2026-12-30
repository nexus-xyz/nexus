import { useEffect, useState } from 'react'
import { useSessionRow } from '@/models/sessions'

/** How many requests the session counts while its server lists none. After an answer the count is late for a moment, so it has to last. */
export function useUnsaid(session: string, none: boolean): number {
  const row = useSessionRow(session)
  const count = none ? (row?.details?.openRequests ?? 0) : 0
  const [lasting, setLasting] = useState(0)
  useEffect(() => {
    const timer = setTimeout(() => setLasting(count), count ? 2000 : 0)
    return () => clearTimeout(timer)
  }, [count, session])
  return Math.min(count, lasting)
}
