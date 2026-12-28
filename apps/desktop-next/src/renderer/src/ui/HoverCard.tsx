import * as P from '@radix-ui/react-popover'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { cn } from '@/lib/cn'
import { Comes, getParts } from './Comes'
import { usePortalContainer } from './portal'

// A panel that opens when the pointer rests on something. It takes no focus, and the pointer may move into it.

const REST = 500
const LEAVE = 180
/** Right after one closes, its neighbour opens at once. */
const WARM = 300
let closedAt = 0
/** The presses of Escape that closed a card and are still for what the person is in: nobody opened the card on purpose. */
export const alsoForOthers = new WeakSet<Event>()

/** `inline`: around words in a line of text. The card then opens over or under the line, not beside it,
 * and has a height of its own: it goes to the side that has room. `className`: its width and padding. */
export function HoverCard({ children, card, off, inline, className = 'w-72 p-3' }: { children: ReactNode; card(): ReactNode; /** There is nothing to show. */ off?: boolean; inline?: boolean; className?: string }) {
  const Around = inline ? 'span' : 'div'
  const [open, setOpen] = useState(false)
  // Most rows never open theirs, and a list has hundreds.
  const [used, setUsed] = useState(false)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const container = usePortalContainer()
  const stop = () => clearTimeout(timer.current)
  const show = (next: boolean) => {
    if (!next && open) closedAt = Date.now()
    setOpen(next)
    if (next) setUsed(true)
  }
  const later = (next: boolean, ms: number) => {
    stop()
    if (next && off) return
    timer.current = setTimeout(() => show(next), ms)
  }
  const hide = () => {
    stop()
    show(false)
  }
  useEffect(() => stop, [])
  return (
    <P.Root open={open} onOpenChange={show}>
      <P.Anchor asChild>
        <Around onPointerEnter={(e) => {
          if (e.pointerType !== 'mouse') return
          if (!off && !used) getParts(card())
          later(true, Date.now() - closedAt < WARM ? 0 : REST)
        }} onPointerLeave={() => later(false, LEAVE)} onPointerDown={hide} onContextMenu={hide}>
          {children}
        </Around>
      </P.Anchor>
      {used && (
        <P.Portal container={container}>
          <P.Content
            side={inline ? 'top' : 'right'}
            align="start"
            sideOffset={inline ? 4 : 8}
            collisionPadding={12}
            onOpenAutoFocus={(e) => e.preventDefault()}
            onCloseAutoFocus={(e) => e.preventDefault()}
            onEscapeKeyDown={(e) => void alsoForOthers.add(e)}
            onPointerEnter={stop}
            onPointerLeave={() => later(false, LEAVE)}
            className={cn('animate-pop z-50 flex flex-col rounded-md bg-menu floats text-sm text-foreground shadow-pop ring-1 ring-ring-menu outline-none', !inline && 'max-h-(--radix-popover-content-available-height)', className)}
          >
            <Comes>
              <Card of={card} />
            </Comes>
          </P.Content>
        </P.Portal>
      )}
    </P.Root>
  )
}

/** Drawn only while it is open or leaves. */
const Card = ({ of }: { of(): ReactNode }) => of()
