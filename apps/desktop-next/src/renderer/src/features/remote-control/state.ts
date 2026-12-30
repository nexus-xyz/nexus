import type { RemoteView } from '@shared/contract'
import { useAccount } from '@/models/account'
import { useConnection } from '@/models/connection'
import { openOverlay, useOverlay } from '@/models/overlay'
import { samePerson, scopedStore } from '@/models/scope'
import { call, platform } from '@/services/platform'
import { useRemoteOn } from './on'
import { nextQuestion, type Question } from './questions'

// Remote control as the engine on this computer has it, and the questions it asks the person. The window reads it every
// 3 s while the person looks at it, as the desktop app does, so a phone that asks is answered at once; and once a minute
// otherwise, which the person sees when they come back.

declare module '@/models/registry' {
  interface Overlays {
    'remote-question': { question: Question }
  }
}

export const useRemote = scopedStore<{ view: RemoteView | null; failed: boolean; held: ReadonlySet<string> }>(() => ({ view: null, failed: false, held: new Set() }))

const LOOKED_AT_MS = 3_000
const AWAY_MS = 60_000

/** The person put this question off for this run of the app. */
export const hold = (key: string) => useRemote.setState(({ held }) => ({ held: new Set([...held, key]) }))

// A background read must not replace a newer retry or an answer to a device.
let revision = 0

/** The newest answer, and what it asks. */
export function take(view: RemoteView | null) {
  revision++
  useRemote.setState({ view, failed: false })
  useRemoteOn.setState({ on: !!view?.control?.available && !!view.control.enabled })
  askNext()
}

/** One question at a time, and never over another dialog: the person may be in the middle of something there. */
export function askNext() {
  if (useOverlay.getState().open) return
  const { view, held, failed } = useRemote.getState()
  if (failed) return
  const question = nextQuestion(view, held)
  if (question) openOverlay('remote-question', { question })
}

// Both stores change only once the platform has started, so `platform()` is not asked before then.
const canAsk = () => useAccount.getState().auth.status === 'signed-in' && useConnection.getState().state === 'ready' && platform().has.localEngine

export async function readRemote(): Promise<RemoteView | null> {
  if (!canAsk()) {
    take(null)
    return null
  }
  const same = samePerson()
  const at = ++revision
  try {
    const view = await call('remote.view')
    if (same() && at === revision) take(canAsk() ? view : null)
    return view
  } catch {
    if (same() && at === revision) {
      if (canAsk()) useRemote.setState({ failed: true })
      else take(null)
    }
    return null
  }
}

/** From the start of the app's main window. */
export function watchRemote() {
  let timer: ReturnType<typeof setTimeout> | undefined
  let reading = false
  const looked = () => document.visibilityState === 'visible' && document.hasFocus()
  const tick = async () => {
    clearTimeout(timer)
    if (!reading) {
      reading = true
      await readRemote().finally(() => (reading = false))
    }
    // Signed out, or no engine yet: the stores below start it again.
    if (canAsk()) timer = setTimeout(() => void tick(), looked() ? LOOKED_AT_MS : AWAY_MS)
  }
  window.addEventListener('focus', () => void tick())
  useConnection.subscribe((now, was) => now.state !== was.state && void tick())
  useAccount.subscribe((now, was) => now.auth.status !== was.auth.status && void tick())
  // A dialog that closed may have waited in front of a question.
  useOverlay.subscribe((now, was) => !now.open && was.open && askNext())
  void tick()
}
