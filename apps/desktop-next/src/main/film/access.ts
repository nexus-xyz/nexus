import type { FilmNone, FilmProject } from '@shared/contract'
import type { FilmPlace } from '@shared/ipc'
import { hasFilms, projectPath } from '../../film/worker/projects'
import type { Allow } from './allow'
import { realFolder, safePath } from './paths'

export interface Access {
  place(session: string, signal: AbortSignal): Promise<FilmPlace | null>
  findProjects(folder: string): Promise<FilmProject[]>
  allow: Pick<Allow, 'has' | 'give'>
}

export interface Choice {
  root: string
  projects: FilmProject[]
  project: string | null
  folder: string | null
  none: FilmNone | null
}

// Reuse the picker only as a list of candidates. Trust and grants can change.
const pickers = new WeakMap<Access, { session: string; root: string; projects: FilmProject[] }>()

async function candidates(access: Access, session: string, root: string, project?: string) {
  const last = pickers.get(access)
  if (last?.session === session && last.root === root && safePath(project) &&
      projectPath(project) && last.projects.some((item) => item.path === project)) {
    const folder = await realFolder(root, project)
    if (folder && await hasFilms(folder).catch(() => false)) return last.projects
  }
  const projects = (await access.findProjects(root)).filter((one) => safePath(one.path) && projectPath(one.path))
  pickers.set(access, { session, root, projects })
  return projects
}

/** A yes applies only to the same project that the window just saw. */
export async function discover(access: Access, session: string, signal: AbortSignal, project?: string, approve?: Choice): Promise<Choice> {
  const place = await access.place(session, signal)
  const root = place?.folder ?? ''
  const unavailable = (none: FilmNone): Choice => ({ root, projects: [], project: null, folder: null, none })
  if (!place || signal.aborted) return unavailable({ why: 'cloud' })
  if (place.trusted !== true) return unavailable({ why: 'untrusted' })
  const projects = await candidates(access, session, root, project)
  const selected = project === undefined ? projects[0] : projects.find((one) => one.path === project)
  if (!selected) return { ...unavailable({ why: 'no-project' }), projects }
  const folder = await realFolder(root, selected.path)
  if (!folder || signal.aborted) return unavailable({ why: 'no-project' })
  if (approve?.none?.why === 'ask' && approve.root === root && approve.folder === folder && approve.project === project) {
    await access.allow.give(folder)
  }
  const allowed = await access.allow.has(folder)
  return { root, projects, project: selected.path, folder, none: allowed ? null : { why: 'ask' } }
}
