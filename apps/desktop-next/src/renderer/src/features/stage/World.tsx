import { useEffect, useRef, useState } from 'react'
import { dots, useReduced } from '@/features/backgrounds'
import { gridOf } from './places'

/** Something connected: where, from the window's middle, in window heights. `count` is another one for each. */
export interface Wave {
  count: number
  x: number
  y: number
}

/** Says in the page that it stands still, and works no more: for tests. */
const rests = (room: HTMLElement | null, now: boolean) => room?.toggleAttribute('data-rests', now)

/** The one place behind all steps. `at`: the step whose view it is. */
export function World({ at, wave }: { at: number; wave: Wave }) {
  const room = useRef<HTMLDivElement>(null)
  const drawing = useRef<ReturnType<typeof dots>>(undefined)
  const reduced = useReduced()
  const [first] = useState(() => ({ at, still: reduced || document.hidden }))
  const gone = useRef(at)
  const seen = useRef(wave.count)

  useEffect(() => {
    const worker = new Worker(new URL('./world.worker.ts', import.meta.url), { type: 'module' })
    worker.addEventListener('message', ({ data }) => data === 'rest' && rests(room.current, true))
    drawing.current = dots(room.current!, worker, gridOf, first)
    return () => drawing.current?.stop()
  }, [first])
  useEffect(() => {
    if (gone.current === at) return
    gone.current = at
    rests(room.current, false)
    // Nobody sees a hidden window: it is there when they come back.
    drawing.current?.say({ kind: 'go', at, still: reduced || document.hidden })
  }, [at, reduced])
  useEffect(() => {
    if (seen.current === wave.count) return
    seen.current = wave.count
    if (reduced || document.hidden) return
    rests(room.current, false)
    drawing.current?.say({ kind: 'wave', x: wave.x, y: wave.y })
  }, [wave, reduced])

  return <div ref={room} aria-hidden data-world={at} className="pointer-events-none absolute inset-0 overflow-hidden text-foreground opacity-30 [mask-image:radial-gradient(ellipse_at_center,transparent_18rem,black_44rem)]" />
}
