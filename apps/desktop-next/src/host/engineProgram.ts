import { createHash } from 'node:crypto'
import { chmodSync, copyFileSync, createReadStream, mkdirSync, readdirSync, renameSync, rmSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'
import { pipeline } from 'node:stream/promises'
import { versionOf } from './engineUpdate'
import { log } from './log'

// The engine outlives the app, also through an update. On two systems its program cannot stay where the app has it:
// the installer on Windows ends every program that runs from the app's folder, and an AppImage is a disk that is gone
// when the app quits. There it runs from a copy of its own beside its data, in a folder named after what is in it. On a
// Mac and in a .deb the old file lives on for whoever runs it.

export const movesAway = (platform = process.platform, env: NodeJS.ProcessEnv = process.env) => platform === 'win32' || (platform === 'linux' && !!env.APPIMAGE)

async function sumOf(path: string): Promise<string> {
  const hash = createHash('sha256')
  await pipeline(createReadStream(path), hash)
  return hash.digest('hex')
}

/** The program to start: the copy, compared with the app's own each time. The app's own when there can be no copy. */
export async function lastingProgram(own: string, data: string, runs: (program: string) => Promise<unknown> = versionOf): Promise<string> {
  try {
    const sum = await sumOf(own)
    const copy = join(data, 'program', sum.slice(0, 16), basename(own))
    if ((await sumOf(copy).catch(() => undefined)) !== sum) {
      mkdirSync(dirname(copy), { recursive: true, mode: 0o700 })
      // Another start may do the same now: each writes a file of its own, and the last one stands.
      const part = `${copy}.${process.pid}`
      copyFileSync(own, part)
      chmodSync(part, 0o755)
      renameSync(part, copy)
    }
    // Some computers let no program run from a person's folders.
    if (await runs(copy)) return copy
    log('warn', "the service's own copy doesn't run here, so an update of the app may end it")
  } catch (error) {
    log('warn', `the service has no copy of its own, so an update of the app may end it: ${(error as Error).message}`)
  }
  return own
}

/** Once an engine from `program` runs, no other one does: the copies of older ones can go. */
export function dropOlderPrograms(program: string, data: string) {
  const all = join(data, 'program')
  if (dirname(dirname(program)) !== all) return
  for (const name of readdirSync(all)) {
    if (name === basename(dirname(program))) continue
    try {
      rmSync(join(all, name), { recursive: true, force: true })
    } catch {
      // Windows keeps one that still ends. The next start looks again.
    }
  }
}
