import { useQuery } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { Select, Tooltip } from '@/ui'

// What the tabs of Usage share: the days they are about, the bars of a figure by day, and the figures in a line.

/** Days up to today, this calendar month, or an earlier one as `YYYY-MM`. */
export type Range = '7d' | 'month' | '30d' | '90d' | `${number}-${number}`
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

export type CallFilters = { model?: string; person?: string; day?: string; product?: string; team?: string; session?: string }
/** The days, and the calls that a day, a model, a team and so on was pressed for. */
export const useView = scopedStore<{ range: Range; filters: CallFilters; /** The Calls tab shows agent sessions in place of calls. */ runs?: boolean }>(() => ({ range: 'month', filters: {} }))

export function RangeSelect() {
  const range = useView((s) => s.range)
  const year = useQuery({ queryKey: ['usage', 'months'], queryFn: () => call('usage.report', { from: iso(first(new Date(), 11)), to: iso(new Date()), groupBy: 'model' }) })
  // The picked month stays listed while the year's answer is on its way.
  const months = new Set([...monthsWithSpend(year.data?.days ?? []), ...(/^\d{4}-\d{2}$/.test(range) ? [range] : [])])
  return <Select label="Time range" value={range} onValueChange={(range) => useView.setState({ range })} options={[...RANGES, ...[...months].sort().reverse().map((value) => ({ value, label: monthLabel(value) }))]} />
}

const short = (date: string) => new Date(date).toLocaleDateString(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' })

/** A figure by day, as bars. A day says its date and figure under the pointer and with the keyboard. Null: not counted. */
export function Bars({ days, say, none, open, openSays }: { days: readonly { date: string; value: number | null }[]; say(value: number): string; none: string; open?(day: string): void; openSays?: string }) {
  const max = Math.max(0, ...days.map((d) => d.value ?? 0))
  if (max === 0) return <p className="text-sm text-muted-foreground">{none}</p>
  return (
    <div>
      <ul className="flex h-32 items-end">
        {days.map((d) => {
          const says = `${short(d.date)} · ${d.value === null ? 'not counted' : say(d.value)}`
          const bar = <span className={cn('transition-state w-full rounded-xs bg-icon group-hover:bg-primary', !!d.value && 'min-h-0.5')} style={{ height: `${((d.value ?? 0) / max) * 100}%` }} />
          const box = cn('group flex h-full w-full items-end rounded-xs outline-none hover:bg-hover focus-visible:ring-2 focus-visible:ring-ring', days.length > 45 ? 'px-px' : 'px-0.5')
          return (
            <li key={d.date} className="flex h-full min-w-0 flex-1">
              <Tooltip label={says} side="top" delay={0}>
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

export type Fact = readonly [label: string, value: string, beside?: ReactNode]
/** Figures side by side. One without a value is left out: it is not known, which is not 0. */
export const Facts = ({ facts }: { facts: readonly (Fact | null | false)[] }) => {
  const known = facts.filter((one): one is Fact => !!one)
  if (!known.length) return null
  return (
    <dl className="-mx-4 flex flex-wrap overflow-hidden rounded-b-md">
      {known.map(([label, value, beside]) => (
        // The rule before the first in a line falls outside the card.
        <div key={label} className="-ml-px min-w-32 flex-1 border-l border-border px-4 py-3">
          <dt className="text-hint text-muted-foreground">{label}</dt>
          <dd className="mt-0.5 flex flex-wrap items-baseline gap-x-2">
            <span className="text-md font-medium text-foreground tabular-nums">{value}</span>
            {beside && <span className="text-xs text-faint">{beside}</span>}
          </dd>
        </div>
      ))}
    </dl>
  )
}
