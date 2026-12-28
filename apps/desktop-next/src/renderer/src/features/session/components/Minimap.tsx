import { memo, type PointerEvent, type RefObject, useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/cn'

/** One of the person's messages on the rail. */
export interface Mark {
  key: string
  you: string
  answer: string
}

/** A dot's height and the gap to the next one. */
const PITCH = 10

/**
 * A rail of dots beside a wide transcript, one for each of the person's messages. Pointing at one shows its first
 * lines; a press or a drag goes there, and the wheel scrolls the transcript. A long session shows the dots around the
 * one being read.
 */
export const Minimap = memo(function Minimap({ marks, current, go, scroller }: { marks: readonly Mark[]; current: number; go(key: string): void; scroller: RefObject<HTMLDivElement | null> }) {
  const rail = useRef<HTMLDivElement>(null)
  const [fits, setFits] = useState(30)
  const [over, setOver] = useState<number>()
  const dragged = useRef<number>(undefined)
  useLayoutEffect(() => {
    const box = rail.current?.parentElement
    if (!box) return
    const measure = () => setFits(Math.max(3, Math.floor((box.clientHeight * 0.6) / PITCH)))
    const watch = new ResizeObserver(measure)
    watch.observe(box)
    return () => watch.disconnect()
  }, [])
  if (marks.length < 2) return null
  const from = Math.max(0, Math.min(current - Math.floor(fits / 2), marks.length - fits))
  const shown = marks.slice(from, from + fits)
  const under = (e: PointerEvent) => from + Math.max(0, Math.min(shown.length - 1, Math.floor((e.clientY - e.currentTarget.getBoundingClientRect().top) / PITCH)))
  const preview = over === undefined ? undefined : marks[over]
  return (
    <div ref={rail} className="absolute top-1/2 left-0 z-10 hidden w-6 -translate-y-1/2 @min-[720px]:block">
      <div
        role="group"
        aria-label="Your messages"
        onPointerMove={(e) => {
          const at = under(e)
          setOver(at)
          if (dragged.current !== undefined && dragged.current !== at) go(marks[(dragged.current = at)]!.key)
        }}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId)
          go(marks[(dragged.current = under(e))]!.key)
        }}
        onPointerUp={() => (dragged.current = undefined)}
        onPointerLeave={() => setOver(undefined)}
        onWheel={(e) => scroller.current?.scrollBy({ top: e.deltaY })}
        className="cursor-pointer touch-none"
      >
        {shown.map((mark, at) => (
          <button key={mark.key} type="button" tabIndex={-1} aria-label={`Go to: ${mark.you}`} aria-current={from + at === current || undefined} style={{ height: PITCH }} className="flex w-full items-center justify-center">
            <span className={cn('transition-state size-1.5 rounded-full', from + at === current ? 'bg-foreground' : over === from + at ? 'bg-muted-foreground' : 'bg-border')} />
          </button>
        ))}
      </div>
      {preview && (
        <div role="tooltip" className="animate-fade pointer-events-none absolute left-6 flex w-72 flex-col gap-1 rounded-md bg-lid px-3 py-2 text-xs shadow-pop ring-1 ring-ring-menu" style={{ top: (over! - from) * PITCH - 12 }}>
          <Line who="You" text={preview.you} />
          <Line who="Answer" text={preview.answer} />
        </div>
      )}
    </div>
  )
})

function Line({ who, text }: { who: string; text: string }) {
  return (
    <p className="truncate">
      <span className="text-faint">{who} </span>
      <span className="text-foreground">{text}</span>
    </p>
  )
}
