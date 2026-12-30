import type { By, CallFilters, Range } from './usageDays'

// What an address asks of Usage, in the names the website always had: `?month=2026-11&by=team`, `?from=…&to=…&status=failed`.
// Links in reports, emails and Slack messages have them.

const DAY = /^\d{4}-\d{2}-\d{2}$/
const FILTERS = ['model', 'provider', 'person', 'product', 'team', 'session', 'status', 'agent', 'via'] as const
const NAMES = ['days', 'month', 'from', 'to', 'by', 'under', 'depth', 'people', 'view', 'call', 'tab', ...FILTERS]
const BYS: readonly By[] = ['model', 'team', 'person', 'provider', 'product', 'key']

export interface Asked {
  range?: Range
  by?: By
  /** Only the person's own calls. */
  mine?: boolean
  /** The team that Usage is held to. */
  team?: string
  filters?: CallFilters
  runs?: boolean
  /** One call to open. */
  call?: string
}

function rangeOf(of: Record<string, string>, today: string): Range | undefined {
  const { from = '', to = '', month = '', days = '' } = of
  if (DAY.test(from) || DAY.test(to)) {
    // One end alone: up to today, or that one day.
    const [first, last] = [DAY.test(from) ? from : to, DAY.test(to) ? to : today]
    return first <= last ? `${first}..${last}` : `${last}..${first}`
  }
  if (/^\d{4}-(0[1-9]|1[0-2])$/.test(month)) return month === today.slice(0, 7) ? 'month' : (month as Range)
  return days === '7' || days === '30' || days === '90' ? `${days}d` : undefined
}

/** What the address asks of the page `section`. Undefined: nothing. */
export function askedOf(params: Record<string, string | undefined>, section: string, today = new Date().toISOString().slice(0, 10)): Asked | undefined {
  const of = Object.fromEntries(Object.entries(params).filter((one): one is [string, string] => NAMES.includes(one[0]) && !!one[1]))
  if (!Object.keys(of).length) return undefined
  const range = rangeOf(of, today)
  if (section === 'usage-calls') {
    const filters = Object.fromEntries(FILTERS.filter((name) => of[name]).map((name) => [name, of[name]])) as CallFilters
    // One day is a filter of its own here: a bar of the chart sets it too.
    const day = of.from && of.from === of.to && DAY.test(of.from) ? of.from : undefined
    return { ...(range && !day && { range }), filters: { ...filters, ...(day && { day }) }, runs: of.view === 'sessions', ...(of.call && { call: of.call }) }
  }
  const team = of.under ?? of.team
  // Only what the website had: an unknown word is the page as it always starts.
  const by = of.by === 'team' && !of.under && of.depth && of.depth !== '1' ? ('teams' as const) : BYS.find((one) => one === of.by) ?? (of.under ? ('team' as const) : undefined)
  return { ...(range && { range }), ...(by && { by }), ...(of.person === 'me' && { mine: true }), ...(section === 'usage' && team && team !== 'unassigned' && { team }) }
}
