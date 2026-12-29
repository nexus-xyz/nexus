import { createHash, randomUUID } from 'node:crypto'
import { constants } from 'node:fs'
import { access, lstat, mkdir, open, realpath, rename, unlink } from 'node:fs/promises'
import { basename, dirname, join, relative, resolve, sep } from 'node:path'
import { isWay } from '@shared/film/messages'

export const digest = (value: string | Buffer) => createHash('sha256').update(value).digest('hex')
export const missing = (error: unknown) => (error as NodeJS.ErrnoException).code === 'ENOENT'
export const stat = (file: string) => lstat(file).catch((error: unknown) => {
  if (!missing(error)) throw error
  return null
})

// Drain each batch before returning an error. No late write can race recovery.
export async function batch<T, U>(items: T[], work: (item: T, index: number) => Promise<U>, width = 6) {
  const values: U[] = []
  for (let start = 0; start < items.length; start += width) {
    const results = await Promise.allSettled(items.slice(start, start + width).map((item, i) => work(item, start + i)))
    for (const result of results) {
      if (result.status === 'rejected') throw result.reason
      values.push(result.value)
    }
  }
  return values
}

export function blob(blobs: string, hash: string) {
  if (!/^[a-f0-9]{64}$/.test(hash)) throw new Error('Invalid video content.')
  return join(blobs, hash)
}

export class UnsafeFile extends Error {}

export function checkPath(path: string) {
  if (!isWay(path) || path.split('/').some((name) =>
    !name || /^\.git$/i.test(name) ||
    (process.platform === 'win32' && (/[. ]$|[<>"|?*\p{Cc}]/u.test(name) || /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(name)))
  )) throw new Error('Unsafe video file path.')
}

export async function rootOf(folder: string) {
  if (!folder) throw new Error('Missing video folder.')
  const root = resolve(folder)
  const info = await lstat(root)
  if (!info.isDirectory()) throw new Error('The video folder must be a directory, without links.')
  return realpath(root)
}

// Check every parent, including links that happen to point back inside. Never create through a link.
export async function inside(root: string, path: string, create: boolean | 'inherit' = false) {
  checkPath(path)
  let here = root
  const names = path.split('/')
  const leaf = names.pop()!
  for (const name of ['', ...names]) {
    here = join(here, name)
    let info = await stat(here)
    if (!info && create && name) {
      const mode = create === 'inherit' ? (await lstat(dirname(here))).mode & 0o777 : 0o700
      await mkdir(here, { mode }).catch((error: NodeJS.ErrnoException) => {
        if (error.code !== 'EEXIST') throw error
      })
      info = await lstat(here)
    }
    if (!info && name && !create) return join(root, path)
    if (!info?.isDirectory()) throw new UnsafeFile('The video folder changed or contains a link.')
    const actual = await realpath(here)
    if (actual !== here && (!name || dirname(actual) !== dirname(here) || folded(actual) !== folded(here))) throw new UnsafeFile('The video folder changed.')
    here = actual
  }
  return join(here, leaf)
}

export const folded = (path: string) => path.normalize().toLowerCase()

// Use the spelling on disk only where the volume itself resolves both names.
export async function assetName(root: string, path: string) {
  const file = await inside(root, path)
  const actual = (await stat(file))?.isFile() ? await realpath(file) : file
  if (dirname(actual) !== dirname(file) || folded(basename(actual)) !== folded(basename(file))) throw new UnsafeFile('The video asset changed.')
  return relative(root, actual).split(sep).join('/')
}

// Check every destination before staging anything, including a delete with no replacement.
export async function writable(root: string, path: string) {
  const file = await inside(root, path)
  let parent = dirname(file)
  while (!await stat(parent)) parent = dirname(parent)
  for (const name of [parent, file]) {
    const info = await stat(name)
    if (!info) continue
    if (!(info.mode & 0o222)) throw new UnsafeFile('Read-only video file or folder.')
    await access(name, constants.W_OK)
  }
}

export async function fingerprint(file: string) {
  const info = await lstat(file, { bigint: true })
  if (!info.isFile() || info.nlink !== 1n) throw new UnsafeFile('Video needs regular files without links.')
  return [info.dev, info.ino, info.size, info.mtimeNs, info.ctimeNs].join('/')
}

export interface Content {
  hash: string
  mode: number
}
export const equal = (a: Content | null, b: Content | null) => a?.hash === b?.hash && a?.mode === b?.mode

// An open handle pins the bytes we inspect. In particular, never block on a pipe substituted for a file.
export async function regular(file: string) {
  const before = await stat(file)
  if (!before) return null
  if (!before.isFile() || before.nlink !== 1) throw new UnsafeFile('Video needs regular files without links.')
  const actual = await realpath(file)
  // On a case-insensitive volume only the spelling on disk is present.
  if (actual !== file) {
    if (dirname(actual) === dirname(file) && actual.normalize().toLowerCase() === file.normalize().toLowerCase()) return null
    throw new UnsafeFile('Video needs regular files without links.')
  }
  const handle = await open(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const info = await handle.stat()
    if (!info.isFile() || info.nlink !== 1 || info.ino !== before.ino || info.dev !== before.dev) throw new UnsafeFile('A video file changed.')
    return handle
  } catch (error) {
    await handle.close()
    throw error
  }
}

export async function content(file: string, blobs?: string): Promise<Content | null> {
  const source = await regular(file)
  if (!source) return null
  const temp = blobs && join(blobs, randomUUID())
  try {
    const before = await source.stat()
    if (before.mode & 0o7000) throw new UnsafeFile('Unsupported video file permissions.')
    const hash = createHash('sha256')
    const copy = temp ? await open(temp, 'wx', 0o600) : null
    try {
      const buffer = Buffer.allocUnsafe(Math.min(before.size + 1, 512 * 1024))
      let size = 0
      for (;;) {
        const { bytesRead } = await source.read(buffer)
        size += bytesRead
        if (size > before.size) throw new UnsafeFile('A video file grew while saving.')
        if (!bytesRead) break
        const chunk = buffer.subarray(0, bytesRead)
        hash.update(chunk)
        if (copy) await copy.writeFile(chunk)
      }
      if (size !== before.size) throw new UnsafeFile('A video file changed while saving.')
      await copy?.sync()
    } finally {
      await copy?.close()
    }
    const after = await source.stat()
    if (before.ctimeMs !== after.ctimeMs || before.size !== after.size) throw new UnsafeFile('A video file changed while saving.')
    const id = hash.digest('hex')
    if (temp && blobs) {
      const to = join(blobs, id)
      if (await stat(to)) await unlink(temp)
      else await rename(temp, to)
    }
    return { hash: id, mode: before.mode & 0o777 }
  } finally {
    await source.close()
  }
}

export async function writeIndex(file: string, value: unknown) {
  const temp = join(dirname(file), randomUUID())
  const handle = await open(temp, 'wx', 0o600)
  try {
    await handle.writeFile(JSON.stringify(value))
    await handle.sync()
  } finally {
    await handle.close()
  }
  await rename(temp, file)
  if (process.platform === 'win32') return
  const folder = await open(dirname(file), 'r')
  try {
    await folder.sync()
  } finally {
    await folder.close()
  }
}
