import { defineLater } from './api'

// What a page's own code asks of Nexus through the app around it: a model's answer, values it keeps, its files and
// the rows of its queries. Each is for the person who reads the page, with what they may do.

export interface Said {
  role: 'system' | 'user' | 'assistant'
  content: string
}
/** Who sees a value: the reader alone, or everybody who can open the page. */
export type Scope = 'personal' | 'shared'
export interface Rows {
  columns: { name: string; type: string }[]
  rows: unknown[][]
  /** There are more than these. */
  truncated: boolean
  readAt: string
  /** The last try to read them again failed: these are the ones from before. */
  error?: { code: string; message: string }
}

declare module './api' {
  interface RestApi {
    /** The reader pays for it. */
    'pageCalls.complete': { params: { messages: Said[]; maxTokens: number }; result: string }
    'pageCalls.get': { params: { id: string; scope: Scope; key: string }; result: string | null }
    'pageCalls.set': { params: { id: string; scope: Scope; key: string; value: string }; result: void }
    'pageCalls.delete': { params: { id: string; scope: Scope; key: string }; result: boolean }
    'pageCalls.list': { params: { id: string; scope: Scope; prefix: string; cursor?: string }; result: { keys: string[]; next?: string } }
    /** `data`: in base64. Without a version, the newest that the reader may open. */
    'pageCalls.file': { params: { id: string; name: string; version?: number }; result: { type: string; data: string } }
    /** `refresh`: read it again now, for the page's owner. */
    'pageCalls.run': { params: { id: string; name: string; values?: Record<string, unknown>; refresh?: true }; result: Rows }
  }
}

export default defineLater<'pageCalls'>(
  { 'pageCalls.complete': true, 'pageCalls.get': true, 'pageCalls.set': true, 'pageCalls.delete': true, 'pageCalls.list': true, 'pageCalls.file': true, 'pageCalls.run': true },
  // Few pages ask for anything.
  async () => (await import('./pageCalls/calls')).default,
)
