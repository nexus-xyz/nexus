import { defineLater } from './api'
import type { Obj } from './read'

// The audit log (crates/nexus-desktop-pages/src/audit.rs).

export interface AuditEvent {
  id: string
  at: string
  actor: string
  actorKind: string
  action: string
  targetType: string
  targetId: string
  targetSlug: string
  before: unknown
  after: unknown
  surface: string
  requestId: string
  metadata: Obj | null
  /** The event as Gateway sent it, for "Copy as JSON". */
  raw: unknown
}
export interface AuditFilters {
  since?: string
  /** Patterns by commas: `team.*`. */
  action?: string
  actor?: string
  team?: string
}

declare module './api' {
  interface RestApi {
    /** `scope`: `all`, `team` or `self`, what this person sees. */
    'audit.list': { params: AuditFilters & { cursor?: string }; result: { events: AuditEvent[]; nextCursor: string; scope: string } }
    'audit.csv': { params: AuditFilters; result: string }
  }
}

export default defineLater<'audit'>(
  { 'audit.list': true, 'audit.csv': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./audit/calls')).default,
)
