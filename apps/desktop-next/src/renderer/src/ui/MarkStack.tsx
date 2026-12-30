import { type ReactNode, useState } from 'react'
import { cn } from '@/lib/cn'

const [SIZE, STEP] = [20, 14]

/** Small round marks that lie over each other, such as the logos of what was used. One more slides the words after them on. */
export function MarkStack({ marks, className }: { marks: readonly { id: string; mark: ReactNode }[]; className?: string }) {
  // Those that it came with are there at once: a list that scrolls brings many.
  const [had] = useState(() => new Set(marks.map(({ id }) => id)))
  if (!marks.length) return null
  return (
    <span aria-hidden className={cn('mark-stack relative h-5 shrink-0', className)} style={{ width: SIZE + STEP * (marks.length - 1) }}>
      {marks.map(({ id, mark }, at) => (
        <span key={id} data-joins={had.has(id) ? undefined : ''} className="absolute top-0 flex size-5 items-center justify-center rounded-full bg-background ring-1 ring-ring-panel" style={{ left: at * STEP }}>
          {mark}
        </span>
      ))}
    </span>
  )
}
