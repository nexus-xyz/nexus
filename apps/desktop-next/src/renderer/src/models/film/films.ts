import type { FilmState } from '@shared/contract'

const { compare } = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
export const byName = <T extends { id: string }>(films: readonly T[]) => [...films].sort((a, b) => compare(a.id, b.id))

type Project = FilmState['projects'][number]
/** Many projects have the same name, such as "video": the path tells them apart. `root`: what the person calls the session's own folder, which can be a worktree with a made-up name. */
export const projectLabel = ({ name, path }: Project, root?: string) => path.includes('/') ? path : path === '' && root ? root : name

export interface FilmGroup {
  path: string
  label: string
  /** Null: nobody opened the project yet, so its films are not known. */
  films: string[] | null
}

/** The project that the agent asks for comes first, else the newest one. The rest go from A to Z. */
export function filmGroups({ projects, project, compositions, asking }: FilmState, root?: string): FilmGroup[] {
  const newest = Math.max(...projects.map(({ made }) => made ?? 0))
  const top = projects.find(({ path }) => path === asking?.project) ?? (newest > 0 ? projects.find(({ made }) => made === newest) : undefined)
  return projects.map((one) => {
    const known = one.path === project && compositions.length ? compositions.map(({ id }) => id) : one.films ?? []
    const films = asking?.project === one.path && asking.composition && !known.includes(asking.composition) ? [asking.composition, ...known] : known
    return { path: one.path, label: projectLabel(one, root), films: films.length ? [...films].sort(compare) : null }
  }).sort((a, b) => Number(b.path === top?.path) - Number(a.path === top?.path) || compare(a.label, b.label))
}

/** Every word must be in the film's name or its project's. */
export function findFilms(groups: FilmGroup[], search: string): FilmGroup[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean)
  return groups.flatMap((group) => {
    const has = (text: string) => words.every((word) => (text + ' ' + group.label).toLowerCase().includes(word))
    if (!group.films) return has('') ? [group] : []
    const films = group.films.filter(has)
    return films.length ? [{ ...group, films }] : []
  })
}
