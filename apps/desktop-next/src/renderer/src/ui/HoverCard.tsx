import * as P from '@radix-ui/react-popover'
import { Slot } from '@radix-ui/react-slot'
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
/** The card that is open now. The next one to open takes its place at once, as a toolbar's tooltips do after the first. */
let current: { replace(): void } | undefined
/** The presses of Escape that closed a card and are still for what the person is in: nobody opened the card on purpose. */
export const alsoForOthers = new WeakSet<Event>()

/** Whether the next card opens at once, with no entrance: another one is open, or one closed a moment ago. */
export const isWarm = (now: number, open: boolean, closed: number) => open || now - closed < WARM

/** `inline`: around words in a line of text. The card then opens over or under the line, not beside it,
 * and has a height of its own: it goes to the side that has room. `className`: its width and padding; give `''` with a
 * `HoverCardFrame`, which has its own. */
export function HoverCard({ children, card, off, inline, asChild, className = 'w-72 p-3' }: {
  children: ReactNode
  card(close: () => void): ReactNode
  /** There is nothing to show. */
  off?: boolean
  inline?: boolean
  /** Use the button itself as the anchor, so it keeps its place in a flex row. */
  asChild?: boolean
  className?: string
}) {
  const Around = asChild ? Slot : inline ? 'span' : 'div'
  const [open, setOpen] = useState(false)
  // It opened, or closed, in another card's place: it neither comes nor goes, it is there or not.
  const [instant, setInstant] = useState(false)
  // Most rows never open theirs, and a list has hundreds.
  const [used, setUsed] = useState(false)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  // Another card took its place: it goes at once, and the one that came is the open one now.
  const [self] = useState(() => ({
    replace() {
      clearTimeout(timer.current)
      setInstant(true)
      setOpen(false)
    },
  }))
  const container = usePortalContainer()
  const stop = () => clearTimeout(timer.current)
  const show = (next: boolean, now = false) => {
    if (!next && open) closedAt = Date.now()
    setInstant(now)
    setOpen(next)
    if (next) {
      setUsed(true)
      if (current !== self) current?.replace()
      current = self
    } else if (current === self) current = undefined
  }
  const later = (next: boolean, ms: number) => {
    stop()
    if (next && off) return
    timer.current = setTimeout(() => show(next), ms)
  }
  const hide = () => {
    stop()
    show(false)
    // A press says the person is done here: the next row's card waits again.
    closedAt = 0
  }
  useEffect(
    () => () => {
      clearTimeout(timer.current)
      if (current === self) current = undefined
    },
    [self],
  )
  return (
    <P.Root open={open} onOpenChange={(next) => show(next)}>
      <P.Anchor asChild>
        <Around
          onPointerEnter={(e) => {
            if (e.pointerType !== 'mouse') return
            if (!off && !used) getParts(card(hide))
            stop()
            // Back from its own card: it stays as it is.
            if (off || open) return
            if (isWarm(Date.now(), !!current && current !== self, closedAt)) show(true, true)
            else later(true, REST)
          }}
          onPointerLeave={() => later(false, LEAVE)}
          onPointerDown={hide}
          onClick={asChild ? hide : undefined}
          onContextMenu={hide}
        >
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
            data-beside={inline ? undefined : ''}
            data-instant={instant ? '' : undefined}
            onOpenAutoFocus={(e) => e.preventDefault()}
            onCloseAutoFocus={(e) => e.preventDefault()}
            onEscapeKeyDown={(e) => void alsoForOthers.add(e)}
            onPointerEnter={stop}
            onPointerLeave={() => later(false, LEAVE)}
            className={cn('animate-pop z-50 flex flex-col rounded-md bg-menu floats text-sm text-foreground shadow-pop ring-1 ring-ring-menu outline-none', !inline && 'max-h-(--radix-popover-content-available-height)', className)}
          >
            <Comes>
              <Card of={() => card(hide)} />
            </Comes>
          </P.Content>
        </P.Portal>
      )}
    </P.Root>
  )
}

/** Drawn only while it is open or leaves. */
const Card = ({ of }: { of(): ReactNode }) => of()
