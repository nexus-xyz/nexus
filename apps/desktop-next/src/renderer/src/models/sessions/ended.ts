import { useEffect } from 'react'
import { useShallow } from 'zustand/react/shallow'
import type { QueuedMessage } from '@shared/nexus-kit/protocol/types'
import { discardMessage, type Unsent, unsentOf, useOutbox } from './outbox'
import { useWaited } from './waited'
import { settle } from './waitedFate'

// A cloud session ended, and the person goes on in a new one. Nothing they wrote may stay behind, so first it has to be
// known of each message whether the agent got it.

/** Out, with no answer yet: the server may have it or not. */
const open = ({ state }: Unsent) => state === 'sending' || state === 'unanswered'

/** Whether something is still open. Asks the server while it is. `queue`: what the server shows as waiting, which never runs. */
export function useUnsettled(session: string, queue: readonly QueuedMessage[]): boolean {
  const turns = useWaited(useShallow((all) => (all[session] ?? []).flatMap(({ turn, never, done }) => (never || done || queue.some((one) => one.turn === turn) ? [] : [turn]))))
  const out = useOutbox((all) => Object.values(all).some((one) => one?.session === session && open(one)))
  useEffect(() => {
    if (turns.length === 0) return
    const gone = new AbortController()
    void settle(session, turns, gone.signal)
    return () => gone.abort()
  }, [session, turns])
  return turns.length > 0 || out
}

/** The messages that never left this device, or were refused: the session does not have them. */
const kept = (session: string) => unsentOf(session).filter(([, { state }]) => state === 'failed' || state === 'held' || state === 'back')
export const useKeptBack = (session: string): boolean => useOutbox((all) => Object.values(all).some((one) => one?.session === session && one.state !== 'sent' && !open(one)))
/** Takes them out, the oldest first: whoever calls has their words and files now. */
export const takeKept = (session: string): Unsent[] => kept(session).map(([, one]) => one)
export const dropKept = (session: string) => kept(session).forEach(([id]) => discardMessage(id))
