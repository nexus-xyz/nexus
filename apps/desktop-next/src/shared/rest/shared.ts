import type { StoredEvent } from '../nexus-kit/protocol/types'
import { defineLater } from './api'

/** A session that somebody shared, as it was then. */
export interface SharedRead {
  title: string
  by: string
  /** When it was shared. */
  at: string
  models: string[]
  /** Nobody outside the organization gets it. */
  costUsd?: number
  /** Its author lets readers go on in a copy of their own. */
  continues: boolean
  /** A later one of the same session that this person may read. */
  newer?: { id: string; version: number }
  /** How many sources it leaves out, because this person may not see them. */
  hidden: number
  /** Its pictures have an `id` and no `data`: `shared.picture` reads one. */
  events: StoredEvent[]
}

declare module './api' {
  interface RestApi {
    'shared.read': { params: { id: string }; result: SharedRead }
    /** In base64. */
    'shared.picture': { params: { id: string; picture: string }; result: string }
    /** Copies it into a session of the person's own. `elsewhere`: the organization the copy had to go to, when it is not this one. */
    'shared.continue': { params: { id: string; outside: boolean }; result: { session: string; elsewhere?: string } }
  }
}

export default defineLater<'shared'>(
  { 'shared.read': true, 'shared.picture': true, 'shared.continue': true },
  async () => (await import('./shared/calls')).default,
)
