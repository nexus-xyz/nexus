import type { UpdateSessionArgs } from '@shared/nexus-kit/protocol/types'
import { navigate, useNavigation } from '@/models/navigation'
import { deletes } from '@/models/fullDelete'
import { archiveSessions, canRestore, isFolderGone, knownSession, sessionOf, updateSession } from '@/models/sessions'
import { failed, notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { wordsOfStayed } from './deleteWords'
import { endSelect, useSelect } from './select'
import { inSession } from '@/models/change'

// One action on every picked session.

const picked = () => [...useSelect.getState().ids].filter((id) => knownSession(id))

/** Leaves the open session before it goes. */
function leave(ids: readonly string[]) {
  const open = sessionOf(useNavigation.getState().route)
  if (open && ids.includes(open)) navigate('home')
}

export function changeAll(change: Omit<UpdateSessionArgs, 'session' | 'idempotencyKey'>) {
  const ids = picked()
  if (change.archived) {
    leave(ids)
    void archiveSessions(ids)
  } else for (const session of ids) if (change.archived !== false || canRestore(knownSession(session)?.row)) void updateSession(session, change)
  endSelect()
}

/** Those that can't be deleted stay as they are. `unsure`: the person was told that these can have work which is only on their machine. */
export function deleteAll(unsure: readonly string[] = []) {
  const ids = picked().filter(deletes)
  leave(ids)
  const names = new Map(ids.map((id) => [id, knownSession(id)?.row.title ?? '']))
  const stayed: string[] = []
  const all = ids.map((session) =>
    inSession(session, 'deleteSession', isFolderGone(session) || unsure.includes(session) ? { discardUncommitted: true } : {}).catch((error: { code?: string }) => {
      if (error.code === 'confirmation_required') stayed.push(names.get(session)!)
      else failed("Couldn't delete the session")(error)
    }),
  )
  // Each is asked about alone, so one line names them all.
  void Promise.all(all).then(() => {
    if (!stayed.length) return
    const [title, description] = wordsOfStayed(stayed)
    notify(title, { tone: 'error', description, stays: true })
  })
  endSelect()
}

/** Every picked session is archived, so the bar offers to bring them back. */
export const allArchived = (ids: Iterable<string>) => [...ids].every((id) => knownSession(id)?.row.archived)
/** At least one of them can come back. */
export const anyRestores = (ids: Iterable<string>) => [...ids].some((id) => canRestore(knownSession(id)?.row))
export const snoozePicked = () => openOverlay('snooze', { sessions: picked() })
