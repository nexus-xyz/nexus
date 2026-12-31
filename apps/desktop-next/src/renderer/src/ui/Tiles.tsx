import { type ReactNode, useRef } from 'react'
import { cn } from '@/lib/cn'

// A choice by what it looks like: a picture for each, with its name under it.

export interface Tile<V extends string> {
  value: V
  label: string
  /** Under its name. */
  hint?: string
  /** It cannot be picked. */
  locked?: boolean
  picture: ReactNode
}

/** One of a few, each shown. Arrow keys move the choice. `low`: pictures of half the height, for what matters less. */
export function Tiles<V extends string>({ label, value, options, low, onPick }: { label: string; value: V | undefined; options: readonly Tile<V>[]; low?: boolean; onPick(value: V): void }) {
  const box = useRef<HTMLDivElement>(null)
  const step = (by: number) => {
    const open = options.filter((one) => !one.locked)
    const next = open[(open.findIndex((one) => one.value === value) + by + open.length) % open.length]!
    onPick(next.value)
    box.current?.querySelector<HTMLElement>(`[data-value="${next.value}"]`)?.focus()
  }
  return (
    <div
      ref={box}
      role="radiogroup"
      aria-label={label}
      className={cn('-mx-[3px] grid gap-2', options.length === 4 ? 'grid-cols-4 max-sm:grid-cols-2' : 'grid-cols-3')}
      onKeyDown={(e) => {
        const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]
        if (!by) return
        e.preventDefault()
        step(by)
      }}
    >
      {options.map((one, at) => {
        const picked = one.value === value
        return (
          <button
            key={one.value}
            type="button"
            role="radio"
            aria-checked={picked}
            data-value={one.value}
            disabled={one.locked}
            // With none picked (a choice of the person's own), the first takes the Tab key.
            tabIndex={picked || (at === 0 && !options.some((o) => o.value === value)) ? 0 : -1}
            onClick={() => onPick(one.value)}
            className="transition-state group/tile flex min-w-0 flex-col rounded-md text-center outline-none disabled:opacity-50"
          >
            <span className={cn('transition-state block rounded-md p-[3px] ring-inset group-focus-visible/tile:outline-2 group-focus-visible/tile:outline-offset-1 group-focus-visible/tile:outline-focus', picked ? 'ring-2 ring-strong' : 'ring-0')}>
              <span className={cn('relative flex overflow-hidden rounded-control ring-1 ring-ring-control group-hover/tile:ring-ring-control-hover', low ? 'h-16' : 'h-27')}>{one.picture}</span>
            </span>
            <span className={cn('block pt-1.5 text-sm text-balance', picked ? 'font-medium text-foreground' : 'text-muted-foreground group-hover/tile:text-foreground')}>{one.label}</span>
            {one.hint && <span className="block text-hint text-balance text-muted-foreground tabular-nums">{one.hint}</span>}
          </button>
        )
      })}
    </div>
  )
}
