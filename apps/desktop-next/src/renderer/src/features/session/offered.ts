import type { Row } from '@/models/sessions'

/** The person's last message started work that Nexus had offered, and the last turn brought something of it. A turn that
 *  only started a session has nothing yet: that comes with a later one. */
export function offerGaveResult(rows: readonly Row[]): boolean {
  const at = rows.findLastIndex((row) => row.kind === 'user' && !row.from)
  const asked = rows[at]
  const end = rows.at(-1)
  // `completed`: how a turn of Nexus ends well.
  if (asked?.kind !== 'user' || end?.kind !== 'end' || end.status !== 'completed') return false
  if (!rows.slice(0, at).some((row) => row.kind === 'nexus' && row.card.type === 'offers' && row.card.offers.some(({ title }) => title === asked.text))) return false
  const turns = rows.slice(at + 1, -1)
  const last = turns.slice(turns.findLastIndex((row) => row.kind === 'end') + 1)
  return last.some((row) => row.kind === 'text') && !last.some((row) => row.kind === 'nexus' && row.card.type === 'session' && !ENDED.has(row.card.state))
}
const ENDED = new Set(['done', 'ready'])
