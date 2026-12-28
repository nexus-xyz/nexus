import { useSyncExternalStore } from 'react'
import { useBilled, useBudgetStop } from '@/features/pay'
import { hasEnded, leavingNow, useLeaving, useLive, useServerOf, useSessionRow } from '@/models/sessions'

const listen = (changed: () => void) => {
  window.addEventListener('online', changed)
  window.addEventListener('offline', changed)
  return () => {
    window.removeEventListener('online', changed)
    window.removeEventListener('offline', changed)
  }
}

/**
 * Whether a message cannot go to this session now, and why, when nothing else on the screen says it. A session on this
 * computer runs on without the network.
 */
export function useSendStop(session: string): { why?: string } | undefined {
  const online = useSyncExternalStore(listen, () => navigator.onLine)
  const cloud = useServerOf(session) === 'cloud'
  const over = hasEnded(useServerOf(session), useSessionRow(session)?.state)
  const unstarted = useLive(session, (s) => s.loaded && s.settled.length === 0)
  const leaving = leavingNow(useLeaving((all) => all[session]))
  const budget = useBudgetStop(useBilled(session))
  if (!online && cloud) return { why: "You're offline. Your cloud sessions keep running. Nexus reconnects when you're back." }
  if (unstarted && leaving) return { why: leaving.to === 'stop' ? 'This start is being stopped. What you write here is kept.' : 'This session is being started again. What you write here goes with it.' }
  // One that ran and ended has no box (components/States.tsx).
  if (over) return { why: "This session didn't start. What you write here is kept." }
  // The line over the message box says it.
  return budget && {}
}

/** What `whenConnected` needs of the client. */
export interface Link {
  status(): { kind: string }
  statusChanges(listener: (status: { kind: string }) => void): () => void
}

/**
 * Resolves true once the service is connected, so that a message pressed before then goes once, when it is. False:
 * the person went elsewhere first (`signal`), and the words stay in that place's draft.
 */
export function whenConnected(link: Link, signal: AbortSignal): Promise<boolean> {
  if (link.status().kind === 'up') return Promise.resolve(true)
  return new Promise((resolve) => {
    const listening: { stop?: () => void } = {}
    let done = false
    const end = (up: boolean) => {
      if (done) return
      done = true
      listening.stop?.()
      signal.removeEventListener('abort', gone)
      resolve(up)
    }
    const gone = () => end(false)
    signal.addEventListener('abort', gone)
    listening.stop = link.statusChanges((status) => status.kind === 'up' && end(true))
    if (done) listening.stop()
  })
}
