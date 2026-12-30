import { useEffect, useRef } from 'react'
import type { FilmState } from '@shared/contract'
import { kept } from '../kept'
import { useLive } from '../sessions/live'
import type { Row } from '../sessions/timeline'
import { type FilmNote, finished } from './notes'
import { receipts } from './notesHandoff'
import { noteText } from './notesText'
import { useFilms } from './store'

const ended = kept<{ session: string; revision: string }>('filmEnded', { stays: true, session: (_, entry) => entry.session })

const filmKey = (project: string | null | undefined, composition: string) => project == null ? composition : JSON.stringify([project, composition])

/** The revision of the files as they are now. An old version and a film that does not work have none. */
const liveRevision = (state: FilmState) => state.showing || state.building || state.problem || state.none ? null : state.revision

// Only settled user rows count. A queued message can be moved into a different turn before it is read.
export function seeTurns(session: string, notes: FilmNote[], rows: readonly Row[], latest: ReadonlyMap<string, string> = new Map()) {
  for (const note of notes) {
    const receipt = receipts.getState()[note.id]
    if (note.state !== 'sent' || !receipt || ended.getState()[note.id]) continue
    const block = noteText(note, receipt.picture)
    const at = rows.findIndex((row) => row.kind === 'user' && !row.from && !row.sending && !row.midTurn &&
      (row.key === 'sent:' + receipt.message || (receipt.after !== undefined && row.seq !== undefined && row.seq > receipt.after && row.text.includes(block))))
    if (at < 0 || !rows.slice(at + 1).some((row) => row.kind === 'end')) continue
    // The film can already be open when the composer starts listening.
    const film = useFilms.getState()[session]
    const current = film?.open?.id === note.composition && (note.project === undefined || note.project === film.project) ? liveRevision(film) : null
    const known = current ?? latest.get(filmKey(note.project, note.composition))
    // A note about an old version has no live revision to compare with. The first one seen from here on is its start.
    const start = note.version == null ? note.revision : known ?? ''
    ended.put(note.id, { session, revision: start })
    if (known && start && known !== start) finished.put(note.id, { session })
  }
}

/** An edit has another revision. A build of the same files, such as after an export, has the same one. */
export function seeRevision(notes: FilmNote[], state: FilmState) {
  const revision = liveRevision(state)
  if (!revision) return
  for (const note of notes) {
    if (note.project !== undefined && note.project !== state.project) continue
    const end = ended.getState()[note.id]
    if (note.state !== 'sent' || end?.session !== state.session || state.open?.id !== note.composition || finished.getState()[note.id]) continue
    if (!end.revision) ended.put(note.id, { ...end, revision })
    else if (revision !== end.revision) finished.put(note.id, { session: state.session })
  }
}

export function useNoteProgress(session: string, notes: FilmNote[]) {
  const rows = useLive(session, (live) => live.kept ? undefined : live.settled)
  const latest = useRef(new Map<string, string>())
  useEffect(() => {
    latest.current.clear()
  }, [session])
  useEffect(() => {
    if (rows) seeTurns(session, notes, rows, latest.current)
  }, [session, notes, rows])
  useEffect(() => {
    return useFilms.subscribe((all, before) => {
      const state = all[session]
      const revision = state && state !== before[session] && liveRevision(state)
      if (!revision || !state.open) return
      latest.current.set(filmKey(state.project, state.open.id), revision)
      seeRevision(notes, state)
    })
  }, [session, notes])
}
