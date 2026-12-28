import { kept } from './kept'
import type { ListedProject } from './sessions/join'

export const useCopy = kept<string>('project-copy', { stays: true })
export const usePlaceChoice = kept<'local' | 'cloud'>('project-place', { stays: true })

/** A link identifies the group. Only the person's choice identifies the checkout to write to. */
export function localStart(folders: readonly ListedProject[], saved: string | undefined, place: string | undefined, offline: boolean) {
  const local = offline || place === 'local'
  const folder = folders.find(({ id }) => id === saved)
  return { folder: local ? folder : undefined, ask: local && !folder, local }
}
