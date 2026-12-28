import { addFiles, clearFiles, giveFiles, notUploaded, upload, type Uploaded } from '@/features/composer'
import { addToDraft } from '@/models/drafts'
import { dropEdit, keepEdit } from '@/models/edits'
import { notify } from '@/models/notices'
import { samePerson, scopedStore } from '@/models/scope'
import { keepLive, knownSession, liveNow, replaceMessage, stopTurn } from '@/models/sessions'
import { LOST, picturesOf, type Sent } from './again'
import { splitSent, type SentFile } from './sent'

// A sent message being changed in place. Nothing is taken away until Send, and Send cuts only once the message's
// files are on the server again.

export interface Edit {
  seq: number
  text: string
  /** What the message said. */
  was: string
  /** Files the session already has on its computer: they stay with the message. */
  files: readonly SentFile[]
  sending: boolean
  /** Send was pressed while the agent works: it is asked to stop first. */
  stopping?: boolean
  /** The agent went on all the same. */
  unstopped?: boolean
  failed?: boolean
}

export const useEditing = scopedStore<Readonly<Record<string, Edit>>>(() => ({}))
/** The draft that holds the pictures of the edit. */
export const editDraft = (session: string) => `edit:${session}`

export function changeEdit(session: string, change: Partial<Edit>) {
  const now = useEditing.getState()[session]
  if (!now) return
  useEditing.setState({ [session]: { ...now, ...change } })
  // The person's words, also after a quit. What it said before is in the transcript.
  if (change.text !== undefined) keepEdit(`message ${session}`, session, change.text)
}

export function endEdit(session: string) {
  const next = { ...useEditing.getState() }
  delete next[session]
  clearFiles(editDraft(session))
  dropEdit(`message ${session}`)
  useEditing.setState(next, true)
}

export async function startEdit(session: string, { seq, text, images }: Sent): Promise<void> {
  const pictures = picturesOf(images)
  if (!pictures) return notify(LOST, { tone: 'error' })
  endEdit(session)
  const sent = splitSent(text)
  useEditing.setState({ [session]: { seq, text: sent.text, was: sent.text, files: sent.files, sending: false } })
  await addFiles(editDraft(session), pictures)
}

/** The note that names files the session already has, as nexus-workbench writes it. */
const note = (files: readonly SentFile[]) =>
  files.length ? `\n\nAttached files (on this session's computer):${files.map((one) => `\n- ${JSON.stringify(one.name)}: ${JSON.stringify(one.path)}`).join('')}` : ''

/** How long the agent has to stop. */
const STOP = 20_000

/** Stops the agent, and answers whether its turn is over. The session may be out of sight meanwhile. */
async function stopped(session: string): Promise<boolean> {
  const letGo = keepLive(session)
  try {
    stopTurn(session)
    for (const end = Date.now() + STOP; Date.now() < end; ) {
      // The turn can be over a moment before the session says that it rests, and until then it cannot go back.
      const row = knownSession(session)?.row
      if (liveNow(session)?.turn === undefined && !row?.busy && !row?.background) return true
      await new Promise((done) => setTimeout(done, 100))
    }
    return false
  } finally {
    letGo()
  }
}

/** Send while the agent works: it stops first. If it does not, nothing is replaced and the words stay. */
async function stopFirst(session: string, { seq }: Edit): Promise<boolean> {
  const same = samePerson()
  changeEdit(session, { stopping: true, unstopped: false, failed: false })
  const done = await stopped(session)
  // Cancelled meanwhile, or another message is open now.
  if (!same() || useEditing.getState()[session]?.seq !== seq || !useEditing.getState()[session]?.stopping) return false
  changeEdit(session, { stopping: false, unstopped: !done })
  return done
}

export async function sendEdit(session: string): Promise<void> {
  const open = useEditing.getState()[session]
  if (!open || open.sending || open.stopping) return
  if (liveNow(session)?.turn !== undefined && !(await stopFirst(session, open))) return
  const edit = useEditing.getState()[session]
  const server = knownSession(session)?.server
  if (!edit || !server || edit.sending || liveNow(session)?.turn !== undefined) return
  changeEdit(session, { sending: true, failed: false })
  const same = samePerson()
  let up: Uploaded
  try {
    up = await upload(editDraft(session), server, session)
  } catch (error) {
    if (!same()) return
    notUploaded(error)
    return changeEdit(session, { sending: false, failed: true })
  }
  // From here the outbox has the words, whatever happens. Refused: nothing was cut, so the edit stays open.
  const sent = replaceMessage(session, edit.seq, edit.text.trim() + note(edit.files), up.files)
  dropEdit(`message ${session}`)
  const done = await sent
  if (!same()) return
  const still = useEditing.getState()[session]?.seq === edit.seq
  if (done) return still ? endEdit(session) : undefined
  if (still) return changeEdit(session, { sending: false, failed: true, text: edit.text })
  // The person went on to change another message: these words have no box of their own.
  addToDraft(session, edit.text)
  giveFiles(session, up.files)
}
