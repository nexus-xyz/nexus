import { defineLater } from './api'
import type { Rows } from './pageCalls'

// The live data of a page: queries on a database that its owner connected. An agent proposes one, the owner approves
// it, and every reader of the page sees its rows.

export interface QueryParam {
  name: string
  type: string
  default?: unknown
}
/** What is optional is for the page's owner alone. */
export interface PageQuery {
  name: string
  params: QueryParam[]
  refreshSeconds: number
  readAt?: string
  /** It has no rows until the owner approves it. */
  waits?: boolean
  connector?: string
  account?: string
  statement?: string
  /** Why the agent wants it. */
  reason?: string
  rowCount?: number
  /** Why the last try to read it again failed. */
  failed?: string
}

declare module './api' {
  interface RestApi {
    /** Null: live data is off, or this Nexus has none. */
    'pageData.queries': { params: { id: string }; result: { owner: boolean; queries: PageQuery[] } | null }
    /** Saving approves it. */
    'pageData.save': { params: { id: string; query: PageQuery }; result: void }
    'pageData.remove': { params: { id: string; name: string }; result: void }
  }
}
export type { Rows }

export default defineLater<'pageData'>({ 'pageData.queries': true, 'pageData.save': true, 'pageData.remove': true }, async () => (await import('./pageData/calls')).default)
