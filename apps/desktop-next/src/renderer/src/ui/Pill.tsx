import type { HTMLAttributes } from 'react'
import { cn } from '@/lib/cn'

/**
 * A notice by the message box: a few words and what to do about them. It is as wide as what it says, never as the box.
 * It has the ground and the edge of the tray under the box. Its corners are half of one line's height, so one line is a pill and a longer text a soft card.
 */
export const Pill = ({ className, ...rest }: HTMLAttributes<HTMLDivElement>) => (
  <div data-pill className={cn('animate-arrive flex min-h-9 w-fit max-w-full items-center gap-2 rounded-shell bg-tray py-1 pr-1 pl-3.5 text-left text-sm text-secondary shadow-composer ring-1 ring-ring-panel not-has-[button]:pr-3.5 [&_button]:rounded-full', className)} {...rest} />
)

/** The place of the pills: in the middle, side by side while they fit. Anything else in it, like a card, takes a whole row. */
export const Pills = ({ className, ...rest }: HTMLAttributes<HTMLDivElement>) => (
  <div className={cn('flex flex-wrap justify-center gap-2 empty:hidden *:w-full *:data-pill:w-fit', className)} {...rest} />
)
