import { paidThroughNexus } from '@/lib/payers'
import { CircleStop, Play } from 'lucide-react'
import type { ReactNode } from 'react'
import { hasEnded, stopTurn, useLive, useLost, useServerOf, useSessionRow } from '@/models/sessions'
import { CONTINUE, limitBar } from '@shared/view-models'
import { Button, Pill } from '@/ui'
import { sendFirstThenLost } from '../lost'
import { resumeTurn, useCut } from '../resume'
import { stillRunning, stoppedShort } from '../conversation'
import { BY_YOU } from '../subsessions'

/** After a stop: Continue, the way back into the turn, and what still runs with Stop all (GPUI: interrupt_bars.rs). */
export function ContinueBar({ session }: { session: string }) {
  const stopped = useLive(session, (s) => !s.kept && s.turn === undefined && stoppedShort(s.rows))
  const row = useSessionRow(session)
  const over = hasEnded(useServerOf(session), row?.state)
  // Messages that wait are the next step: the queue says so, and Resume goes on.
  const queued = useLive(session, (s) => s.queue.length > 0)
  const cut = useCut(session)
  const waiting = useLost(session).length > 0 || queued
  if (!stopped || !row || over) return null
  const pays = row.details?.provider
  const running = stillRunning(row.background?.work ?? [])
  return (
    <>
      {/* The cut turn goes on first, and what waits follows it. */}
      {cut && (
        <Bar says={['Paused when Nexus closed', pays && (pays.startsWith('subscription') ? 'Your plan' : paidThroughNexus(row.agent))].filter(Boolean).join(' · ')}>
          <Button size="sm" icon={Play} onClick={() => resumeTurn(session)}>
            Resume
          </Button>
        </Bar>
      )}
      {/* The plan's own stop says what to do. */}
      {!cut && !limitBar(row) && !waiting && (
        <Bar says={row.details?.halted === 'person' ? BY_YOU : 'The agent stopped before it finished this turn.'}>
          <Button size="sm" icon={Play} onClick={() => sendFirstThenLost(session, CONTINUE)}>
            Continue
          </Button>
        </Bar>
      )}
      {running && (
        <Bar says={running}>
          {/* An interrupt at rest ends the agent, and all it runs. */}
          <Button size="sm" icon={CircleStop} onClick={() => stopTurn(session)}>
            Stop all
          </Button>
        </Bar>
      )}
    </>
  )
}

function Bar({ says, children }: { says: string; children: ReactNode }) {
  return (
    <Pill role="status">
      <span className="min-w-0 flex-1">{says}</span>
      {children}
    </Pill>
  )
}
