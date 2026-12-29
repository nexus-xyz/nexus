import { useEffect, useState } from 'react'
import { STEP } from '@shared/nexus-agent/words'
import { type Row, useLive, useSessionRow, useStopping } from '@/models/sessions'
import { now } from '@/services/core'
import { cn } from '@/lib/cn'
import { clock } from '@/lib/format'
import { askedOf, serviceOf, toolTarget, toolWords } from '@/lib/toolWords'
import { useTick } from '@/lib/useTick'
import { Spinner, StatusMark } from '@/ui'
import { asksToAct } from '../prompts'
import { CallLogo } from './CallLogo'
import { canLeave, ToBackground } from './ToBackground'

/** What the agent does right now: "Reading · 0:12  Esc to stop". */
export function NowLine({ session }: { session: string }) {
  // A request is only counted on the row. It waits for the person as much as a prompt does.
  const requests = (useSessionRow(session)?.details?.openRequests ?? 0) > 0
  const waits = useLive(session, (s) => requests || s.prompts.length > 0)
  const word = useLive(session, (s) => (requests || s.prompts.length > 0 ? 'Waiting for you' : (lost(s.status) ?? wordOf(s.rows))))
  const target = useLive(session, (s) => (requests || s.prompts.length > 0 || lost(s.status) ? '' : targetOf(s.rows)))
  const service = useLive(session, (s) => (requests || s.prompts.length > 0 || lost(s.status) ? undefined : serviceNow(s.rows)))
  const startedAt = useLive(session, (s) => s.turn?.startedAt)
  // Waiting on the person, Esc answers the card, not the run.
  const stops = useLive(session, (s) => s.prompts.length === 0 && !asksToAct(s.prompts))
  const stopping = useStopping((s) => startedAt !== undefined && s[session] === startedAt)
  const slow = useSlow(session)
  // The card of what Nexus reads says it already, with its own spinner.
  const said = useLive(session, ({ rows, status }) => !lost(status) && cardSays(rows.at(-1)))
  useTick(1000)
  if (said && !waits && !stopping) return <div className="h-7" />
  return (
    <div role="status" className="flex h-7 items-center gap-2">
      {waits ? <StatusMark mark="you" className="mr-0.5 -ml-5" /> : <Spinner size={12} className="-ml-5 shrink-0" />}
      {service && !stopping && <CallLogo service={service} />}
      <span className={cn('shrink-0', waits ? 'text-foreground' : 'shimmer')}>{stopping && !waits ? 'Stopping…' : word}</span>
      {target && !stopping && <span className="min-w-0 truncate font-mono text-xs text-muted-foreground">{target}</span>}
      {startedAt && <span className="shrink-0 text-xs text-faint tabular-nums">{clock(now() - Date.parse(startedAt))}</span>}
      {slow && !waits && !stopping && <ToBackground key={slow} session={session} call={slow} />}
      {stops && !stopping && <span className="ml-auto shrink-0 text-xs text-faint">Esc to stop</span>}
    </div>
  )
}

const cardSays = (row?: Row) => row?.kind === 'nexus' && row.card.type === 'seen' && row.card.now !== undefined

/** The state in a word, when it is more than that the agent works: what it works on says that better. */
const lost = (status: { label: string } | undefined) => (status?.label === 'Working' ? undefined : status?.label)

/** A command that runs longer than this offers to go to the background, in ms: a quick one would only flash a button. */
const SLOW = 5_000
/** The call of the command that has run for a while, when the agent need not wait for it. */
function useSlow(session: string): string | undefined {
  const call = useLive(session, (s) => {
    const last = s.rows.at(-1)
    return canLeave(session, last) ? last.id : undefined
  })
  const [slow, setSlow] = useState<string>()
  useEffect(() => {
    if (!call) return
    const timer = setTimeout(() => setSlow(call), SLOW)
    return () => clearTimeout(timer)
  }, [call])
  return call === slow ? call : undefined
}

function wordOf(rows: readonly Row[]): string {
  const last = rows.at(-1)
  if (last?.kind === 'tool' && last.state === 'running') {
    if (last.name === 'Setup') return 'Running the setup script'
    return toolWords(last.name, last.input).now
  }
  return last?.kind === 'text' && last.streaming ? 'Writing' : 'Thinking…'
}

function targetOf(rows: readonly Row[]): string {
  const last = rows.at(-1)
  // A step of Nexus stands right above this line, in its own words.
  if (last?.kind !== 'tool' || last.state !== 'running' || last.name === STEP) return ''
  if (last.name === 'Setup') return typeof last.input.command === 'string' ? last.input.command.split('\n')[0]! : ''
  return toolTarget(askedOf(last.name, last.input))
}

/** The service that the call which runs goes to, for its logo. */
function serviceNow(rows: readonly Row[]): string | undefined {
  const last = rows.at(-1)
  return last?.kind === 'tool' && last.state === 'running' ? serviceOf(last.name, last.input) : undefined
}
