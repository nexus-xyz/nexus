import { useEffect, useState } from 'react'

/** Draws again every `ms`, for an age or a running time. Without it: no more. */
export function useTick(ms: number | undefined): void {
  const [, tick] = useState(0)
  useEffect(() => {
    if (ms === undefined) return
    const timer = setInterval(() => document.hidden || tick((n) => n + 1), ms)
    return () => clearInterval(timer)
  }, [ms])
}
