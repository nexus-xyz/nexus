import { type MouseEvent, type ReactNode, useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/cn'
import { Chevron, comeFrom, Spinner } from '@/ui'
import { fadeOut, ghostOf } from '@/ui/motion'

/** The lines that this commit took out of the page, by row. A fold that takes the place of one shows it out. */
const left = new Map<string, HTMLElement>()

/**
 * A line that opens: a step, a group of steps, a thought. Its chevron hangs left of the text, so that all words of a
 * turn start at one edge. The fill under the pointer goes as far out as the chevron. `row`: the step it is, and for a
 * fold the first of its steps: one that takes that step's place changes into it.
 */
export function StepRow({ row, fold, open, running, onPress, children }: { row?: string; fold?: boolean; open: boolean; running?: boolean; onPress(event: MouseEvent): void; children: ReactNode }) {
  const line = useRef<HTMLButtonElement>(null)
  const [ran] = useState(running)
  useLayoutEffect(() => {
    const own = line.current
    if (!own || !row) return
    const was = fold ? left.get(row) : undefined
    if (was && !document.hidden) {
      const ghost = ghostOf(was)
      Object.assign(ghost.style, { position: 'absolute', inset: '0', margin: '0', width: '100%' })
      own.append(ghost)
      fadeOut(ghost, 'swap-out', { translate: '0 -4px' })
      for (const part of own.children) if (part !== ghost) comeFrom(part as HTMLElement, 0, 4)
    }
    if (fold) return
    return () => {
      // Out of the page in this commit, and what takes its place comes in the same one.
      left.set(row, own)
      queueMicrotask(() => left.delete(row))
    }
  }, [row, fold])
  return (
    <button ref={line} type="button" aria-expanded={open} onClick={onPress} className="group/step transition-state relative -mx-6 flex min-h-7 w-[calc(100%+32px)] items-center gap-2 rounded-sm py-0.5 pr-2 pl-6 text-left text-muted-foreground hover:bg-hover active:bg-pressed">
      <span className="-ml-5 flex size-3 shrink-0 items-center justify-center">
        {running ? <Spinner size={12} /> : <Chevron open={open} size={12} className={cn('group-hover/step:text-foreground', ran && 'animate-fade', open ? 'text-icon' : 'text-faint')} />}
      </span>
      {children}
    </button>
  )
}
