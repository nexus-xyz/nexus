import * as P from '@radix-ui/react-popover'
import { forwardRef, type ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { stayWhereTheyAre } from './afterClose'
import { BoxSide, EDGE, useBoxSide, useGap } from './clear'
import { Comes, useAhead } from './Comes'
import { usePortalContainer } from './portal'

// A floating panel anchored to a trigger, for content richer than a menu (pickers, details).

export const Popover = P.Root
export const PopoverTrigger = P.Trigger
export const PopoverAnchor = P.Anchor

export interface PopoverContentProps {
  children: ReactNode
  align?: 'start' | 'center' | 'end'
  side?: 'top' | 'bottom' | 'left' | 'right'
  /** The least height that it is of use with, in px (clear.ts). */
  need?: number
  /** A width or a padding here takes the place of the usual one. */
  className?: string
  /** A press or a focus elsewhere, just before it closes. Escape does not count. */
  onInteractOutside?(): void
}

export function PopoverContent(props: PopoverContentProps) {
  useAhead(props.children)
  const container = usePortalContainer()
  return (
    <P.Portal container={container}>
      <Panel {...props} />
    </P.Portal>
  )
}

// A part of its own: it is there only while the popover is open, and measures then.
const Panel = forwardRef<HTMLDivElement, PopoverContentProps>(function Panel({ children, align = 'start', side = 'bottom', need, className = '', ...rest }, ref) {
  const gap = useGap(need)
  const box = useBoxSide()
  return (
      <P.Content ref={ref} onCloseAutoFocus={stayWhereTheyAre} {...rest} align={align} side={box.side ?? side} sideOffset={gap} collisionPadding={EDGE} className={cn('animate-pop z-50 max-w-[calc(100vw-24px)] rounded-md bg-menu floats text-sm text-foreground shadow-pop ring-1 ring-ring-menu outline-none', !/(^|\s)w-/.test(className) && 'w-72', !/(^|\s)p-/.test(className) && 'p-3', className)}>
        {box.mark}
        <BoxSide value={undefined}>
          <Comes>{children}</Comes>
        </BoxSide>
      </P.Content>
  )
})
