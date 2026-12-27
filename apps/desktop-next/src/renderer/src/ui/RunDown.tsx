import { cn } from '@/lib/cn'

/** A bar that says how much time is left: `ms` from when it comes. It stands still while `held`. */
export function RunDown({ ms, held, className }: { ms: number; held?: boolean; className?: string }) {
  return <span aria-hidden className={cn('block h-0.5 origin-left bg-foreground', className)} style={{ animation: `run-down ${ms}ms linear forwards`, animationPlayState: held ? 'paused' : 'running' }} />
}
