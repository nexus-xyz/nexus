import { useQuery, type UseQueryResult } from '@tanstack/react-query'
import { type ReactNode, useState } from 'react'
import { Loaded, Note, Row, Section, Table } from '@/features/settings'
import { useAccess } from '@/models/access'
import { agentName } from '@/lib/format'
import { folded } from '@/lib/folded'
import { call } from '@/services/platform'
import { AgentMark, Button, EmptyState } from '@/ui'
import type { ActiveDay, ArtifactUsage, PullRequestFigures, PullRequests, SessionCounts, SessionDay } from '@shared/rest/analytics'
import { count, day, estimateOf, usd, utcDay } from './format'
import { type Bar, Bars, daysOf, everyDay, type Fact, Facts, Legend, RangeSelect, useAsked, useView } from './usageDays'
import { Export } from './UsageExport'
import { artifactsCsv, AUDIENCES, cloudCsv } from './usageFiles'
import type { Part } from './usageGroups'
import { hours, percent, spell } from './usageWords'
import { outcomeDone, outcomeRest, runningCount } from './tableFolds'
import { costSource } from './runWords'

// Usage › Coding agents, Cloud and Artifacts: counts from the same addresses that the desktop app and the website read.

export const useAgentUsage = (enabled = true) => {
  const range = useView((s) => s.range)
  return useQuery({ queryKey: ['usage', 'agents', range], queryFn: () => call('analytics.agents', daysOf(range)), enabled })
}

/** An answer, or that this Gateway does not have that count. */
function Counted<T>({ query, what, children }: { query: UseQueryResult<T | null>; what: string; children(data: T): ReactNode }) {
  return (
    <Loaded query={query} what={what}>
      {(data) => (data === null ? <EmptyState title="Not available" description={`Your Nexus server doesn't report ${what} yet.`} /> : children(data))}
    </Loaded>
  )
}

/** A figure by day, and the figures of all days under it. */
const ByDay = ({ title, days, say, none, facts, foot, extra, parts }: { extra?: ReactNode; title: string; days: Bar[]; say(n: number): string; none: string; facts: (Fact | null | false)[]; foot?: string; /** The names of the bars' colors. */ parts?: readonly Part[] }) => (
  <Section
    title={title}
    action={
      <div className="flex items-center gap-2">
        {extra}
        <RangeSelect />
      </div>
    }
    foot={[foot, 'Days are in UTC.'].filter(Boolean).join(' ')}
  >
    {days.length > 0 && (
      <div className="py-4">
        <Bars days={days} say={say} none={none} />
        {parts && days.some((d) => d.value) && <Legend parts={parts} />}
      </div>
    )}
    <Facts facts={facts} />
  </Section>
)

/** How a day's sessions ended. The colors of a result, so they say the same as its badge. */
const ENDS = [
  { key: 'succeeded', label: 'Succeeded', tone: 'bg-success' },
  { key: 'failed', label: 'Failed', tone: 'bg-failed' },
  { key: 'interrupted', label: 'Interrupted', tone: 'bg-waiting' },
  { key: 'lost', label: 'Lost', tone: 'bg-icon' },
] as const
const RUNNING: Part = { key: 'running', label: 'No result yet', tone: 'bg-track' }
const endsOf = (d: SessionDay): Bar => {
  if (!d.ended || !d.count) return { date: d.date, value: d.count }
  const known = ENDS.map((one) => ({ ...one, value: d.ended![one.key] }))
  const open = d.count - known.reduce((sum, one) => sum + one.value, 0)
  return { date: d.date, value: d.count, parts: [...known, { ...RUNNING, value: open }].filter((one) => one.value > 0) }
}
/** Whether the days reach into the last 24 hours: a session of today can still end, and one with no word is lost after a day. */
const stillMoves = (to: string) => Date.parse(to) + 2 * 86_400_000 > Date.now()

const some = (n: number, one: string, more = `${one}s`) => `${count(n)} ${n === 1 ? one : more}`

export function UsageAgents() {
  useAsked()
  const usage = useAgentUsage()
  const range = useView((s) => s.range)
  const plans = useQuery({ queryKey: ['usage', 'own-plans', range], queryFn: () => call('analytics.ownPlans', daysOf(range)) })
  return (
    <Counted query={usage} what="coding agent sessions">
      {(u) => (
        <>
          {u.own && <Note>You see your own sessions. Owners and admins see the whole organization&apos;s.</Note>}
          <ByDay
            title="Sessions"
            days={u.days.map(endsOf)}
            parts={u.days.some((d) => d.ended) ? [...ENDS, RUNNING] : undefined}
            foot={[u.since && `Counted from ${utcDay(u.since)}.`, stillMoves(daysOf(range).to) && 'Results of the last 24 hours can still change.'].filter(Boolean).join(' ')}
            say={(n) => some(n, 'session')}
            none="No sessions in this period."
            facts={[
              ['Sessions', count(u.started)],
              u.success !== null && ['Success rate', percent(u.success)],
              u.medianMs !== null && ['Median duration', spell(u.medianMs)],
              !u.own && u.people !== null && ['Active people', count(u.people)],
            ]}
          />
          {u.agents.length > 0 && (
            <Section title="By agent">
              <Outcomes label="Sessions by agent" head="Agent" rows={u.agents.map((g) => ({ ...g, name: <Agent of={g.key} /> }))} />
            </Section>
          )}
          {u.routes.length > 0 && (
            <Section title="By billing" foot="Lost: the agent stopped responding for a day, so the result is unknown.">
              <Outcomes label="Sessions by billing" head="Billed to" rows={u.routes.map((g) => ({ ...g, name: ROUTES[g.key] ?? g.key }))} />
            </Section>
          )}
          {!!plans.data?.calls && (
            <Section
              title="Personal subscriptions"
              hint={u.own ? 'What your agents ran on your own Claude or ChatGPT plan.' : "What agents ran on people's own Claude or ChatGPT plans."}
              foot={`An estimate. You aren't charged for it.${plans.data.unpriced > 0 && plans.data.estimateUsd !== null ? ` It covers ${count(plans.data.calls - plans.data.unpriced)} of ${some(plans.data.calls, 'call')}: ${plans.data.unpriced === 1 ? '1 has' : `${count(plans.data.unpriced)} have`} no list price.` : ''}`}
            >
              <Table
                figures
                label="Personal plan usage by agent"
                rows={plans.data.agents}
                rowKey={(g) => g.key}
                empty="Nothing in this period."
                columns={[
                  {
                    head: 'Agent',
                    grow: true,
                    cell: (g) => (
                      <>
                        <Agent of={g.key} />
                        <span className="hidden text-xs text-muted-foreground @max-xl:block">{folded([['Tokens in / out', `${known(g.inputTokens, count)} / ${known(g.outputTokens, count)}`]])}</span>
                      </>
                    ),
                  },
                  { head: 'Calls', end: true, cell: (g) => count(g.calls) },
                  { head: 'Tokens in / out', end: true, wide: true, cell: (g) => `${known(g.inputTokens, count)} / ${known(g.outputTokens, count)}` },
                  { head: 'Cost from', wide: 'very', cell: (g) => costSource(g.key) },
                  { head: 'Estimated cost', end: true, cell: (g) => known(g.estimateUsd, estimateOf) },
                ]}
              />
            </Section>
          )}
          <Pulls />
          {plans.isError && <Note tone="warning">Couldn&apos;t load personal subscriptions: {plans.error.message}</Note>}
        </>
      )}
    </Counted>
  )
}

const lines = (n: number | null, sign: string) => (n === null ? '–' : n === 0 ? '0' : `${sign}${count(n)}`)

/** What the coding agents' sessions led to. */
function Pulls() {
  const range = useView((s) => s.range)
  const pulls = useQuery({ queryKey: ['usage', 'pulls', range], queryFn: () => call('analytics.pullRequests', daysOf(range)) })
  if (pulls.isError) return <Note tone="warning">Couldn&apos;t load pull requests: {pulls.error.message}</Note>
  // None, or a server that doesn't count them: nothing to show.
  if (!pulls.data?.opened) return null
  const figures: [string, (g: PullRequestFigures) => string][] = [
    ['Pull requests', (g) => known(g.opened, count)],
    ['Merged', (g) => known(g.merged, count)],
    ['Lines added', (g) => lines(g.added, '+')],
    ['Lines removed', (g) => lines(g.removed, '−')],
    ['With GitHub figures', (g) => known(g.measured, count)],
  ]
  return (
    <Section title="Pull requests" foot="Lines and merges are counted in repositories with the Nexus GitHub app.">
      <Facts facts={figures.map(([name, say]) => [name, say(pulls.data!)] as const)} />
      <Table<PullRequests['agents'][number]>
        figures
        label="Pull requests by agent"
        rows={pulls.data.agents}
        rowKey={(g) => g.key}
        empty="None."
        columns={[
          {
            head: 'Agent',
            grow: true,
            cell: (g) => (
              <>
                <Agent of={g.key} />
                <span className="hidden text-xs text-muted-foreground @max-xl:block">{folded(figures.slice(2).map(([label, say]) => [label, say(g)] as const))}</span>
              </>
            ),
          },
          ...figures.map(([head, say], at) => ({ head, end: true, wide: at > 1, cell: say })),
        ]}
      />
    </Section>
  )
}

const PRODUCTS: Record<string, string> = { core: 'API', agents: 'Coding agents', chat: 'Chat' }

/** How many people used Nexus on each day: counts, never who. */
export function ActivePeople() {
  const range = useView((s) => s.range)
  const [open, setOpen] = useState(false)
  const usage = useQuery({ queryKey: ['usage', 'people', range], queryFn: () => call('analytics.people', daysOf(range)) })
  // An older Gateway doesn't count it: the page is whole without it.
  if (usage.data === null) return null
  return (
    <Section title="Active people" foot="People with at least one call that day, also on their own plan. Days are in UTC.">
      <Loaded query={usage} what="the active people">
        {(u) => {
          const products = [...new Set(u!.days.flatMap((d) => Object.keys(d.products)))].sort((a, b) => Object.keys(PRODUCTS).indexOf(a) - Object.keys(PRODUCTS).indexOf(b))
          return (
            <div className="py-4">
              <Bars days={u!.days.map((d) => ({ date: d.date, value: d.people }))} say={(n) => some(n, 'person', 'people')} none="No one was active in this period." />
              {u!.days.some((d) => d.people > 0) && (
                <Button size="sm" variant="ghost" aria-expanded={open} className="mt-2 -ml-2.5" onClick={() => setOpen(!open)}>
                  {open ? 'Hide each day' : 'Show each day'}
                </Button>
              )}
              {open && (
                <Table
                  figures
                  label="Active people by day"
                  rows={[...u!.days].reverse()}
                  rowKey={(d) => d.date}
                  empty="No days."
                  columns={[
                    {
                      head: 'Day',
                      grow: true,
                      cell: (d) => (
                        <>
                          {day(`${d.date}T12:00:00`)}
                          <span className="hidden text-xs text-muted-foreground @max-3xl:block">
                            {folded([['Agents through Nexus', known(d.nexus, count)], ['Agents on own plan', known(d.ownPlan, count)]])}
                          </span>
                        </>
                      ),
                    },
                    { head: 'People', end: true, cell: (d) => count(d.people) },
                    ...products.map((key) => ({ head: PRODUCTS[key] ?? key, end: true, cell: (d: ActiveDay) => count(d.products[key] ?? 0) })),
                    { head: 'Agents through Nexus', end: true, wide: 'very', cell: (d) => known(d.nexus, count) },
                    { head: 'Agents on own plan', end: true, wide: 'very', cell: (d) => known(d.ownPlan, count) },
                  ]}
                />
              )}
            </div>
          )
        }}
      </Loaded>
    </Section>
  )
}

const ROUTES: Record<string, string> = { nexus: 'Nexus Gateway', subscription: 'Personal subscription', ori: 'Ori' }
const known = (n: number | null, say: (n: number) => string) => (n === null ? '–' : say(n))

const Agent = ({ of }: { of: string }) => (
  <span className="flex items-center gap-2">
    <AgentMark of={of} size={14} />
    {agentName(of) === 'The agent' ? of : agentName(of)}
  </span>
)

function Outcomes({ label, head, rows }: { label: string; head: string; rows: (SessionCounts & { key: string; name: ReactNode })[] }) {
  return (
    <Table
      figures
      label={label}
      rows={rows}
      rowKey={(g) => g.key}
      empty="No sessions in this period."
      columns={[
        {
          head,
          grow: true,
          cell: (g) => (
            <>
              {g.name}
              <span className="hidden text-xs text-muted-foreground @max-3xl:block">
                <span className="hidden @max-xl:inline">{outcomeDone(g)} · </span>
                {outcomeRest(g)}
                <span className="hidden @max-xl:inline"> · Median {known(g.medianMs, spell)}</span>
              </span>
            </>
          ),
        },
        { head: 'Sessions', end: true, cell: (g) => count(g.started) },
        { head: 'Succeeded', end: true, wide: true, cell: (g) => count(g.succeeded) },
        { head: 'Failed', end: true, wide: true, cell: (g) => count(g.failed) },
        { head: 'Interrupted', end: true, wide: 'very', cell: (g) => count(g.interrupted) },
        { head: 'Lost', end: true, wide: 'very', cell: (g) => count(g.lost) },
        { head: 'Running', end: true, wide: 'very', cell: (g) => count(runningCount(g)) },
        { head: 'Success rate', end: true, cell: (g) => known(g.success, percent) },
        { head: 'Median', end: true, wide: true, cell: (g) => known(g.medianMs, spell) },
      ]}
    />
  )
}

/** Names for the people that Gateway gives by id. */
function useNames() {
  const access = useAccess()
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), enabled: !access.personal })
  return (id: string) => members.data?.find((m) => m.userId === id)?.name || (id === access.userId ? 'You' : members.isPending ? '…' : 'Former member')
}

const MOST = 50

const CLOUD = 'cloud/compute'

/** What cloud machines cost, by day and by `groupBy`. Null: an older server, which can't hold its report to them. */
function useCloudSpend(groupBy: 'person' | 'team') {
  const range = useView((s) => s.range)
  return useQuery({
    queryKey: ['usage', 'cloud-spend', range, groupBy],
    queryFn: async () => {
      const report = await call('usage.report', { ...daysOf(range), groupBy, product: CLOUD })
      return report.product === CLOUD ? report : null
    },
  })
}

export function UsageCloud() {
  useAsked()
  const range = useView((s) => s.range)
  const nameOf = useNames()
  const usage = useQuery({ queryKey: ['usage', 'cloud', range], queryFn: () => call('analytics.cloud', daysOf(range)) })
  const spent = useCloudSpend('person')
  const teams = useCloudSpend('team').data
  const money = spent.data
  return (
    <Counted query={usage} what="cloud usage">
      {(u) => {
        const { from, to } = daysOf(range)
        const cost = new Map((money?.groups ?? []).map((g) => [g.key, g]))
        // Who ran machines, then who only has spend: sandboxes of reviews and fixes are charged and have no hours.
        const alone = (money?.groups ?? []).filter((g) => !u.people.some((p) => p.userId === g.key))
        const people = [...u.people.map((p) => ({ ...p, name: nameOf(p.userId) })), ...alone.map((g) => ({ userId: g.key, sessions: null, hours: null, planHours: null, name: g.key === 'unassigned' ? 'Other cloud use' : nameOf(g.key) }))]
        return (
          <>
            <ByDay
              title="Machine hours"
              extra={<Export name="cloud-usage" make={() => cloudCsv(u, people.map((p) => ({ ...p, spentUsd: money ? (cost.get(p.userId)?.spentUsd ?? 0) : null })), money ?? null, teams ?? null)} />}
              foot={u.since && `Hours are counted from ${utcDay(u.since)}.`}
              days={u.days.map(countOf)}
              say={hours}
              none="No cloud machines ran in this period."
              facts={[
                !!money && ['Cloud spend', usd(money.spentUsd)],
                u.sessions !== null && ['Machines started', count(u.sessions)],
                u.hours !== null && ['Machine hours', hours(u.hours), !!u.planHours && `${hours(u.planHours)} from the plan`],
                !!u.plan && u.plan !== 'unavailable' && ['Plan hours this month', `${count(Math.round(u.plan.used * 10) / 10)} of ${hours(u.plan.included)}`, u.plan.resetsAt && `Resets ${day(u.plan.resetsAt)}`],
              ]}
            />
            {u.plan === 'unavailable' && <Note tone="warning">Couldn&apos;t load the plan&apos;s cloud hours. The other numbers are correct.</Note>}
            {spent.isError && <Note tone="warning">Couldn&apos;t load cloud spend: {spent.error.message}</Note>}
            {!!money?.spentUsd && (
              <Section title="Spend by day">
                <div className="py-4">
                  <Bars days={everyDay(from, to, money.days)} say={usd} none="No spend in this period." />
                </div>
              </Section>
            )}
            {people.length > 0 && (
              <Section title="By person" action={money && <Export name="cloud" params={{ what: 'analytics/usage', from, to, product: CLOUD }} />} foot={alone.length > 0 && 'Reviews and fix runs are charged here too, and have no machine hours.'}>
                <Table
                  figures
                  label="Cloud use by person"
                  rows={people.slice(0, MOST)}
                  rowKey={(p) => p.userId}
                  empty="No one."
                  columns={[
                    {
                      head: 'Person',
                      grow: true,
                      cell: (p) => (
                        <>
                          {p.name}
                          <span className="hidden text-xs text-muted-foreground @max-xl:block">{folded([['Machines started', known(p.sessions, count)], ...(u.planHours ? ([['From the plan', known(p.planHours, hours)]] as const) : [])])}</span>
                        </>
                      ),
                    },
                    { head: 'Machines started', end: true, wide: true, cell: (p) => known(p.sessions, count) },
                    { head: 'Machine hours', end: true, cell: (p) => known(p.hours, hours) },
                    ...(u.planHours ? [{ head: 'From the plan', end: true, wide: true, cell: (p: (typeof people)[number]) => known(p.planHours, hours) }] : []),
                    ...(money ? [{ head: 'Spend', end: true, cell: (p: (typeof people)[number]) => usd(cost.get(p.userId)?.spentUsd ?? 0) }] : []),
                  ]}
                />
                {people.length > MOST && <Row label={`And ${count(people.length - MOST)} more people`} />}
              </Section>
            )}
            {!!teams?.groups.length && (
              <Section title="By team">
                <Table
                  figures
                  label="Cloud spend by team"
                  rows={teams.groups}
                  rowKey={(g) => g.key}
                  empty="No teams."
                  columns={[
                    { head: 'Team', grow: true, cell: (g) => (g.key === 'unassigned' ? 'No team' : g.label) },
                    { head: 'Spend', end: true, cell: (g) => usd(g.spentUsd) },
                  ]}
                />
              </Section>
            )}
          </>
        )
      }}
    </Counted>
  )
}

const countOf = (d: { date: string; count: number | null }): Bar => ({ date: d.date, value: d.count })

const VIEWERS = [
  { key: 'member', label: 'In the organization', tone: 'bg-chart-1' },
  { key: 'external', label: 'Outside, by name', tone: 'bg-chart-2' },
  { key: 'public', label: 'Public link', tone: 'bg-chart-3' },
] as const

/** How often pages and shares were opened. Nothing where the server does not count it. */
function Views({ days }: { days: ArtifactUsage['views'] }) {
  if (!days.some((d) => d.by)) return null
  const first = days.find((d) => d.by)!.date
  const sum = (key: (typeof VIEWERS)[number]['key']) => days.reduce((all, d) => all + (d.by?.[key] ?? 0), 0)
  return (
    <Section title="Views" foot={[first !== days[0]!.date && `Counted from ${utcDay(first)}.`, 'Opening a page again within 30 minutes counts once. Days are in UTC.'].filter(Boolean).join(' ')}>
      <div className="py-4">
        <Bars days={days.map((d) => ({ date: d.date, value: d.by && VIEWERS.reduce((all, one) => all + d.by![one.key], 0), parts: d.by ? VIEWERS.map((one) => ({ ...one, value: d.by![one.key] })).filter((one) => one.value > 0) : undefined }))} say={(n) => some(n, 'view')} none="Nothing was opened in this period." />
        <Legend parts={VIEWERS} />
      </div>
      <Facts facts={VIEWERS.map((one) => [one.label, count(sum(one.key))] as const)} />
    </Section>
  )
}

export function UsageArtifacts() {
  useAsked()
  const range = useView((s) => s.range)
  const nameOf = useNames()
  const usage = useQuery({ queryKey: ['usage', 'artifacts', range], queryFn: () => call('analytics.artifacts', daysOf(range)) })
  return (
    <Counted query={usage} what="shared artifacts">
      {(u) => (
        <>
          <ByDay
            title="Shares"
            extra={<Export name="artifacts" make={() => artifactsCsv(u, nameOf)} />}
            days={u.days.map(countOf)}
            say={(n) => some(n, 'share')}
            none="Nothing was shared in this period."
            facts={[
              u.shared !== null && ['Shares', count(u.shared)],
              u.pages !== null && ['Pages', count(u.pages)],
              u.sessions !== null && ['Sessions', count(u.sessions + (u.chats ?? 0))],
              u.readers !== null && ['Readers outside', count(u.readers)],
              u.reports !== null && ['Reports', count(u.reports)],
              u.opens !== null && ['External opens', count(u.opens)],
              u.requests !== null && ['Access requests', count(u.requests)],
              !!u.made && ['Pages created', count(u.made.pages)],
              !!u.made && ['Page versions', count(u.made.versions)],
            ]}
          />
          <Views days={u.views} />
          {u.audiences.some((one) => one.count > 0) && (
            <Section title="By audience">
              {u.audiences.map((one) => (
                <Row key={one.key} label={AUDIENCES[one.key] ?? one.key}>
                  <span className="text-sm text-foreground tabular-nums">{count(one.count)}</span>
                </Row>
              ))}
            </Section>
          )}
          {u.authors.length > 0 && (
            <Section title="Top authors">
              {u.authors.map((one) => (
                <Row key={one.userId} label={nameOf(one.userId)}>
                  <span className="text-sm text-foreground tabular-nums">{count(one.count)}</span>
                </Row>
              ))}
            </Section>
          )}
        </>
      )}
    </Counted>
  )
}
