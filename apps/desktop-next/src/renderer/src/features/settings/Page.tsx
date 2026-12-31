import type { ReactNode } from 'react'
import { Skeleton, ViewBar } from '@/ui'

/** A line of a list on such a page: a mark, two lines of words, what is at its end. */
export const pageRow = 'transition-state -mx-2 flex min-h-12 items-center gap-3 rounded-control px-2 hover:bg-hover'

/** Lines in the shape of the ones to come. */
export const WaitingLines = ({ what, rows = 6 }: { what: string; rows?: number }) => (
  <div role="status" aria-label={`Loading ${what}`}>
    {Array.from({ length: rows }, (_, at) => (
      <div key={at} className="flex min-h-12 items-center gap-3">
        <Skeleton width={16} className="h-4" />
        <div className="flex flex-1 flex-col gap-2">
          <Skeleton width={['38%', '52%', '30%'][at % 3]} />
          <Skeleton width={['22%', '18%', '26%'][at % 3]} className="h-2" />
        </div>
        <Skeleton width={24} />
      </div>
    ))}
  </div>
)

/** A page of its own route (Inbox, Library, Models…): a bar with its name, then a centred column that scrolls. */
export function Page({ title, lead, actions, wide, fill, children }: { title: string; /** Before the name: the way back on a phone. */ lead?: ReactNode; actions?: ReactNode; wide?: boolean; fill?: boolean; children: ReactNode }) {
  return (
    <>
      <ViewBar border>
        {lead}
        <h1 className="min-w-0 flex-1 truncate text-sm font-medium text-foreground">{title}</h1>
        <div className="no-drag flex items-center gap-2">{actions}</div>
      </ViewBar>
      {fill ? (
        <div className="min-h-0 flex-1">{children}</div>
      ) : (
        <div className="scroll-y min-h-0 flex-1">
          <div className={`mx-auto px-8 pt-6 pb-16 ${wide ? 'max-w-240' : 'max-w-180'}`}>{children}</div>
        </div>
      )}
    </>
  )
}
