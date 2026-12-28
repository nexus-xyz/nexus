import { useQuery } from '@tanstack/react-query'
import { Smartphone } from 'lucide-react'
import { useEffect } from 'react'
import { knownSession, useSessionRow } from '@/models/sessions/lists'
import { call, platform } from '@/services/platform'
import { Icon } from '@/ui'
import { controlledLine } from './questions'

// "Controlled from iPhone · 2 min ago" in an open session's bar, for ten minutes after a device's command ran in it on
// this computer, as the GPUI app has it beside the title (apps/desktop/src/workspace/controlled_from.rs). It asks when
// the session changes, at most once a second, and again every 20 s while the line shows so its time moves.

const ASK_EVERY_MS = 20_000
const ASK_GAP_MS = 1_000

export function ControlledFrom({ session }: { session: string }) {
  const updated = useSessionRow(session)?.updatedAt
  // A server's or the cloud's session answers its own phones: only this computer's engine is asked.
  const here = updated !== undefined && platform().has.localEngine && knownSession(session)?.server === 'local'
  const { data, dataUpdatedAt, refetch } = useQuery({
    queryKey: ['remote', 'controlled-from', session],
    queryFn: () => call('remote.controlledFrom', { session }),
    enabled: here,
    staleTime: ASK_GAP_MS,
    refetchInterval: (query) => (controlledLine(query.state.data) ? ASK_EVERY_MS : false),
  })
  useEffect(() => {
    if (!here || Date.now() - dataUpdatedAt < ASK_GAP_MS) return
    void refetch()
    // Only a change of the session asks: `dataUpdatedAt` moves with each answer.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [updated, here])
  const line = here ? controlledLine(data) : null
  if (!line) return null
  return (
    <span className="flex max-w-64 min-w-0 items-center gap-1 self-center text-xs text-faint">
      <Icon icon={Smartphone} size={12} />
      <span className="truncate">{line}</span>
    </span>
  )
}
