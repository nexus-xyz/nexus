import type { CSSProperties, ReactNode } from 'react'
import { cn } from '@/lib/cn'

/**
 * Turns a drawing for as long as something lasts. Chromium turns a box on the graphics side alone. An `<svg>` that
 * turns itself wakes the page for every picture of the screen (docs/ARCHITECTURE.md, What makes it slow).
 */
export function Turning({ turn = 'animate-spin', className, style, children }: { turn?: string; className?: string; style?: CSSProperties; children: ReactNode }) {
  return (
    // All on one beat: marks that each keep their own time make the window draw twice as often.
    <span className={cn('flex w-fit shrink-0', turn, className)} style={style} onAnimationStart={({ currentTarget }) => currentTarget.getAnimations().forEach((one) => (one.startTime = 0))}>
      {children}
    </span>
  )
}
