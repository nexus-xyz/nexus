import { constants } from 'node:fs'
import { copyFile, mkdir, readdir, symlink } from 'node:fs/promises'
import { basename, dirname, join, parse, relative, resolve } from 'node:path'
import { isInside } from '../code/place'
import { auxiliary, reusableFiles } from './auxiliary'

export interface Tree {
  /** The place's folder. */
  folder: string
  /** Its double, which the compiler reads. The same as `folder` when it compiles in place. */
  inside: string
  /** The main file, in `inside`. */
  main: string
  reused?: Set<string>
}
/** `last`: the `out/` of the last good run. `beside`: from the recipe. */
export async function treeOf(r: { folder: string; main: string; inside: string; last?: string; withoutBib?: boolean; beside: Record<string, string> }): Promise<Tree> {
  const { folder, main, inside, last, beside } = r
  const base = dirname(relative(folder, main))
  const directories = new Set<string>()
  function include(dir: string) {
    while (!directories.has(dir)) {
      directories.add(dir)
      dir = dirname(dir)
    }
  }
  include(base)
  const saved = new Map<string, string>()
  const reused = last && !r.withoutBib ? await reusableFiles(last).catch(() => undefined) : undefined
  if (last && reused) {
    for (const name of reused) {
      const path = join(base, name)
      include(dirname(path))
      saved.set(path, join(last, name))
    }
  }
  const stem = join(base, parse(main).name)
  const links: [string, string, boolean][] = []
  const local = new Set<string>()
  for (const dir of directories) {
    const entries = await readdir(join(folder, dir), { withFileTypes: true }).catch(error => {
      if (error.code === 'ENOENT') return []
      throw error
    })
    for (const entry of entries) {
      const path = join(dir, entry.name)
      if (r.withoutBib) {
        if (entry.isSymbolicLink() || /\.bib$/i.test(path) || auxiliary.test(path)) continue
        if (entry.isDirectory()) directories.add(path)
        if (directories.size > 2000) throw new Error('Too many directories')
      }
      local.add(path)
      if (directories.has(path) || saved.has(path)) continue
      if (auxiliary.test(path) && path.slice(0, -4) === stem) continue
      links.push([join(folder, path), join(inside, path), entry.isDirectory()])
      if (links.length > 2000) {
        if (r.withoutBib) throw new Error('Too many inputs')
        return { folder, main, inside: folder }
      }
    }
  }
  await Promise.all([...directories].map(dir => mkdir(join(inside, dir), { recursive: true })))
  for (const [name, path] of Object.entries(beside)) {
    const target = join(base, name)
    if (!local.has(target) && !saved.has(target) && basename(name) === name) saved.set(target, path)
  }
  await Promise.all([...saved].map(([name, path]) => copyFile(path, join(inside, name), constants.COPYFILE_EXCL)))
  for (let i = 0; i < links.length; i += 64) {
    const results = await Promise.allSettled(links.slice(i, i + 64).map(([from, to, dir]) => symlink(from, to, dir ? 'dir' : 'file')))
    if (results.some(result => result.status === 'rejected')) {
      if (r.withoutBib) throw new Error('Cannot isolate bibliography')
      return { folder, main, inside: folder }
    }
  }
  return { folder, inside, main: join(inside, relative(folder, main)), reused }
}

export function sourceOf(tree: Tree, said: string): string {
  const file = resolve(dirname(tree.main), said)
  return isInside(tree.inside, file) ? join(tree.folder, relative(tree.inside, file)) : file
}

export function insideOf(tree: Tree, source: string): string {
  return isInside(tree.folder, source) ? join(tree.inside, relative(tree.folder, source)) : source
}
