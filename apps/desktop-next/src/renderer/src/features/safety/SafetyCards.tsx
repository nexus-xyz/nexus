import { Suspense, useEffect, useState } from 'react'
import { cn } from '@/lib/cn'
import { useSignedIn } from '@/models/account'
import { part } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { call } from '@/services/platform'
import type { CrashSeen, Resumable } from '@shared/contract'
import { useNotices } from './state'

const AfterCrash = part(() => import('./AfterCrash').then((m) => m.AfterCrash))
const ContinueAgents = part(() => import('./ContinueAgents').then((m) => m.ContinueAgents))
const Notices = part(() => import('./Notices').then((m) => m.Notices))

/**
 * What the app must say, one card at a time: a withdrawn build before anything, then Nexus's notices. In the middle of
 * the page (its anchor), or of the window while the side pane has the page's place. `under`: a sidebar that lies over
 * the page lies over them too.
 */
export function SafetyCards({ under }: { under: boolean }) {
  return (
    <>
      <div className={cn('pointer-events-none fixed inset-x-0 right-[anchor(--page_right,0px)] bottom-4 left-[anchor(--page_left,0px)] flex flex-col items-center gap-2 px-4', under ? 'z-19' : 'z-40')}>
        <Notice />
        <Resume />
      </div>
      <Crash />
    </>
  )
}

/** What it says is seldom there, so it is not in the page's first load. */
function Notice() {
  const told = useNotices()
  const [closed, setClosed] = useState<string>()
  if (!told.revoked && !told.notice && (!told.server || told.server.text === closed)) return null
  return (
    <Suspense>
      <Notices {...told} onClose={setClosed} />
    </Suspense>
  )
}

/** The agents an update stopped: each goes on only when the person says so. */
function Resume() {
  const [left, setLeft] = useState<Resumable['sessions']>([])
  const lists = useLists((s) => s.sessions)
  useEffect(() => void call('app.takeResumable').then((found) => found && setLeft(found.sessions), () => {}), [])
  // One that goes on already, or is gone, needs nothing.
  const waiting = left.filter(({ id }) => {
    const row = lists.get(id)?.row
    return row && !row.archived && row.state !== 'running' && row.state !== 'starting'
  })
  if (waiting.length === 0) return null
  return (
    <Suspense>
      <ContinueAgents waiting={waiting} onGone={(ids) => setLeft((all) => all.filter(({ id }) => !ids.includes(id)))} />
    </Suspense>
  )
}

/** Once after a crash, signed in. */
function Crash() {
  const signedIn = !!useSignedIn()
  const [crash, setCrash] = useState<CrashSeen | null>(null)
  useEffect(() => void (signedIn && call('app.takeCrash').then(setCrash, () => {})), [signedIn])
  return crash && (
    <Suspense>
      <AfterCrash crash={crash} onClose={() => setCrash(null)} />
    </Suspense>
  )
}
