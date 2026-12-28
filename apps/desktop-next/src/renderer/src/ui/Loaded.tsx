import { type ReactNode, useEffect, useState } from 'react'

/** `--wait` of tokens.css. */
const WAIT = 300

/** True once content was late: the person saw the lines that stand for it. What comes sooner is drawn whole, at once. */
export function useLate(ready: boolean): boolean {
  const [late, setLate] = useState(false)
  useEffect(() => {
    if (ready) return
    const timer = setTimeout(() => setLate(true), WAIT)
    return () => clearTimeout(timer)
  }, [ready])
  return late
}

/**
 * Lines that stand for content, until it is there: then it fades in. What was there from the start, or came at once, does not fade.
 *   <Loaded ready={!!data} placeholder={<Skeleton />}>{…}</Loaded>
 */
export function Loaded({ ready, placeholder, className, children }: { ready: boolean; placeholder: ReactNode; className?: string; children: ReactNode }) {
  const late = useLate(ready)
  return (
    <div key={String(ready)} className={[late && 'animate-fade', className].filter(Boolean).join(' ') || undefined}>
      {ready ? children : placeholder}
    </div>
  )
}
