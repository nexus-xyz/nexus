import { addFiles, sendFile } from '@/features/composer'
import { addToDraft } from '@/models/drafts'
import { notify } from '@/models/notices'
import { knownSession, type Picture, replaceMessage, type SentUp } from '@/models/sessions'
import { decode } from '@/models/workbench/bytes'

// Going back to a message never loses it: its words and its files are in hand before anything is cut.

/** A sent message, as far as sending or writing it again needs. */
export interface Sent {
  seq: number
  text: string
  images: readonly Picture[]
}

/** The message's pictures as files again. Undefined: one of them is not here, so it cannot be given back whole. */
export function picturesOf(images: readonly Picture[]): File[] | undefined {
  const files: File[] = []
  for (const [at, { type, data, name }] of images.entries()) {
    if (!data) return undefined
    const bytes = decode(data)
    files.push(new File([bytes], name || `picture-${at + 1}.${type.split('/')[1] ?? 'png'}`, { type }))
  }
  return files
}

export const LOST = "This message's attachments are no longer available, so it can't be sent again. Write a new message and attach the files."

/** The pictures sent up again, for a new message. Undefined: one is not here. Throws when they do not go up. */
export async function filesAgain(session: string, images: readonly Picture[]): Promise<SentUp[] | undefined> {
  const files = picturesOf(images)
  const server = knownSession(session)?.server
  if (!files || !server) return undefined
  return Promise.all(files.map(async (file) => {
    const about = { name: file.name, type: file.type, size: file.size }
    const id = await sendFile(server, session, { ...about, file })
    return { ...about, id, uploaded: { server, session, id, at: Date.now() } }
  }))
}

/** Takes the answer away and sends the same message again, with its files. */
export async function askAgain(session: string, { seq, text, images }: Sent): Promise<void> {
  let sent: SentUp[] | undefined
  try {
    sent = await filesAgain(session, images)
  } catch {
    return notify("Couldn't send the attachments again. Nothing changed.", { tone: 'error' })
  }
  if (!sent) return notify(LOST, { tone: 'error' })
  await replaceMessage(session, seq, text, sent)
}

/** After a rewind: the message and its files go back into the composer, beside what is there. */
export async function giveBack(session: string, text: string, files: File[]): Promise<void> {
  addToDraft(session, text)
  await addFiles(session, files)
}
