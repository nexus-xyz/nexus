import type { Row } from '@/models/sessions'
import { duration } from '@/lib/format'
import { toolKind } from '@/lib/toolWords'

// What a folded card has to know of its steps: whether one went wrong, and how long they took. The rest is in toolResult.ts,
// which comes with the rows.

/** Steps of ordinary work: an agent runs a test to see it fail, or looks for a file that is not there, and goes on. */
const ROUTINE = new Set(['command', 'read', 'search', 'find', 'web'])
/** The agent held a tool wrong, such as an edit of a file that it had not read. It does it again. */
const MISUSED = /^\s*<tool_use_error>/
/** Whether a call that failed is news for the person. */
export const isBad = (row: Row) => row.kind === 'tool' && row.state === 'failed' && !ROUTINE.has(toolKind(row.name)) && !MISUSED.test(row.output ?? '')

/** Less than this is no time to a person, in ms. */
const NOTICED = 100
/** "0.8 s", "1.2 s", "2 min 4 s". Undefined: too short to say, or not known. */
export const tookOf = (ms: number | undefined) => (ms === undefined || ms < NOTICED ? undefined : ms < 9_950 ? `${(ms / 1000).toFixed(1).replace(/\.0$/, '')} s` : duration(ms))

/** How long the calls took together. Those that ran at once count once, and what lies between them is not theirs. */
export function tookTogether(rows: readonly Row[]): number | undefined {
  const spans = rows.flatMap((row) => (row.kind === 'tool' && row.began !== undefined && row.ms !== undefined ? [[row.began, row.began + row.ms] as const] : [])).sort(([a], [b]) => a - b)
  if (!spans.length) return undefined
  let [sum, until] = [0, -Infinity]
  for (const [from, to] of spans) {
    sum += Math.max(0, to - Math.max(from, until))
    until = Math.max(until, to)
  }
  return sum
}
