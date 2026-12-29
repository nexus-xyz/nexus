import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Row } from '@/models/sessions'
import { askedOf, toolDetail, toolWords } from '@/lib/toolWords'
import { type CardState, stateOf } from './subsessions'

// Who works for a session, as one tree: the agent, the sub-agents its calls started and its subsessions
// (GPUI: agents_tool/model.rs, crew_map/model.rs).

export interface AgentNode {
  id: string
  kind: 'lead' | 'task' | 'session'
  name: string
  state: CardState
  agent?: string
  /** What it was for, such as `Explore`. */
  role?: string
  model?: string
  steps?: number
  /** Its last steps, in words, the newest last. */
  latest: string[]
  cost?: number
  from?: string
  to?: string
  /** The session that the node is, or that holds its transcript. */
  session: string
  /** Its row in that transcript. */
  row?: string
  children: AgentNode[]
}

type ToolRow = Extract<Row, { kind: 'tool' }>
const isTask = (row: Row): row is ToolRow => row.kind === 'tool' && (row.name === 'Task' || row.name === 'Agent')
export const stepLine = (row: ToolRow) => `${toolWords(row.name, row.input).done} ${toolDetail(askedOf(row.name, row.input))}`.trim()
const TASK_STATE: Partial<Record<ToolRow['state'], CardState>> = { running: 'running', waiting: 'needs', failed: 'failed', stopped: 'stopped', denied: 'stopped' }
const said = (value: unknown) => (typeof value === 'string' && value ? value : undefined)

export function taskNode(row: ToolRow, session: string): AgentNode {
  const steps = row.children.filter((child): child is ToolRow => child.kind === 'tool')
  return {
    id: row.key,
    kind: 'task',
    name: said(row.input.description) ?? said(row.input.prompt) ?? 'Sub-agent',
    role: said(row.input.subagent_type),
    model: said(row.input.model),
    state: TASK_STATE[row.state] ?? 'completed',
    steps: steps.length,
    latest: steps.map(stepLine),
    session,
    row: row.key,
    children: row.children.filter(isTask).map((child) => taskNode(child, session)),
  }
}

function sessionNode(row: SessionRow, sessions: readonly SessionRow[], seen: Set<string>): AgentNode {
  seen.add(row.id)
  const state = stateOf(row)
  return {
    id: row.id,
    kind: 'session',
    name: row.title || 'Subsession',
    agent: row.agent ?? undefined,
    model: row.model ?? undefined,
    state,
    latest: [],
    cost: row.details?.costUsd || undefined,
    from: row.createdAt,
    to: state === 'running' || state === 'needs' ? undefined : row.updatedAt,
    session: row.id,
    children: childrenOf(row.id, sessions, seen),
  }
}

const childrenOf = (id: string, sessions: readonly SessionRow[], seen: Set<string>) =>
  sessions
    .filter((row) => row.parent === id && !row.archived && !seen.has(row.id))
    .sort((a, b) => a.createdAt.localeCompare(b.createdAt))
    .map((row) => sessionNode(row, sessions, seen))

/** The agent itself, with everything below it. */
export function crewTree(session: SessionRow, rows: readonly Row[], sessions: readonly SessionRow[]): AgentNode {
  const own = rows.filter((row): row is ToolRow => row.kind === 'tool')
  return {
    ...sessionNode(session, [], new Set()),
    kind: 'lead',
    name: 'Your session',
    steps: own.length,
    latest: own.map(stepLine),
    children: [...own.filter(isTask).map((row) => taskNode(row, session.id)), ...childrenOf(session.id, sessions, new Set([session.id]))],
  }
}

export interface Line {
  node: AgentNode
  depth: number
  parent?: string
}

/** The tree as lines, without what is folded. */
export function linesOf(node: AgentNode, folded: ReadonlySet<string>, depth = 0, parent?: string): Line[] {
  const below = folded.has(node.id) ? [] : node.children.flatMap((child) => linesOf(child, folded, depth + 1, node.id))
  return [{ node, depth, parent }, ...below]
}

export const flat = (node: AgentNode): AgentNode[] => [node, ...node.children.flatMap(flat)]

/**
 * The words of the top bar's crew pill: what still works, and nothing once it is done. A command counts only while the
 * agent waits on its end, so a server that is only kept running shows none. Commands come from the session's row, which
 * is pushed, so their count goes as soon as the agent stops.
 */
export function pillWords(agents: number, work: readonly { kind: string; waits: boolean }[]): string | undefined {
  const commands = work.filter((one) => one.kind === 'shell' && one.waits).length
  const part = (n: number, one: string) => (n ? `${n} ${one}${n === 1 ? '' : 's'}` : '')
  return agents + commands ? `${[part(agents, 'agent'), part(commands, 'command')].filter(Boolean).join(' and ')} running` : undefined
}
