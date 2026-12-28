import { useEffect } from 'react'
import type { Watch } from '@shared/nexus-kit/protocol/client'
import type { ErrorObject, ImportNotesArgs, Note, NoteAnswer, NoteExport, NotePlace, NoteRepository, SharedMemoryChanged } from '@shared/nexus-kit/protocol/types'
import { agentName } from '@/lib/format'
import { core } from '@/services/core'
import { ask } from './change'
import { useOffered } from './engineSettings'
import { onScopeReset, scopedStore } from './scope'

// The notes that the person's agents share on this computer (the `sharedMemory` feature), live while a page shows them.
// They are files here, which agents write by themselves. So each change names the version that the person saw, and the
// background service refuses it when the note is another one by now. No delete has an undo.

interface Shared {
  on: boolean
  /** The newest first. */
  notes: readonly Note[]
  /** Files that do not read. No note stands for them. */
  unreadable: number
  /** All of them came. */
  loaded: boolean
  /** The background service ended the watch. Nothing more comes until the person asks again. */
  failed?: boolean
}
const NONE: Shared = { on: false, notes: [], unreadable: 0, loaded: false }
export const useShared = scopedStore<Shared>(() => NONE)

const newest = (a: Note, b: Note) => b.savedAt.localeCompare(a.savedAt)
/** The notes after a push. */
export function pushed(was: Shared, { reset, more, on, unreadable, notes, removed }: SharedMemoryChanged): Shared {
  const gone = new Set([...removed, ...notes.map(({ id }) => id)])
  const kept = reset ? [] : was.notes.filter(({ id }) => !gone.has(id))
  return { on, unreadable, notes: [...notes, ...kept].sort(newest), loaded: !more || (was.loaded && !reset) }
}

let watch: Watch | undefined
let watching = 0
function begin() {
  watch ??= core('local').watchSharedMemory((item) => {
    if (item.kind === 'push') useShared.setState((was) => pushed(was, item.push))
    if (item.kind !== 'ended') return
    watch = undefined
    useShared.setState({ failed: true })
  })
}
function end() {
  watch?.end()
  watch = undefined
  useShared.setState(NONE, true)
}
onScopeReset(() => {
  watch?.end()
  watch = undefined
  if (watching) begin()
})
export function lookAgain() {
  useShared.setState(NONE, true)
  begin()
}

/** Undefined `offered`: not connected yet. False: an engine from before it told an app. */
export function useSharedNotes() {
  const offered = useOffered('sharedMemory')
  useEffect(() => {
    if (!offered) return
    watching++
    begin()
    return () => {
      if (--watching === 0) end()
    }
  }, [offered])
  return { offered, ...useShared() }
}

/** A place as one word, for a choice: `everywhere`, or the repository's own key. */
export const EVERYWHERE = 'everywhere'
export const keyOf = (place: NotePlace) => (place.kind === 'repository' ? place.repository : place.kind === 'folder' ? place.folder : EVERYWHERE)
export const placeOf = (key: string): NotePlace => (key === EVERYWHERE ? { kind: 'everywhere' } : { kind: 'repository', repository: key })
export const countOf = (n: number) => (n === 1 ? '1 note' : `${n} notes`)

const day = (at: string) => new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })
/** Where a note counts, who saved it, and when. */
export const factsOf = ({ place, placeName, savedBy, agent, savedAt }: Note) =>
  [place.kind === 'everywhere' ? 'All projects' : placeName || 'A repository', savedBy === 'person' ? 'You' : savedBy === 'import' ? `Imported from ${agentName(agent)}` : agentName(agent), day(savedAt)].join(' · ')

const refusal = (error: unknown): ErrorObject | undefined => (error as { error?: ErrorObject }).error
/** The note as it is now, when it changed after the person saw it. */
export const changedTo = (error: unknown): NoteAnswer | undefined => {
  const why = refusal(error)
  return why?.code === 'note_changed' ? (why.nexus?.current as NoteAnswer | undefined) : undefined
}
export const isGone = (error: unknown) => refusal(error)?.code === 'note_not_found'
/** How many notes there are really, when it is not the number the person agreed to. */
export const reallyThere = (error: unknown): number | undefined => {
  const why = refusal(error)
  return why?.code === 'confirmation_required' && typeof why.nexus?.notes === 'number' ? why.nexus.notes : undefined
}

/** `agreed`: the person knows that agents stop using the notes there are. */
export const turnSharedMemory = (on: boolean, agreed = false) => ask('local', 'setSharedMemory', { on, ...(agreed && { confirmed: true }) })
export const readNote = (note: string) => ask('local', 'getNote', { note })
export const addNote = (text: string, place: NotePlace) => ask('local', 'addNote', { text, place })
export const editNote = (note: string, version: string, text: string) => ask('local', 'changeNote', { note, version, change: { kind: 'edit', text } })
export const readRepositories = async (): Promise<NoteRepository[]> => (await ask('local', 'listNoteRepositories', {})).repositories

/** Moves or copies each of them. One that an agent changed meanwhile stays as it is: `left` counts those. */
export async function placeNotes(kind: 'move' | 'copy', notes: readonly Note[], place: NotePlace): Promise<{ done: number; left: number }> {
  let done = 0
  let left = 0
  for (const { id, version } of notes) {
    try {
      await ask('local', 'changeNote', { note: id, version, change: { kind, place } })
      done++
    } catch (error) {
      if (!changedTo(error) && !isGone(error)) {
        if (!done) throw error
        throw new Error(`${countOf(done)} ${kind === 'move' ? 'moved' : 'copied'}, then it stopped: ${(error as Error).message}`, { cause: error })
      }
      left++
    }
  }
  return { done, left }
}

/** All of them or none. */
export async function deleteNotes(notes: readonly Note[]) {
  try {
    await ask('local', 'deleteNotes', { notes: notes.map(({ id, version }) => ({ note: id, version })) })
  } catch (error) {
    const why = refusal(error)
    if (why?.code !== 'note_changed') throw error
    const changed = (why.nexus?.changed as unknown[] | undefined)?.length ?? 1
    throw new Error(`Nothing was deleted. ${changed === 1 ? '1 note has' : `${changed} notes have`} changed since you opened this. Cancel, look at the list and try again.`, { cause: error })
  }
}

/** Every note of a place, or every note there is. `count`: as many as the person agreed to. */
export async function clearNotes(count: number, place?: NotePlace) {
  try {
    await ask('local', 'clearNotes', { count, ...(place && { place }) })
  } catch (error) {
    const there = reallyThere(error)
    throw there === undefined ? error : new Error(`Nothing was deleted. There ${there === 1 ? 'is 1 note' : `are ${there} notes`} now. Cancel, look at the list and try again.`, { cause: error })
  }
}

export const reconnectNotes = async (repository: string, folder: string) => (await ask('local', 'moveNotes', { repository, folder })).notes
export const importNotes = async (from: Omit<ImportNotesArgs, 'idempotencyKey'>) => (await ask('local', 'importNotes', from)).notes
export const exportNotes = async (to: NoteExport) => (await ask('local', 'exportNotes', { to })).notes
