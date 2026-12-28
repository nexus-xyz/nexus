import { useQuery } from '@tanstack/react-query'
import type { NotePlace, NoteRepository } from '@shared/nexus-kit/protocol/types'
import { EVERYWHERE, keyOf, readRepositories, useShared } from '@/models/sharedNotes'

const KEY = ['note-repositories']
/** The repositories that a note can be for. Read again when the notes change: one more may have some, or none. */
export function useRepositories(): readonly NoteRepository[] {
  const notes = useShared((s) => s.notes)
  const having = [...new Set(notes.map(({ place }) => keyOf(place)))].sort().join('\n')
  return useQuery({ queryKey: [...KEY, having, notes.length], queryFn: readRepositories, staleTime: 0, placeholderData: (was) => was }).data ?? []
}

/** A folder that the person picks, instead of one of the list. */
export const PICK = 'pick'
export interface Choice {
  value: string
  label: string
  place: NotePlace
  /** Where it is on this computer. */
  folder?: string
}
const lastPart = (path: string) => path.replace(/[/\\]+$/, '').split(/[/\\]/).at(-1) || path
export const ofFolder = (folder: string): Choice => ({ value: `folder:${folder}`, label: lastPart(folder), place: { kind: 'folder', folder }, folder })

/** Where a note can be for. One that is gone from this computer takes no more. */
export const placesOf = (repositories: readonly NoteRepository[], picked?: string): Choice[] => [
  { value: EVERYWHERE, label: 'All projects', place: { kind: 'everywhere' } },
  ...repositories.filter(({ gone }) => !gone).map(({ repository, name, folders }) => ({ value: repository, label: name, place: { kind: 'repository', repository } as const, ...(folders?.[0] && { folder: folders[0] }) })),
  ...(picked ? [ofFolder(picked)] : []),
]

/** Where an agent's own notes can be read or written: a repository there needs a folder, and one with several clones has each. */
export const foldersOf = (repositories: readonly NoteRepository[], picked?: string): Choice[] => [
  { value: EVERYWHERE, label: 'All projects', place: { kind: 'everywhere' } },
  ...repositories.flatMap(({ name, gone, folders = [] }) => (gone ? [] : folders.map((folder) => ({ ...ofFolder(folder), label: folders.length > 1 ? `${name} (${lastPart(folder)})` : name })))),
  ...(picked && !repositories.some(({ folders }) => folders?.includes(picked)) ? [ofFolder(picked)] : []),
]
