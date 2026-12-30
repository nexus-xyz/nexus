import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { knownSession } from './lists'
import { type Row, Timeline } from './timeline'

/** A call answers so many events at most. */
const PART = 100
/** One turn can be longer than this. Its last words are what a card is after. */
const PARTS = 3

/**
 * The last turn of a session as it is now, read once. For a card that stands for a finished session: a watch for each
 * would be one more for the server to serve, and Nexus's service takes a watched conversation as read.
 */
export async function readEnd(session: string): Promise<readonly Row[]> {
  const server = knownSession(session)?.server
  if (!server) return []
  const ask = (after: number, limit: number) => core(server).call('listSessionEvents', { session, after, limit })
  let from = (await ask(0, 1)).head ?? 0
  let events: StoredEvent[] = []
  for (let part = 0; part < PARTS && from > 0 && !events.some(({ event }) => event.kind === 'turnStart'); part++) {
    const after = Math.max(0, from - PART)
    events = [...(await ask(after, from - after)).events, ...events]
    from = after
  }
  const timeline = new Timeline()
  timeline.read(events)
  return timeline.rows
}
