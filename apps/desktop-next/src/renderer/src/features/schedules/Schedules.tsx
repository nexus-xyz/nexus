import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { CalendarClock, Pencil, Play, Plus } from 'lucide-react'
import type { NewScheduleWebhook, Schedule, ScheduleRun } from '@shared/nexus-kit/protocol/types'
import { confirm, DangerRow, Lead, Note, One, Row, Section, Status, Waiting } from '@/features/settings'
import { modeWords, NEVER_ASKS, payWords } from '@/lib/agentWords'
import { agentName, modelName } from '@/lib/format'
import { navigate, useNavigation } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { deleteSchedule, promptOf, retrySchedules, runSchedule, setWebhook, updateSchedule, useSchedules } from '@/models/schedules'
import { useLists, useSessionRow } from '@/models/sessions'
import { Button, Dialog, EmptyState, Skeleton, Switch } from '@/ui'
import { byProject, can, curlOf, overlapOf, runOf, stateOf, timesOf, whenOf } from './words'

const open = (schedule?: string) => navigate('settings', { section: 'schedules', row: schedule })

/** The scheduled sessions of this computer: a message that starts a new session at its times. */
export function Schedules() {
  const { on, list, loaded, unsure, failed: broken } = useSchedules()
  const picked = useNavigation((s) => (s.route.name === 'settings' ? (s.route.params as { row?: string }).row : undefined))
  const projects = useLists((s) => s.projects.some(({ server }) => server === 'local'))
  const one = list.find(({ id }) => id === picked)
  if (one) return <Details key={one.id} schedule={one} />
  if (on === false) return <EmptyState icon={CalendarClock} title="Schedules need a newer version" description="Update Nexus on this computer to use them." />
  if (broken) return <EmptyState title="Couldn't load the schedules" description={broken} action={<Button size="sm" onClick={retrySchedules}>Try again</Button>} />
  // Not known yet whose they are: none, or the one that is open here missing, says nothing.
  if (!loaded || (unsure && (picked || !list.length))) return <Waiting what="schedules" />
  const add = projects && (
    <Button size="sm" icon={Plus} variant="primary" onClick={() => navigate('new-schedule', {})}>
      New schedule
    </Button>
  )
  return (
    <>
      <div className="flex items-start justify-between gap-4">
        <Lead>Nexus starts a new session with your message, at the times you set.</Lead>
        {list.length > 0 && add}
      </div>
      <Note>Schedules run only while Nexus is running on this computer. Times follow this computer's clock.</Note>
      {list.length === 0 ? (
        <EmptyState icon={CalendarClock} title="No schedules yet" description={projects ? 'Try one that reviews new changes every weekday morning.' : 'Add a project on this computer first.'} action={add} />
      ) : (
        byProject(list).map(({ name, schedules }) => (
          <Section key={name} title={name}>
            {schedules.map((schedule) => (
              <Line key={schedule.id} schedule={schedule} />
            ))}
          </Section>
        ))
      )}
    </>
  )
}

const FullAccess = () => <span className="text-xs whitespace-nowrap text-warning">{modeWords(NEVER_ASKS)}</span>

function Line({ schedule }: { schedule: Schedule }) {
  const { text, tone } = stateOf(schedule)
  const last = schedule.runs[0]
  return (
    <Row
      label={schedule.title}
      open={() => open(schedule.id)}
      hint={
        <>
          {schedule.newer ? 'Made by a newer Nexus' : timesOf(schedule.when)}
          {last && last.status !== 'started' && <span className="block text-destructive">Last run: {runOf(last)}</span>}
        </>
      }
    >
      {schedule.mode === NEVER_ASKS && <FullAccess />}
      <Status tone={tone}>{text}</Status>
      {/* One that an agent added is turned on where all of it shows. */}
      {can(schedule).toggle && !(schedule.waitsForPerson && !schedule.enabled) && <Toggle schedule={schedule} />}
    </Row>
  )
}

function Toggle({ schedule }: { schedule: Schedule }) {
  const [busy, setBusy] = useState(false)
  const turn = async (enabled: boolean) => {
    setBusy(true)
    await updateSchedule(schedule.id, { enabled }).catch(failed(`Couldn't turn the schedule ${enabled ? 'on' : 'off'}`))
    setBusy(false)
  }
  return <Switch label={`${schedule.title}: on`} checked={schedule.enabled} disabled={busy} onCheckedChange={(on) => void turn(on)} />
}

const Value = ({ children }: { children: React.ReactNode }) => <span className="selectable text-right text-sm text-secondary">{children}</span>

/** One schedule: what it runs, when, what it may do, and what its runs did. */
function Details({ schedule }: { schedule: Schedule }) {
  const { change, toggle, remove } = can(schedule)
  const [starting, setStarting] = useState(false)
  const { text, tone } = stateOf(schedule)
  const run = async () => {
    setStarting(true)
    try {
      const row = await runSchedule(schedule.id)
      notify('Started a session', { tone: 'success', action: { label: 'Open', run: () => navigate('session', { session: row.id }) } })
    } catch (error) {
      failed("Couldn't start a run")(error)
    }
    setStarting(false)
  }
  const waits = schedule.waitsForPerson && !schedule.enabled
  return (
    <One
      from="Schedules"
      back={() => open()}
      title={schedule.title}
      hint={schedule.projectName ?? 'The project is closed'}
      action={
        change && (
          <>
            <Button size="sm" icon={Play} loading={starting} onClick={() => void run()}>
              Run now
            </Button>
            <Button size="sm" icon={Pencil} onClick={() => openOverlay('schedule', { schedule: schedule.id })}>
              Edit
            </Button>
          </>
        )
      }
    >
      {waits && <Note tone="warning">An agent added this schedule. It won't run until you turn it on.</Note>}
      {schedule.newer && <Note>A newer Nexus made this schedule. This version can only turn it off or delete it.</Note>}
      <Section>
        <Row label="Enabled" hint={<Status tone={tone}>{text}</Status>}>
          {toggle && <Toggle schedule={schedule} />}
        </Row>
      </Section>
      {!schedule.newer && <Facts schedule={schedule} />}
      <Runs runs={schedule.runs} />
      {change && <Webhook schedule={schedule} />}
      {remove && (
        <Section>
          <DangerRow
            label="Delete schedule"
            hint="Sessions it started aren't deleted."
            action="Delete"
            confirm={{
              title: `Delete “${schedule.title}”?`,
              body: "It won't run again. Sessions it started aren't deleted.",
              run: async () => {
                await deleteSchedule(schedule.id)
                open()
              },
            }}
          />
        </Section>
      )}
    </One>
  )
}

function Facts({ schedule }: { schedule: Schedule }) {
  const { id, agent, model, effort, mode, provider, worktree, repo, runsPerDay, catchUp, overlap, timeoutMinutes, createdBy } = schedule
  const never = mode === NEVER_ASKS
  // Its own key for each state of the schedule: an edit reads the message again.
  const prompt = useQuery({ queryKey: ['schedule', id, schedule], queryFn: () => promptOf(id), staleTime: Infinity })
  const facts: [string, React.ReactNode][] = [
    ['Runs', timesOf(schedule.when)],
    ['Agent', [agentName(agent), model ? modelName(model) : 'Default model', effort && `${effort} effort`].filter(Boolean).join(', ')],
    ['Permissions', never ? <span className="font-medium text-warning">{modeWords(mode)}</span> : modeWords(mode)],
    ['Billed to', payWords(provider, agent)],
    ['Folder', worktree ? `A new worktree for each run${repo ? `, from ${repo}` : ''}` : 'The project folder'],
    ['Maximum runs per day', String(runsPerDay)],
    ['Run late if missed', catchUp ? 'Yes' : 'No'],
    ['If a run is still in progress', overlapOf(overlap)],
    ['Stops after', timeoutMinutes ? `${timeoutMinutes} minutes` : 'No limit'],
    ['Added by', createdBy ? 'An agent' : 'You'],
  ]
  return (
    <>
      <Section title="Message">
        <div className="py-3">
          {prompt.data !== undefined ? (
            <p className="selectable max-h-72 scroll-y text-sm break-words whitespace-pre-wrap">{prompt.data}</p>
          ) : prompt.isError ? (
            <p role="alert" className="text-sm text-destructive">
              Couldn't load the message. {prompt.error.message}
            </p>
          ) : (
            <Skeleton width="60%" />
          )}
        </div>
      </Section>
      <Section title="Details">
        {facts.map(([label, value]) => (
          <Row key={label} label={label}>
            <Value>{value}</Value>
          </Row>
        ))}
      </Section>
    </>
  )
}

function Runs({ runs }: { runs: readonly ScheduleRun[] }) {
  return (
    <Section title="Runs">{runs.length === 0 ? <Row label="No runs yet" /> : runs.map((run) => <Run key={`${run.at}${run.session ?? run.status}`} run={run} />)}</Section>
  )
}

/** A run, with the session that shows what it did. */
function Run({ run }: { run: ScheduleRun }) {
  const row = useSessionRow(run.session ?? '')
  const bad = run.status === 'failed'
  return (
    <Row
      label={whenOf(run.at)}
      hint={
        <span className={bad ? 'text-destructive' : undefined}>
          {runOf(run)}
          {row ? ` · ${row.title}` : run.session ? ' · Its session is archived or deleted' : ''}
        </span>
      }
      open={row && (() => navigate('session', { session: row.id }))}
    >
      {row && (row.openPrompts > 0 ? <Status tone="waiting">Needs input</Status> : row.busy ? <Status tone="good">Working</Status> : <Status>Finished</Status>)}
    </Row>
  )
}

/** Its address on this computer, which starts a run for a program that has the token. */
function Webhook({ schedule }: { schedule: Schedule }) {
  const { webhook } = schedule
  const [made, setMade] = useState<NewScheduleWebhook>()
  const [busy, setBusy] = useState(false)
  const turn = async (on: boolean) => {
    setBusy(true)
    await setWebhook(schedule.id, on).then(setMade, failed(on ? "Couldn't turn on the webhook" : "Couldn't turn off the webhook"))
    setBusy(false)
  }
  return (
    <Section title="Webhook" hint="Lets another program on this computer start a run.">
      <Row label={webhook ? 'On' : 'Off'} hint={webhook && <span className="selectable font-hint break-all">{webhook.url ?? 'The address shows when Nexus is ready.'}</span>}>
        {webhook && (
          <Button size="sm" disabled={busy} onClick={() => confirm({ title: 'Make a new token?', body: 'Programs that use the old token can no longer start runs.', action: 'Make a new token', run: async () => setMade(await setWebhook(schedule.id, true)) })}>
            New token
          </Button>
        )}
        <Button size="sm" loading={busy} onClick={() => void turn(!webhook)}>
          {webhook ? 'Turn off' : 'Turn on'}
        </Button>
      </Row>
      {made && <Token made={made} close={() => setMade(undefined)} />}
    </Section>
  )
}

/** The token goes to the clipboard and is not drawn: nobody has to read it, and a picture of the window has none. */
function Token({ made: { url, token }, close }: { made: NewScheduleWebhook; close(): void }) {
  const copy = (text: string, what: string) => void navigator.clipboard.writeText(text).then(() => notify(`Copied the ${what}`, { tone: 'success' }), failed(`Couldn't copy the ${what}`))
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Copy the token now"
      description="Nexus won't show it again. Anyone who has it can start this schedule from this computer."
      footer={
        <>
          <Button onClick={close}>Done</Button>
          <Button onClick={() => copy(curlOf(url, token), 'command')}>Copy as a command</Button>
          <Button variant="primary" data-autofocus onClick={() => copy(token, 'token')}>
            Copy token
          </Button>
        </>
      }
    />
  )
}
