import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { navigate } from '@/models/navigation'
import { isStart, useLists } from '@/models/sessions'
import { useScopeEpoch } from '@/models/scope'
import { site } from '@/services/site'
import { showTabNotice } from '@/services/tabNotices'
import { moment, type Told, toldOf } from './moments'

/** A session that ends and starts again within this time (a queued message) did not finish. */
const SETTLE = 1_200

export function startTabNotices() {
  if (!site) return
  let before = new Map<string, Told>()
  let epoch = useScopeEpoch.getState()
  const now = (id: string) => useLists.getState().sessions.get(id)?.row

  useLists.subscribe(({ sessions, loaded }) => {
    if (!loaded.cloud) return
    const same = epoch === useScopeEpoch.getState()
    epoch = useScopeEpoch.getState()
    const next = new Map<string, Told>()
    for (const { row } of sessions.values()) {
      if (row.archived || isStart(row.id)) continue
      const is = toldOf(row)
      next.set(row.id, is)
      const words = same ? moment(before.get(row.id), is) : undefined
      if (words) tell(row, is, words)
    }
    before = next
  })

  function tell(row: SessionRow, is: Told, words: string) {
    setTimeout(
      () => {
        const later = now(row.id)
        if (later && toldOf(later) === is) showTabNotice(row.id, row.title || 'Untitled session', words, () => navigate('session', { session: row.id }))
      },
      is === 'approval' ? 0 : SETTLE,
    )
  }
}
