import type { HeldBy } from '@shared/nexus-kit/protocol/types'
import { resume } from '@shared/nexus-kit/protocol/waiting'
import { CONTINUE } from '@shared/view-models'
import { askToGoOn, changeQueued, editingNow, hasEnded, isTheirs, knownSession, liveNow, lostNow, useLive, useLost, useServerOf, useSessionRow, useTheirs } from '@/models/sessions'
import { cutByClosing } from './conversation'
import { sendLost } from './lost'

// Messages that wait for the person go when the person says: Resume, Enter in an empty box, a new message, or Send now.
// The rule of when Resume shows, and which message it sends, is the shared one.

type Waiting = readonly { turn: string; held: boolean; heldBy?: HeldBy | null }[]
/** Whether the person paused this message themselves. It goes only when they say so on its own row. */
type Theirs = (one: Waiting[number]) => boolean

/** The message Resume sends, the others following it. A message being changed is held by its edit, not waiting. */
export function resumable(queue: Waiting, working: boolean, limited: boolean, theirs: Theirs): string | undefined {
  const at = resume(queue.map((one) => one.held && !editingNow.has(one.turn) && !theirs(one)), working, limited)
  return at === undefined ? undefined : queue[at]!.turn
}

/**
 * The message an Enter in an empty box sends. With the send-now key, while the agent works, it is the first that the
 * person did not pause, and it alone goes into the turn under way. Without it, it is Resume.
 */
export function toSend(queue: Waiting, working: boolean, limited: boolean, now: boolean, theirs: Theirs): string | undefined {
  if (!now || !working) return resumable(queue, working, limited, theirs)
  return queue.find((one) => !theirs(one) && !editingNow.has(one.turn))?.turn
}

/** What goes on with a turn that Nexus closing cut. The messages that wait follow it, so none of them is sent beside it. */
export const resumeTurn = (session: string) => {
  const waited = lostNow(session)
  void askToGoOn(session, CONTINUE).then((how) => (how === 'sent' && waited.length ? sendLost(session, waited) : undefined))
}

/** Whether Nexus closed in the middle of the last turn, and it waits for the person. Never from the kept part: the turn may go on by now. */
export function useCut(session: string): boolean {
  const row = useSessionRow(session)
  const over = hasEnded(useServerOf(session), row?.state)
  const cut = useLive(session, (s) => !s.kept && s.turn === undefined && cutByClosing(s.rows))
  return cut && !over && !row?.limited
}

/** Resume for the messages that wait, when it shows. */
export function useResume(session: string): (() => void) | undefined {
  const row = useSessionRow(session)
  const over = hasEnded(useServerOf(session), row?.state)
  const limited = !!row?.limited
  const theirs = useTheirs(session)
  const turn = useLive(session, (s) => resumable(s.queue, s.turn !== undefined, limited, theirs))
  const lost = useLost(session).length > 0
  // The cut turn goes first, and its own line says so (./components/ContinueBar.tsx).
  const cut = useCut(session)
  if (over || cut) return undefined
  // These waited longest. The queue's own follow the first of them, as they follow every message after a stop.
  if (lost) return () => void sendLost(session)
  return turn === undefined ? undefined : () => void changeQueued(session, turn, { kind: 'sendNow' })
}

/** Enter in an empty message box. True when the press was taken. */
export function emptyEnter(session: string, now: boolean, limited: boolean): boolean {
  const live = liveNow(session)
  const known = knownSession(session)
  if (!live || hasEnded(known?.server, known?.row.state)) return false
  if (!live.kept && live.turn === undefined && !limited && cutByClosing(live.rows)) return resumeTurn(session), true
  if (lostNow(session).length > 0) return void sendLost(session), true
  const turn = toSend(live.queue, live.turn !== undefined, limited, now, (one) => isTheirs(session, one))
  if (turn === undefined) return false
  void changeQueued(session, turn, { kind: 'sendNow' })
  return true
}
