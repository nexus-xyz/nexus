import { notify } from '@/models/notices'
import { archive } from '@/models/archive'
import { knownSession, updateSession } from '@/models/sessions'
import { snoozePresets, wakeText } from '@/models/snooze'
import { now } from '@/services/core'

/** A session dropped on one of the folded groups. The notice says what happened and takes it back. */
export function putAway(session: string, group: 'snoozed' | 'done' | 'archived') {
  const known = knownSession(session)
  if (!known) return
  const title = known.row.title
  const listing = known.row.listing
  if (group === 'archived') return archive(session)
  if (group === 'done') {
    void updateSession(session, { settled: true })
    return notify(`Marked “${title}” done`, { action: { label: 'Undo', run: () => void updateSession(session, { settled: false }) } })
  }
  const at = now(known.server)
  const morning = snoozePresets(at).find(({ label }) => label === 'Until tomorrow morning')!
  const before = listing?.snoozedUntil ?? '1970-01-01T00:00:00Z'
  void updateSession(session, { snoozedUntil: new Date(morning.at).toISOString() })
  notify(`Snoozed “${title}” until ${wakeText(morning.at, at)}`, { action: { label: 'Undo', run: () => void updateSession(session, { snoozedUntil: before }) } })
}
