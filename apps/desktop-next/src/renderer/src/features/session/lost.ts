import { addToDraft } from '@/models/drafts'
import { type Lost, lostNow, settleLost, type SentUp, trySend } from '@/models/sessions'
import { addFiles } from '@/features/composer'
import { notify } from '@/models/notices'
import { filesAgain, LOST, picturesOf } from './again'

// What waited when the engine or the agent went (models/sessions/lost.ts) goes out as new messages, in its order.

const going = new Set<string>()

/** Sends `messages` one after the other. One that does not go keeps the ones after it waiting. */
export async function sendLost(session: string, messages: readonly Lost[] = lostNow(session)): Promise<void> {
  if (going.has(session)) return
  going.add(session)
  try {
    for (const one of messages) {
      let files: SentUp[] | undefined
      try {
        files = await filesAgain(session, one.images)
      } catch {
        return notify("Couldn't send the attachments again. The message is still in the queue.", { tone: 'error' })
      }
      if (!files) return notify(LOST, { tone: 'error' })
      const sent = trySend(session, one.text, files)
      // From here the outbox has its words.
      settleLost(session, one.seq)
      if ((await sent) !== 'sent') return
    }
  } finally {
    going.delete(session)
  }
}

/** Sends the person's message, which goes first, and lets follow what waited. */
export function sendFirstThenLost(session: string, text: string, files?: readonly SentUp[], now?: boolean) {
  const waited = lostNow(session)
  void trySend(session, text, files, now).then((how) => (how === 'sent' && waited.length ? sendLost(session, waited) : undefined))
}

/** Puts it in the message box, to change it. */
export function editLost(session: string, one: Lost) {
  const pictures = picturesOf(one.images)
  if (!pictures) return notify(LOST, { tone: 'error' })
  addToDraft(session, one.text)
  settleLost(session, one.seq)
  void addFiles(session, pictures)
}
