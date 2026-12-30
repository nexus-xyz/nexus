import { ChevronRight } from 'lucide-react'
import { type ReactNode, useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'

/**
 * What a fold shows. Put it under the button that opens it, always, and give it `open`. What is inside is in the page
 * only while it is open or closing.
 *
 * `room="at-once"`: the height changes in one step and what is inside fades in. For a fold in the transcript or in a long
 * list, where each step of a height would lay all of it out again.
 *
 * `fades`: what is inside goes before the room does, for a card that closes by itself.
 */
export function Collapse({ open, room = 'moves', fades, className, children }: { open: boolean; room?: 'moves' | 'at-once'; fades?: boolean; className?: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null)
  const [here, setHere] = useState(open)
  // Closing goes on from the height it has, so opening again on the way turns round.
  if (open && !here) setHere(true)
  useLayoutEffect(() => {
    if (open || !here) return
    let still = true
    // An `at-once` fold has no box: it is gone at once.
    const moving = box.current?.getAnimations() ?? []
    void Promise.allSettled(moving.map((one) => one.finished)).then(() => still && setHere(false))
    return () => void (still = false)
  }, [open, here])
  if (room === 'at-once') return open ? <div className={cn('animate-fade', className)}>{children}</div> : null
  return (
    <div ref={box} data-open={open || undefined} data-fades={fades || undefined} inert={!open} className="collapse-box">
      {(open || here) && <div className={className}>{children}</div>}
    </div>
  )
}

/** The chevron of a fold: right while shut, down while open. `end`: it stands at the end of its row, down while shut and up while open. */
export const Chevron = ({ open, size = 14, end, className }: { open: boolean; size?: number; end?: boolean; className?: string }) => <Icon icon={ChevronRight} size={size} className={cn('transition-state', end ? (open ? '-rotate-90' : 'rotate-90') : open && 'rotate-90', className)} />
