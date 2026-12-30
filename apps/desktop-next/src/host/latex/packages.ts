import { constants, existsSync } from 'node:fs'
import { copyFile, mkdir, mkdtemp, readdir, readFile, rename, rm, stat } from 'node:fs/promises'
import { dirname, isAbsolute, join } from 'node:path'
import { cloneCache, copyContents } from './clone'

export interface Recipe {
  /** Extra arguments for this main file, such as `--format nexus`. */
  args: string[]
  /** Files put beside the main file where it has none of that name: name to absolute path. */
  beside: Record<string, string>
}
export interface Packages {
  /** Puts the shipped set in the cache once. Safe to call again, and at the same time. */
  ready(): Promise<void>
  program(): string | null
  /** Only what it adds, such as `TECTONIC_CACHE_DIR`. */
  env(): NodeJS.ProcessEnv
  /** Extra flags and inputs requested by this main file. */
  recipe(main: string): Promise<Recipe>
  /** What the compiler may read and write besides the project and its own run folder. */
  readonly folders: { read: string[]; write: string[] }
}

// A format update must not discard packages fetched by the previous version.
// Publish the new key last, so an interrupted update retries on the next start.
async function updateFormat(root: string, seed: string, cache: string) {
  const marker = join(seed, 'format.json')
  if (!existsSync(marker)) return
  const version = await readFile(marker, 'utf8')
  const installed = join(cache, 'format.json')
  const { bundle }: { bundle: string } = JSON.parse(version)
  const name = bundle + '-nexus-33.fmt'
  const target = join(cache, 'formats', name)
  if (existsSync(target) && existsSync(installed) && (await readFile(installed, 'utf8')) === version) return
  const staging = await mkdtemp(join(root, 'format-'))
  try {
    // An earlier compiler-only installation can already have a cache.
    const bundles = join(seed, 'bundles')
    if (existsSync(bundles)) {
      await mkdir(join(cache, 'bundles'), { recursive: true })
      await copyContents(bundles, join(cache, 'bundles'))
    }
    await mkdir(join(cache, 'formats'), { recursive: true })
    await copyFile(join(seed, 'formats', name), join(staging, name), constants.COPYFILE_FICLONE)
    await copyFile(marker, join(staging, 'format.json'))
    await rename(join(staging, name), target)
    await rename(join(staging, 'format.json'), installed)
  } finally {
    await rm(staging, { recursive: true, force: true })
  }
}

async function install(root: string, seed: string, cache: string) {
  await mkdir(root, { recursive: true })
  for (const entry of await readdir(root, { withFileTypes: true })) {
    // A manually saved backup also has a six-character suffix.
    if (/-backup$/i.test(entry.name)) continue
    if (!entry.isDirectory() || !/^(cache|format)-[a-zA-Z0-9]{6}$/.test(entry.name)) continue
    const path = join(root, entry.name)
    const info = await stat(path).catch(() => null)
    if (info && Date.now() - info.mtimeMs > 86_400_000) await rm(path, { recursive: true, force: true }).catch(() => {})
  }
  if (existsSync(cache)) return updateFormat(root, seed, cache)
  if (!existsSync(seed)) {
    await mkdir(cache, { recursive: true })
    return
  }
  const staging = await mkdtemp(join(root, 'cache-'))
  try {
    const copy = join(staging, 'cache')
    await cloneCache(dirname(seed), seed, copy)
    try {
      await rename(copy, cache)
    } catch (error) {
      // Another host may have finished the same copy first.
      if (!existsSync(cache)) throw error
    }
  } finally {
    await rm(staging, { recursive: true, force: true })
  }
}

export function packagesOf(shipped: string, root: string): Packages {
  const program = join(shipped, process.platform === 'win32' ? 'tectonic.exe' : 'tectonic')
  const cache = join(root, 'cache')
  const seed = join(shipped, 'cache')
  const nexus = existsSync(join(seed, 'format.json'))
  let ready: Promise<void> | undefined
  return {
    ready: () => (ready ??= install(root, seed, cache).catch((error) => {
      ready = undefined
      throw error
    })),
    program: () => isAbsolute(program) && existsSync(program) ? program : null,
    env: () => ({ TECTONIC_CACHE_DIR: cache }),
    recipe: async () => ({ args: nexus ? ['--format', 'nexus'] : [], beside: {} }),
    folders: { read: [shipped, cache], write: [] },
  }
}
