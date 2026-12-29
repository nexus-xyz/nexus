import type { FilmNone, FilmProject } from '@shared/contract'
import type { FilmPlace } from '@shared/ipc'
import { basename, isAbsolute, relative, sep } from 'node:path'
import { madeAt, projectPath } from '../../film/worker/projects'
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
  const known = last?.session === session && last.root === root ? last.projects : undefined
  const named = await projectAt(root, project)
  if (named && known?.some((item) => item.path === project)) return known
  return search(access, session, root, named)
}

/** The project at this path, without a search. */
export async function projectAt(root: string, path?: string): Promise<FilmProject | null> {
  if (!safePath(path) || !projectPath(path)) return null
  const folder = await realFolder(root, path)
  const made = folder && await madeAt(folder).catch(() => null)
  return folder && made ? { path, name: basename(folder), made } : null
}

async function search(access: Access, session: string, root: string, named: FilmProject | null) {
  const projects = (await access.findProjects(root)).filter((one) => safePath(one.path) && projectPath(one.path))
  // The search ends at a depth and after a time. What somebody named is there all the same.
  if (named && !projects.some(({ path }) => path === named.path)) projects.push(named)
  pickers.set(access, { session, root, projects })
  return projects
}

/** What is there now, and the open project wherever it is. Null: the folder is gone, or no longer trusted. */
export async function lookAgain(access: Access, session: string, open: string | null) {
  const place = await access.place(session, AbortSignal.timeout(10_000))
  return place?.trusted ? search(access, session, place.folder, await projectAt(place.folder, open ?? undefined)) : null
}

/** A path as an agent gives it, from the session's folder. An absolute one inside that folder is as good. */
export function fromRoot(root: string, path: string) {
  const way = isAbsolute(path) ? relative(root, path) : path.replace(/^\.\//, '')
  return way.split(sep).join('/').replace(/\/$/, '').replace(/^\.$/, '')
}

/** Why nothing opens at this path, and what to do. */
export async function whyNot(root: string, path: string, asked = path) {
  const name = JSON.stringify(asked)
  if (path.split('/').includes('..') || isAbsolute(path) || path.includes(':'))
    return `${name} is outside this session's folder, ${JSON.stringify(root)}. Video opens only what is inside it: put the project or its git worktree there, then give video_open its path from that folder.`
  if (!safePath(path)) return `Video can't open the path ${name}. Rename folders that have special characters.`
  if (!projectPath(path))
    return `${name} is in a folder that Video skips: a name that starts with a dot, or node_modules, build, dist, target, out or coverage. Move the project.`
  if (!await realFolder(root, path))
    return `There is no folder ${name} in this session's folder, ${JSON.stringify(root)}, or a link leads to it. Give the real path.`
  return `${name} is no Remotion project: its package.json has to be there and name remotion in its dependencies.`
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
