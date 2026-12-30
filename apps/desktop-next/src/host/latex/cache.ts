import { lstat, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { cloneCache } from './clone'
import type { Packages } from './packages'

const version = (dir: string) => readFile(join(dir, 'format.json'), 'utf8').catch(() => undefined)

async function clone(seed: string, target: string, program: string | null) {
  const staging = await mkdtemp(join(dirname(target), 'clone-'))
  const copy = join(staging, 'cache')
  try {
    await cloneCache(program ? dirname(program) : undefined, seed, copy)
    // Keep the version marker outside the directory that a document can change.
    const marker = await version(seed)
    if (marker !== undefined) await writeFile(join(staging, 'format.json'), marker)
    await rename(staging, target)
  } finally {
    await rm(staging, { recursive: true, force: true })
  }
}

// TeX can open absolute paths even in untrusted mode. Never grant writes to the seed,
// including during downloads. Only this document can use files from its writable copy.
export async function cacheFor(packages: Packages, cwd: string, network: boolean) {
  const env = packages.env()
  const shared = env.TECTONIC_CACHE_DIR
  const read = [...packages.folders.read]
  const write = [cwd]
  if (shared) {
    const target = join(dirname(cwd), 'packages')
    const cache = join(target, 'cache')
    let local = await lstat(target).catch(() => undefined)
    if (local && (!local.isDirectory() || !(await lstat(cache).catch(() => null))?.isDirectory() || await version(target) !== await version(shared))) {
      await rm(target, { recursive: true, force: true })
      local = undefined
    }
    // An empty installation needs to create its bundle directories even before the first download.
    if (local || network || !await lstat(join(shared, 'bundles')).catch(() => undefined)) {
      if (!local) await clone(shared, target, packages.program())
      write.push(cache)
      return { env: { ...env, TECTONIC_CACHE_DIR: cache }, read, write }
    }
    if (!read.includes(shared)) read.push(shared)
  }
  return { env, read, write }
}
