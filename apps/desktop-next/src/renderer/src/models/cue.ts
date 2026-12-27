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

/**
 * A soft sound, only while the app is in front, never for a `session` that is not on the screen, and never on a computer
 * whose own sounds are off or that asks for less motion: a calmer app.
 */
export function cue(kind: Cue, session?: string) {
  if (session && !shown.includes(session)) return
  const { sounds, reduceMotion } = useSettings.getState()
  if (!sounds || reduceMotion || !inFront() || matchMedia('(prefers-reduced-motion: reduce)').matches) return
  void call('app.cue', { cue: kind })
    .then(async (played) => played || (await import('@/services/cue')).playCue(kind))
    .catch(() => {})
}

/** Whether an answer landed between these two looks at a session: its turn ended by itself, and well. */
export const answered = (was: SessionRow | undefined, row: SessionRow | undefined) => !!was?.busy && !!row && row.id === was.id && !row.busy && !['failed', 'interrupted'].includes(row.lastTurn?.state ?? '')
