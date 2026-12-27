import { useMemo, useState } from 'react'
import { GitFork } from 'lucide-react'
import { navigate } from '@/models/navigation'
import type { OverlayProps } from '@/models/registry'
import { startFrom, useLive, useSessionRow, useWhole } from '@/models/sessions'
import { Dialog, EmptyState, ListRow, Skeleton } from '@/ui'
import { forkPoints } from '../branching'

/** "Where should the fork start?": a new session from the end of one turn. */
export function Fork({ session, close }: OverlayProps<'fork-session'>) {
  const title = useSessionRow(session)?.title
  const rows = useLive(session, (s) => s.rows)
  // They are counted from the first.
  const whole = useWhole(session)
  const points = useMemo(() => forkPoints(rows), [rows])
  // One press does one thing: a fork takes a moment.
  const [forking, setForking] = useState<number>()

  async function fork(seq: number) {
    setForking(seq)
    const id = await startFrom(session, { kind: 'fork', after: seq })
    if (!id) return setForking(undefined)
    close()
    navigate('session', { session: id })
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Where should the fork start?"
      description={`Creates a new session in its own worktree, with the files and the conversation as they were at that point.${title ? ` From “${title}”.` : ''}`}
    >
      {whole === 'failed' ? (
        <EmptyState title="Couldn't load the messages" description="Close this and try again." />
      ) : whole === 'reading' ? (
        <div aria-busy className="flex flex-col gap-3 py-2">
          <p className="text-sm text-secondary">Loading…</p>
          <Skeleton width="80%" />
          <Skeleton width="65%" />
        </div>
      ) : points.length === 0 ? (
        <EmptyState title="Nothing to fork yet" description="Wait for the agent's first answer." />
      ) : (
        <div className="-mx-2 flex max-h-80 flex-col overflow-y-auto">
          {points.map((point) => (
            <ListRow
              key={point.seq}
              icon={GitFork}
              label={forking === point.seq ? 'Forking…' : point.label}
              disabled={forking !== undefined}
              onClick={() => void fork(point.seq)}
              trailing={<span className="max-w-60 truncate text-xs text-faint">{point.text}</span>}
            />
          ))}
        </div>
      )}
    </Dialog>
  )
}
