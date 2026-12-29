import { useEffect, useRef, useState } from 'react'

/** What changes faster than people read: each thing stays for `least` ms, and what came and went meanwhile is left out. The last one always shows. */
export function useCalm(now: string, least: number): string {
  const [shown, setShown] = useState(now)
  const since = useRef(-Infinity)
  useEffect(() => {
    if (now === shown) return
    const timer = setTimeout(
      () => {
        since.current = performance.now()
        setShown(now)
      },
      Math.max(0, since.current + least - performance.now()),
    )
    return () => clearTimeout(timer)
  }, [now, shown, least])
  return shown
}
