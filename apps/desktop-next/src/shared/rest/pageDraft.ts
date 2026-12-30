import { defineLater } from './api'

// The shared draft of a page: what everybody who edits it now has typed, as Yjs updates. Gateway stores the bytes and
// passes them on, and never reads them. Every editor of every app speaks this, so nothing here may change alone.

/** The draft as Gateway keeps it. No `seed`: nobody edits this version yet. */
export interface StoredDraft {
  /** The version it started from. */
  seed?: number
  /** Its newest update. */
  last?: number
  /** Oldest first, each in base64url. */
  updates: string[]
}
export type DraftBody = { seed: number; update: string; snapshot?: boolean; upTo?: number } | { awareness: string }
export interface PageNow {
  version: number
  /** SHA-256 of its source, in hex. */
  sha: string
}
/** What the page's stream tells: an update, the cursors, a new version, that readers see newer text, or that a query has new rows. */
export type DraftEvent = { type: 'doc'; seed: number; update: string } | { type: 'awareness'; update: string } | { type: 'version'; version: number; sha: string } | { type: 'preview'; version: number; sha: string } | { type: 'query'; name: string; paramsKey: string; readAt: string }

declare module './api' {
  interface RestApi {
    'pageDraft.read': { params: { id: string }; result: StoredDraft }
    /** Refused with `page_doc_stale` when the draft started over from a newer version. */
    'pageDraft.post': { params: { id: string; body: DraftBody }; result: void }
    'pageDraft.latest': { params: { id: string }; result: PageNow }
    /** Letter for letter: the draft's start is made of it. */
    'pageDraft.source': { params: { id: string; version: number }; result: string }
    /** Writes the version after `base`. Undefined: another version came first. */
    'pageDraft.save': { params: { id: string; content: string; base: number }; result: number | undefined }
    /** What readers of the page see until the next version. */
    'pageDraft.preview': { params: { id: string; content: string; base: number }; result: void }
    /** Waits for what the page's stream tells next. The stream stays open between two calls of one `ear`. `ended`: it is over, and the next call opens another. */
    'pageDraft.hear': { params: { id: string; ear: string }; result: { events: DraftEvent[]; ended: boolean } }
    'pageDraft.hush': { params: { ear: string }; result: void }
  }
}

export default defineLater<'pageDraft'>(
  { 'pageDraft.read': true, 'pageDraft.post': true, 'pageDraft.latest': true, 'pageDraft.source': true, 'pageDraft.save': true, 'pageDraft.preview': true, 'pageDraft.hear': true, 'pageDraft.hush': true },
  // Only who edits a page needs these.
  async () => (await import('./pageDraft/calls')).default,
)
