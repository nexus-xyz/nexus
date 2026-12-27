import { NONE } from '@/features/home'
import type { LinkedRepo } from '@shared/rest/projects'

/** The folder that is still to be picked. */
export const FOLDER = '+'
/** A repository that is no project yet, as an answer. */
export const repoPick = (repo: LinkedRepo) => `repo:${repo.key}`

/** The answer that is on when the step opens: the project the person had last or the first one, else a
 *  repository they linked, else a folder. `runs`: whether a repository can be started right away. One that has to be
 *  cloned first is no answer to begin with. */
export function firstPick(projects: readonly { id: string }[], repos: readonly LinkedRepo[], last: string, folders: boolean, runs: boolean): string {
  if (last === NONE) return NONE
  const project = projects.find(({ id }) => id === last) ?? projects[0]
  return project?.id ?? (runs && repos[0] ? repoPick(repos[0]) : folders ? FOLDER : NONE)
}
