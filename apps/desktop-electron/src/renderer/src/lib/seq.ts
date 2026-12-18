import type { StoredEvent } from './types'

/** The last seq before the first gap: a live push can arrive before the catch-up read fills the gap. */
export function contiguousSeq(events: StoredEvent[]): number {
  let n = events[0]?.seq ?? 0
  for (const e of events) {
    if (e.seq > n + 1) break
    n = e.seq
  }
  return n
}
