import { cn } from '@/lib/cn'

/** The line where a drop lands, or the fill of what takes it. Its parent is `relative`. */
export function DropMark({ where }: { where?: 'before' | 'after' | 'into' }) {
  if (!where) return null
  return <span aria-hidden className={cn('pointer-events-none absolute inset-x-1', where === 'into' ? 'inset-y-0 rounded-sm bg-pressed' : 'h-0.5 rounded-full bg-info', where === 'before' && '-top-px', where === 'after' && '-bottom-px')} />
}
