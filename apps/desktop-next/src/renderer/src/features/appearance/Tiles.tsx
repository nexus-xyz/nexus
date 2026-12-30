import { type CSSProperties, type ReactNode, useRef } from 'react'
import type { ReplyStreaming } from '@shared/view-models'
import { cn } from '@/lib/cn'

// A look is chosen by what it looks like: small windows of Nexus, each as its choice draws it, with the name under it.
// The colours are the app's own tokens, read under the picture's own light or dark.

export type Scheme = 'light' | 'dark'

export interface Tile<V extends string> {
  value: V
  label: string
  picture: ReactNode
}

/** One of a few, each shown. Arrow keys move the choice. `low`: pictures of half the height, for what matters less. */
export function Tiles<V extends string>({ label, value, options, low, onPick }: { label: string; value: V | undefined; options: readonly Tile<V>[]; low?: boolean; onPick(value: V): void }) {
  const box = useRef<HTMLDivElement>(null)
  const step = (by: number) => {
    const next = options[(options.findIndex((one) => one.value === value) + by + options.length) % options.length]!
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
            // With none picked (a choice of the person's own), the first takes the Tab key.
            tabIndex={picked || (at === 0 && !options.some((o) => o.value === value)) ? 0 : -1}
            onClick={() => onPick(one.value)}
            className="transition-state group/tile flex min-w-0 flex-col rounded-md text-center outline-none"
          >
            <span className={cn('transition-state block rounded-md p-[3px] ring-inset group-focus-visible/tile:outline-2 group-focus-visible/tile:outline-offset-1 group-focus-visible/tile:outline-focus', picked ? 'ring-2 ring-strong' : 'ring-0')}>
              <span className={cn('relative flex overflow-hidden rounded-control ring-1 ring-ring-control group-hover/tile:ring-ring-control-hover', low ? 'h-16' : 'h-27')}>{one.picture}</span>
            </span>
            <span className={cn('block pt-1.5 text-sm text-balance', picked ? 'font-medium text-foreground' : 'text-muted-foreground group-hover/tile:text-foreground')}>{one.label}</span>
          </button>
        )
      })}
    </div>
  )
}

const line = 'block h-1 shrink-0 rounded-full bg-pressed'

/** A window of Nexus, small. `through`: how much of a desktop shows behind it, 0 to 1. */
export function MiniWindow({ scheme, through }: { scheme?: Scheme; through?: number }) {
  const glass = through !== undefined
  return (
    <span className="relative isolate flex min-w-0 flex-1 bg-ground p-1.5 pl-0" style={scheme && ({ colorScheme: scheme } as CSSProperties)}>
      {glass && <span aria-hidden className="absolute -top-4 -right-2 -z-1 size-21 rounded-full bg-info blur-xl" style={{ opacity: through * 0.7 }} />}
      {glass && <span aria-hidden className="absolute -bottom-6 -left-4 -z-1 size-18 rounded-full bg-waiting blur-xl" style={{ opacity: through * 0.6 }} />}
      <span className="flex w-3.5 shrink-0 flex-col items-center gap-1.5 pt-2">
        <span className="block size-1.5 shrink-0 rounded-full bg-icon" />
        <span className="block size-1.5 shrink-0 rounded-full bg-track" />
        <span className="block size-1.5 shrink-0 rounded-full bg-track" />
      </span>
      <span aria-hidden className="absolute inset-y-1.5 right-1.5 left-3.5 -z-1 rounded-xs bg-background ring-1 ring-ring-panel" style={glass ? { opacity: 1 - through * 0.4 } : undefined} />
      <span className="flex w-1/4 max-w-12 shrink-0 flex-col gap-1.5 border-r border-border p-1.5 pt-2">
        <span className="block h-1 w-4/5 shrink-0 rounded-full bg-icon" />
        <span className={cn(line, 'w-full')} />
        <span className={cn(line, 'w-full')} />
        <span className={cn(line, 'w-3/5')} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-1.5 p-2">
        <span className="block h-3 w-2/5 shrink-0 self-end rounded-xs bg-bubble" />
        <span className={cn(line, 'w-full')} />
        <span className={cn(line, 'w-4/5')} />
        <span className="mt-auto block h-4 w-full shrink-0 rounded-xs bg-surface ring-1 ring-ring-composer" />
      </span>
    </span>
  )
}

const COLUMN = { standard: '44%', wide: '68%', fit: '88%', custom: '56%' }
/** The conversation's column in its window. */
export const WidthPicture = ({ width }: { width: keyof typeof COLUMN }) => (
  <span className="flex min-w-0 flex-1 items-center justify-center gap-1 bg-background">
    {width === 'custom' && <Edge />}
    <span className="flex flex-col gap-1.5" style={{ width: COLUMN[width] }}>
      <span className={cn(line, 'w-full')} />
      <span className={cn(line, 'w-full')} />
      <span className={cn(line, 'w-3/5')} />
      <span className="mt-0.5 block h-2.5 w-full rounded-xs bg-surface ring-1 ring-ring-composer" />
    </span>
    {width === 'custom' && <Edge />}
  </span>
)
/** What a hand would drag. */
const Edge = () => <span className="block h-7 w-0.5 rounded-full bg-icon" />

/** A reply half on its way: what of it shows. */
export function ReplyPicture({ mode }: { mode: ReplyStreaming }) {
  return (
    <span className="flex min-w-0 flex-1 flex-col justify-center gap-1.5 bg-background px-5">
      {mode === 'whole' ? (
        <span className="flex gap-1 self-center">
          {[0, 1, 2].map((dot) => (
            <span key={dot} className="block size-1.5 rounded-full bg-icon" />
          ))}
        </span>
      ) : (
        <>
          <span className="block h-1 w-full rounded-full bg-icon" />
          <span className="block h-1 w-3/4 rounded-full bg-icon" />
          <span className="mt-1.5 flex items-center gap-1">
            {mode === 'word' ? (
              <>
                <span className="block h-1 w-2/5 rounded-full bg-icon" />
                <span className="block h-3 w-0.5 rounded-full bg-strong" />
              </>
            ) : (
              <span className={cn(line, 'w-full')} />
            )}
          </span>
          {mode === 'paragraph' && <span className={cn(line, 'w-1/2')} />}
        </>
      )}
    </span>
  )
}
