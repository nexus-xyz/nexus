import { useEffect, useLayoutEffect, useState } from 'react'
import { STEP } from '@shared/nexus-agent/words'
import { lost, useAhead, useIsAhead } from '../thinks'
import { type Row, useLive, useSessionRow, useStopping } from '@/models/sessions'
import { now } from '@/services/core'
import { cn } from '@/lib/cn'
import { clock } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { DotStrip, StatusMark } from '@/ui'
import { asksToAct } from '../prompts'
import { startedOf } from '../subsessions'
import { callNow, LiveCall, liveCall } from './LiveCall'
import { LiveMark } from './LiveMark'
import { Ahead } from './StepsCard'
import { canLeave, ToBackground } from './ToBackground'

/**
 * What the agent does right now: "Reading · 0:12  Esc to stop". `showsLast`: the step that runs is on the screen above.
 * `saysWaits`: its card says when it waits for the person. `carded`: the card above says too when the agent thinks.
 */
export function NowLine({ session, showsLast, saysWaits, carded, holds, began }: { session: string; showsLast: boolean; saysWaits: boolean; carded?: 'open' | 'shut'; /** Hears that a card stands here, which the first step takes over. */ holds(on: boolean): void; /** The card of the start stood here. */ began: boolean }) {
  // A request is only counted on the row. It waits for the person as much as a prompt does.
  const requests = (useSessionRow(session)?.details?.openRequests ?? 0) > 0
  const waits = useLive(session, (s) => requests || s.prompts.length > 0)
  const call = useLive(session, (s) => {
    const state = lost(s.status)
    return state ? liveCall(state) : callOf(s.rows)
  })
  const startedAt = useLive(session, (s) => s.turn?.startedAt)
  // Waiting on the person, Esc answers the card, not the run.
  const stops = useLive(session, (s) => s.prompts.length === 0 && !asksToAct(s.prompts))
  const stopping = useStopping((s) => startedAt !== undefined && s[session] === startedAt)
  const slow = useSlow(session)
  // The card of what Nexus reads says it already, with its own spinner.
  const said = useLive(session, ({ rows, status }) => !lost(status) && cardSays(rows.at(-1)))
  // Keep the expandable step. Announce the call without drawing it twice.
  const repeated = useLive(session, ({ rows, status }) => {
    const last = rows.at(-1)
    return showsLast && !lost(status) && (last?.kind === 'thinking' || (last?.kind === 'tool' && last.state === 'running' && last.name !== 'AskUserQuestion' && !startedOf(last)))
  })
  // Words that come say themselves that it writes.
  const writes = useLive(session, ({ rows, status }) => {
    const last = rows.at(-1)
    return !lost(status) && last?.kind === 'text' && !!last.streaming
  })
  const asks = useLive(session, ({ rows }) => {
    const last = rows.at(-1)
    return saysWaits && last?.kind === 'tool' && last.state === 'waiting'
  })
  const thinks = useIsAhead(session)
  const card = useAhead(session, !carded)
  useLayoutEffect(() => {
    holds(card)
    return () => holds(false)
  }, [card, holds])
  // Then only the clock shows here.
  const quiet = !stopping && (waits ? asks : repeated || writes || (thinks && carded !== 'shut'))
  // Before the model starts (the setup script): the mark breathes, and a strip of dots runs under the words.
  const starts = useLive(session, ({ rows, status }) => !lost(status) && settingUp(rows.at(-1)))
  useTick(1000)
  if (said && !waits && !stopping) return <div className="h-7" />
  const line = (
    <div className="flex min-h-7 items-center gap-x-2 @max-[400px]:flex-wrap">
      {/* The mark starts the line in the transcript's column, where the rows above start. */}
      {quiet ? null : waits ? <StatusMark mark="you" className="mr-0.5" /> : <LiveMark session={session} starts={starts && !stopping} />}
      <div role="status" className={quiet ? 'sr-only' : 'flex min-w-0 animate-fade @max-[400px]:flex-1'}>
        <LiveCall key={String(quiet)} call={waits ? liveCall('Waiting for you') : stopping ? liveCall('Stopping…') : call} atOnce={waits || stopping} still={waits} className={cn('gap-2', waits && 'text-foreground')} />
      </div>
      {slow && !showsLast && !waits && !stopping && (
        <div className="shrink-0 empty:hidden @max-[400px]:order-last @max-[400px]:w-full">
          <ToBackground key={slow} session={session} call={slow} />
        </div>
      )}
      {/* At the other end: the words change with each call, and would push it around. */}
      <span className="ml-auto flex shrink-0 gap-2 text-xs text-faint">
        {startedAt && <span className="tabular-nums">{clock(now() - Date.parse(startedAt))}</span>}
        {stops && !stopping && <span className="@max-[400px]:hidden">Esc to stop</span>}
      </span>
    </div>
  )
  if (card)
    return (
      <div className="flex flex-col gap-1.5">
        <Ahead session={session} still={began} />
        {line}
      </div>
    )
  if (!starts || quiet || waits || stopping) return line
  return (
    <div>
      {line}
      {/* Under the words, as wide as a short line: the strip starts where they do, past the 18 px mark and the 8 px gap. */}
      <DotStrip className="-mt-0.5 ml-6.5" />
    </div>
  )
}

const settingUp = (row?: Row) => row?.kind === 'tool' && row.state === 'running' && row.name === 'Setup'

const cardSays = (row?: Row) => row?.kind === 'nexus' && row.card.type === 'seen' && row.card.now !== undefined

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

function callOf(rows: readonly Row[]): string {
  const last = rows.at(-1)
  if (last?.kind !== 'tool' || last.state !== 'running') return liveCall(last?.kind === 'text' && last.streaming ? 'Writing' : 'Thinking…')
  if (last.name === 'Setup') return liveCall('Running the setup script', typeof last.input.command === 'string' ? last.input.command.split('\n')[0]! : '')
  // A step of Nexus stands right above this line, in its own words.
  return last.name === STEP ? liveCall('Working') : callNow(last)
}
