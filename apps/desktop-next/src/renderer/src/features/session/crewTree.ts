import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Row } from '@/models/sessions'
import { askedOf, toolDetail, toolWords } from '@/lib/toolWords'
import { type CardState, stateOf } from './subsessions'

// Who works for a session, as one tree: the agent, the sub-agents its calls started and its subsessions.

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
  /** When each of its steps began, in ms, the oldest first. */
  beats: number[]
  /** The step it takes now, in words. */
  now?: string
  /** How many times its last command failed with the same error, once that is `SAME` or more and nothing fixed it. */
  stuck?: number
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
// The tree is made again on each draw while a sub-agent streams, over every step of the session. A row does not change,
// so its line is kept with it.
const lines = new WeakMap<ToolRow, string>()
export const stepLine = (row: ToolRow) => {
  const had = lines.get(row)
  if (had !== undefined) return had
  const { by, done } = toolWords(row.name, row.input)
  // No logo stands beside it, so it names the service.
  const line = `${by && !done.startsWith(by) ? `${by} · ` : ''}${done} ${toolDetail(askedOf(row.name, row.input))}`.trim()
  lines.set(row, line)
  return line
}
const TASK_STATE: Partial<Record<ToolRow['state'], CardState>> = { running: 'running', waiting: 'needs', failed: 'failed', stopped: 'stopped', denied: 'stopped' }
const said = (value: unknown) => (typeof value === 'string' && value ? value : undefined)

const nowLine = (row: ToolRow) => `${toolWords(row.name, row.input).now} ${toolDetail(askedOf(row.name, row.input))}`.trim()

/** What its steps say of how it goes: when each began, the one it takes now, and a command that keeps failing. */
const work = (steps: readonly ToolRow[]) => {
  const running = steps.findLast((step) => step.state === 'running')
  return { beats: steps.flatMap((step) => (typeof step.began === 'number' ? [step.began] : [])), now: running && nowLine(running), stuck: repeated(steps) }
}

/** The fails in a row that make an agent stuck. */
export const SAME = 3
/** How far back a fail still counts, in steps. */
const BACK = 12
const asked = (step: ToolRow) => `${step.name}\n${JSON.stringify(step.input)}`
const error = (step: ToolRow) => `${asked(step)}\n${(step.output ?? '').trim().split('\n').at(-1) ?? ''}`

/** How many times the last command that failed failed the same way, of its last steps. Not once the same command worked after it. */
export function repeated(steps: readonly ToolRow[]): number | undefined {
  const near = steps.slice(-BACK)
  const last = near.findLastIndex((step) => step.state === 'failed')
  if (last < 0) return undefined
  const it = near[last]!
  if (near.slice(last + 1).some((step) => step.state === 'done' && asked(step) === asked(it))) return undefined
  const times = near.filter((step) => step.state === 'failed' && error(step) === error(it)).length
  return times >= SAME ? times : undefined
}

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
    ...work(steps),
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
    beats: [],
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
    ...work(own),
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

/** How long a running agent may take no step before it counts as silent. */
export const QUIET = 5 * 60_000

/** The minutes since its last step, while it runs and has been silent for `QUIET` or more. */
export function silentFor(node: AgentNode, at: number): number | undefined {
  const last = node.beats.at(-1)
  if (node.state !== 'running' || node.now || last === undefined || at - last < QUIET) return undefined
  return Math.floor((at - last) / 60_000)
}

/** What an agent does, in a few words for its row, and whether that wants a look. */
export function doing(node: AgentNode, at: number): { words: string; look: boolean } {
  if (node.state === 'needs') return { words: 'Waiting for you', look: true }
  if (node.state === 'failed') return { words: 'Failed', look: true }
  if (node.state === 'stopped') return { words: 'Stopped', look: false }
  if (node.state === 'completed') return { words: node.kind === 'lead' ? 'Idle' : node.steps ? `Done · ${node.steps === 1 ? '1 step' : `${node.steps} steps`}` : 'Done', look: false }
  if (node.stuck) return { words: `Stuck: the same error ${node.stuck} times`, look: true }
  const silent = silentFor(node, at)
  if (silent !== undefined) return { words: `Silent for ${silent} minutes`, look: true }
  return { words: node.now ?? node.latest.at(-1) ?? 'Working', look: false }
}

/** How many of the agents want a look, still work, and are done. */
export function tally(root: AgentNode, at: number) {
  const all = flat(root)
  const look = all.filter((node) => doing(node, at).look).length
  const working = all.filter((node) => node.state === 'running').length - all.filter((node) => node.state === 'running' && doing(node, at).look).length
  const done = all.filter((node) => node.state === 'completed' && node.kind !== 'lead').length
  return { look, working, done }
}

/** Steps a minute, over the last `minutes`, the oldest first, each from 0 to 1 of the busiest minute. */
export function pulseOf(beats: readonly number[], at: number, minutes = 30): number[] {
  const counts = Array.from({ length: minutes }, () => 0)
  for (const beat of beats) {
    const ago = Math.floor((at - beat) / 60_000)
    if (ago >= 0 && ago < minutes) counts[minutes - 1 - ago]!++
  }
  const most = Math.max(1, ...counts)
  return counts.map((n) => n / most)
}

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
