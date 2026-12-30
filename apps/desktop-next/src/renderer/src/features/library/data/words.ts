import { age } from '@/lib/format'
import type { PageQuery, QueryParam } from '@shared/rest/pageData'

/** How often rows can be read again: from the least to the most that Nexus takes. */
const TIMES = [60, 300, 900, 3_600, 21_600, 86_400]

export function every(seconds: number): string {
  const [count, unit] = seconds % 86_400 === 0 ? [seconds / 86_400, 'day'] : seconds % 3_600 === 0 ? [seconds / 3_600, 'hour'] : seconds % 60 === 0 ? [seconds / 60, 'minute'] : [seconds, 'second']
  return count === 1 ? `Every ${unit}` : `Every ${count} ${unit}s`
}
/** Its own time is a choice too, also when it is none of ours. */
export const timesFor = (seconds: number) => [...new Set([...TIMES, seconds])].sort((a, b) => a - b).map((one) => ({ value: String(one), label: every(one) }))

export const nameOf = (connector: string | undefined) => ({ postgres: 'Postgres', snowflake: 'Snowflake' })[connector ?? ''] ?? connector ?? ''
export const takes = ({ name, type, default: value }: QueryParam) => `${name} (${type}${value === undefined ? '' : `, ${wordsOf(value)} by default`})`

/** When its rows are from, and for the owner how many. Empty: it has none, and says so in another way. */
export function lastRead({ readAt, rowCount, refreshSeconds, waits }: PageQuery, now: number): string {
  if (!readAt) return waits ? '' : 'Not read yet'
  const ago = age(Date.parse(readAt), now)
  return [ago === 'now' ? 'Read just now' : `Read ${ago} ago`, rowCount !== undefined && (rowCount === 1 ? '1 row' : `${rowCount} rows`), every(refreshSeconds).toLowerCase()].filter(Boolean).join(' · ')
}

export function wordsOf(cell: unknown): string {
  if (cell === null || cell === undefined) return ''
  if (typeof cell !== 'object') return String(cell)
  const { bytes } = cell as { bytes?: unknown }
  return typeof bytes === 'number' ? `${bytes} bytes` : JSON.stringify(cell)
}

/** What it runs with when nobody says it. Undefined: it takes nothing, or one of them has to be said. */
export function usual(params: readonly QueryParam[]): Record<string, unknown> | undefined {
  if (!params.length || params.some((one) => one.default === undefined)) return undefined
  return Object.fromEntries(params.map((one) => [one.name, one.default]))
}
