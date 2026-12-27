// What a session's row tells the person, and its mark. A port of crates/nexus-session-types/src/attention.rs.
import type { SessionRow } from '../nexus-kit/protocol/types'
import { millis, optionalMillis } from './time'

export type Attention = 'needs' | 'working' | 'error' | 'limited' | 'unread'
/** A shape, never a hue. The `Unread` ones also say that a reply waits. */
export type Mark = 'running' | 'you' | 'failed' | 'idle' | 'background' | 'backgroundUnread' | 'scheduled' | 'scheduledUnread'
export type Status = 'approval' | 'error' | 'running' | 'starting' | 'idle'

export const ATTENTION_LABEL: Record<Attention, string> = {
  needs: 'Needs input',
  working: 'Working',
  error: 'Error',
  limited: 'Limited',
  unread: 'Finished, unread',
}

/** When the person last saw each session, in ms since 1970. */
export type Seen = Readonly<Record<string, number>>

/**
 * How many things the session waits on the person for: its prompts, and its requests, which a row only counts
 * (`details.openRequests`, so a watch asks for details). The one place that says it: an agent never waits in silence.
 */
export const asksOf = (row: SessionRow): number => row.openPrompts + (row.details?.openRequests ?? 0)

export function statusOf(row: SessionRow): Status {
  if (asksOf(row) > 0) return 'approval'
  if (row.state === 'failed') return 'error'
  if (row.busy) return 'running'
  if (row.state === 'starting') return 'starting'
  return 'idle'
}

/** When the person last had a reason to look. */
export const movedAt = (row: SessionRow): number => optionalMillis(row.attentionAt) ?? millis(row.updatedAt)

/** The one state a row shows. Undefined: nothing to tell. `seenAt`: undefined when the person never looked. */
export function attentionOf(row: SessionRow, seenAt: number | undefined): Attention | undefined {
  const status = statusOf(row)
  const moved = movedAt(row)
  const busy = status === 'running' || status === 'starting' || status === 'approval'
  // Once seen, the bar over the composer says it, so the row rests.
  if (row.limited && !busy && !(seenAt !== undefined && moved <= seenAt)) return 'limited'
  switch (status) {
    case 'approval':
      return 'needs'
    case 'running':
    case 'starting':
      return 'working'
    case 'error':
      return 'error'
    case 'idle':
      return seenAt !== undefined && moved > seenAt ? 'unread' : undefined
  }
}

/** The mark: what the session needs from the person first, else how it stands. */
export function markOf(row: SessionRow, attention: Attention | undefined): Mark {
  const mark = plainMark(statusOf(row), attention)
  const unread = mark === 'you' && attention === 'unread'
  const rests = mark === 'idle' || mark === 'failed'
  // Work that goes on by itself outranks an unread reply and a failure, never what the person must answer.
  if (row.background?.waits) {
    if (unread) return 'backgroundUnread'
    if (rests) return 'background'
  }
  if (row.wake && !row.background?.waits) {
    if (unread) return 'scheduledUnread'
    if (rests) return 'scheduled'
  }
  return mark
}

function plainMark(status: Status, attention: Attention | undefined): Mark {
  if (attention === 'error' || status === 'error') return 'failed'
  if (attention === 'needs' || attention === 'limited' || attention === 'unread' || status === 'approval') return 'you'
  if (attention === 'working' || status === 'running' || status === 'starting') return 'running'
  return 'idle'
}

const RANK: Record<Mark, number> = { you: 4, running: 3, background: 2, backgroundUnread: 2, scheduled: 1, scheduledUnread: 1, failed: 0, idle: 0 }

/** The strongest state behind a fold. Undefined: none of them works, waits or is scheduled. */
export function loudest(marks: Iterable<Mark>): Mark | undefined {
  let top: Mark | undefined
  for (const mark of marks) if (RANK[mark] > 0 && RANK[mark] >= (top ? RANK[top] : 0)) top = mark
  // A fold says only that something runs behind it, not that a reply waits.
  if (top === 'backgroundUnread') return 'background'
  if (top === 'scheduledUnread') return 'scheduled'
  return top
}
