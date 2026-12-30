import { execFile } from 'node:child_process'
import { constants } from 'node:fs'
import { copyFile, mkdir, readdir, realpath } from 'node:fs/promises'
import { isAbsolute, join } from 'node:path'
import { promisify } from 'node:util'

// Both callers publish a complete cache by renaming a private staging directory.
export async function cloneCache(shipped: string | undefined, seed: string, destination: string) {
  // Never give the compiler a writable link back to the seed.
  const source = await realpath(seed)
  if (process.platform === 'darwin' && shipped && isAbsolute(shipped)) {
    try {
      await promisify(execFile)(join(shipped, 'clone-cache'), [source, destination])
      return
    } catch {
      // A directory clone requires both paths on the same APFS volume.
    }
  }
  await mkdir(destination)
  await copyContents(source, destination)
}

// The bundle has hundreds of files in one directory. Keep the filesystem pool busy
// without asking it to stat both ends of every copy.
export async function copyContents(source: string, destination: string) {
  const entries = await readdir(source, { withFileTypes: true })
  async function copy() {
    for (let entry; (entry = entries.pop()); ) {
      const from = join(source, entry.name)
      const to = join(destination, entry.name)
      if (entry.isDirectory()) {
        await mkdir(to, { recursive: true })
        await copyContents(from, to)
      } else {
        await copyFile(from, to, constants.COPYFILE_FICLONE)
      }
    }
  }
  const results = await Promise.allSettled(Array.from({ length: Math.min(entries.length, 8) }, copy))
  for (const result of results) if (result.status === 'rejected') throw result.reason
}
