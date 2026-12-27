import { cn } from '@/lib/cn'

/** The dot of a tool, which says why it is there: amber waits for the person, blue runs or is news. */
export function Dot({ waiting, busy, className }: { waiting?: boolean; busy?: boolean; className?: string }) {
  const says = waiting ? 'Needs input' : busy ? 'Running' : 'New activity'
  return <span role="status" aria-label={says} title={says} className={cn('size-[5px] shrink-0 rounded-full', waiting ? 'bg-warning' : 'bg-info', busy && !waiting && 'animate-breathe', className)} />
}
