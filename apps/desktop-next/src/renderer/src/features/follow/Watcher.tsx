import { useEffect, useRef } from 'react'
import { useLive } from '@/models/sessions'
import { useSettings } from '@/models/settings'
import { touched } from '@/models/workbench/follow'
import { newest, targetIn } from './targets'
import { inSession } from '@/models/change'

/** How long a thing has to stay the newest before the pane goes there: a burst opens only its end. */
const QUIET = 125

/** Tells the pane what the agent touches. It draws nothing. */
export function Watcher({ session }: { session: string }) {
  const latest = useLive(session, (live) => (live.loaded ? newest(live.rows) : undefined))
  const from = useLive(session, (live) => live.from)
  const before = useRef<{ session: string; from: number; value: string }>(undefined)
  useEffect(() => {
    if (latest === undefined) return
    const had = before.current
    // What was there when the session opened is not news, nor what an older part has.
    if (!latest || had?.session !== session || had.from !== from || had.value === latest) {
      before.current = { session, from, value: latest }
      return
    }
    let gone = false
    const later = setTimeout(async () => {
      before.current = { session, from, value: latest }
      const target = targetIn(latest)
      // A link can come before its file, or name one as an example: only a file that is there opens.
      if (target.tool === 'files' && !(await inSession(session, 'readSessionFile', { path: target.path!, offset: 0 }).then(Boolean, () => false))) return
      if (!gone) touched(session, target, target.tool !== 'changes' || useSettings.getState().followEdits)
    }, QUIET)
    return () => {
      gone = true
      clearTimeout(later)
    }
  }, [session, latest, from])
  return null
}
