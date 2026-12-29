import { constants } from 'node:fs'
import { lstat, open, opendir } from 'node:fs/promises'
import { basename, join } from 'node:path'
import type { FilmProject } from '../../shared/contract/film'

// Main calls this before approval. Never import a package, config or build tool here.
export async function hasFilms(folder: string) {
  const file = join(folder, 'package.json')
  if (!(await lstat(file)).isFile()) return false
  const handle = await open(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const stat = await handle.stat()
    if (!stat.isFile() || stat.size > 512 * 1024) return false
    const bytes = Buffer.alloc(stat.size)
    await handle.read(bytes)
    const json = JSON.parse(bytes.toString())
    return ['dependencies', 'devDependencies', 'optionalDependencies', 'peerDependencies'].some((key) => typeof json?.[key]?.remotion === 'string')
  } finally {
    await handle.close()
  }
}

const skip = new Set(['node_modules', 'build', 'dist', 'target', 'out', 'coverage'])
const depthLimit = 4
const included = (name: string) => !!name && !name.startsWith('.') && !skip.has(name) && !/[\\:]/.test(name)

export function projectPath(path: string) {
  if (!path) return true
  const names = path.split('/')
  return names.length <= depthLimit && names.every(included)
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
      if (await hasFilms(dir).catch(() => false)) found.push({ path, name: basename(dir) })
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
