import { Skeleton } from '@/ui'

/** Where the rows will be: a project, and the sessions under it. */
export function Loading() {
  return (
    <div aria-busy className="flex flex-col px-2 pt-2">
      {[38, 70, 58, 0, 30, 64, 76, 50].map((width, at) =>
        width === 0 ? (
          <span key={at} className="h-2" />
        ) : (
          <span key={at} className="flex h-line items-center gap-2">
            <span className="size-4 shrink-0">{(at === 0 || at === 4) && <Skeleton className="mt-0.5 h-3!" />}</span>
            <Skeleton width={`${width}%`} />
          </span>
        ),
      )}
    </div>
  )
}
