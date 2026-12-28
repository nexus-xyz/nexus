import { Skeleton } from '@/ui'

/** Messages that are still on their way. */
export function Rows() {
  return (
    <div aria-busy aria-label="Loading messages" className="mx-auto flex w-full max-w-lane flex-1 flex-col gap-5 px-6 pt-6">
      {[60, 82, 45, 70].map((width) => (
        <div key={width} className="flex gap-3">
          <Skeleton width={28} className="h-7 rounded-full" />
          <div className="flex flex-1 flex-col gap-2 pt-1">
            <Skeleton width={120} />
            <Skeleton width={`${width}%`} />
          </div>
        </div>
      ))}
    </div>
  )
}
