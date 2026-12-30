import { Suspense, useState } from 'react'
import { retryLocal, takeOver, useConnection, useTakingOver } from '@/models/connection'
import type { LocalState } from '@shared/contract'
import { part } from '@/models/registry'
import { platform } from '@/services/platform'
import { Button, Pill } from '@/ui'

const UpdateWaits = part(() => import('./Details').then((m) => m.UpdateWaits))
const Problem = part(() => import('./Details').then((m) => m.Problem))

const WORDS: Partial<Record<LocalState, string>> = {
  'held-by-gpui': 'The other Nexus app runs the sessions on this computer. Quit it, or turn on "Keep agents running" there, to use them here.',
  refused: 'The background service on this computer rejected the connection.',
  unsupported: "Sessions on this computer aren't supported here yet.",
  offline: 'Reconnecting to this computer…',
}
/** A try that fails at once must still be seen to happen. */
const SHOWN_MS = 800

/** Why sessions on this computer cannot run. It says nothing while they can. */
export function LocalBanner() {
  const { state, error, problem, update } = useConnection()
  const waiting = useTakingOver((s) => s.waiting)
  const [tries, setTries] = useState({ running: false, done: 0 })
  // Dismissed until this update comes: a new wait after it shows the line again.
  const waits = !!update?.waitsFor.length
  const [dismissed, setDismissed] = useState(false)
  if (dismissed && !waits) setDismissed(false)
  if (!platform().has.localEngine) return null
  const retry = async () => {
    setTries(({ done }) => ({ running: true, done }))
    await Promise.all([retryLocal(), new Promise((r) => setTimeout(r, SHOWN_MS))]).catch(() => {})
    setTries(({ done }) => ({ running: false, done: done + 1 }))
  }
  const trying = tries.running || (state === 'starting' && !!problem)
  if (problem && !waiting && state !== 'ready') return <Problem problem={problem} trying={trying} again={tries.done > 0} retry={() => void retry()} />

  if (update && waits && (state === 'ready' || state === 'update-waits')) {
    // With the sessions closed, the line is all that says why: it stays.
    const closed = state !== 'ready'
    if (dismissed && !closed) return null
    return (
      <Suspense>
        <UpdateWaits update={update} closed={closed} dismiss={closed ? undefined : () => setDismissed(true)} />
      </Suspense>
    )
  }

  // A try on the way says "starting": the line stays while this waits for the other app.
  const words = waiting ? 'Quit the other Nexus app. Waiting for it to quit…' : WORDS[state]
  if (!words) return null
  const held = state === 'held-by-gpui'
  return (
    <Pill role="status">
      <span className="min-w-0 flex-1">
        {words} {!waiting && error && <span className="text-muted-foreground">{error}</span>}
      </span>
      {!waiting && state !== 'unsupported' && state !== 'offline' && (
        <Button size="sm" loading={tries.running} onClick={() => void (held ? takeOver() : retry())}>
          {held ? 'Take over' : 'Try again'}
        </Button>
      )}
    </Pill>
  )
}

/** Where the list would have the installed app's sessions: this app is too old to read them. */
export function MissesInstalled() {
  const misses = useConnection((s) => s.missesInstalled && s.state === 'ready')
  return misses ? <Pill role="status">Your earlier sessions are safe, but this version of Nexus can&apos;t show them. Update Nexus to see them.</Pill> : null
}
