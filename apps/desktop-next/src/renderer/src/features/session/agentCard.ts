import type { Row } from '@/models/sessions'
import { askedOf, toolTarget, toolWords } from '@/lib/toolWords'
import { callNow, liveCall } from './callWords'
import type { CardState } from './subsessions'

// What the card of a sub-agent says (components/AgentCard.tsx). Closed, it is one line whatever the sub-agent does:
// the call that runs, what it asks, how it failed, or the first sentence of its report.

type ToolRow = Extract<Row, { kind: 'tool' }>

/** A call that started a sub-agent in this session: Claude Code's Task, which newer versions call Agent. */
export const isAgentCall = (row: Row): boolean => row.kind === 'tool' && (row.name === 'Task' || row.name === 'Agent')

/** Its steps and theirs, in order, each before its own. */
function stepsOf(rows: readonly Row[]): ToolRow[] {
  return rows.flatMap((row) => (row.kind === 'tool' ? [row, ...stepsOf(row.children)] : []))
}

/** The step of the sub-agent, or of one it started, that waits for the person. */
export const waitingStep = (row: ToolRow) => stepsOf(row.children).findLast((step) => step.state === 'waiting')
/** The step of the sub-agent, or of one it started, that runs now. */
export const runningStep = (row: ToolRow) => stepsOf(row.children).findLast((step) => step.state === 'running')

/** How the sub-agent stands. One whose step waits for the person needs them, though the call itself still runs. */
export function agentState(row: ToolRow): CardState {
  if (row.state === 'waiting' || waitingStep(row)) return 'needs'
  if (row.state === 'running') return 'running'
  if (row.state === 'failed') return 'failed'
  if (row.state === 'stopped' || row.state === 'denied') return 'stopped'
  return 'completed'
}

/** The first sentence of a text, from its first line that says something, without the marks of Markdown before it. */
export function firstSentence(text: string): string {
  const line = text.split('\n').find((one) => one.trim())?.replace(/^[#>\-*\s]+/, '').trim() ?? ''
  return /^.*?[.!?](?=\s|$)/.exec(line)?.[0] ?? line
}

/** What the sub-agent reported at its end, or the error it failed with. */
export const reportOf = (row: ToolRow) => row.output?.trim() || undefined

/** The closed card's line, as `liveCall` text: it fades from one to the next. */
export function agentLine(row: ToolRow): string {
  const state = agentState(row)
  // Its state word ("Needs input") is beside the line: the line says what it wants.
  if (state === 'needs') {
    const step = waitingStep(row)
    return step ? liveCall(`Wants to ${toolWords(step.name, step.input).wants}`, toolTarget(askedOf(step.name, step.input))) : liveCall('')
  }
  if (state === 'running') {
    const step = runningStep(row)
    return step ? callNow(step) : liveCall(row.children.length ? 'Thinking…' : 'Starting…')
  }
  const report = firstSentence(reportOf(row) ?? '')
  return liveCall(state === 'completed' ? report || 'Done' : report)
}
