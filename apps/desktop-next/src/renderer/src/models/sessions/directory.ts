// The person's sessions on their other computers, as the local engine's session directory has them
// (`listSessionDirectory`). It leaves out this computer's own sessions and ended ones. Read when "@" opens its menu, and
// when a message names a session that the lists do not have; kept for a few seconds.

import { useEffect } from 'react'
import type { DirectorySession } from '@shared/nexus-kit/protocol/types'
import { core, now } from '@/services/core'
import { scopedStore } from '../scope'
import { useSessionRow } from './lists'

/** How long a read is good for. */
const FRESH = 10_000

export const useDirectory = scopedStore<{ sessions: ReadonlyMap<string, DirectorySession>; at: number }>(() => ({ sessions: new Map(), at: 0 }))

/** An engine from before the directory has none. */
const offers = () => core('local').hello()?.features?.includes('sessionDirectory') ?? false

let reading: Promise<void> | undefined

/** Reads the directory again, unless a read is on its way or the last one is fresh. Signed out or with the mesh off it
 *  is empty. */
export function readDirectory() {
  if (!offers() || reading || now() - useDirectory.getState().at < FRESH) return
  reading = core('local')
    .call('listSessionDirectory', {})
    .then(({ sessions }) => useDirectory.setState({ sessions: new Map(sessions.map((one) => [one.id, one])), at: now() }))
    .catch(() => {})
    .finally(() => (reading = undefined))
}

/** A session on another computer, for a session that this app does not list. Undefined for one it lists. */
export function useDirectorySession(id: string): DirectorySession | undefined {
  const listed = !!useSessionRow(id)
  const entry = useDirectory((s) => (listed ? undefined : s.sessions.get(id)))
  useEffect(() => {
    if (!listed && !entry) readDirectory()
  }, [listed, entry])
  return entry
}
