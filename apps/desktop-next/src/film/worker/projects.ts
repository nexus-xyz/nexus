import { constants } from 'node:fs'
import { lstat, open, opendir } from 'node:fs/promises'
import { basename, join } from 'node:path'
import type { FilmProject } from '../../shared/contract/film'

// Main calls this before approval. Never import a package, config or build tool here.
/** When the manifest of a Remotion project was made. Null: there is no such project here. */
export async function madeAt(folder: string) {
  const file = join(folder, 'package.json')
  if (!(await lstat(file)).isFile()) return null
  const handle = await open(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const stat = await handle.stat()
    if (!stat.isFile() || stat.size > 512 * 1024) return null
    const bytes = Buffer.alloc(stat.size)
    let used = 0
    while (used < bytes.length) {
      const { bytesRead } = await handle.read(bytes.subarray(used))
      if (!bytesRead) break
      used += bytesRead
    }
    const json = JSON.parse(bytes.toString('utf8', 0, used))
    const has = ['dependencies', 'devDependencies', 'optionalDependencies', 'peerDependencies'].some((key) => typeof json?.[key]?.remotion === 'string')
    return has ? stat.birthtimeMs || stat.mtimeMs : null
  } finally {
    await handle.close()
  }
}

const skip = new Set(['node_modules', 'build', 'dist', 'target', 'out', 'coverage'])
// A worktree inside the session's folder puts a repository's own projects two levels deeper.
const depthLimit = 6
const included = (name: string) => !!name && !name.startsWith('.') && !skip.has(name) && !/[\\:]/.test(name)

/** Any depth: only the search below has a limit, and a path that somebody names needs no search. */
export function projectPath(path: string) {
  return !path || path.split('/').every(included)
}

export async function findProjects(folder: string): Promise<FilmProject[]> {
  const found: FilmProject[] = []
  const queue = [{ path: '', depth: 0 }]
  const until = performance.now() + 750
  let left = 30_000
  for (const { path, depth } of queue) {
    if (found.length >= 100 || performance.now() > until) break
    const dir = join(folder, path)
    try {
      if (!(await lstat(dir)).isDirectory()) continue
      const made = await madeAt(dir).catch(() => null)
      if (made !== null) found.push({ path, name: basename(dir), made })
      if (depth >= depthLimit || queue.length >= 2000 || left <= 0) continue
      for await (const child of await opendir(dir)) {
        if (--left <= 0 || queue.length >= 2000 || performance.now() > until) break
        const name = child.name
        if (child.isDirectory() && included(name)) {
          queue.push({ path: path ? path + '/' + name : name, depth: depth + 1 })
        }
      }
    } catch {
      // A folder may disappear or deny access during the walk.
    }
  }
  return found.sort((a, b) => a.path.localeCompare(b.path))
}
