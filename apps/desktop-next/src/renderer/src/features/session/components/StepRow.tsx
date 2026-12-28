import type { MouseEvent, ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Chevron, Spinner } from '@/ui'

/**
 * A line that opens: a step, a group of steps, a thought. Its chevron hangs left of the text, so that all words of a
 * turn start at one edge. The fill under the pointer goes as far out as the chevron.
 */
export function StepRow({ open, running, onPress, children }: { open: boolean; running?: boolean; onPress(event: MouseEvent): void; children: ReactNode }) {
  return (
    <button type="button" aria-expanded={open} onClick={onPress} className="group/step transition-state -mx-6 flex min-h-7 w-[calc(100%+32px)] items-center gap-2 rounded-sm py-0.5 pr-2 pl-6 text-left text-muted-foreground hover:bg-hover active:bg-pressed">
      <span className="-ml-5 flex size-3 shrink-0 items-center justify-center">
        {running ? <Spinner size={12} /> : <Chevron open={open} size={12} className={cn('group-hover/step:text-foreground', open ? 'text-icon' : 'text-faint')} />}
      </span>
      {children}
    </button>
  )
}
