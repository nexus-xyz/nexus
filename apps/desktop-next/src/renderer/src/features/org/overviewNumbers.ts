import { agentName, modelName } from '@/lib/format'
import type { AgentRun } from '@shared/rest/overview'
import type { Call } from '@shared/rest/usage'
import { count } from './format'

// What the organization's Overview works out from the answers (today's app: overview.rs).

const HOUR = 3_600_000

export interface Route {
  key: string
  from: string
  model: string
  calls: number
  people: number
  blocked: number
  micros: number
}
export interface Routes {
  /** The calls of the last hour, or the latest ones when it had none. */
  lastHour: boolean
  rows: Route[]
}
const FROM: Record<string, string> = { chat: 'Sessions with no project', core: 'API', agents: 'Coding agents' }
const MOST = 6

/** Which agent or product called which model, the busiest first. What is left after six is one row. */
export function routesOf(calls: readonly Call[], runs: readonly AgentRun[], now: number): Routes {
  const made = calls.filter((one) => one.status !== 'released')
  const recent = made.filter((one) => Date.parse(one.at) >= now - HOUR)
  const agents = new Map(runs.map((one) => [one.id, one.agent]))
  const rows = new Map<string, Route & { who: Set<string> }>()
  for (const one of recent.length ? recent : made) {
    const agent = agents.get(one.agentSessionId)
    const from = agent && agentName(agent) !== 'The agent' ? agentName(agent) : (FROM[one.product] ?? (one.product || 'Other'))
    const model = one.model ? modelName(one.model) : '–'
    const key = `${from} ${model}`
    const row = rows.get(key) ?? { key, from, model, calls: 0, people: 0, blocked: 0, micros: 0, who: new Set<string>() }
    rows.set(key, row)
    row.calls++
    row.micros += Math.round((Number(one.costUsd) || 0) * 1_000_000)
    if (one.status === 'refused') row.blocked++
    if (one.userId) row.who.add(one.userId)
  }
  const all = [...rows.values()].map(({ who, ...row }) => ({ ...row, people: who.size })).sort((a, b) => b.calls - a.calls)
  if (all.length <= MOST) return { lastHour: recent.length > 0, rows: all }
  const rest = all.slice(MOST - 1)
  const sum = (of: (one: Route) => number) => rest.reduce((total, one) => total + of(one), 0)
  return { lastHour: recent.length > 0, rows: [...all.slice(0, MOST - 1), { key: 'others', from: `${rest.length} others`, model: '', calls: sum((one) => one.calls), people: 0, blocked: sum((one) => one.blocked), micros: sum((one) => one.micros) }] }
}

export function versusYesterday(today: number, yesterday: number): string {
  if (!yesterday) return today ? 'None yesterday' : 'None yesterday either'
  const change = Math.round(((today - yesterday) / yesterday) * 100)
  return change === 0 ? 'Same as yesterday' : `${change > 0 ? '+' : '−'}${count(Math.abs(change))}% against yesterday`
}

/** One decimal under 10%: a small rate is not nothing. */
export const rate = (part: number) => (part < 0.1 ? `${(part * 100).toFixed(1)}%` : `${Math.round(part * 100)}%`)

/** "2 Claude Code · 1 Codex". */
export function working(runs: readonly AgentRun[]): string {
  const by = new Map<string, number>()
  for (const one of runs) if (one.status === 'running') by.set(agentName(one.agent), (by.get(agentName(one.agent)) ?? 0) + 1)
  return [...by].map(([name, n]) => `${n} ${name === 'The agent' ? 'other' : name}`).join(' · ') || 'None working now'
}

export function took(run: AgentRun, now: number): string {
  const ms = run.tookMs ?? (run.status === 'running' ? now - Date.parse(run.startedAt) : NaN)
  if (!Number.isFinite(ms)) return '–'
  const minutes = Math.floor(Math.max(0, ms) / 60_000)
  if (minutes < 1) return `${Math.round(Math.max(0, ms) / 1000)} s`
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`
}

/** Those that work now first, then the newest. */
export const newest = (runs: readonly AgentRun[], most = 5) => [...runs].sort((a, b) => Number(b.status === 'running') - Number(a.status === 'running') || b.startedAt.localeCompare(a.startedAt)).slice(0, most)

/** Pages are newest first. A quiet hour still shows the newest page. */
export async function hourCalls(read: (cursor?: string) => Promise<{ calls: Call[]; nextCursor: string }>, at: number, signal: AbortSignal) {
  const calls: Call[] = []
  const seen = new Set<string>()
  let cursor: string | undefined
  do {
    signal.throwIfAborted()
    const page = await read(cursor)
    calls.push(...page.calls)
    cursor = page.nextCursor
    if (!cursor || !page.calls.length || page.calls.some((one) => Date.parse(one.at) < at - HOUR)) break
    if (seen.has(cursor)) throw new Error('Could not load all calls.')
    seen.add(cursor)
  } while (cursor)
  return { calls, at }
}
