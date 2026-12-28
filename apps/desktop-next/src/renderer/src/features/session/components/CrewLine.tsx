import { useMemo } from 'react'
import { CircleStop } from 'lucide-react'
import { stopTurn, useFamily, useLive, useLists, useSessionRow } from '@/models/sessions'
import { Button, Pill } from '@/ui'
import { stoppedShort } from '../conversation'
import { BY_YOU, crewOf, live, stateOf } from '../subsessions'
import { CrewPill } from './CrewPill'

/** Stops it, and every session it started that still works. */
export function stopCrew(ids: readonly string[]) {
  const sessions = [...useLists.getState().sessions.values()].map((one) => one.row)
  const seen = new Set<string>()
  const stop = (id: string) => {
    if (seen.has(id)) return
    seen.add(id)
    stopTurn(id)
    for (const row of sessions) if (row.parent === id && live(stateOf(row))) stop(row.id)
  }
  ids.forEach(stop)
}

/** Above the composer: why the tree stopped, what waits to go with the next message, and Stop for what still runs. */
export function CrewLine({ session }: { session: string }) {
  const row = useSessionRow(session)
  const family = useFamily(session, true)
  const crew = useMemo(() => row && crewOf(row, family), [row, family])
  // The line with Continue says that one itself.
  const continues = useLive(session, (s) => !s.kept && s.turn === undefined && s.queue.length === 0 && stoppedShort(s.rows))
  const notes = crew?.notes.filter((note) => !continues || note !== BY_YOU)
  if (!crew || !notes || (!notes.length && !crew.stop.length)) return null
  return (
    <>
      {notes.map((note) => (
        <Pill key={note} role="status" className="text-foreground">
          {note}
        </Pill>
      ))}
      {crew.stop.length > 0 && (
        <Pill role="status" className="gap-1 pl-1">
          <CrewPill session={session} />
          <Button size="sm" variant="ghost" icon={CircleStop} onClick={() => stopCrew(crew.stop)}>
            Stop
          </Button>
        </Pill>
      )}
    </>
  )
}
