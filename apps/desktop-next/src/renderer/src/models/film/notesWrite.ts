import { call } from '@/services/platform'
import { readJson } from '@/services/persist'
import { notify } from '../notices'
import { OUT, scopeKey } from '../account'
import { flushKept, isWritten, mayKeep } from '../kept'
import { samePerson, scopedStore } from '../scope'
import { type FilmNote, type NoteTarget, type Saved, saved } from './notes'
import { receipts } from './notesHandoff'
import { useFilms } from './store'

interface Writing extends NoteTarget {
  id: string
  text: string
}
export const useWritingNote = scopedStore<Record<string, Writing | undefined>>(() => ({}))
const saving = new Set<string>()
export function startNote(session: string, target: NoteTarget) {
  const old = useWritingNote.getState()[session]
  const text = old && !saving.has(old.id) ? old.text : ''
  useWritingNote.setState({ [session]: { ...target, id: crypto.randomUUID(), text: text.trim() ? text : '' } })
}

export async function addNote(session: string, target: NoteTarget, words: string) {
  const text = words.replace(/\r\n?/g, '\n').trim()
  const same = samePerson()
  const scope = scopeKey()
  if (!text || !scope || scope === OUT || !await mayKeep() || !same()) throw new Error("Couldn't save this note on this computer.")
  const active = useFilms.getState()[session]?.project
  if (target.project !== undefined && active != null && active !== target.project) throw new Error('Open the original project to save this note.')
  const id = crypto.randomUUID()
  const { from: frame, revision, area } = target
  // A missing frame leaves a usable text note. Wait for the capture before another window can send it.
  const picture = await call('app.film.keepPicture', { session, note: id, revision, frame, area }).catch(() => null)
  if (!same()) throw new Error('The account changed.')
  const note: Saved = { ...target, project: target.project ?? active ?? undefined, picture, id, text, session, state: 'waiting', at: Date.now() }
  saved.put(id, note)
  flushKept()
  if (!isWritten('filmNotes', id)) {
    saved.put(id, undefined)
    flushKept()
    dropPictures(session, [id])
    throw new Error("Couldn't save the note. Free up space and try again.")
  }
  await call('app.keepStorage').catch(() => {
    // The note is already in storage. Keep one chip even if main did not answer.
    if (same()) notify("Couldn't confirm the video note was saved. Keep this window open.", { tone: 'error' })
  })
  return note
}

/** Turns what the person is writing into a waiting note. Their words stay in the box if that fails. */
export async function saveWriting(session: string) {
  const note = useWritingNote.getState()[session]
  if (!note?.text.trim() || saving.has(note.id)) return null
  const same = samePerson()
  saving.add(note.id)
  try {
    const saved = await addNote(session, note, note.text)
    if (useWritingNote.getState()[session]?.id === note.id) useWritingNote.setState({ [session]: undefined })
    return saved
  } catch (error) {
    const now = useWritingNote.getState()[session]
    if (same() && !now?.text.trim()) useWritingNote.setState({ [session]: now ? { ...now, text: note.text } : note })
    throw error
  } finally {
    saving.delete(note.id)
  }
}

export function dropPictures(session: string, notes: string[]) {
  void call('app.film.dropPictures', { session, notes }).catch(() => {})
}

// The storage event from another window can arrive after the lock changes hands.
export async function withWaiting(session: string, notes: FilmNote[], run: () => Promise<boolean>) {
  const scope = scopeKey()
  const same = samePerson()
  if (!scope || scope === OUT || !navigator.locks || !notes.length || new Set(notes.map(({ id }) => id)).size !== notes.length) return false
  return navigator.locks.request(`nexus.video.${scope}.${session}`, async () => {
    if (!same()) return false
    const folder = 'kept/' + encodeURIComponent(scope)
    for (const { id, picture, project } of notes) {
      const note = readJson<Saved | null>(folder + '/filmNotes/' + id, null)
      if (note?.session !== session || note.picture !== picture || note.project !== project) return false
      if (receipts.getState()[id] || readJson(folder + '/filmSent/' + id, null)) return false
    }
    return run()
  })
}

export function removeNote(session: string, note: FilmNote) {
  return withWaiting(session, [note], async () => {
    saved.put(note.id, undefined)
    flushKept()
    dropPictures(session, [note.id])
    return true
  })
}
