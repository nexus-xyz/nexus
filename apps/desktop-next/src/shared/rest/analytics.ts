import { defineLater } from './api'
import type { CallsOf } from './usage'

// How coding agents, the cloud and shared pages were used: counts, never a title or a word of what was done. A figure that
// Gateway does not count is null here, and is left out on the page: never 0. A whole answer is null when this Gateway does
// not have that count.

/** One UTC day. Null: it was not counted yet. */
export interface UsageDay {
  date: string
  count: number | null
}
/** A day's sessions by how they ended. Null: not counted yet. */
export interface SessionDay extends UsageDay {
  ended: Record<'succeeded' | 'failed' | 'interrupted' | 'lost', number> | null
}
export interface SessionCounts {
  started: number
  succeeded: number
  failed: number
  interrupted: number
  lost: number
  /** Part of the ended ones that succeeded. Null: none ended. */
  success: number | null
  /** About how long the middle one took. */
  medianMs: number | null
}
export interface AgentUsage extends SessionCounts {
  /** Only the person's own: they are a member. */
  own: boolean
  people: number | null
  /** The first day that is counted, when it is after the first one asked for. */
  since: string
  days: SessionDay[]
  agents: (SessionCounts & { key: string })[]
  routes: (SessionCounts & { key: string })[]
}
/** People with at least one call that day, own plans too. Never who. */
export interface ActiveDay {
  date: string
  people: number
  /** Whose coding agents went through Nexus, and whose only through their own plan. Null: not counted yet. */
  nexus: number | null
  ownPlan: number | null
  products: Record<string, number>
}
export interface ActivePeople {
  own: boolean
  days: ActiveDay[]
}
export interface PlanFigures {
  calls: number
  inputTokens: number | null
  outputTokens: number | null
  /** At list prices, never a charge. Null: no call has a list price. */
  estimateUsd: number | null
  unpriced: number
}
export interface PlanUsage extends PlanFigures {
  agents: (PlanFigures & { key: string })[]
}
export interface CloudUsage {
  sessions: number | null
  hours: number | null
  /** The part of the hours that the plan pays. */
  planHours: number | null
  /** The first day whose hours are counted, when it is after the first one asked for. */
  since: string
  days: UsageDay[]
  people: { userId: string; sessions: number; hours: number; planHours: number }[]
  /** The plan's hours this month. `unavailable`: they could not be read. Null: the plan has none. */
  plan: { used: number; included: number; resetsAt: string } | 'unavailable' | null
}
export interface ArtifactUsage {
  shared: number | null
  pages: number | null
  opens: number | null
  requests: number | null
  chats: number | null
  sessions: number | null
  /** Named people outside the organization with access, and reports of public links. */
  readers: number | null
  reports: number | null
  audiences: { key: string; count: number }[]
  authors: { userId: string; count: number }[]
  days: UsageDay[]
  /** Pages made and versions written in these days. Null: this server does not count them. */
  made: { pages: number; versions: number } | null
  /** Who opened pages and shares, by day. Empty: this server does not count them. */
  views: { date: string; by: Record<'member' | 'external' | 'public', number> | null }[]
}

/** Pull requests of coding agents. Null: not counted, as lines are without the GitHub app. */
export interface PullRequestFigures {
  opened: number | null
  /** Those with figures from GitHub: the lines and merges are of these. */
  measured: number | null
  merged: number | null
  added: number | null
  removed: number | null
}
export interface PullRequests extends PullRequestFigures {
  agents: (PullRequestFigures & { key: string })[]
}

type Span = { from: string; to: string }
/** One run of a coding agent. */
export interface AgentRun {
  id: string
  agent: string
  model: string
  /** `subscription`: on the person's own plan. `nexus`: through Gateway, from the budget. */
  via: string
  /** Whose key paid a Gateway session's calls, when it says. */
  access: string
  person: string
  userId: string
  team: string
  cwd: string
  /** The agent's own id of the conversation. */
  agentSessionId: string
  status: string
  exitCode: number | null
  startedAt: string
  durationMs: number | null
  calls: number | null
  /** Taken from the budget. */
  costUsd: number | null
  /** What an agent on its person's plan reported. */
  inputTokens: number | null
  outputTokens: number | null
  estimateUsd: number | null
}
export interface AgentRuns {
  runs: AgentRun[]
  nextCursor: string
  /** Over every page. */
  totals: { calls: number; costUsd: number | null; planSessions: number; planReported: number; planEstimateUsd: number | null } | null
}
/** A file, and what asks for its next part when it stopped at the server's row limit. */
export interface ExportedFile {
  text: string
  next?: { cursor: string; from?: string; to?: string }
  /** It may have stopped there, and the server does not say. */
  unsure?: boolean
}
export type AgentRunsOf = { from?: string; to?: string; person?: string; status?: string; agent?: string; via?: string; team?: string; limit?: number; cursor?: string }

declare module './api' {
  interface RestApi {
    'analytics.agents': { params: Span; result: AgentUsage | null }
    /** A file of Gateway's figures, as text. */
    'analytics.export': { params: { what: 'analytics/usage' | 'spend/calls' | 'agents/sessions'; format?: 'csv' | 'jsonl'; from?: string; to?: string; agent?: string; via?: string; cursor?: string } & CallsOf; result: ExportedFile }
    /** Whether the website passes on the session and JSON Lines files yet. */
    'analytics.exportsPassed': { params: void; result: boolean }
    'analytics.runs': { params: AgentRunsOf; result: AgentRuns }
    'analytics.people': { params: Span; result: ActivePeople | null }
    /** What agents ran on people's own plans. */
    'analytics.ownPlans': { params: Span; result: PlanUsage | null }
    'analytics.pullRequests': { params: Span; result: PullRequests | null }
    'analytics.cloud': { params: Span; result: CloudUsage | null }
    'analytics.artifacts': { params: Span; result: ArtifactUsage | null }
  }
}

export default defineLater<'analytics'>(
  {
    'analytics.agents': true,
    'analytics.runs': true,
    'analytics.export': true,
    'analytics.exportsPassed': true,
    'analytics.people': true,
    'analytics.ownPlans': true,
    'analytics.pullRequests': true,
    'analytics.cloud': true,
    'analytics.artifacts': true,
  },
  // Only the Usage page needs these.
  async () => (await import('./analytics/calls')).default,
)
