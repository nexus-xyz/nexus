import { useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
import { AgentMark, comeFrom, drawIn, flyFrom, LogoMark } from '@/ui'
import { useStage, waveFrom } from './state'

/** Where each one that joins stands around the mark, as the clock's hand has it: 0 is up. The first two stand level, and
 *  nobody moves for one who comes later. */
const HOURS = [-52, 52, 0, -26, 26, -78, 78]
const FAR = 66
const place = (hour: number) => {
  const angle = (hour * Math.PI) / 180
  return { left: `${50 + Math.sin(angle) * FAR}%`, top: `${50 - Math.cos(angle) * FAR}%` }
}

/** The Nexus mark on the card's upper edge, in one place through all steps. It draws itself as the first step comes, and what
 *  the person connects flies from its row and stands around it. */
export function Mark() {
  const { joined, waits } = useStage()
  const mark = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => drawIn(mark.current!), [])
  return (
    <div aria-hidden data-stage-mark className="pointer-events-none relative z-1 mt-6 -mb-13 size-26 shrink-0 text-foreground [@media(max-height:600px)]:mt-3 [@media(max-height:600px)]:-mb-8 [@media(max-height:600px)]:size-16">
      {/* Solid in the card's own colour, so that the card's edge ends at it. */}
      <span className="absolute -inset-1 rounded-full bg-menu" />
      <div ref={mark} className={cn('absolute inset-0', waits && 'animate-breathe')}>
        <LogoMark className="size-full" />
      </div>
      {joined.slice(0, HOURS.length).map((one, at) => (
        <Joined key={one} of={one} hour={HOURS[at]!} order={at} />
      ))}
    </div>
  )
}

function Joined({ of, hour, order }: { of: string; hour: number; order: number }) {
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
      style={place(hour)}
      className="absolute -mt-3.75 -ml-3.75 flex size-7.5 items-center justify-center rounded-full bg-control shadow-raised [@media(max-height:600px)]:-mt-3 [@media(max-height:600px)]:-ml-3 [@media(max-height:600px)]:size-6"
    >
      <AgentMark of={of} size={16} className="[@media(max-height:600px)]:scale-80" />
    </span>
  )
}
