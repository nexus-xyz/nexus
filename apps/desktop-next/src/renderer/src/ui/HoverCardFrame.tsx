import { type ReactNode, useState } from 'react'
import { cn } from '@/lib/cn'

// The inside of a HoverCard that says much: a head that stays, a body that scrolls between it and the foot, and a foot
// with the card's one action. Which thing it is, and what to do with it, stay in sight however far the body scrolls.

/** `wide`: room for what has long lines, such as a pull request's title and its reviews. Give the HoverCard `className=''`. */
export function HoverCardFrame({ head, children, foot, wide }: { head: ReactNode; children?: ReactNode; foot?: ReactNode; wide?: boolean }) {
  const [scrolled, setScrolled] = useState(false)
  return (
    <div data-frame className={cn('flex max-h-140 min-h-0 flex-col text-xs text-muted-foreground', wide ? 'w-96' : 'w-70')}>
      <div className="relative flex shrink-0 flex-col gap-2 px-3 pt-3 pb-1">
        {head}
        {/* While the body is scrolled from its top. It takes no room: a card that does not scroll looks the same. */}
        <span aria-hidden className={cn('transition-state pointer-events-none absolute inset-x-0 bottom-0 border-b border-border', !scrolled && 'opacity-0')} />
      </div>
      {children && (
        <div className={cn('scroll-y flex min-h-0 flex-1 flex-col gap-2 overscroll-contain px-3 pt-1', foot ? 'pb-2.5' : 'pb-3')} onScroll={(e) => setScrolled(e.currentTarget.scrollTop > 0)}>
          {children}
        </div>
      )}
      {foot && <div className="flex shrink-0 items-center justify-between gap-3 border-t border-border px-3 pt-2.5 pb-3">{foot}</div>}
    </div>
  )
}

/** The title of what the card is about, and its age at the end. */
export function HoverCardTitle({ children, age }: { children: ReactNode; age?: string }) {
  return (
    <div className="flex items-start gap-2">
      <p className="min-w-0 flex-1 text-sm font-medium text-foreground">{children}</p>
      {age && <span className="shrink-0 pt-px font-hint text-xs text-faint">{age}</span>}
    </div>
  )
}

/** A part of the body, under a line that parts it from what comes before. */
export const HoverCardSection = ({ children, className }: { children: ReactNode; className?: string }) => <div className={cn('flex flex-col gap-1.5 border-t border-border pt-2', className)}>{children}</div>
