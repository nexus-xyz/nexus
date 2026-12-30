import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'

/**
 * The bar on top of a view or a pane: 40 px, level with the head of the sidebar's list. It moves the window. In a tiny window it
 * is the title bar too, and leaves room for the window's own buttons: the shell says how much with `--bar-lead` and `--bar-trail`. A pane that lies under
 * those buttons itself sets `--bar-covered` to nothing: the bar beside it leaves no room for them.
 */
export function ViewBar({ children, border, className }: { children?: ReactNode; border?: boolean; className?: string }) {
  return (
    <header
      className={cn('drag flex h-[calc(var(--spacing-bar)+var(--bar-air,0px))] shrink-0 items-center gap-2 pt-(--bar-air,0px) slide-bar', border ? 'border-b border-border' : 'border-b border-transparent', className)}
      style={{ paddingLeft: 'calc(var(--bar-pad, 16px) + var(--bar-lead, 0px))', paddingRight: 'calc(12px + var(--bar-covered, var(--bar-trail, 0px)))' }}
    >
      {children}
    </header>
  )
}
