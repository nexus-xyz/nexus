import { newKey } from '@/services/core'
import { call } from '@/services/platform'
import { mayKeep } from '../kept'
import { samePerson } from '../scope'
import { lastSeen, liveNow } from '../sessions/live'
import { knownSession } from '../sessions/lists'
import { post, releasePost, useOutbox, type SentUp } from '../sessions/outbox'
import { type FilmNote, useCanSendNote } from './notes'
import { durable, forgetHandoff, published, record, reserve, type Handoff } from './notesHandoff'
import { noteText } from './notesText'
import { dropPictures, withWaiting } from './notesWrite'
import { useFilms } from './store'

export type Enqueue = (files?: readonly SentUp[], now?: boolean, delivered?: () => void) => Promise<boolean>
type Send = (text: string, enqueue: Enqueue) => void | boolean | Promise<void | boolean>

const pictureError = () => new Error("Couldn't share a video note picture. Open the original project and try again.")
const storageError = () => new Error("Couldn't save your message. Free up space and try again.")

/** A declined upload never reaches here. A saved message is private until its pictures are available. */
export async function complete(message: string, entry: Handoff, delivered?: () => void) {
  const { session, notes } = entry
  const same = samePerson()
  const one = useOutbox.getState()[message]
  if (!one?.preparing || one.session !== session || one.key !== message) return false
  const shared = published(entry)
  let accepted = false
  try {
    if (!await mayKeep() || !same()) return false
    if (!await durable(message, one)) throw storageError()
    if (!same()) return false
    const ids = Object.keys(notes).filter((id) => notes[id]!.picture)
    if (!shared && ids.length) {
      const projects = new Set(ids.map((id) => notes[id]!.project))
      const active = useFilms.getState()[session]?.project
      if (projects.size > 1 || (active != null && !projects.has(active))) throw pictureError()
      const paths = await call('app.film.sharePictures', { session, notes: ids })
      if (!same()) return false
      if (paths.length !== ids.length || ids.some((id, i) => !paths[i] || paths[i] !== notes[id]!.picture)) {
        throw pictureError()
      }
    }
    if (!record(entry)) throw storageError()
    const result = releasePost(message)
    if (!result) return false
    accepted = true
    if (delivered) void result.then((how) => { if (how === 'sent' && same()) delivered() })
    if (ids.length) dropPictures(session, ids)
    return true
  } finally {
    if (same() && (accepted || !shared)) {
      if (!accepted) useOutbox.put(message, undefined)
      forgetHandoff(message)
    }
  }
}

export async function sendNotes(session: string, notes: FilmNote[], body: string, send: Send) {
  const same = samePerson()
  return withWaiting(session, notes, async () => {
    const message = newKey()
    const blocks = notes.map((note) => noteText(note, note.picture ?? null))
    const text = [...blocks, ...(body ? [body] : [])].join('\n\n')
    let accepted = false
    await send(text, async (files, now, delivered) => {
      if (!same() || accepted || !await mayKeep() || !same()) return false
      const after = lastSeen(session)
      const entry = { session, notes: Object.fromEntries(notes.map(({ id, picture, project }) => [id, { session, message, after, project, picture: picture ?? null }])) }
      if (!reserve(message, entry)) {
        forgetHandoff(message)
        throw storageError()
      }
      const live = liveNow(session)
      const row = knownSession(session)?.row
      const queues = !now && (live?.turn !== undefined || (!!live?.kept && !!row?.busy) || row?.state === 'starting')
      const how = await post(session, text, {
        key: message, preparing: true, after, now, queues, files, attachments: files?.map(({ uploaded }) => uploaded.id),
      })
      if (!same()) return false
      if (how === 'refused') {
        forgetHandoff(message)
        return false
      }
      accepted = await complete(message, entry, delivered)
      return accepted
    })
    return accepted
  })
}

/** This send leaves the composer's text, files, comments and all other notes in place. */
export function sendNoteNow(session: string, note: FilmNote) {
  const allowed = () => useCanSendNote.getState()[session] && knownSession(session)?.server === 'local'
  if (!allowed()) return Promise.resolve(false)
  return sendNotes(session, [note], '', (_, enqueue) => allowed() && enqueue(undefined, true))
}
