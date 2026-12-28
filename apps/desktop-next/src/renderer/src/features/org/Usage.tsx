import { useQuery } from '@tanstack/react-query'
import { type ReactNode, useState } from 'react'
import { cn } from '@/lib/cn'
import { confirm, Figure, Loaded, Row, Section, Table, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { replaceRoute, useNavigation } from '@/models/navigation'
import { call } from '@/services/platform'
import { Button, Input, SearchField, Select, Switch } from '@/ui'
import type { Budgets, Report, Spend } from '@shared/rest/usage'
import { count, estimateOf, isUsd, resetDay, tokens, usd } from './format'
import { movers } from './movers'
import { TeamBudgets } from './TeamBudgets'
import { ProductBudgets } from './ProductBudgets'
import { Bars, type CallFilters, everyDay, Facts, type Range, RangeSelect, span, useView } from './usageDays'
import { Export } from './UsageExport'
import { ActivePeople, useAgentUsage } from './UsageMore'

/** The words of the organization's budget period, as GPUI says them (usage/format.rs `BudgetPeriod`). */
const PERIODS = {
  day: { spent: 'Spent today', budget: 'daily', name: 'day' },
  week: { spent: 'Spent this week', budget: 'weekly', name: 'week' },
  month: { spent: 'Spent this month', budget: 'monthly', name: 'month' },
}

const openCalls = (filters: CallFilters) => {
  useView.setState({ runs: false, filters })
  replaceRoute('settings', { section: 'usage-calls' })
}
const openTeam = (team: string) => replaceRoute('settings', { section: 'usage', row: `team:${team}` })

/** The budget, then what was spent in some days, then who or what spent it. */
export function Usage() {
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
      {!team && (
        <>
          {figure}
          <Spent range={range} said={spend.data?.spentUsd} days={<RangeSelect />} />
        </>
      )}
      <Breakdown key={team ?? ''} range={range} team={team} days={team && <RangeSelect />} />
      {!team && <Movers range={range} />}
      {!team && <ActivePeople />}
    </>
  )
}

type By = 'team' | 'person' | 'model' | 'product' | 'key'

const useReport = (range: Range, groupBy: By, team?: string, previous = false) =>
  useQuery({
    queryKey: ['usage', range, groupBy, team, previous],
    queryFn: () => {
      const { from, to, previous: before } = span(range)
      // Teams roll up what is under them, as on the website. Inside a team, "by team" is the teams under it.
      const of = groupBy !== 'team' ? { ...(team && { team }) } : team ? { under: team } : { depth: 1 as const }
      return call('usage.report', { from, to, ...(previous && before), groupBy, ...of })
    },
  })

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

/** The month's end at the pace so far (GPUI's `budget_pace`): none without a monthly budget. */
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

/** A member is told what is left for them: the tightest of the caps on them, the figure the next refusal gives. */
function Left({ spend: s }: { spend: Spend }) {
  const { name } = PERIODS[s.period]
  // Their own limit is one of those caps. Without the answer the figure above still holds.
  const own = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets') }).data
  const me = own?.scope === 'own' ? own.people[0] : undefined
  return (
    <Section>
      <Figure
        value={s.remainingUsd === null ? 'No limit' : usd(Math.max(0, s.remainingUsd))}
        of={
          s.remainingUsd === null
            ? 'You have no spending limit here.'
            : s.remainingUsd > 0
              ? `left for you this ${name}${s.resetsAt ? ` · resets ${resetDay(s.resetsAt)}` : ''}`
              : `Used up. New calls are blocked ${s.resetsAt ? `until ${resetDay(s.resetsAt)}` : `for the rest of the ${name}`}, unless an owner or admin raises your limit. Your own plans and keys keep working.`
        }
      >
        {me && <p className="mt-1 text-hint text-muted-foreground">{me.limitUsd === null ? `You spent ${usd(me.spentUsd)} this month. You have no limit of your own.` : `You spent ${usd(me.spentUsd)} of your ${usd(me.limitUsd)} limit this month.`}</p>}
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
      <Figure value={usd(s.spentUsd)} of={s.budgetUsd === null ? spent.toLowerCase() : `${spent.toLowerCase()}, of ${whose} ${usd(s.budgetUsd)} ${budget} budget`}>
        {s.budgetUsd === null ? (
          <p className="mt-1 text-hint text-muted-foreground">No {budget} budget is set. Set one in Budgets.</p>
        ) : (
          <>
            <div role="meter" aria-label="Budget used" aria-valuemin={0} aria-valuemax={s.budgetUsd} aria-valuenow={s.spentUsd} className="mt-3 mb-2.5 h-2 overflow-hidden rounded-full bg-muted">
              <div className={cn('h-full rounded-full', s.spentUsd >= s.budgetUsd ? 'bg-destructive' : s.spentUsd > s.budgetUsd * 0.8 ? 'bg-waiting' : 'bg-primary')} style={{ width: `${Math.min(100, (s.spentUsd / (s.budgetUsd || 1)) * 100)}%` }} />
            </div>
            <div className="flex flex-wrap justify-between gap-x-4 text-hint text-muted-foreground tabular-nums">
              <span>
                {usd(left)} left · {usd(s.reservedUsd)} reserved for calls in progress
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

/** The days' spend and calls. `said`: a sum that stands over it already. */
function Spent({ range, said, days }: { range: Range; said?: number; days: ReactNode }) {
  const report = useReport(range, 'model')
  const before = useReport(range, 'model', undefined, true).data
  // Of the coding agents' sessions.
  const people = useAgentUsage().data?.people ?? null
  const facts = (r: Report) =>
    [
      ['Calls', count(r.calls), versus(r.calls, before?.calls)],
      ['Failed', count(r.failed), versus(r.failed, before?.failed)],
      ['Blocked by limits', count(r.refused), [r.stoppedUsd > 0 && `${usd(r.stoppedUsd)} stopped`, versus(r.refused, before?.refused)].filter(Boolean).join(' · ')],
      ['Tokens', tokens(r.inputTokens + r.outputTokens), `${tokens(r.outputTokens)} output`],
      people !== null && (['Active people', count(people)] as const),
    ] as const
  return (
    <Section title="Spend" action={days} foot={report.data && 'Days are in UTC.'}>
      <Loaded query={report} what="the usage">
        {(r) => (
          <>
            <Days report={r} range={range} said={said === r.spentUsd} change={before?.spentUsd && versus(r.spentUsd, before.spentUsd) ? `${versus(r.spentUsd, before.spentUsd)} against ${against(range)}` : ''} open={(day) => openCalls({ day })} />
            <Facts facts={facts(r)} />
          </>
        )}
      </Loaded>
    </Section>
  )
}

/** Spend by day, as bars. A day says its date and amount under the pointer and with the keyboard. */
function Days({ report, range, said, change, open }: { report: Report; range: Range; said: boolean; change: string; open?(day: string): void }) {
  const { from, to } = span(range)
  const sum = [!said && usd(report.spentUsd), change].filter(Boolean)
  return (
    <div className="py-4">
      {sum.length > 0 && (
        <p className="mb-3 flex items-baseline gap-2 tabular-nums">
          {!said && <span className="text-md font-medium text-foreground">{usd(report.spentUsd)}</span>}
          <span className="text-xs text-faint">{change}</span>
        </p>
      )}
      <Bars days={report.days.length ? everyDay(from, to, report.days) : []} say={usd} none="No spend in these days." open={open} openSays="See its calls" />
    </div>
  )
}

function Groups({ report, what, open }: { report: Report; what: string; open?(key: string): (() => void) | undefined }) {
  return (
    <Table
      label={`Spend by ${what.toLowerCase()}`}
      rows={report.groups}
      rowKey={(g) => g.key}
      empty="No spend in this period. Usage billed through Nexus shows here."
      columns={[
        {
          head: what,
          grow: true,
          cell: (g) => {
            const go = open?.(g.key)
            const name = g.direct ? `${g.label} itself` : g.label
            return go && !g.direct ? (
              <Button size="sm" variant="ghost" className="-ml-2.5 max-w-[calc(100%+0.625rem)] min-w-0" title={name} aria-label={`${what === 'Team' && g.key !== 'unassigned' ? 'People' : 'Calls'} of ${g.label}`} onClick={go}>
                <span className="fade-end min-w-0">{name}</span>
              </Button>
            ) : (
              name
            )
          },
        },
        { head: 'Share', end: true, cell: (g) => `${Math.round(g.share * 100)}%` },
        { head: 'Calls', end: true, cell: (g) => count(g.calls) },
        { head: 'Errors', end: true, cell: (g) => count(g.failed) },
        { head: 'Tokens in / out', end: true, wide: true, cell: (g) => `${count(g.inputTokens)} / ${count(g.outputTokens)}` },
        { head: 'Per call', end: true, cell: (g) => (g.calls ? usd(g.spentUsd / g.calls) : '–') },
        { head: 'Spent', end: true, cell: (g) => usd(g.spentUsd) },
      ]}
    />
  )
}

const BY = [
  { value: 'model' as const, label: 'By model' },
  { value: 'team' as const, label: 'By team' },
  { value: 'person' as const, label: 'By person' },
  { value: 'product' as const, label: 'By product' },
  { value: 'key' as const, label: 'By API key' },
]
const WHAT = { model: 'Model', team: 'Team', person: 'Person', product: 'Product', key: 'API key' }

function Breakdown({ range, team, days }: { range: Range; team?: string; days?: ReactNode }) {
  const [by, setBy] = useState<(typeof BY)[number]['value']>(team ? 'person' : 'model')
  const report = useReport(range, by, team)
  /** A team opens its people, anything else its calls. What stands for several, or for no one, opens nothing. */
  const opens = (key: string) => {
    // Calls can't be picked by their key.
    if (by === 'key' || key === 'others' || (key === 'unassigned' && by !== 'team')) return
    if (by === 'team' && key !== 'unassigned') return () => openTeam(report.data?.groups.find((g) => g.key === key)?.slug ?? key)
    return () => openCalls({ team, [by]: key })
  }
  return (
    <Section
      title="Spend breakdown"
      hint={team ? `Only the team ${team} and the teams under it.` : undefined}
      anchor="breakdown"
      action={
        <div className="flex items-center gap-2">
          {team && (
            <Button size="sm" variant="ghost" onClick={() => replaceRoute('settings', { section: 'usage' })}>
              All teams
            </Button>
          )}
          <Export name="usage" params={{ what: 'analytics/usage', from: span(range).from, to: span(range).to, groupBy: by, ...(team && { team }) }} />
          {days}
          <Select label="Group by" value={by} onValueChange={(v) => setBy(v as typeof by)} options={BY} />
        </div>
      }
    >
      <Loaded query={report} what="the usage">
        {(r) => <Groups report={r} what={WHAT[by]} open={opens} />}
      </Loaded>
    </Section>
  )
}

/** One budget: its amount, a field to change it, and a question before the change. */
function Amount({ label, hint, value, lock, what, per = 'month', period, removeLabel, onSave }: { label: string; hint?: string; value: number | null; lock?: string | false; what: string; per?: string; /** A budget whose period is chosen with it. */ period?: Spend['period']; removeLabel?: string; onSave(usd: string | null, period?: Spend['period']): Promise<unknown> }) {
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
    <Row label={label} hint={hint} lock={lock}>
      {text === null ? (
        <>
          <span className="text-sm text-foreground">{value === null ? 'No limit' : usd(value)}</span>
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

/** At, or four fifths of the way there, counting what is held (GPUI's `LimitState`). */
const nearLimit = (p: PersonBudget) => !p.atLimit && !!p.limitUsd && (p.spentUsd + p.reservedUsd) * 5 >= p.limitUsd * 4
const FILTERS: [LimitFilter, string, (p: PersonBudget) => boolean, string][] = [
  ['all', 'All', () => true, 'No one is in the organization yet.'],
  ['near', 'Near limit', nearLimit, 'No one is near their limit.'],
  ['at', 'At limit', (p) => p.atLimit, 'No one is at their limit.'],
  ['own', 'Own limit', (p) => p.source === 'own', 'No one has a limit of their own.'],
]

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
        const people = b.people.filter((p) => keep(p) && p.name.toLowerCase().includes(query.toLowerCase()))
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
                <Amount key={p.userId} label={p.name} hint={`${usd(p.spentUsd)} this month${p.atLimit ? ' · at their limit' : nearLimit(p) ? ' · near their limit' : ''}${p.source === 'own' ? ' · own limit' : ''}`} what={`the limit of ${p.name}`} value={p.limitUsd} lock={lock} removeLabel={p.source === 'own' && b.personDefaultUsd !== null ? 'Use default' : undefined} onSave={(usd) => call('usage.setPersonBudget', { userId: p.userId, usd })} />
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
