import { realpath } from 'node:fs/promises'
import { isAbsolute, join, relative, sep } from 'node:path'

// The folder that a view of files works in, and the files in it. The page only ever names a session or a project: which
// folder that is, the engine says.

const MARK = 'project:'
const KEPT_MS = 30_000

export interface Engine {
  /** The folder of a session, by the core protocol. */
  sessionFolder(session: string): Promise<string | undefined>
  /** The folder of each project, and whether its own settings may run. */
  projectFolders(): Promise<Record<string, string>>
  trusted(place: string): Promise<boolean | null>
}

const known = new Map<string, { at: number; folder: Promise<string> }>()

async function ask(engine: Engine, place: string): Promise<string> {
  const folder = place.startsWith(MARK) ? (await engine.projectFolders())[place.slice(MARK.length)] : await engine.sessionFolder(place)
  if (!folder || !isAbsolute(folder)) throw new Error('This folder is not on this computer.')
  return realpath(folder)
}

/** The folder, with no link in its path. */
export function folderOf(engine: Engine, place: string): Promise<string> {
  if (typeof place !== 'string' || !place) return Promise.reject(new Error('No folder.'))
  const had = known.get(place)
  if (had && Date.now() - had.at < KEPT_MS) return had.folder
  const folder = ask(engine, place)
  known.set(place, { at: Date.now(), folder })
  folder.catch(() => known.delete(place))
  return folder
}

export function isInside(folder: string, file: string): boolean {
  const way = relative(folder, file)
  return way !== '' && way !== '..' && !way.startsWith(`..${sep}`) && !isAbsolute(way)
}

/** A file of the folder, by its real path. A link that leads out of the folder is refused, as the engine does. */
export async function fileIn(folder: string, path: string): Promise<string> {
  if (typeof path !== 'string' || !path || path.includes('\0')) throw new Error('No file.')
  const file = await realpath(isAbsolute(path) ? path : join(folder, path))
  if (!isInside(folder, file)) throw new Error('This file is outside of the folder.')
  return file
}
