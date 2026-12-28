import { addToDraft } from '@/models/drafts'
import { dropEdit, keepEdit } from '@/models/edits'
import { notify } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { changeQueued, editingNow, liveNow, saysHolder } from '@/models/sessions'

// Changing a queued message. It is on hold meanwhile, so the end of a turn does not send the old words from under the
// person, and words that could not reach it go to the message box.
//
// A server that says who holds a message lets all of its own go together. So the edit takes one that the server keeps as
// well, and gives it back to the server at the end, which knows whether it still waits.

export function editQueued(session: string, turn: string, was: { text: string; held: boolean; theirs?: boolean }) {
  editingNow.add(turn)
  const says = saysHolder(session)
  const mine = says ? !was.theirs : !was.held
  const took = mine ? changeQueued(session, turn, { kind: 'hold', held: true }) : undefined
  const waiting = () => !!liveNow(session)?.queue.some((one) => one.turn === turn)
  const lastEnd = () => liveNow(session)?.rows.findLast((row) => row.kind === 'end')
  const before = lastEnd()?.key
  // A turn that was stopped or failed meanwhile keeps what waits. To release the edit's hold would send the message.
  const stoppedMeanwhile = () => {
    const last = lastEnd()
    return !liveNow(session)?.turn && last?.key !== before && last?.status !== 'completed'
  }

  const same = samePerson()
  return {
    /** What the person typed so far. */
    typed: (text: string) => (text.trim() === was.text ? dropEdit(turn) : keepEdit(turn, session, text)),
    /** Ends the edit. `text` undefined: as it was. */
    async end(text?: string) {
      editingNow.delete(turn)
      // Somebody else is signed in: the words wait for who typed them.
      if (!same()) return
      const next = text?.trim()
      const changed = next && next !== was.text ? next : undefined
      if (!changed) dropEdit(turn)
      if (!waiting()) {
        if (!changed) return
        dropEdit(turn)
        addToDraft(session, changed)
        notify('That message was sent before you saved your change. Your edited text is in the message box.')
        return
      }
      // The words that did not reach it are the person's again.
      if (changed) {
        const took = await changeQueued(session, turn, { kind: 'edit', text: changed })
        if (!same()) return
        if (!took) addToDraft(session, changed)
        dropEdit(turn)
      }
      // An engine takes saved words as the end of every hold, so it may have sent the message by now: that is no fault.
      const mayBeSent = !!changed
      // What the person paused stays paused.
      if (changed && was.theirs) return void (await changeQueued(session, turn, { kind: 'hold', held: true }, true))
      // Without the edit's hold there is none to end, and to end the server's would send the message.
      if (says ? await took : mine && !stoppedMeanwhile()) await changeQueued(session, turn, { kind: 'hold', held: false }, mayBeSent)
    },
  }
}
