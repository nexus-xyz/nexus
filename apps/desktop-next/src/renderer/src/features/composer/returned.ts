import { useEffect } from 'react'
import { addToDraft, useHolds } from '@/models/drafts'
import { bySession, flushKept, kept } from '@/models/kept'
import { cameBack, discardMessage, useCameBack } from '@/models/sessions/outbox'
import { giveFiles, useHasFiles } from './files'

// A message whose session was not there for the person comes back: with its files into that session's message box, under
// what is typed there. Until the box shows, it stays with the messages on their way (models/sessions/outbox.ts), which
// are the person's own in their organization, as the box is.

/** The boxes with something in them that was not sent. */
const returned = kept<true>('returned', { session: bySession })

function take(session: string) {
  const all = cameBack(session)
  if (all.length === 0) return
  for (const [id, { text, files }] of all) {
    addToDraft(session, text)
    if (files?.length) giveFiles(session, files)
    discardMessage(id)
  }
  returned.put(session, true)
  flushKept()
}

/** Whether the box of `session` holds a message that came back, until it is sent or removed. */
export function useReturned(session: string): boolean {
  const waits = useCameBack(session)
  useEffect(() => {
    if (!waits) return
    if (!navigator.locks) return take(session)
    // In one window: the others hear of it a moment later.
    void navigator.locks.request(`nexus.returned.${session}`, { ifAvailable: true }, async (mine) => {
      if (!mine) return
      take(session)
      await new Promise((done) => setTimeout(done, 1_000))
    })
  }, [waits, session])
  const empty = [useHolds(session, ''), !useHasFiles(session)].every(Boolean)
  const is = returned((all) => !!all[session])
  useEffect(() => {
    if (is && empty) returned.put(session, undefined)
  }, [is, empty, session])
  return is && !empty
}
