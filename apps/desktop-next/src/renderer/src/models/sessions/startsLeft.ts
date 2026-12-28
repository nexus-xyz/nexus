import { turnOfKey } from '@shared/nexus-agent/words'
import { core } from '@/services/core'
import { renameDraft } from '../drafts'
import { arriveAs } from './arrive'
import { keyOf } from './earlyStop'
import { byHere, windowThere } from './leavingStarts'
import { type Begun, fresh, startNow, tellStart, useStarts } from './starts'

// A start whose window is gone: the app was closed in the middle

/** Where nobody can say whether that window is open. */
const LONG = 2 * 60_000
/** Its lock is there by then. */
const A_MOMENT = 3_000
export const CLOSED = 'Nexus was closed while this session started.'
/** The first look at what Nexus has can come before Nexus has read it. */
const LOOKS = 5
const looked = new Map<string, number>()
let timer: ReturnType<typeof setTimeout> | undefined
export function lookSoon(after = 0) {
  timer ??= setTimeout(() => {
    timer = undefined
    void look()
  }, after)
}
/** It does not go on by itself: it can cost money, and only a press starts anything. */
async function look() {
  let more = false
  for (const [id, one] of Object.entries(useStarts.getState())) {
    if (!one || byHere(one) || one.failed || one.session) continue
    const there = await windowThere(one)
    if (there || Date.now() - one.at < (there === false ? A_MOMENT : LONG)) more = true
    else if (one.server === 'nexus' && one.sent) {
      const session = await askedIn(one.sent)
      if (startNow(id) !== one) continue
      looked.set(id, (looked.get(id) ?? 0) + 1)
      if (session) goOn(id, session)
      else if (looked.get(id)! < LOOKS) more = true
      else tellLeft(id, one)
    } else if (startNow(id) === one) tellLeft(id, one)
  }
  if (more) lookSoon(A_MOMENT)
}

const tellLeft = (id: string, one: Begun) => tellStart(id, { step: undefined, failed: { words: one.sent ? `${CLOSED} It may run already. Trying again won't start a second one.` : `${CLOSED} Your message was not sent.`, unsure: !!one.sent } })

/** The conversation in which Nexus has this question: its turn has the question's name. Nothing is sent for it. */
async function askedIn(sent: NonNullable<Begun['sent']>): Promise<string | undefined> {
  const turn = turnOfKey(keyOf(sent))
  try {
    const { rows } = await core('nexus').call('listSessions', {})
    // The question is new, so it is in one that was used last.
    for (const { id: session } of [...rows].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)).slice(0, 5)) {
      const { head } = await core('nexus').call('listSessionEvents', { session, limit: 1 })
      const { events } = await core('nexus').call('listSessionEvents', { session, after: Math.max(head - 200, 0), limit: 200 })
      if (events.some((event) => event.turn === turn)) return session
    }
  } catch {
    // It cannot say now.
  }
  return undefined
}
function goOn(id: string, session: string) {
  looked.delete(id)
  renameDraft(id, session)
  arriveAs(id, session)
  // Its page is still to be read, unlike one that this window began.
  fresh.delete(session)
}
