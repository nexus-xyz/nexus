import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import { core, type CoreServerName } from '@/services/core'
import type { Row } from './timeline'

// A long session opens with its last part, and its older parts come after it (./live.ts). Here: how a part is read, and
// where in the log the transcript can begin without telling half a story.

/** How many events a session opens with. */
export const FIRST = 200
/** One part of a session that nobody waits for: more at once would hold up what streams on a slow line. */
export const STEP = 1_000
/** One part when somebody waits for it. */
export const HURRY = 4_000
/** How much of a session is read when nobody asks. The rest comes as the person goes up. */
export const IDLE = 4_000
/** One turn can be longer than any part. After this many events without a good beginning, any place will do. */
const MOST = 1_000

/**
 * Reads the events after `after`, up to `to`. It watches the session for that long: a call answers 100 events at most, and
 * a server takes 300 calls a minute, the person's own among them. It waits through a lost connection, as every watch.
 */
export function readPart(server: CoreServerName, session: string, after: number, to: number): Promise<StoredEvent[]> {
  return new Promise((resolve, reject) => {
    const events: StoredEvent[] = []
    const watch = core(server).watchSession(session, after, (item) => {
      if (item.kind === 'ended' || item.kind === 'restarted') {
        watch.end()
        return reject(new Error(item.error.message))
      }
      if (item.kind !== 'push' || item.push.event !== 'sessionEvents') return
      for (const event of item.push.payload.events) if (event.seq > (events.at(-1)?.seq ?? after) && event.seq <= to) events.push(event)
      if ((events.at(-1)?.seq ?? after) < to) return
      watch.end()
      resolve(events)
    })
  })
}

const QUEUE = new Set(['queueCancel', 'queueDropped', 'queueEdit', 'queueSteer', 'queueDelivered', 'read'])
/** The older event that `event` changes, by its `seq`: a message in the queue, or the one a rewind goes back to. */
export function changes({ event }: StoredEvent): number | undefined {
  const seq = event.kind === 'rewind' ? event.before : QUEUE.has(event.kind) ? event.seq : undefined
  return seq === undefined ? undefined : Number(seq)
}

/** What `event` is about, by a name that the event it goes on from has too. */
function names({ event }: StoredEvent): { is?: string; of: string[] } {
  const of = typeof event.parent === 'string' ? [`tool ${event.parent}`] : []
  switch (event.kind) {
    case 'tool':
      return { is: `tool ${String(event.id)}`, of }
    case 'toolResult':
      return { of: [...of, `tool ${String(event.id)}`] }
    case 'approval':
      return { is: `ask ${String(event.requestId)}`, of: [...of, `tool ${String(event.toolUseId)}`] }
    case 'approvalResolved':
      return { of: [...of, `ask ${String(event.requestId)}`] }
    case 'inboxSent':
      return { is: `inbox ${String(event.inboxId)}`, of }
    case 'inboxEdited':
    case 'inboxState':
      return { of: [...of, `inbox ${String(event.inboxId)}`] }
    default:
      return { of }
  }
}

/**
 * The first place in `events` where the transcript can begin: at a message or a turn after the end of another, with
 * nothing after it that is about something before it. -1: nowhere.
 *
 * `inside`: at the agent's words in the middle of a turn. One turn can be longer than what a window shows, and the last
 * words of it are what the person comes for. The steps between two answers fold into one card, so it never begins there.
 * That the agent has read a message does not count then: it says so of the turn's own message too, and only one that was
 * sent into the turn moves by it. That one comes with the older events (./live.ts).
 */
export function startIn(events: readonly StoredEvent[], inside = false): number {
  const first = events[0]?.seq ?? 0
  const known = new Map<string, number>()
  // The message after a rewind shows what it took the place of.
  let cut: number | undefined
  const about = events.map((event, at) => {
    const { is, of } = names(event)
    const seq = inside && event.event.kind === 'read' ? undefined : changes(event)
    let lowest = seq === undefined ? at : Math.min(at, seq - first)
    for (const one of of) lowest = Math.min(lowest, known.get(one) ?? -1)
    if (event.event.kind === 'rewind') cut = lowest
    else if (event.event.kind === 'user' && cut !== undefined) {
      lowest = Math.min(lowest, cut)
      cut = undefined
    }
    if (is && !known.has(is)) known.set(is, at)
    return lowest
  })
  let between = false
  const starts = events.map(({ event }) => {
    if (inside) return event.kind === 'text' && !event.parent && typeof event.text === 'string' && event.text.trim() !== ''
    const can = between && (event.kind === 'user' || event.kind === 'turnStart')
    // A turn does not begin without the message that asked for it.
    if (event.kind === 'turnStart' || event.kind === 'user') between = false
    else if (event.kind === 'turnEnd') between = true
    return can
  })
  let found = -1
  let lowest = Infinity
  for (let at = events.length - 1; at >= 0; at--) {
    lowest = Math.min(lowest, about[at]!)
    if (starts[at] && lowest >= at) found = at
  }
  return found
}

/** Whether `events` begin while a turn runs. */
export const beginsInTurn = (events: readonly StoredEvent[]) => events.find(({ event }) => event.kind === 'turnStart' || event.kind === 'turnEnd')?.event.kind !== 'turnStart'

/** Whether `part` is long enough to take whatever beginning it has. */
export const longEnough = (part: readonly StoredEvent[]) => part.length >= MOST

/** Whether the rows are sure to fill a window, so that the older ones come in out of sight. Steps fold, so they count for little. */
export function fills(rows: readonly Row[]): boolean {
  let height = 0
  for (const row of rows) height += row.kind === 'text' ? 24 + Math.ceil(row.text.length / 110) * 22 : row.kind === 'user' ? 80 : row.kind === 'end' ? 34 : 0
  return height > 2_200
}
