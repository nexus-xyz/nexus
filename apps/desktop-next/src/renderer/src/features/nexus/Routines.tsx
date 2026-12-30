import { useQuery } from '@tanstack/react-query'
import { ArrowLeft, CalendarClock } from 'lucide-react'
import { showHidden } from '@shared/links'
import type { Routine, RoutineRun } from '@shared/nexus-agent/routines'
import { DangerRow, Loaded, Row, Section } from '@/features/settings'
import { whenOf } from '@/features/schedules'
import { useTick } from '@/lib/useTick'
import { navigate } from '@/models/navigation'
import { useScopeEpoch } from '@/models/scope'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { IconButton, ListRow, ViewBar } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { cn } from '@/lib/cn'
import { useRoutines } from './useRoutines'
import { asksOf, runsAt, saidOf, startsNow, stateOf } from './routineWords'

/** What Nexus does for the person at set times. Nothing while there is none: one is made by asking for it. */
export function RoutineRows({ routines }: { routines: readonly Routine[] }) {
  useTick(60_000)
  return (
    <div className="flex flex-col">
      {routines.map((one) => {
        const { text, bad } = stateOf(one, now())
        return <ListRow key={one.id} icon={CalendarClock} label={showHidden(one.title)} onClick={() => navigate('nexus', { routine: one.id })} trailing={<span className={cn('shrink-0 text-xs tabular-nums', bad ? 'text-destructive' : 'text-faint')}>{text}</span>} />
      })}
    </div>
  )
}

/** One of them: when it runs, what Nexus was asked, and what each run said. */
export function RoutinePage({ id }: { id: string }) {
  const epoch = useScopeEpoch()
  const query = useQuery({
    queryKey: ['nexus', 'routines', 'one', id, epoch],
    queryFn: () => call('nexus.routine', { id }),
    retry: false,
    refetchInterval: ({ state: { data } }) => (data && startsNow(data.routine, data.runs, now()) ? 5_000 : 60_000),
  })
  const back = () => navigate('nexus', {})
  const title = query.data?.routine.title
  return (
    <>
      <ViewBar border>
        <IconButton size="sm" icon={ArrowLeft} label="Back to Nexus" onClick={back} />
        <h1 className="min-w-0 truncate text-row font-semibold text-foreground">{title ? showHidden(title) : 'Schedule'}</h1>
      </ViewBar>
      <div className="scroll-y min-h-0 flex-1">
        <div className="mx-auto flex w-full max-w-lane flex-col gap-8 px-6 pt-8 pb-16">
          <Loaded query={query} what="this schedule" rows={4}>
            {(data) => (data ? <Detail routine={data.routine} runs={data.runs} back={back} /> : <Section><Row label="This schedule no longer exists." /></Section>)}
          </Loaded>
        </div>
      </div>
    </>
  )
}

function Detail({ routine, runs, back }: { routine: Routine; runs: readonly RoutineRun[]; back(): void }) {
  const { refresh } = useRoutines()
  const { text, bad } = stateOf({ ...routine, last: undefined }, now())
  return (
    <>
      <Section>
        <Row label="Frequency">
          <span className="text-right text-sm text-secondary">{runsAt(routine.times)}</span>
        </Row>
        {text && (
          <Row label={routine.paused ? 'Status' : 'Next run'}>
            <span className={cn('text-sm', bad ? 'text-destructive' : 'text-secondary')}>{text}</span>
          </Row>
        )}
        <Row label="Message" hint={<span className="selectable break-words whitespace-pre-wrap">{showHidden(routine.prompt)}</span>} />
      </Section>
      <Section title="Runs">
        {startsNow(routine, runs, now()) && <Row label="The first run is in progress" />}
        {runs.map((run) => (
          <Run key={run.at} run={run} />
        ))}
        {runs.length === 0 && !startsNow(routine, runs, now()) && <Row label="No runs yet" />}
      </Section>
      <Section>
        <DangerRow label="Delete schedule" hint="Its runs are deleted too." action="Delete" confirm={{ title: `Delete “${routine.title}”?`, body: "It won't run again, and what its runs said is deleted.", run: () => call('nexus.deleteRoutine', { id: routine.id }).then(() => (back(), void refresh())) }} />
      </Section>
    </>
  )
}

function Run({ run }: { run: RoutineRun }) {
  const said = saidOf(run)
  const asks = asksOf(run)
  return (
    <article className="flex flex-col gap-1.5 py-3">
      <header className="flex flex-wrap items-baseline gap-x-3 text-xs text-muted-foreground">
        <time dateTime={run.at} className="tabular-nums">{whenOf(run.at)}</time>
        {asks && <span className="text-warning">{asks}</span>}
      </header>
      {said ? <p className={cn('selectable text-sm break-words', run.outcome === 'failed' ? 'text-destructive' : 'text-muted-foreground')}>{showHidden(said)}</p> : <Markdown text={run.text!} />}
    </article>
  )
}
