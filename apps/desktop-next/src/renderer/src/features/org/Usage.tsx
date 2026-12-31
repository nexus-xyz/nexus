import { useQuery } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { confirm, Figure, Loaded, Row, Section, Table, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { replaceRoute, useNavigation } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge, Button, Input, SearchField, Select, Switch } from '@/ui'
import { Meter } from '@/ui/Meter'
import type { Budgets, Group, Report, Spend } from '@shared/rest/usage'
import { count, estimateOf, isUsd, resetDay, tokens, usd } from './format'
import { movers } from './movers'
import { TeamBudgets } from './TeamBudgets'
import { ProductBudgets } from './ProductBudgets'
import { Bars, type By, type CallFilters, Dot, everyDay, Facts, Legend, type Range, RangeSelect, span, Trend, useAsked, useView } from './usageDays'
import { Export } from './UsageExport'
import { foldMachines, MACHINES, nameOf, type Part, partsOf, REST, splitDay } from './usageGroups'
import { ActivePeople, useAgentUsage } from './UsageMore'
import { percent } from './usageWords'

/** The words of the organization's budget period. */
const PERIODS = {
  day: { spent: 'Spent today', budget: 'daily', name: 'day' },
  week: { spent: 'Spent this week', budget: 'weekly', name: 'week' },
  month: { spent: 'Spent this month', budget: 'monthly', name: 'month' },
}

const openCalls = (filters: CallFilters) => {
  useView.setState({ runs: false, filters })
  replaceRoute('settings', { section: 'usage-calls' })
}
/** A team opens at its people. */
const openTeam = (team?: string) => {
  useView.setState({ by: undefined })
  replaceRoute('settings', { section: 'usage', ...(team && { row: `team:${team}` }) })
}

/** The budget, then what was spent in some days, then who or what spent it. */
export function Usage() {
  useAsked()
  // A team's page links here with `team:<slug>`: its spend, person by person.
  const team = useNavigation((s) => {
    const row = s.route.name === 'settings' ? (s.route.params as { row?: string }).row : undefined
    return row?.startsWith('team:') ? row.slice(5) : undefined
  })
  const range = useView((s) => s.range)
  // The organization's spend is for owners and admins, as on the website. A member reads what is left of their own limit.
  const all = useAccess().can('spend.read_all')
  const spend = useQuery({ queryKey: ['usage', 'spend'], queryFn: () => call('usage.spend') })
  const figure = (
    <Loaded query={spend} what="the spend" rows={2}>
      {(s) => (all ? <Budget spend={s} /> : <Left spend={s} />)}
    </Loaded>
  )
  if (!all) return figure
  return (
    <>
      {team ? <TeamPath range={range} team={team} /> : figure}
      <Spent range={range} team={team} said={team ? undefined : spend.data?.spentUsd} />
      <Breakdown range={range} team={team} />
      {!team && <Movers range={range} />}
      {!team && <ActivePeople />}
    </>
  )
}

/** What the page is by: a team starts at its people, and has no "every team" in it. */
const useBy = (team?: string): By => {
  const by = useView((s) => s.by)
  if (!by) return team ? 'person' : 'model'
  return team && by === 'teams' ? 'team' : by
}

function useReport(range: Range, by: By, team?: string, previous = false) {
  const mine = useView((s) => s.mine)
  return useQuery({
    queryKey: ['usage', range, by, team, previous, ...(mine ? ['me'] : [])],
    queryFn: () => {
      const { from, to, previous: before } = span(range)
      // Teams roll up what is under them, as on the website. Inside a team, "by team" is the teams under it. `teams` rolls
      // up nothing: each has its own calls only.
      const of = by === 'teams' ? {} : by !== 'team' ? { ...(team && { team }) } : team ? { under: team } : { depth: 1 as const }
      return call('usage.report', { from, to, ...(previous && before), groupBy: by === 'teams' ? 'team' : by, ...of, ...(mine && { person: 'me' as const }) })
    },
    select: foldMachines,
  })
}

/** "+25% vs. Nov 1 – Nov 23", or why there is nothing to say. */
function versus(now: number, before: number | undefined) {
  if (before === undefined) return ''
  if (before === 0) return now === 0 ? '' : 'None in the previous period'
  const change = Math.round(((now - before) / before) * 100)
  return change === 0 ? '' : `${change > 0 ? '+' : ''}${change}%`
}

/** "Nov 1 – 23": the days the tiles compare against, said once over them. */
function against(range: Range) {
  const { previous } = span(range)
  const format = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' })
  return format.formatRange(new Date(previous.from), new Date(previous.to))
}

function Movers({ range }: { range: Range }) {
  const models = useReport(range, 'model')
  const before = useReport(range, 'model', undefined, true)
  const teams = useReport(range, 'team')
  const teamsBefore = useReport(range, 'team', undefined, true)
  if (!models.data || !before.data || !teams.data || !teamsBefore.data) return null
  const moved = movers([
    ['Model', models.data, before.data],
    ['Team', teams.data, teamsBefore.data],
  ])
  return (
    <Section title="Biggest changes">
      {moved.length === 0 && <Row label="Nothing changed by a cent or more." />}
      {moved.map((m) => (
        <Row key={m.id} label={m.label} hint={m.kind}>
          <span className="text-sm text-foreground">
            {m.change > 0 ? '+' : '−'}
            {usd(Math.abs(m.change))}
            {m.was > 0 ? ` (${m.change > 0 ? '+' : ''}${Math.round((m.change / m.was) * 100)}%)` : ' (new)'}
          </span>
        </Row>
      ))}
    </Section>
  )
}

/** The month's end at the pace so far: none without a monthly budget. */
function pace(s: Spend) {
  const end = Date.parse(s.resetsAt ?? '')
  if (!s.budgetUsd || s.period !== 'month' || !end) return ''
  const start = new Date(end - 86_400_000)
  start.setUTCDate(1)
  start.setUTCHours(0, 0, 0, 0)
  const now = Date.now()
  if (now < start.getTime() || now >= end) return ''
  const projected = (s.spentUsd / Math.max(1, (now - start.getTime()) / 86_400_000)) * Math.round((end - start.getTime()) / 86_400_000)
  const by = resetDay(new Date(end - 86_400_000).toISOString())
  if (projected > s.budgetUsd) return `On pace for ${estimateOf(projected)} by ${by}, over the ${usd(s.budgetUsd)} budget. Calls stop when it runs out.`
  return `On pace for ${estimateOf(projected)} by ${by}, ${projected * 5 > s.budgetUsd * 4 ? 'close to' : 'well within'} the ${usd(s.budgetUsd)} budget.`
}

/** A member is told what they used, and whether the tightest of the caps on them, the one the next refusal names, stops calls. */
function Left({ spend: s }: { spend: Spend }) {
  const { name } = PERIODS[s.period]
  // Their own limit is one of those caps. Without the answer the figure above still holds.
  const own = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets') }).data
  const me = own?.scope === 'own' ? own.people[0] : undefined
  const atLimit = me && me.limitUsd !== null && (me.atLimit || me.spentUsd >= me.limitUsd)
  const left = s.remainingUsd
  const until = s.resetsAt ? ` · resets ${resetDay(s.resetsAt)}` : ''
  const said =
    left === null
      ? 'You have no spending limit here.'
      : left > 0
        ? `${usd(left)} left for you this ${name}${until}`
        : `Used up. New calls are blocked ${s.resetsAt ? `until ${resetDay(s.resetsAt)}` : `for the rest of the ${name}`}, unless an owner or admin raises ${atLimit ? 'your limit' : 'the budget that ran out'}. Your own plans and keys keep working.`
  // Gateway tells a member nothing of the organization's spend: what they used is in their own line of the budgets.
  if (!me) return <Section>{left !== null && left > 0 ? <Figure label={`Left for you this ${name}`} value={usd(left)} of={s.resetsAt && `Resets ${resetDay(s.resetsAt)}`} /> : <Row label={said} />}</Section>
  return (
    <Section>
      <Figure label="You spent this month" value={usd(me.limitUsd === null ? me.spentUsd : me.usedUsd)} of={me.limitUsd !== null && `of your ${usd(me.limitUsd)} limit`}>
        <p className="text-sm text-muted-foreground">{said}</p>
      </Figure>
    </Section>
  )
}

function Budget({ spend: s }: { spend: Spend }) {
  const left = Math.max(0, s.remainingUsd ?? 0)
  const { spent, budget } = PERIODS[s.period]
  const whose = useAccess().personal ? 'your' : "the organization's"
  return (
    <Section>
      <Figure label={spent} value={usd(s.spentUsd)} of={s.budgetUsd !== null && `of ${whose} ${usd(s.budgetUsd)} ${budget} budget`}>
        {s.budgetUsd === null ? (
          <p className="text-sm text-muted-foreground">No {budget} budget is set. Set one in Budgets.</p>
        ) : (
          <>
            <Meter big label="Budget used" text={`${usd(s.spentUsd)} of ${usd(s.budgetUsd)}`} used={Math.round((s.spentUsd / (s.budgetUsd || 1)) * 100)} low={s.spentUsd > s.budgetUsd * 0.8} className="my-1.5" />
            <div className="flex flex-wrap justify-between gap-x-4 text-hint text-muted-foreground tabular-nums">
              <span>
                {usd(s.reservedUsd)} reserved for calls in progress · {usd(left)} left
              </span>
              {s.resetsAt && <span>Resets {resetDay(s.resetsAt)}</span>}
            </div>
          </>
        )}
        {pace(s) && <p className="mt-2 text-hint text-foreground">{pace(s)}</p>}
      </Figure>
    </Section>
  )
}

/** Where a team is: every team over it, each a way back, and its part of everything spent. */
function TeamPath({ range, team }: { range: Range; team: string }) {
  const under = useReport(range, 'team', team).data
  const all = useReport(range, 'model').data
  const over = under?.under?.path ?? []
  const part = under && all?.spentUsd ? under.spentUsd / all.spentUsd : undefined
  return (
    <nav aria-label="Teams" className="mb-3 -ml-2.5 flex flex-wrap items-center gap-x-0.5 text-sm">
      {[{ slug: '', name: 'All teams' }, ...over].map((one) => (
        <span key={one.slug} className="flex items-center text-faint">
          <Button size="sm" variant="ghost" onClick={() => openTeam(one.slug)}>
            {one.name}
          </Button>
          /
        </span>
      ))}
      <span aria-current="page" className="px-2.5 font-medium text-foreground">
        {under?.under?.name ?? team}
      </span>
      {part !== undefined && <span className="text-hint text-muted-foreground tabular-nums">{percent(part)} of the organization's spend</span>}
    </nav>
  )
}

const OnlyYou = () => {
  const mine = useView((s) => s.mine)
  return mine ? (
    <Button size="sm" icon={X} aria-label="Clear the filter on Only you" onClick={() => useView.setState({ mine: undefined })}>
      Only you
    </Button>
  ) : null
}

/** The days' spend and calls. `said`: a sum that stands over it already. */
function Spent({ range, team, said }: { range: Range; team?: string; said?: number }) {
  const by = useBy(team)
  const report = useReport(range, by, team)
  const before = useReport(range, by, team, true).data
  const mine = useView((s) => s.mine)
  // Of the coding agents' sessions.
  const people = useAgentUsage(!team && !mine).data?.people ?? null
  const facts = (r: Report) => {
    const { from, to } = span(range)
    const days = everyDay(from, to, r.days).length
    const active = r.days.filter((d) => d.calls > 0).length
    return [
      ['Calls', count(r.calls), [versus(r.calls, before?.calls), active > 0 && `${active} of ${days} days`].filter(Boolean).join(' · ')],
      ['Failed', count(r.failed), versus(r.failed, before?.failed)],
      ['Blocked by limits', count(r.refused), [r.stoppedUsd > 0 && `${usd(r.stoppedUsd)} stopped`, versus(r.refused, before?.refused)].filter(Boolean).join(' · ')],
      ['Tokens', tokens(r.inputTokens + r.outputTokens), `${tokens(r.outputTokens)} output`],
      !team && !mine && people !== null && (['Active people', count(people)] as const),
    ] as const
  }
  return (
    <Section
      title="Spend"
      action={
        <div className="flex items-center gap-2">
          <OnlyYou />
          <RangeSelect />
        </div>
      }
      foot={report.data && "Days are in UTC. Costs leave out Nexus's AI rate. The card's figures in Billing include it."}
    >
      <Loaded query={report} what="the usage">
        {(r) => (
          <>
            <Days report={r} range={range} said={said === r.spentUsd} change={before?.spentUsd && versus(r.spentUsd, before.spentUsd) ? `${versus(r.spentUsd, before.spentUsd)} against ${against(range)}` : ''} open={(day) => openCalls({ day, team })} />
            <Facts facts={facts(r)} />
          </>
        )}
      </Loaded>
    </Section>
  )
}

/** Spend by day, as bars made of what the breakdown lists. A day says its date and amounts under the pointer and with the keyboard. */
function Days({ report, range, said, change, open }: { report: Report; range: Range; said: boolean; change: string; open?(day: string): void }) {
  const { from, to } = span(range)
  const sum = [!said && usd(report.spentUsd), change].filter(Boolean)
  const parts = partsOf(report)
  const by = new Map(report.days.map((d) => [d.date, d.by]))
  const days = report.days.length ? everyDay(from, to, report.days).map((d) => ({ ...d, parts: splitDay(by.get(d.date), d.value, parts) })) : []
  return (
    <div className="py-4">
      {sum.length > 0 && (
        <p className="mb-3 flex items-baseline gap-2 tabular-nums">
          {!said && <span className="text-md font-medium text-foreground">{usd(report.spentUsd)}</span>}
          <span className="text-xs text-faint">{change}</span>
        </p>
      )}
      <Bars days={days} say={usd} none="No spend in these days." open={open} openSays="See its calls" />
      {parts.length > 0 && report.spentUsd > 0 && <Legend parts={parts} />}
    </div>
  )
}

function Name({ group: g, tone, says, open }: { group: Group; tone?: string; says: string; open?(): void }) {
  const name = nameOf(g)
  return (
    <span className="flex min-w-0 items-center gap-2">
      {tone && <Dot tone={tone} />}
      {open && !g.direct ? (
        <Button size="sm" variant="ghost" className="-ml-2.5 max-w-[calc(100%+0.625rem)] min-w-0 first:ml-[-0.625rem]" title={name} aria-label={says} onClick={open}>
          <span className="fade-end min-w-0">{name}</span>
        </Button>
      ) : (
        <span className="min-w-0">{name}</span>
      )}
      {g.level && !g.direct && <span className="shrink-0 text-xs text-faint @max-xl:hidden">{g.level}</span>}
      {g.gone && <Badge>{g.gone}</Badge>}
    </span>
  )
}

function Groups({ report, what, range, open }: { report: Report; what: string; range: Range; open?(group: Group): (() => void) | undefined }) {
  const parts: Part[] = partsOf(report)
  const { from, to } = span(range)
  const every = everyDay(from, to, report.days).map((d) => d.date)
  const by = new Map(report.days.map((d) => [d.date, d.by]))
  const total = report.groups.length > 1
  return (
    <Table
      figures
      label={`Spend by ${what.toLowerCase()}`}
      rows={report.groups}
      rowKey={(g) => (g.direct ? `${g.key} itself` : g.key)}
      empty="No spend in this period. Usage billed through Nexus shows here."
      columns={[
        {
          head: what,
          grow: true,
          foot: total ? 'Total' : undefined,
          cell: (g) => <Name group={g} tone={parts.length ? (parts.find((p) => p.key === g.key) ?? REST).tone : undefined} open={open?.(g)} says={`${what === 'Team' && g.key !== 'unassigned' ? 'People' : g.key === MACHINES ? 'Cloud usage' : 'Calls'} of ${g.label}`} />,
        },
        { head: 'Trend', wide: 'very', cell: (g) => <Trend values={every.map((date) => by.get(date)?.[g.key] ?? 0)} /> },
        { head: 'Share', end: true, cell: (g) => percent(g.share) },
        { head: 'Calls', end: true, foot: total ? count(report.calls) : undefined, cell: (g) => count(g.calls) },
        { head: 'Errors', end: true, wide: true, foot: total ? count(report.failed) : undefined, cell: (g) => count(g.failed) },
        { head: 'Error rate', end: true, wide: 'very', cell: (g) => (g.errorRate === null ? '–' : percent(g.errorRate)) },
        { head: 'Tokens in / out', end: true, wide: 'very', foot: total ? `${count(report.inputTokens)} / ${count(report.outputTokens)}` : undefined, cell: (g) => `${count(g.inputTokens)} / ${count(g.outputTokens)}` },
        { head: 'Per call', end: true, wide: true, foot: total && report.calls ? usd(report.spentUsd / report.calls) : undefined, cell: (g) => (g.calls ? usd(g.spentUsd / g.calls) : '–') },
        { head: 'Spent', end: true, foot: total ? usd(report.spentUsd) : undefined, cell: (g) => usd(g.spentUsd) },
      ]}
    />
  )
}

const BY: { value: By; label: string }[] = [
  { value: 'model', label: 'By model' },
  { value: 'team', label: 'By team' },
  { value: 'teams', label: 'Every team' },
  { value: 'person', label: 'By person' },
  { value: 'provider', label: 'By provider' },
  { value: 'product', label: 'By product' },
  { value: 'key', label: 'By API key' },
]
const WHAT: Record<By, string> = { model: 'Model', team: 'Team', teams: 'Team', person: 'Person', provider: 'Provider', product: 'Product', key: 'API key' }

function Breakdown({ range, team }: { range: Range; team?: string }) {
  const by = useBy(team)
  const mine = useView((s) => s.mine)
  const { userId } = useAccess()
  const report = useReport(range, by, team)
  /** A team opens its people, anything else its calls. What stands for several, or for no one, opens nothing. */
  const opens = ({ key, slug }: Group) => {
    const teams = by === 'team' || by === 'teams'
    // Calls can't be picked by their key.
    if (by === 'key' || key === 'others' || (key === 'unassigned' && !teams)) return
    if (key === MACHINES) return () => replaceRoute('settings', { section: 'usage-cloud' })
    if (teams && key !== 'unassigned') return () => openTeam(slug ?? key)
    return () => openCalls({ team, ...(mine && { person: userId }), [teams ? 'team' : by]: key })
  }
  const { from, to } = span(range)
  return (
    <Section
      title="Spend breakdown"
      hint={by === 'teams' ? 'Each team by itself, without the teams under it.' : team && by !== 'team' ? 'With the teams under it.' : undefined}
      anchor="breakdown"
      foot={report.data?.groups.some((g) => g.errorRate !== null) && 'Error rate counts failed and blocked calls.'}
      action={
        <div className="flex items-center gap-2">
          <Export name="usage" params={{ what: 'analytics/usage', from, to, ...(team && { team }), ...(mine && { person: userId }) }} />
          <Select label="Group by" value={by} onValueChange={(by) => useView.setState({ by })} options={team ? BY.filter((one) => one.value !== 'teams') : BY} />
        </div>
      }
    >
      <Loaded query={report} what="the usage">
        {(r) => <Groups report={r} what={WHAT[by]} range={range} open={opens} />}
      </Loaded>
    </Section>
  )
}

/** One budget: its amount, a field to change it, and a question before the change. */
function Amount({ label, badge, hint, value, shown, lock, what, per = 'month', period, removeLabel, onSave }: { label: string; badge?: ReactNode; hint?: string; value: number | null; /** Said in place of the amount alone. */ shown?: string; lock?: string | false; what: string; per?: string; /** A budget whose period is chosen with it. */ period?: Spend['period']; removeLabel?: string; onSave(usd: string | null, period?: Spend['period']): Promise<unknown> }) {
  const [text, setText] = useState<string | null>(null)
  const [every, setEvery] = useState(period)
  const change = (next: string | null) =>
    confirm({
      title: next === null ? `Remove ${what}?` : `Set ${what} to $${next}?`,
      body: next === null ? 'This limit will no longer block calls.' : `Calls are blocked when the ${every ?? per}'s spend reaches it.`,
      action: next === null ? 'Remove' : 'Set',
      danger: next === null,
      run: async () => {
        await onSave(next, next === null ? undefined : every)
        setText(null)
      },
    })
  return (
    <Row label={badge ? <span className="flex flex-wrap items-center gap-2">{label}{badge}</span> : label} hint={hint} lock={lock}>
      {text === null ? (
        <>
          <span className="text-sm text-foreground tabular-nums">{shown ?? (value === null ? 'No limit' : usd(value))}</span>
          <Button size="sm" aria-label={`Change ${what}`} onClick={() => setText(value === null ? '' : String(value))}>
            Change
          </Button>
        </>
      ) : (
        <form
          className="flex items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault()
            if (isUsd(text)) change(text.trim())
          }}
          onKeyDown={(e) => e.key === 'Escape' && setText(null)}
        >
          <div className="w-28"><Input autoFocus aria-label="Amount in US dollars" inputMode="decimal" placeholder="12.50" value={text} aria-invalid={text !== '' && !isUsd(text)} onChange={(e) => setText(e.target.value)} /></div>
          {every && <Select label="How often" value={every} onValueChange={(value) => setEvery(value as Spend['period'])} options={[{ value: 'day', label: 'Every day' }, { value: 'week', label: 'Every week' }, { value: 'month', label: 'Every month' }]} />}
          <Button size="sm" type="submit" disabled={!isUsd(text)}>
            Save
          </Button>
          {value !== null && (
            <Button size="sm" variant="ghost" aria-label={removeLabel ? `${removeLabel} for ${what}` : `Remove ${what}`} onClick={() => change(null)}>
              {removeLabel ?? 'Remove'}
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => setText(null)}>
            Cancel
          </Button>
        </form>
      )}
    </Row>
  )
}

type LimitFilter = 'all' | 'near' | 'at' | 'own'
type PersonBudget = Budgets['people'][number]

/** At, or four fifths of the way there, counting what is held. */
const nearLimit = (p: PersonBudget) => !p.atLimit && !!p.limitUsd && (p.usedUsd + p.reservedUsd) * 5 >= p.limitUsd * 4
/** 0 to 99: only a limit that is reached looks full. */
const usedPart = (used: number, limit: number) => Math.min(99, Math.round((used / (limit || 1)) * 100))
const FILTERS: [LimitFilter, string, (p: PersonBudget) => boolean, string][] = [
  ['all', 'All', () => true, 'No one is in the organization yet.'],
  ['near', 'Near limit', nearLimit, 'No one is near their limit.'],
  ['at', 'At limit', (p) => p.atLimit, 'No one is at their limit.'],
  ['own', 'Own limit', (p) => p.source === 'own', 'No one has a limit of their own.'],
]

/** What a person used of their limit, with a bar of it, and the button that changes the limit. */
function PersonLimit({ person: p, lock, hasDefault }: { person: PersonBudget; lock: string | false; hasDefault: boolean }) {
  const { limitUsd: limit } = p
  const near = nearLimit(p)
  const hint = [
    p.email !== p.name && p.email,
    p.source === 'own' && 'Own limit',
    p.reservedUsd > 0 && `${usd(p.reservedUsd)} held for calls in progress`,
    p.remainingUsd !== null && !p.atLimit && `${usd(p.remainingUsd)} left`,
  ].filter(Boolean)
  return (
    <div className={limit === null ? undefined : 'pb-3.5'}>
      <Amount
        label={p.name}
        badge={p.atLimit ? <Badge tone="danger">At limit</Badge> : near && <Badge tone="warning">Near limit</Badge>}
        hint={hint.join(' · ')}
        what={`the limit of ${p.name}`}
        value={limit}
        shown={limit === null ? `${usd(p.spentUsd)} this month · No limit` : `${usd(p.usedUsd)} of ${usd(limit)} this month`}
        lock={lock}
        removeLabel={p.source === 'own' && hasDefault ? 'Use default' : undefined}
        onSave={(usd) => call('usage.setPersonBudget', { userId: p.userId, usd })}
      />
      {limit !== null && (
        <Meter big label={`Budget used by ${p.name}`} text={`${usd(p.usedUsd)} of ${usd(limit)}`} used={p.atLimit ? 100 : usedPart(p.usedUsd + p.reservedUsd, limit)} low={near} />
      )}
    </div>
  )
}

export function UsageLimits() {
  const access = useAccess()
  const spend = useQuery({ queryKey: ['usage', 'spend'], queryFn: () => call('usage.spend') })
  const budgets = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets') })
  const [query, setQuery] = useState('')
  const [filter, setFilter] = useState<LimitFilter>('all')
  const save = useSave(['usage', 'budgets'])
  return (
    <Loaded query={budgets} what="the limits">
      {(b) => {
        const lock = !b.canManage && 'Only owners, and the admins they choose, can change limits.'
        const [, , keep, none] = FILTERS.find(([key]) => key === filter)!
        const people = b.people.filter((p) => keep(p) && `${p.name} ${p.email}`.toLowerCase().includes(query.toLowerCase()))
        const own = b.people.filter((p) => p.source === 'own').length
        const byDefault = b.people.filter((p) => p.source === 'default').length
        const admins = b.people.filter((p) => p.role === 'admin')
        const s = spend.data
        return (
          <>
            <Section title="Budgets" anchor="budgets" foot="A budget limits spending. It doesn't add credits.">
              {s && <Amount label="Organization budget" hint={`All calls are blocked when it is reached.${s.budgetUsd === null ? '' : ` ${usd(Math.max(0, s.remainingUsd ?? 0))} left this ${PERIODS[s.period].name}.`}`} per={PERIODS[s.period].name} period={s.period} what="the organization budget" value={s.budgetUsd} lock={lock} onSave={(usd, period) => call('usage.setOrgBudget', { usd, ...(period && { period }) })} />}
              <Amount
                label="Default per person"
                hint={
                  b.personDefaultUsd === null
                    ? `No default. ${own} ${own === 1 ? 'person has' : 'people have'} their own limit.`
                    : `Applies to ${byDefault} of ${b.people.length} people.${own ? ` ${own} ${own === 1 ? 'has their' : 'have their'} own limit.` : ''}`
                }
                what="the default per person"
                value={b.personDefaultUsd}
                lock={lock}
                onSave={(usd) => call('usage.setDefaultBudget', { usd })}
              />
            </Section>
            {!access.personal && <TeamBudgets />}
            <ProductBudgets />
            <Section title="People" anchor="people-limits" action={<SearchField aria-label="Search people" placeholder="Search people" value={query} onChange={(e) => setQuery(e.target.value)} className="h-7 w-44" />}>
              <div className="flex flex-wrap gap-1 py-2">
                {FILTERS.map(([key, label, is]) => (
                  <Button key={key} size="sm" variant={filter === key ? 'secondary' : 'ghost'} aria-pressed={filter === key} onClick={() => setFilter(key)}>
                    {label} {b.people.filter(is).length}
                  </Button>
                ))}
              </div>
              {people.map((p) => (
                <PersonLimit key={p.userId} person={p} lock={lock} hasDefault={b.personDefaultUsd !== null} />
              ))}
              {people.length === 0 && <Row label={query ? 'No one matches.' : none} />}
            </Section>
            {b.canGrant && admins.length > 0 && (
              <Section title="Who can change limits" anchor="limit-managers" hint="Owners always can. Choose which admins can too." action={save.status}>
                {admins.map((p) => (
                  <Row key={p.userId} label={p.name}>
                    <Switch label={`${p.name} can change limits`} checked={p.limitManager} disabled={save.busy} onCheckedChange={(allowed) => void save.save(() => call('usage.setLimitManager', { userId: p.userId, allowed }))} />
                  </Row>
                ))}
              </Section>
            )}
          </>
        )
      }}
    </Loaded>
  )
}
