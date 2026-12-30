import { type UseQueryResult, useQuery } from '@tanstack/react-query'
import { Circle, CircleCheck } from 'lucide-react'
import { cn } from '@/lib/cn'
import { folded } from '@/lib/folded'
import { agentName, modelName } from '@/lib/format'
import { AskAdmin, Loaded, Row, Section, Table } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate, replaceRoute } from '@/models/navigation'
import { kept } from '@/models/kept'
import { useView } from './usageDays'
import { call } from '@/services/platform'
import { AgentMark, Badge, Button, Icon } from '@/ui'
import type { AgentRun } from '@shared/rest/overview'
import { count, estimateOf, resetDay, usd } from './format'
import { hourCalls, newest, rate, routesOf, took, versusYesterday, working } from './overviewNumbers'

/** How often the figures are read again. */
const AGAIN = 30_000
const iso = (at: number) => new Date(at).toISOString().slice(0, 10)
const DAY = 86_400_000

const useRuns = () => useQuery({ queryKey: ['overview', 'runs'], queryFn: () => call('overview.runs'), refetchInterval: AGAIN })

/** For who looks after the organization: is all well now, and what is left to set up. */
export function Overview() {
  const access = useAccess()
  const all = access.can('spend.read_all')
  return (
    <>
      <Figures />
      <Setup />
      {all && <Calls />}
      <Runs all={all} />
    </>
  )
}

const TONES = { danger: 'bg-destructive', waiting: 'bg-waiting', ok: 'bg-primary' }

function Tile({ label, query, value, beside, part }: { label: string; query: UseQueryResult<unknown>; value?: string; beside?: string; part?: number }) {
  return (
    <div role="group" aria-label={label} className="flex min-w-0 flex-col gap-1 rounded-md bg-card p-4 ring-1 ring-ring-panel">
      <span className="text-hint text-muted-foreground">{label}</span>
      {query.isError && value === undefined ? (
        <>
          <span role="alert" className="text-sm text-foreground">Couldn&apos;t load this figure.</span>
          <Button size="sm" className="self-start" loading={query.isFetching} onClick={() => void query.refetch()}>Try again</Button>
        </>
      ) : (
        <>
          <span className="text-lg font-semibold text-foreground tabular-nums">{value ?? '…'}</span>
          <span className="text-hint text-faint">{beside}</span>
        </>
      )}
      {part !== undefined && (
        <span aria-hidden className="mt-1 h-1.5 overflow-hidden rounded-full bg-muted">
          <span className={cn('block h-full rounded-full', TONES[part >= 1 ? 'danger' : part > 0.8 ? 'waiting' : 'ok'])} style={{ width: `${Math.min(1, part) * 100}%` }} />
        </span>
      )}
    </div>
  )
}

function Figures() {
  const spend = useQuery({ queryKey: ['usage', 'spend'], queryFn: () => call('usage.spend'), refetchInterval: AGAIN })
  const today = useQuery({ queryKey: ['overview', 'today'], queryFn: () => call('overview.today', { today: iso(Date.now()), yesterday: iso(Date.now() - DAY) }), refetchInterval: AGAIN })
  const runs = useRuns()
  const s = spend.data
  const t = today.data
  const access = useAccess()
  const resets = s?.resetsAt ? `resets ${resetDay(s.resetsAt)}` : ''
  const every = s && { day: ' a day', week: ' a week', month: ' a month' }[s.period]
  return (
    <div className="@container mb-6">
      <div className="grid gap-3 @md:grid-cols-2 @2xl:grid-cols-4">
        {s && s.budgetUsd !== null ? (
          <Tile label={access.personal ? 'Your budget used' : 'Organization budget used'} query={spend} value={usd(s.spentUsd)} beside={`of ${usd(s.budgetUsd)}${every}${resets && ` · ${resets}`}`} part={s.spentUsd / (s.budgetUsd || 1)} />
        ) : s && s.remainingUsd !== null ? (
          <Tile label="Left for you" query={spend} value={usd(Math.max(0, s.remainingUsd))} beside={resets.replace('r', 'R')} />
        ) : (
          <Tile label="Spent" query={spend} value={s && usd(s.spentUsd)} beside={s && 'No budget is set'} />
        )}
        <Tile label="Calls today" query={today} value={t && count(t.calls)} beside={t && versusYesterday(t.calls, t.yesterday)} />
        <Tile label="Failed today" query={today} value={t && (t.errorRate === null ? 'None' : rate(t.errorRate))} beside={t && `${count(t.failed)} failed · ${count(t.refused)} blocked`} />
        <Tile label="Agents working" query={runs} value={runs.data && count(runs.data.running)} beside={runs.data && working(runs.data.runs)} />
      </div>
    </div>
  )
}

/** Whether the checklist is put away, on this computer. */
const useSetup = kept<boolean>('overview-setup')

function Setup() {
  const access = useAccess()
  const away = useSetup((s) => s.hidden)
  // A read that fails counts as not done: the step's own page says why.
  const keys = useQuery({ queryKey: ['providers'], queryFn: () => call('providers.list'), retry: false })
  const people = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false })
  const code = useQuery({ queryKey: ['repositories'], queryFn: () => call('org.repositories'), retry: false })
  if (keys.isPending || people.isPending || code.isPending) return null
  const steps = [
    { label: 'Invite your team', done: (people.data?.length ?? 0) > 1, section: 'members', can: access.can('members.invite'), action: 'Invite people' },
    { label: 'Connect a repository', done: !!code.data?.repositories.length, section: 'repositories', can: access.can('repositories.manage'), action: 'Open Repositories' },
    { label: 'Add a provider key', done: !!keys.data?.providers.some((one) => one.key !== 'none' && one.key !== 'nexus'), section: 'providers', can: access.can('provider_keys.manage'), action: 'Open Provider keys' },
  ]
  const done = steps.filter((one) => one.done).length
  const terminal = <Row label="Set up any terminal" open={() => navigate('settings', { section: 'agents', row: 'terminal' })} />
  if (away || done === steps.length) return <Section>{terminal}</Section>
  return (
    <>
      <Section
        title="Finish setup"
        hint={`${done} of ${steps.length} done`}
        anchor="setup"
        action={
          <Button size="sm" variant="ghost" onClick={() => useSetup.put('hidden', true)}>
            Hide setup
          </Button>
        }
      >
        {steps.map((one) => (
          <Row
            key={one.label}
            label={
              <span className={cn('flex items-center gap-2', one.done && 'text-faint')}>
                <Icon icon={one.done ? CircleCheck : Circle} size={15} className={one.done ? 'text-success' : 'text-icon'} />
                {one.label}
                {one.done && <span className="sr-only">, done</span>}
              </span>
            }
          >
            {one.done ? null : one.can ? (
              <Button size="sm" onClick={() => navigate('settings', { section: one.section })}>
                {one.action}
              </Button>
            ) : (
              <AskAdmin message={`Could you do a setup step for ${access.orgName || 'our organization'} in Nexus? It is “${one.label}”.`} />
            )}
          </Row>
        ))}
      </Section>
      <Section>{terminal}</Section>
    </>
  )
}

function Calls() {
  const calls = useQuery({ queryKey: ['overview', 'calls'], queryFn: ({ signal }) => hourCalls((cursor) => call('usage.calls', { cursor, limit: 200 }), Date.now(), signal), refetchInterval: AGAIN })
  const runs = useRuns()
  const routes = calls.data && routesOf(calls.data.calls, runs.data?.runs ?? [], calls.data.at)
  return (
    <Section title={!routes || (routes.lastHour && calls.data?.whole) || !routes.rows.length ? 'Calls in the last hour' : 'Latest calls'} anchor="last-hour" action={<Button size="sm" onClick={() => replaceRoute('settings', { section: 'usage-calls' })}>All calls</Button>}>
      <Loaded query={calls} what="the calls">
        {() => (
          <Table
            label="Calls by where they come from"
            rows={routes!.rows}
            rowKey={(one) => one.key}
            empty="No calls yet. Those of your agents show here as they happen."
            columns={[
              {
                head: 'From',
                grow: true,
                cell: (one) => (
                  <>
                    {one.from}
                    <span className="hidden text-xs text-muted-foreground @max-xl:block">
                      {folded([['People', one.people ? count(one.people) : '–'], ['Blocked', count(one.blocked)]])}
                    </span>
                  </>
                ),
              },
              { head: 'Model', cell: (one) => one.model },
              { head: 'People', wide: true, end: true, cell: (one) => (one.people ? count(one.people) : '–') },
              { head: 'Blocked', wide: true, end: true, cell: (one) => count(one.blocked) },
              { head: 'Calls', end: true, cell: (one) => count(one.calls) },
              { head: 'Cost', end: true, cell: (one) => usd(one.micros / 1_000_000) },
            ]}
          />
        )}
      </Loaded>
    </Section>
  )
}

const PAID: Record<string, string> = { subscription: 'Their own plan', byok: "The organization's key", nexus: 'Nexus credits' }
const STATUS: Record<string, string> = { running: 'Working', succeeded: 'Done', failed: 'Failed', interrupted: 'Stopped', lost: 'Lost' }
const NARROW = 'hidden flex-wrap items-center gap-x-2 text-xs text-muted-foreground @max-3xl:flex'

function Runs({ all }: { all: boolean }) {
  const runs = useRuns()
  const agentOf = (one: AgentRun) => (
    <span className="flex items-center gap-2">
      <AgentMark of={one.agent} size={14} />
      {agentName(one.agent) === 'The agent' ? one.agent || '–' : agentName(one.agent)}
    </span>
  )
  const status = (one: AgentRun) => <Badge tone={one.status === 'failed' ? 'danger' : one.status === 'running' ? 'success' : 'neutral'}>{STATUS[one.status] ?? one.status}</Badge>
  const details = (one: AgentRun) => (
    <span className={NARROW}>
      {all && agentOf(one)}
      <span>{one.model ? modelName(one.model) : '–'}</span>
      <span>{PAID[one.access] ?? '–'}</span>
      <span>{took(one, runs.dataUpdatedAt)}</span>
    </span>
  )
  return (
    <Section title={all ? 'Newest agent sessions' : 'Your newest agent sessions'} anchor="agent-sessions" action={<Button size="sm" onClick={() => replaceRoute('settings', { section: 'usage-agents' })}>All in Usage</Button>}>
      <Loaded query={runs} what="the sessions">
        {(data) => (
          <Table
            label="Newest agent sessions"
            rows={newest(data.runs)}
            rowKey={(one) => one.id}
            empty="No agent sessions yet. One shows here while its agent works."
            columns={[
              ...(all
                ? [
                    {
                      head: 'Person',
                      grow: true,
                      cell: (one: AgentRun) => (
                        <>
                          <span className="flex flex-wrap items-center gap-x-2">
                            {one.person}
                            <span className="hidden @max-xl:inline">{status(one)}</span>
                          </span>
                          {details(one)}
                        </>
                      ),
                    },
                  ]
                : []),
              {
                head: 'Agent',
                grow: !all,
                wide: all && 'very',
                cell: (one) => (
                  <>
                    {agentOf(one)}
                    {!all && details(one)}
                  </>
                ),
              },
              { head: 'Model', wide: 'very', cell: (one) => (one.model ? modelName(one.model) : '–') },
              { head: 'Paid by', wide: 'very', cell: (one) => PAID[one.access] ?? '–' },
              { head: 'Status', wide: all, cell: status },
              ...(all ? [{ head: 'Cost', end: true, cell: (one: AgentRun) => <SessionCost run={one} /> }] : []),
              { head: 'Time', wide: 'very', end: true, cell: (one) => took(one, runs.dataUpdatedAt) },
            ]}
          />
        )}
      </Loaded>
    </Section>
  )
}

function SessionCost({ run }: { run: AgentRun }) {
  if (run.estimate !== undefined) return <span>~{estimateOf(run.estimate)} on plan</span>
  const cost = run.billed === undefined ? undefined : usd(run.billed)
  if (!run.gateway) return cost ?? '–'
  return (
    <button type="button" className="underline underline-offset-2" onClick={() => {
      useView.setState({ runs: false, filters: { session: run.id } })
      replaceRoute('settings', { section: 'usage-calls' })
    }}>
      {cost ?? 'Calls'}
    </button>
  )
}
