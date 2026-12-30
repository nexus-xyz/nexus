import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { Button } from '@/ui'
import { discard, keep } from './preview'
import { useShown } from './shown'

// The card of an agent's interface change: the window wears the change while it shows. In the body, beside the app,
// so that the Browser's website gives way to it (features/browser/Page.tsx).

export const secondsLeft = (until: number, now = Date.now()) => Math.max(0, Math.ceil((until - now) / 1000))

/** Whole seconds until `until`, again each second. */
function useSecondsLeft(until: number) {
  const [seconds, setSeconds] = useState(() => secondsLeft(until))
  useEffect(() => {
    const tick = setInterval(() => setSeconds(secondsLeft(until)), 1000)
    return () => clearInterval(tick)
  }, [until])
  return seconds
}

export function PreviewCard({ why, seconds, onKeep, onDiscard }: { why: string; seconds: number; onKeep(): void; onDiscard(): void }) {
  return (
    <section
      role="region"
      aria-label="Interface preview"
      data-interface-preview=""
      className="fixed bottom-6 left-1/2 z-100 flex w-[min(30rem,calc(100%-2rem))] -translate-x-1/2 flex-col gap-3 rounded-md bg-lid p-4 shadow-pop ring-1 ring-ring-menu"
    >
      <div className="flex min-w-0 flex-col gap-0.5">
        <div className="text-sm font-medium text-foreground">An agent is trying a new look</div>
        {why && <div className="line-clamp-4 text-sm break-words whitespace-pre-line text-muted-foreground">{why}</div>}
      </div>
      <div className="flex items-center gap-2">
        <span aria-live="off" className="flex-1 text-xs text-muted-foreground tabular-nums">
          Goes back in {seconds} s
        </span>
        <Button size="sm" onClick={onDiscard}>Discard</Button>
        <Button size="sm" variant="primary" onClick={onKeep}>Keep</Button>
      </div>
    </section>
  )
}

export function InterfacePreview() {
  const shown = useShown((state) => state.shown)
  return shown && <Shown key={shown.id} id={shown.id} why={shown.why} until={shown.until} />
}

function Shown({ id, why, until }: { id: string; why: string; until: number }) {
  const seconds = useSecondsLeft(until)
  return createPortal(<PreviewCard why={why} seconds={seconds} onKeep={() => keep(id)} onDiscard={() => discard(id)} />, document.body)
}
