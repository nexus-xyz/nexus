import { Cloud } from 'lucide-react'
import { now } from '@/services/core'
import { BeginLine } from '@/ui/BeginLine'
import { Button, Details } from '@/ui'
import { scrub } from '@/lib/errorWords'
import { agentName } from '@/lib/format'
import { failed } from '@/models/notices'
import { leavingNow, useCloudStarts, useLeaving, useSessionRow } from '@/models/sessions'
import { Done, Elapsed } from './Elapsed'
import { notStarted } from './failed'
import type * as Leave from './leave'
import { useMachine, useMachines, useUsual } from './machines'
import { type Line, lineOf } from './words'

/** The server has the session and did not tell of its machine yet. */
const COMING: Line = { tone: 'coming', text: 'Starting a cloud machine' }

/** Under the first message of a cloud session whose agent never ran: how far its machine is, or why it did not start. */
export function StartOf({ session }: { session: string }) {
  useMachines()
  const machine = useMachine(session)
  const usual = useUsual()
  const row = useSessionRow(session)
  const leaving = leavingNow(useLeaving((all) => all[session]))
  const kept = useCloudStarts((all) => !!all[session])
  if (leaving) return <Leaves session={session} {...leaving} />
  const broke = row?.state === 'failed'
  // The machine sleeps after a failure, and no message wakes it for this session.
  const line = broke ? notStarted(machine) : row?.state === 'starting' ? ((machine && lineOf(machine, now(), usual)) ?? COMING) : { ...COMING, text: `Starting ${row?.agent ? agentName(row.agent) : 'the agent'}` }
  return (
    <BeginLine
      tone={line.tone === 'coming' ? 'coming' : 'failed'}
      icon={Cloud}
      text={line.text}
      detail={line.detail}
      after={line.since !== undefined && <Elapsed since={line.since} />}
      below={
        <>
          {/* Each session began with a message. */}
          {!kept && <p className="text-sm text-muted-foreground">{broke ? 'Its message is on the device it was sent from' : 'Its message shows here once the agent has started'}</p>}
          {line.raw && <Details text={scrub(line.raw)} />}
          <Done of={line} />
        </>
      }
    >
      <StartButtons session={session} failed={broke} again={kept && machine?.retry !== false} kept={kept} />
    </BeginLine>
  )
}

const leave = (go: (made: typeof Leave) => unknown) => void import('./leave').then(go, failed("Couldn't open this part of the app"))

/** What a person can do about a session that has not begun. `kept`: this device has the words. */
function StartButtons({ session, failed, again, kept }: { session: string; failed: boolean; again: boolean; kept: boolean }) {
  if (!failed)
    return (
      <Button size="sm" variant="ghost" title="Deletes the cloud machine. Your message goes back to New session." onClick={() => leave((m) => m.stopStart(session))}>
        Stop
      </Button>
    )
  // The closed session already offers New session and keeps the project and any draft.
  if (!kept) return null
  return (
    <>
      <Button size="sm" variant={again ? 'ghost' : 'secondary'} title="Your message goes back to New session." onClick={() => leave((m) => m.editStart(session))}>
        Edit message
      </Button>
      {again && (
        <Button size="sm" title="Sends your messages to a new session, on a new cloud machine." onClick={() => leave((m) => m.startAgain(session))}>
          Start again
        </Button>
      )}
    </>
  )
}

/** While its machine is being deleted, and when that is not certain. */
function Leaves({ session, to, problem }: { session: string; to: 'stop' | 'again'; problem?: { words: string } }) {
  if (!problem) return <BeginLine tone="coming" icon={Cloud} text={to === 'stop' ? 'Stopping the start' : 'Starting again'} detail={`Deleting the ${to === 'stop' ? '' : 'old '}machine first`} />
  return (
    <BeginLine tone="failed" text={problem.words}>
      <Button size="sm" onClick={() => leave((m) => (to === 'stop' ? m.stopStart(session) : m.startAgain(session)))}>
        Try again
      </Button>
    </BeginLine>
  )
}
