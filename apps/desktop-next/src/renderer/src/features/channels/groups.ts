import { kept } from '@/models/kept'

// The person's own groups of channels, kept on this device for each account (nexus-desktop-channels/src/groups.rs).

export interface Group {
  name: string
  paths: string[]
  folded: boolean
}

const store = kept<Group[]>('groups')
const NONE: Group[] = []
export const useGroups = () => store((all) => all.all ?? NONE)
const keep = (groups: Group[]) => store.put('all', groups)
const now = () => store.getState().all ?? NONE

/** Why a group cannot have this name. */
export function nameProblem(name: string, at?: number): string | undefined {
  if (!name.trim()) return 'Enter a group name.'
  if (name.trim().length > 40) return 'Use up to 40 characters.'
  if (now().some((group, i) => i !== at && group.name.toLowerCase() === name.trim().toLowerCase())) return 'You already have a group with this name.'
  return undefined
}

/** A new group at the end, with a name that is free. Answers where it is. */
export function addGroup(): number {
  let name = 'New group'
  for (let n = 2; nameProblem(name); n++) name = `New group ${n}`
  keep([...now(), { name, paths: [], folded: false }])
  return now().length - 1
}
export const renameGroup = (at: number, name: string) => keep(now().map((group, i) => (i === at ? { ...group, name: name.trim() } : group)))
export const foldGroup = (at: number) => keep(now().map((group, i) => (i === at ? { ...group, folded: !group.folded } : group)))
export const removeGroup = (at: number) => keep(now().filter((_, i) => i !== at))
export function moveGroup(at: number, by: -1 | 1) {
  const next = [...now()]
  const [group] = next.splice(at, 1)
  next.splice(at + by, 0, group!)
  keep(next)
}
/** Puts a channel in a group, or in none. */
export const fileChannel = (path: string, at: number | undefined) => keep(now().map((group, i) => ({ ...group, paths: [...group.paths.filter((one) => one !== path), ...(i === at ? [path] : [])] })))
