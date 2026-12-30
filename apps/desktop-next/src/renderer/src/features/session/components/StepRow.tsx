import type { MouseEvent, ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Chevron, type Run, RunMark } from '@/ui'

/** The ground of what an agent did. */
export const SURFACE = 'rounded-lg bg-well shadow-panel'

/** What stands under a row of a card begins where its words do. */
export const UNDER = 'pr-2.5 pl-[38px]'

/**
 * A step in a card: its picture, what it does, what came of it, how it goes, and a chevron. `action`: a button that is
 * about it now. Without `onPress` there is nothing more to open.
 */
export function CardRow({ picture, open, onPress, facts, action, run, waits, children }: { picture: ReactNode; open?: boolean; onPress?(event: MouseEvent): void; facts?: ReactNode; action?: ReactNode; run?: Run; waits?: boolean; children: ReactNode }) {
  const words = (
    <>
      <span className="flex h-5 shrink-0 items-center self-start">{picture}</span>
      <span className="flex min-w-0 flex-1 items-baseline gap-1.5">{children}</span>
      {facts && <span className="shrink-0 text-xs text-faint tabular-nums">{facts}</span>}
    </>
  )
  const box = 'flex min-h-9 min-w-0 flex-1 items-center gap-3 py-2 pl-2.5 text-left text-sm leading-5 text-muted-foreground'
  return (
    <div className={cn('group/step transition-state flex items-center gap-2.5 rounded-md pr-2.5', onPress && 'hover:bg-hover', waits && 'shadow-waits')}>
      {onPress ? (
        <button type="button" aria-expanded={open} onClick={onPress} className={cn(box, 'focus-ring rounded-md')}>
          {words}
        </button>
      ) : (
        <div className={box}>{words}</div>
      )}
      {action}
      {/* The whole row is pressed, up to its end. The button above says it to a keyboard and a screen reader. */}
      <span aria-hidden onClick={onPress} className="flex h-5 shrink-0 items-center gap-2.5 self-start mt-2">
        {run ? <RunMark run={run} /> : <span className="size-3.5" />}
        {onPress ? <Chevron end open={!!open} size={13} className="text-faint group-hover/step:text-foreground" /> : <span className="w-[13px]" />}
      </span>
    </div>
  )
}
