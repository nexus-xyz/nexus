import { LoaderCircle, X } from 'lucide-react'
import type { ThreadStatus } from '@/lib/types'

/** The 16 px status slot of a session row (comp/status_marks.rs). Idle shows a quiet ring. */
export function StatusMark({ status }: { status: ThreadStatus | undefined }) {
  return (
    <span className="relative inline-flex size-4 shrink-0 items-center justify-center" aria-hidden>
      {status === 'running' || status === 'starting' ? (
        <LoaderCircle size={13} className="spin text-working" strokeWidth={2.2} />
      ) : status === 'approval' ? (
        <>
          <span className="ring-breathe absolute size-3.5 rounded-full border border-waiting" />
          <span className="size-2 rounded-full bg-waiting" />
        </>
      ) : status === 'error' ? (
        <X size={12} className="text-failed" strokeWidth={2.4} />
      ) : (
        <span className="size-[7px] rounded-full border-[1.5px] border-faint" />
      )}
    </span>
  )
}
