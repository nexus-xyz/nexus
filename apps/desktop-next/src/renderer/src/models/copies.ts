import { kept } from './kept'
import type { ListedProject } from './sessions/join'

export const useCopy = kept<string>('project-copy', { stays: true })
export const usePlaceChoice = kept<'local' | 'cloud'>('project-place', { stays: true })

/** A link identifies the group. Only a single unambiguous checkout needs no decision. */
export function localStart(folders: readonly ListedProject[], saved: string | undefined, place: string | undefined, offline: boolean, joined = true) {
  const local = offline || place === 'local'
  const folder = joined && folders.length === 1 ? folders[0] : folders.find(({ id }) => id === saved)
  return { folder: local ? folder : undefined, ask: local && !folder, local }
}
