import type { Run, RunEvent } from '@shared/rest/bots'
import { type Row, Timeline } from '@/models/sessions/timeline'

// What a run did, as rows of a transcript. A port of crates/nexus-desktop-pages/src/bots/run_blocks.rs.

const OMITTED = "Some steps weren't saved."
/** How Claude Code words a refused call to a model in its answer. */
const API_ERROR = 'API Error:'
/** An approval shows on the run's state: it is not a row that a person could answer here. */
const NOT_ROWS = new Set(['approval', 'approvalResolved', 'queueCancel', 'queueEdit', 'queueDropped', 'queueMove', 'queueNoticeHold', 'rewind'])

/** The first message is the prompt that Gateway made of the person's words and the bot's job: the person's own stands for it. */
export function rowsOf(events: readonly RunEvent[], run: Pick<Run, 'reason'>): readonly Row[] {
  const prompt = events.findIndex(({ body }) => body?.kind === 'user')
  const kept = events.filter(({ body }, at) => at !== prompt && !NOT_ROWS.has(String(body?.kind)))
  const log = new Timeline()
  // A timeline counts on numbers without a gap.
  log.read(kept.map(({ at, body }, n) => ({ seq: n + 1, at: new Date(at).toISOString(), event: (body ?? { kind: 'notice', text: OMITTED }) as { kind: string } })))
  const rows = withoutOutcome(log.rows)
  return run.reason?.code === 'budget_limit' ? withoutBudget(rows) : rows
}

/** The line that ends each of a bot's turns is for Gateway, which reads the run's outcome from it. */
const OUTCOME = /^\s*OUTCOME:/
/** Only in the bot's own words: a subagent's, under its call, stay. */
function withoutOutcome(rows: readonly Row[]): readonly Row[] {
  if (!rows.some((row) => row.kind === 'text' && row.text.includes('OUTCOME:'))) return rows
  return rows.flatMap((row) => {
    if (row.kind !== 'text') return row
    const text = row.text.split('\n').filter((line) => !OUTCOME.test(line)).join('\n').trimEnd()
    return text ? { ...row, text } : []
  })
}

/** One note under the run says that the budget refused it. Its raw errors would say it again. */
function withoutBudget(rows: readonly Row[]): readonly Row[] {
  const errors = rows.flatMap((row) => (row.kind === 'note' && row.tone === 'error' ? [row.text] : []))
  return rows.filter((row) => {
    if (row.kind === 'note') return row.tone !== 'error' && !errors.includes(row.text)
    if (row.kind === 'text') return !row.text.trimStart().startsWith(API_ERROR)
    return row.kind !== 'end' || row.status === 'completed'
  })
}

/** The person ended it: its last line says so, and no note does. */
export const stoppedIn = (events: readonly RunEvent[]) => {
  const last = events.at(-1)?.body
  return last?.kind === 'turnEnd' && last.status === 'interrupted'
}
export const endedIn = (events: readonly RunEvent[]) => events.at(-1)?.body?.kind === 'turnEnd'
