import { useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
import { AgentMark, comeFrom, drawIn, flyFrom, LogoMark } from '@/ui'
import { hasServiceMark, ServiceMark } from '@/ui/ServiceMark'
import { useStage, waveFrom } from './state'

/** Where each one that joins stands: a row that goes on from the mark along the card's edge, in the order they came. */
const MOST = 7
const place = (order: number) => ({ left: `calc(100% + ${1.5 + order * 2}rem)` })

/** The Nexus mark on the card's upper edge, over its words. It draws itself as the first step comes, and what
 *  the person connects flies from its row and stands beside it. */
export function Mark() {
  const { joined, waits } = useStage()
  const mark = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => drawIn(mark.current!), [])
  return (
    <div aria-hidden data-stage-mark className="pointer-events-none relative z-1 -mb-8 ml-6 size-16 shrink-0 self-start text-foreground [@media(max-height:600px)]:-mb-6 [@media(max-height:600px)]:size-12">
      {/* Solid in the card's own colour, so that the card's edge ends at it. */}
      <span className="absolute inset-0 rounded-full bg-menu ring-1 ring-ring-menu" />
      <div ref={mark} className={cn('absolute inset-1.5', waits && 'animate-breathe')}>
        <LogoMark className="size-full" />
      </div>
      {joined.slice(0, MOST).map((one, at) => (
        <Joined key={one} of={one} order={at} />
      ))}
    </div>
  )
}

function Joined({ of, order }: { of: string; order: number }) {
  const chip = useRef<HTMLSpanElement>(null)
  useLayoutEffect(() => {
    const element = chip.current!
    const row = document.querySelector<HTMLElement>(`[data-joins="${CSS.escape(of)}"]`)
    // Back from an open app, or on a later step: it stands there already.
    if (!row) return comeFrom(element, 0)
    let here = true
    // Several that are found at once go one after the other.
    void flyFrom(element, row, order * 90).then((flew) => here && flew && waveFrom(element))
    return () => void (here = false)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, as it joins
  }, [])
  return (
    <span
      ref={chip}
      data-joined={of}
      style={place(order)}
      className="absolute top-1/2 -mt-3.5 -ml-3.5 flex size-7 items-center justify-center rounded-full bg-control shadow-raised ring-2 ring-menu"
    >
      {of !== 'github' && hasServiceMark(of) ? <ServiceMark id={of} name={of} className="size-4 rounded-none bg-transparent shadow-none *:size-4" /> : <AgentMark of={of} size={16} />}
    </span>
  )
}
