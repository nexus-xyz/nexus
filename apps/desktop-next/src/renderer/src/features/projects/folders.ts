import { useQueries, useQuery } from '@tanstack/react-query'
import type { FolderSettings } from '@shared/contract/local'
import { showHidden } from '@shared/links'
import { useLists } from '@/models/sessions'
import { call } from '@/services/platform'
import { foldersOf } from './trust'

// The folders of this computer that stand for a Gateway project, with what the background service keeps for each:
// whether it is trusted, and what its agents remember. The Trust and Memory pages set them all at once, or one by one.

export interface Folder {
  id: string
  /** Where it is, as the person reads it. */
  path: string
  /** Undefined: not read yet, or it failed to read. */
  settings?: FolderSettings
  failed?: string
}

/** The project's folders here, each with its settings. The list follows the sidebar's. */
export function useFolders(project: string): Folder[] {
  // Read again when the sidebar's list changes, since `foldersOf` reads it.
  useLists((s) => s.joined)
  const projects = useLists((s) => s.projects)
  const ids = foldersOf(project)
  const paths = useQuery({ queryKey: ['project-folders', ids.join()], queryFn: () => call('local.projectFolders'), enabled: ids.length > 0, retry: false }).data
  const read = useQueries({ queries: ids.map((id) => ({ queryKey: ['folder', id], queryFn: () => call('local.folder', { project: id }), retry: false })) })
  // Until its path is read, a folder goes by its name in the sidebar.
  const named = (id: string) => paths?.[id] || projects.find((one) => one.id === id)?.name || id
  return ids.map((id, at) => ({ id, path: showHidden(named(id)), settings: read[at]?.data, failed: read[at]?.error?.message }))
}

/** One answer for all of them, or `mixed` when they differ. Undefined while none has been read. */
export function together<T>(values: readonly (T | undefined)[]): T | 'mixed' | undefined {
  const known = values.filter((value): value is T => value !== undefined)
  if (!known.length) return undefined
  return known.every((value) => value === known[0]) ? known[0] : 'mixed'
}
