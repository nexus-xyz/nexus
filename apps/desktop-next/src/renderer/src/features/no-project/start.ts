import { useState } from 'react'
import { ask } from '@/models/change'
import { kept } from '@/models/kept'
import { samePerson } from '@/models/scope'
import { useSending } from '@/models/sending'
import { upload, uploadAgain } from '@/features/composer'
import { dropNotices, NOT_STARTED, notify } from '@/models/notices'
import { startWords } from '@/models/sessions/starting'
import { call } from '@/services/platform'
import { unanswered } from '@/services/unanswered'
import { type Picked, sentWith, useCloudChoices } from './choices'

/** Sessions that Gateway made and whose first message did not arrive, by draft: the next try uses the same one. */
const made = kept<string>('made', { session: (_, session) => session })

/** Starts a session with no project in the cloud, with the message in `draft` and with what the person picked. */
export function useStartWithoutProject(draft: string, onStart: (session: string) => void) {
  const offered = useCloudChoices()
  const [picked, setPicked] = useState<Picked>({})
  const starting = useSending((s) => !!s[draft])

  async function send(text: string) {
    const session = await startWithoutProject(draft, text, picked, offered)
    if (session) onStart(session)
    return !!session
  }

  return { send, starting, choices: { picked, offered, onPick: (change: Picked) => setPicked((was) => ({ ...was, ...change })) } }
}

/** Answers the session, or undefined once the person was told why not. */
export async function startWithoutProject(draft: string, text: string, picked: Picked, offered: Parameters<typeof sentWith>[1]): Promise<string | undefined> {
  const same = samePerson()
  dropNotices(NOT_STARTED)
  try {
    const done = await startChat(draft, text, picked, sentWith(picked, offered))
    done?.sent()
    return done?.session
  } catch (error) {
    if (!same()) return undefined
    if (!unanswered(error)) uploadAgain(draft)
    notify(NOT_STARTED, { tone: 'error', description: startWords(error instanceof Error ? error : new Error(String(error)), 'cloud'), stays: true })
    return undefined
  }
}

/** The same start goes on from another box. */
export function moveMade(from: string, to: string) {
  const session = made.getState()[from]
  if (session) made.putAll({ [from]: undefined, [to]: session })
}

interface Started {
  session: string
  attachments: string[]
  /** Its files leave the box. */
  sent(): void
}
/** Answers the session, or undefined when somebody else is signed in now. Throws why not. */
export async function startChat(draft: string, text: string, picked: Pick<Picked, 'model'>, more: ReturnType<typeof sentWith>): Promise<Started | undefined> {
  const same = samePerson()
  let session = made.getState()[draft]
  if (session) {
    try {
      return await first(draft, session, text, picked, more)
    } catch (error) {
      // The person deleted the empty session meanwhile: this is a new start.
      if ((error as { code?: string }).code !== 'session_not_found' || !same()) throw error
      made.put(draft, undefined)
    }
  }
  session = await call('ask.start')
  if (!same()) return undefined
  made.put(draft, session)
  return first(draft, session, text, picked, more)
}

/** Sends the first message to `session`. */
async function first(draft: string, session: string, text: string, picked: Pick<Picked, 'model'>, more: ReturnType<typeof sentWith>): Promise<Started> {
  const { ids: attachments, sent } = await upload(draft, 'cloud', session)
  // Nothing is asked before the model is right.
  if (picked.model) await ask('cloud', 'configureSession', { session, model: picked.model })
  await ask('cloud', 'sendSessionMessage', { session, text, ...(attachments.length && { attachments }), ...more })
  made.put(draft, undefined)
  return { session, attachments, sent }
}
