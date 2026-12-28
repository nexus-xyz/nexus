import { defineLater } from './api'

/** One run of a coding agent. */
export interface AgentRun {
  id: string
  agent: string
  model: string
  person: string
  /** `running`, `succeeded`, `failed`, `interrupted` or `lost`. */
  status: string
  startedAt: string
  /** Null while it runs. */
  tookMs: number | null
  /** `subscription` (their own plan), `byok` (the organization's key) or `nexus`. */
  access: string
  billed?: number
  estimate?: number
  gateway?: boolean
}
export interface Today {
  calls: number
  yesterday: number
  failed: number
  refused: number
  /** Part of the calls that failed. Null: there were none. */
  errorRate: number | null
}

declare module './api' {
  interface RestApi {
    /** The newest runs, and how many work now. A member gets their own. */
    'overview.runs': { params: void; result: { runs: AgentRun[]; running: number } }
    /** Today and yesterday, in UTC days. */
    'overview.today': { params: { today: string; yesterday: string }; result: Today }
  }
}

export default defineLater<'overview'>({ 'overview.runs': true, 'overview.today': true }, async () => (await import('./overview/calls')).default)
