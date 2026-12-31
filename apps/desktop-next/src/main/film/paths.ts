import { constants } from 'node:fs'
import { lstat, open, realpath } from 'node:fs/promises'
import { isAbsolute, join } from 'node:path'
import { isWay } from '@shared/film/messages'

// Reject aliases on every OS. An empty project path means the session folder itself.
export function safePath(path: unknown): path is string {
  return isWay(path) && (path === '' || path.split('/').every((name) =>
    name !== '' && !/[. ]$|[<>|"*?]|%[\da-f]{2}/i.test(name) && !/^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(name),
  ))
}

export async function realFolder(root: string, path: string) {
  if (!isAbsolute(root) || !safePath(path)) return null
  const folder = join(root, path)
  if (await realpath(folder).catch(() => null) !== folder) return null
  return (await lstat(folder).catch(() => null))?.isDirectory() ? folder : null
}

/** Check again after opening. Stream from this handle even if a save replaces the file. */
export async function regularFile(root: string, path: string) {
  if (!isAbsolute(root) || !path || !safePath(path)) return null
  const file = join(root, path)
  if (await realpath(file) !== file) return null
  const before = await lstat(file, { bigint: true })
  if (!before.isFile() || before.nlink !== 1n) return null
  const handle = await open(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const now = await handle.stat({ bigint: true })
    if (now.isFile() && now.ino === before.ino && now.dev === before.dev && now.nlink === 1n && await realpath(file) === file) {
      return { handle, size: Number(now.size) }
    }
  } catch {
    // A file that went away is unavailable.
  }
  await handle.close()
  return null
}
