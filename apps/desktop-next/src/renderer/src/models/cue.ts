import type { Cue } from '@shared/cue'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { call } from '@/services/platform'
import { useSettings } from './settings'

// The tests' document has no such word.
const inFront = () => typeof document !== 'undefined' && !!document.hasFocus?.()

/** The sessions on the screen, each as often as it shows. */
const shown: string[] = []
/** While a session is on the screen. Returns the end of it. */
export function inView(session: string) {
  shown.push(session)
  return () => void shown.splice(shown.indexOf(session), 1)
}

export function soundsOn() {
  const { sounds, reduceMotion } = useSettings.getState()
  return sounds && !reduceMotion && !matchMedia('(prefers-reduced-motion: reduce)').matches
}

let lastMessage = -Infinity

/** Only an incoming message can sound in the background. A burst updates the popup but rings once. */
export function cue(kind: Cue, session?: string) {
  if (session && !shown.includes(session)) return
  if ((kind !== 'message' && !inFront()) || !soundsOn()) return
  if (kind === 'message') {
    const now = performance.now()
    if (now - lastMessage < 1_000) return
    lastMessage = now
  }
  void call('app.cue', { cue: kind })
    .then(async (played) => played || (await import('@/services/cue')).playCue(kind))
    .catch(() => {})
}

/** Whether an answer landed between these two looks at a session: its turn ended by itself, and well. */
export const answered = (was: SessionRow | undefined, row: SessionRow | undefined) => !!was?.busy && !!row && row.id === was.id && !row.busy && !['failed', 'interrupted'].includes(row.lastTurn?.state ?? '')
