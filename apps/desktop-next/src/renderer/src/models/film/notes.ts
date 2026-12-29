// The composer reads notes on every start. What writes them is in notesWrite.ts, which loads when it is used.
import { useEffect, useMemo } from 'react'
import type { FilmPicked } from '@shared/film/messages'
import { kept } from '../kept'
import { scopedStore } from '../scope'
import { receipts } from './notesHandoff'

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

export interface Saved extends FilmNote {
  session: string
  at: number
}
const options = { words: true, stays: true, session: (_: string, entry: { session: string }) => entry.session }
// Distinct keys for each note and each transition. A window typing a note can never write back an old list.
export const saved = kept<Saved>('filmNotes', options)
export const finished = kept<{ session: string }>('filmDone', options)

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
