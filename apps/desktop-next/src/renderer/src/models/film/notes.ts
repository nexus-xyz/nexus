import { useEffect, useMemo } from 'react'
import type { FilmPicked } from '@shared/film/messages'
import { call } from '@/services/platform'
import { readJson } from '@/services/persist'
import { notify } from '../notices'
import { OUT, scopeKey } from '../account'
import { flushKept, isWritten, kept, mayKeep } from '../kept'
import { samePerson, scopedStore } from '../scope'
import { receipts } from './notesHandoff'
import { useFilms } from './store'

export interface NoteTarget {
  project?: string
  revision: string
  composition: string
  from: number
  to: number | null
  area: FilmPicked['area'] | null
  element: FilmPicked['element']
  fps?: number
  scene?: string | null
  version?: number | null
}
export interface FilmNote extends NoteTarget {
  /** The path reserved by main for this capture. Null means text only. */
  picture?: string | null
  id: string
  text: string
  state: 'waiting' | 'sent' | 'done'
}

interface Saved extends FilmNote {
  session: string
  at: number
}
const options = { words: true, stays: true, session: (_: string, entry: { session: string }) => entry.session }
// Distinct keys for each note and each transition. A window typing a note can never write back an old list.
const saved = kept<Saved>('filmNotes', options)
export const finished = kept<{ session: string }>('filmDone', options)

interface Writing extends NoteTarget {
  id: string
  text: string
}
// Send now must respect the same session restrictions as the visible composer.
export const useCanSendNote = scopedStore<Record<string, boolean>>(() => ({}))
export function useNoteComposer(session: string | undefined, allowed: boolean) {
  useEffect(() => {
    if (!session || !allowed) return
    useCanSendNote.setState({ [session]: true })
    return () => {
      const { [session]: _, ...rest } = useCanSendNote.getState()
      useCanSendNote.setState(rest, true)
    }
  }, [session, allowed])
}

export const useWritingNote = scopedStore<Record<string, Writing | undefined>>(() => ({}))
const saving = new Set<string>()
export function startNote(session: string, target: NoteTarget) {
  const old = useWritingNote.getState()[session]
  const text = old && !saving.has(old.id) ? old.text : ''
  useWritingNote.setState({ [session]: { ...target, id: crypto.randomUUID(), text: text.trim() ? text : '' } })
}

function list(session: string, all = saved.getState(), sent = receipts.getState(), done = finished.getState()): FilmNote[] {
  const notes = Object.values(all).filter((note): note is Saved => note?.session === session)
  return notes.sort((a, b) => a.at - b.at || a.id.localeCompare(b.id)).map((note) => ({
    ...note, state: done[note.id] ? 'done' : sent[note.id] ? 'sent' : 'waiting',
  }))
}
export function useFilmNotes(session: string): FilmNote[] {
  const all = saved()
  const sent = receipts()
  const done = finished()
  return useMemo(() => list(session, all, sent, done), [session, all, sent, done])
}

export const waitingNotes = (session: string) => list(session).filter((note) => note.state === 'waiting')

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
