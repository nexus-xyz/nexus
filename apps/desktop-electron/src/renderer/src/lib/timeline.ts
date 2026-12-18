import type { StoredEvent } from './types'

// Folds a session's stored events and live drafts into the rows the transcript draws. Subagent work (events with a
// `parent`) stays under its tool call and is not drawn on its own.

export type ToolRow = { type: 'tool'; key: string; name: string; verb: string; summary: string; input: any; output?: string; isError?: boolean; done: boolean }
export type Row =
  | { type: 'user'; key: string; text: string; at: number; from?: string }
  | { type: 'text'; key: string; text: string; streaming: boolean }
  | { type: 'thinking'; key: string; text: string; streaming: boolean }
  | ToolRow
  | { type: 'approval'; key: string; requestId: string; tool: string; input: any; description?: string; decision?: string }
  | { type: 'turn'; key: string; status: string; durationMs?: number; costUsd?: number; error?: string | null }
  | { type: 'notice'; key: string; text: string; error?: boolean }

export type Draft = { id: string; text: string; parent: string | null }

const TOOL_VERBS: Record<string, [done: string, running: string]> = {
  Bash: ['Ran', 'Run'],
  shell: ['Ran', 'Run'],
  Read: ['Read', 'Read'],
  Edit: ['Edited', 'Edit'],
  MultiEdit: ['Edited', 'Edit'],
  Write: ['Wrote', 'Write'],
  Grep: ['Searched', 'Search'],
  Glob: ['Found files', 'Find files'],
  LS: ['Listed', 'List'],
  WebFetch: ['Fetched', 'Fetch'],
  WebSearch: ['Searched the web', 'Search the web'],
  TodoWrite: ['Updated the plan', 'Update the plan'],
  Task: ['Ran a subagent', 'Run a subagent'],
  Agent: ['Ran a subagent', 'Run a subagent'],
}

export function toolVerb(name: string, done: boolean): string {
  const v = TOOL_VERBS[name]
  if (v) return done ? v[0] : v[1]
  return name.startsWith('mcp__') ? name.split('__').slice(1).join(' ') : name
}

export function toolSummary(name: string, input: any): string {
  if (!input || typeof input !== 'object') return typeof input === 'string' ? input : ''
  const pick = input.command ?? input.cmd ?? input.file_path ?? input.path ?? input.pattern ?? input.url ?? input.query ?? input.description ?? input.prompt
  if (Array.isArray(pick)) return pick.join(' ')
  if (typeof pick === 'string') return pick.split('\n')[0]!
  if (name === 'TodoWrite' && Array.isArray(input.todos)) return `${input.todos.length} steps`
  return ''
}

export function buildRows(events: StoredEvent[], drafts: Draft[]): Row[] {
  const rows: Row[] = []
  const tools = new Map<string, ToolRow>()
  const approvals = new Map<string, Extract<Row, { type: 'approval' }>>()
  const textIds = new Set<string>()
  for (const { seq, at, event: e } of events) {
    const key = String(seq)
    if ('parent' in e && e.parent && e.kind !== 'toolResult') continue
    switch (e.kind) {
      case 'user':
        rows.push({ type: 'user', key, text: e.text ?? '', at, from: e.from?.kind === 'session' ? (e.from.title ?? 'another session') : undefined })
        break
      case 'text':
      case 'thinking':
        textIds.add(e.id)
        if (e.text) rows.push({ type: e.kind, key: `${e.kind}:${e.id}`, text: e.text, streaming: false })
        break
      case 'tool': {
        const row: ToolRow = { type: 'tool', key: `tool:${e.id}`, name: e.name, verb: toolVerb(e.name, false), summary: toolSummary(e.name, e.input), input: e.input, done: false }
        tools.set(e.id, row)
        rows.push(row)
        break
      }
      case 'toolResult': {
        const row = tools.get(e.id)
        if (row) {
          row.output = typeof e.output === 'string' ? e.output : JSON.stringify(e.output)
          row.isError = !!e.isError
          row.done = true
          row.verb = toolVerb(row.name, true)
        }
        break
      }
      case 'approval': {
        const row = { type: 'approval' as const, key: `approval:${e.requestId}`, requestId: e.requestId, tool: e.tool, input: e.input, description: e.description }
        approvals.set(e.requestId, row)
        rows.push(row)
        break
      }
      case 'approvalResolved': {
        const row = approvals.get(e.requestId)
        if (row) row.decision = e.decision
        break
      }
      case 'turnEnd':
        rows.push({ type: 'turn', key, status: e.status, durationMs: e.durationMs, costUsd: e.costUsd, error: e.error })
        break
      case 'notice':
        rows.push({ type: 'notice', key, text: e.text })
        break
      case 'error':
        rows.push({ type: 'notice', key, text: e.text, error: true })
        break
      case 'turnStart':
      case 'session':
      case 'usage':
      case 'commands':
      case 'read':
      case 'connection':
        break
      default:
        if (typeof (e as any).text === 'string' && (e as any).text) rows.push({ type: 'notice', key, text: (e as any).text })
    }
  }
  for (const d of drafts) {
    if (d.parent || textIds.has(d.id) || !d.text) continue
    rows.push({ type: 'text', key: `text:${d.id}`, text: d.text, streaming: true })
  }
  return rows
}

/** The approval still waiting for an answer, if any. */
export function openApproval(rows: Row[]) {
  for (let i = rows.length - 1; i >= 0; i--) {
    const r = rows[i]!
    if (r.type === 'approval' && !r.decision) return r
  }
  return null
}

/** The words of the now line while a turn runs. */
export function nowLine(rows: Row[]): string {
  const last = rows[rows.length - 1]
  if (!last || last.type === 'user') return 'Thinking…'
  if (last.type === 'tool' && !last.done) {
    if (/Bash|shell/.test(last.name)) return 'Running'
    if (/Read|Grep|Glob|LS/.test(last.name)) return 'Reading'
    if (/Edit/.test(last.name)) return 'Editing'
    if (/Write/.test(last.name)) return 'Writing'
    if (/Web/.test(last.name)) return 'Fetching'
  }
  if (last.type === 'approval' && !last.decision) return 'Waiting for you'
  return 'Thinking…'
}
