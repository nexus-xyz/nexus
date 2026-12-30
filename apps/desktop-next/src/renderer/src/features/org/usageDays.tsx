import { useQuery } from '@tanstack/react-query'
import { type ReactNode, useLayoutEffect, useState } from 'react'
import { cn } from '@/lib/cn'
import { scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { replaceRoute, useRoute } from '@/models/navigation'
import { Button, Dialog, FieldLabel, Input, Select, Tooltip } from '@/ui'
import { askedOf } from './usageAsked'
import type { Part } from './usageGroups'

// What the tabs of Usage share: the days they are about, the bars of a figure by day, and the figures in a line.

/** Days up to today, this calendar month, an earlier one as `YYYY-MM`, or chosen days as `from..to`. */
export type Range = '7d' | 'month' | '30d' | '90d' | `${number}-${number}` | `${string}..${string}`
const RANGES: { value: Range; label: string }[] = [
  { value: '7d', label: 'Last 7 days' },
  { value: 'month', label: 'This month' },
  { value: '30d', label: 'Last 30 days' },
  { value: '90d', label: 'Last 90 days' },
]
const iso = (d: Date) => d.toISOString().slice(0, 10)
const DAY = 86_400_000
/** The 1st of the month `back` months before the one of `at`, in UTC. */
const first = (at: Date, back: number) => new Date(Date.UTC(at.getUTCFullYear(), at.getUTCMonth() - back, 1))

/** The range's days in UTC, and the days it compares against, as the website counts them: a month against the month
 * before it (the same days of it while the month runs), a number of days against as many before them. */
export function span(range: Range, now = new Date()) {
  const today = iso(now)
  if (range.includes('..')) {
    const [from = '', to = ''] = range.split('..')
    const length = Math.round((Date.parse(to) - Date.parse(from)) / DAY) + 1
    const back = (day: string) => iso(new Date(Date.parse(day) - length * DAY))
    return { from, to, previous: { from: back(from), to: back(to) } }
  }
  if (!range.endsWith('d')) {
    const start = range === 'month' ? first(now, 0) : new Date(`${range}-01T00:00:00Z`)
    const end = iso(new Date(first(start, -1).getTime() - DAY))
    const before = iso(new Date(start.getTime() - DAY))
    // A month that still runs compares with as many days of the month before: against all of it, the figure misleads.
    const same = iso(new Date(first(start, 1).getTime() + (now.getUTCDate() - 1) * DAY))
    return { from: iso(start), to: end < today ? end : today, previous: { from: iso(first(start, 1)), to: end > today && same < before ? same : before } }
  }
  const days = Number.parseInt(range)
  const before = (n: number) => iso(new Date(now.getTime() - n * DAY))
  return { from: before(days - 1), to: today, previous: { from: before(2 * days - 1), to: before(days) } }
}

/** Each day from `from` to `to`: the server leaves out a day without a call, and a chart does not. */
export function everyDay(from: string, to: string, days: readonly { date: string; spentUsd: number }[]) {
  const spent = new Map(days.map((d) => [d.date, d.spentUsd]))
  const length = Math.round((Date.parse(to) - Date.parse(from)) / DAY) + 1
  return Array.from({ length }, (_, i) => {
    const date = iso(new Date(Date.parse(from) + i * DAY))
    return { date, value: spent.get(date) ?? 0 }
  })
}

/** The earlier months of the last year in which something was spent, newest first. */
export function monthsWithSpend(days: readonly { date: string; spentUsd: number }[], now = new Date()) {
  const current = iso(now).slice(0, 7)
  const spent = new Set(days.filter((one) => one.spentUsd > 0).map((one) => one.date.slice(0, 7) as Range))
  return [...spent].filter((month) => month < current).sort().reverse()
}
const monthLabel = (month: string) => new Date(`${month}-01T00:00:00Z`).toLocaleDateString('en-US', { month: 'long', year: 'numeric', timeZone: 'UTC' })
/** The range's own days, as a call takes them. */
export const daysOf = (range: Range) => {
  const { from, to } = span(range)
  return { from, to }
}

/** `status`, `agent` and `via` are the words Gateway has for them. */
export type CallFilters = { model?: string; provider?: string; person?: string; day?: string; product?: string; team?: string; session?: string; status?: string; agent?: string; via?: string }
/** `teams`: every team by itself, whatever it is under. */
export type By = 'model' | 'team' | 'teams' | 'person' | 'provider' | 'product' | 'key'
/** The days, and the calls that a day, a model, a team and so on was pressed for. */
export const useView = scopedStore<{ range: Range; filters: CallFilters; /** The Calls tab shows agent sessions in place of calls. */ runs?: boolean; by?: By; /** Only the person's own calls. */ mine?: boolean; /** The one call that an address asks for. */ call?: string }>(() => ({ range: 'month', filters: {} }))

/** Does what the address asks (`?month=2026-11&by=team`), once, and takes it out of the address. */
export function useAsked() {
  const { name, params } = useRoute()
  const { section = '', row, ...rest } = params as { section?: string; row?: string }
  const asked = name === 'settings' ? askedOf(rest, section) : undefined
  // Before the first read, which would be of other days.
  useLayoutEffect(() => {
    if (!asked) return
    const { team, ...view } = asked
    useView.setState(view)
    const to = team ? `team:${team}` : row
    replaceRoute('settings', { section, ...(to && { row: to }) })
  })
}

const TODAY = 'today'
const YESTERDAY = 'yesterday'
const CHOOSE = 'choose'
const daysLabel = (from: string, to: string) => new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' }).formatRange(new Date(from), new Date(to))

/** `one`: a single day can be picked too, where the page keeps that apart from the range. */
export function RangeSelect({ one, className }: { one?: { day?: string; pick(day?: string): void }; className?: string } = {}) {
  const [choosing, setChoosing] = useState(false)
  const range = useView((s) => s.range)
  const year = useQuery({ queryKey: ['usage', 'months'], queryFn: () => call('usage.report', { from: iso(first(new Date(), 11)), to: iso(new Date()), groupBy: 'model' }) })
  // The picked month stays listed while the year's answer is on its way.
  const months = new Set([...monthsWithSpend(year.data?.days ?? []), ...(/^\d{4}-\d{2}$/.test(range) ? [range] : [])])
  const today = new Date()
  const single = { [TODAY]: iso(today), [YESTERDAY]: iso(new Date(today.getTime() - DAY)) }
  const day = one?.day
  const value = day ? (Object.keys(single).find((key) => single[key as keyof typeof single] === day) ?? day) : range
  const { from, to } = span(range)
  const pick = (value: string) => {
    if (value === CHOOSE) return setChoosing(true)
    if (value in single) return one?.pick(single[value as keyof typeof single])
    if (value === day) return
    useView.setState({ range: value as Range })
    if (day) one?.pick()
  }
  return (
    <>
      <Select
        label="Time range"
        className={className}
        value={value}
        onValueChange={pick}
        options={[
          ...(one ? [{ value: TODAY, label: 'Today' }, { value: YESTERDAY, label: 'Yesterday' }] : []),
          ...(day && value === day ? [{ value: day, label: daysLabel(day, day) }] : []),
          ...RANGES,
          ...[...months].sort().reverse().map((value) => ({ value, label: monthLabel(value) })),
          ...(range.includes('..') ? [{ value: range, label: daysLabel(from, to) }] : []),
          { value: CHOOSE, label: 'Choose days…' },
        ]}
      />
      {choosing && (
        <ChooseDays
          from={day ?? from}
          to={day ?? to}
          close={() => setChoosing(false)}
          pick={(range) => {
            useView.setState({ range })
            if (day) one?.pick()
          }}
        />
      )}
    </>
  )
}

function ChooseDays({ from, to, close, pick }: { from: string; to: string; close(): void; pick(range: Range): void }) {
  const [days, setDays] = useState({ from, to })
  const today = iso(new Date())
  const wrong = !days.from || !days.to ? 'Choose both days.' : days.from > days.to ? 'The first day is after the last one.' : days.to > today ? 'The last day is still to come.' : ''
  const field = (name: 'from' | 'to', label: string) => (
    <FieldLabel label={label}>
      <Input type="date" max={today} value={days[name]} onChange={(e) => setDays({ ...days, [name]: e.target.value })} />
    </FieldLabel>
  )
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Choose days"
      cancel="Cancel"
      footer={
        <Button
          variant="primary"
          disabled={!!wrong}
          onClick={() => {
            pick(`${days.from}..${days.to}`)
            close()
          }}
        >
          Show
        </Button>
      }
    >
      <div className="grid grid-cols-2 gap-3">
        {field('from', 'First day')}
        {field('to', 'Last day')}
      </div>
      <p role="status" className="text-hint text-muted-foreground">
        {wrong || 'Days are in UTC.'}
      </p>
    </Dialog>
  )
}

const short = (date: string) => new Date(date).toLocaleDateString(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' })

export interface Bar {
  date: string
  /** Null: not counted. */
  value: number | null
  /** What it is made of, from the foot up. */
  parts?: readonly (Part & { value: number })[]
}

/** The names of a stack's colours. */
export const Legend = ({ parts }: { parts: readonly Part[] }) => (
  <ul aria-label="Colors" className="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
    {parts.map((p) => (
      <li key={p.key} className="flex min-w-0 items-center gap-1.5">
        <Dot tone={p.tone} />
        <span className="truncate">{p.label}</span>
      </li>
    ))}
  </ul>
)
export const Dot = ({ tone }: { tone: string }) => <span aria-hidden className={cn('size-2 shrink-0 rounded-full', tone)} />

/** A figure by day, as bars. A day says its date and figure under the pointer and with the keyboard. */
export function Bars({ days, say, none, open, openSays }: { days: readonly Bar[]; say(value: number): string; none: string; open?(day: string): void; openSays?: string }) {
  const max = Math.max(0, ...days.map((d) => d.value ?? 0))
  if (max === 0) return <p className="text-sm text-muted-foreground">{none}</p>
  return (
    <div>
      <ul className="flex h-32 items-end">
        {days.map((d) => {
          const sum = `${short(d.date)} · ${d.value === null ? 'not counted' : say(d.value)}`
          const says = [sum, ...(d.parts ?? []).map((p) => `${p.label} ${say(p.value)}`)].join(', ')
          const bar = (
            <span className={cn('mx-auto flex w-full max-w-8 flex-col-reverse gap-px overflow-hidden rounded-t-xs', !d.parts?.length && 'transition-state bg-icon group-hover:bg-primary', !!d.value && 'min-h-0.5')} style={{ height: `${((d.value ?? 0) / max) * 100}%` }}>
              {d.parts?.map((p) => <span key={p.key} className={cn('min-h-0 shrink', p.tone)} style={{ flexGrow: p.value }} />)}
            </span>
          )
          const box = cn('group flex h-full w-full items-end rounded-xs outline-none hover:bg-hover focus-visible:ring-2 focus-visible:ring-ring', days.length > 45 ? 'px-px' : 'px-0.5')
          return (
            <li key={d.date} className="flex h-full min-w-0 flex-1">
              <Tooltip label={d.parts?.length ? <DayParts sum={sum} parts={d.parts} say={say} /> : sum} side="top" delay={0}>
                {open ? (
                  <button type="button" aria-label={`${says}. ${openSays}`} onClick={() => open(d.date)} className={box}>
                    {bar}
                  </button>
                ) : (
                  <div role="img" aria-label={says} tabIndex={0} className={box}>
                    {bar}
                  </div>
                )}
              </Tooltip>
            </li>
          )
        })}
      </ul>
      <div aria-hidden className="mt-1.5 flex justify-between text-xs text-faint">
        <span>{short(days[0]!.date)}</span>
        {days.length > 1 && <span>{short(days.at(-1)!.date)}</span>}
      </div>
    </div>
  )
}

/** A day under the pointer: its sum, then each part, in the order they stand on each other. */
const DayParts = ({ sum, parts, say }: { sum: string; parts: NonNullable<Bar['parts']>; say(value: number): string }) => (
  <span className="grid gap-1 py-0.5 tabular-nums">
    <span>{sum}</span>
    {[...parts].reverse().map((p) => (
      <span key={p.key} className="flex items-center gap-1.5 text-muted-foreground">
        <Dot tone={p.tone} />
        <span className="max-w-48 truncate">{p.label}</span>
        <span className="ml-auto pl-3">{say(p.value)}</span>
      </span>
    ))}
  </span>
)

/** How a figure went over the days, as a line in a row of a table. Its numbers are in the chart over it. */
export function Trend({ values }: { values: readonly number[] }) {
  const max = Math.max(...values)
  if (values.length < 2 || max <= 0) return null
  const points = values.map((v, at) => `${((at / (values.length - 1)) * 62 + 1).toFixed(1)},${(15 - (v / max) * 14).toFixed(1)}`).join(' ')
  return (
    <svg aria-hidden width={64} height={16} viewBox="0 0 64 16" className="inline-block text-icon">
      <polyline points={points} fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  )
}

export type Fact = readonly [label: string, value: string, beside?: ReactNode]
/** Figures side by side. One without a value is left out: it is not known, which is not 0. */
export const Facts = ({ facts }: { facts: readonly (Fact | null | false)[] }) => {
  const known = facts.filter((one): one is Fact => !!one)
  if (!known.length) return null
  return (
    <dl
      className={cn(
        '-mx-4 grid overflow-hidden rounded-b-md',
        // More than six figures need a second row even in a full-width card. Leave room for at least two there.
        known.length > 6 ? 'grid-cols-[repeat(auto-fit,minmax(clamp(20%,--spacing(32),100%),1fr))]' : 'grid-cols-[repeat(auto-fit,minmax(min(100%,--spacing(32)),1fr))]',
      )}
    >
      {known.map(([label, value, beside]) => (
        // The first row and column hide their outer rules at the edge of the card.
        <div key={label} className="-mt-px -ml-px border-t border-l border-border px-4 py-3">
          <dt className="text-hint text-muted-foreground">{label}</dt>
          <dd className="mt-0.5 flex flex-wrap items-baseline gap-x-2">
            <span className="font-mono text-title text-foreground tabular-nums">{value}</span>
            {beside && <span className="text-xs text-faint">{beside}</span>}
          </dd>
        </div>
      ))}
    </dl>
  )
}
