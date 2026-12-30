import { constants } from 'node:fs'
import { lstat, mkdir, open, realpath, rename, unlink, type FileHandle } from 'node:fs/promises'
import { join } from 'node:path'
import { publishFile } from './versionsPublish'

export class ExportError extends Error {}

const invalid = () => new ExportError('Remotion did not finish a valid MP4, so check the render settings and retry.')

/** Read box headers only. The media itself may be several gigabytes. */
async function boxes(file: FileHandle, start: number, end: number) {
  const parts: { type: string; from: number; to: number }[] = []
  const header = Buffer.alloc(16)
  let count = 0
  while (start < end) {
    if (++count > 4096 || end - start < 8 || (await file.read(header, 0, 8, start)).bytesRead !== 8) throw invalid()
    const type = header.toString('latin1', 4, 8)
    let size = header.readUInt32BE()
    const from = start + (size === 1 ? 16 : 8)
    if (size === 1) {
      if ((await file.read(header, 8, 8, start + 8)).bytesRead !== 8) throw invalid()
      size = Number(header.readBigUInt64BE(8))
    } else if (size === 0) size = end - start
    const to = start + size
    if (to < from || to > end) throw invalid()
    if (to > from) parts.push({ type, from, to })
    start = to
  }
  return parts
}

export async function checkMovie(path: string) {
  const before = await lstat(path)
  if (!before.isFile() || before.nlink !== 1) throw invalid()
  const file = await open(path, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0))
  try {
    const stat = await file.stat()
    if (!stat.isFile() || stat.ino !== before.ino || stat.dev !== before.dev) throw invalid()
    const parts = await boxes(file, 0, stat.size)
    const movie = parts.find((p) => p.type === 'moov')
    if (!parts.some((p) => p.type === 'ftyp') || !parts.some((p) => p.type === 'mdat') || !movie) throw invalid()
    const metadata = await boxes(file, movie.from, movie.to)
    if (!metadata.some((p) => p.type === 'mvhd')) throw invalid()
    // A complete audio-only MP4 has the same outer boxes. Check the media handler of each track.
    for (const track of metadata.filter((p) => p.type === 'trak').slice(0, 64)) {
      const media = (await boxes(file, track.from, track.to)).find((p) => p.type === 'mdia')
      if (!media) continue
      const handler = (await boxes(file, media.from, media.to)).find((p) => p.type === 'hdlr')
      if (!handler || handler.to - handler.from < 12) continue
      const name = Buffer.alloc(4)
      await file.read(name, 0, 4, handler.from + 8)
      if (name.toString('latin1') === 'vide') return
    }
    throw invalid()
  } finally {
    await file.close()
  }
}

export async function directory(path: string) {
  if (!(await lstat(path)).isDirectory() || await realpath(path) !== path)
    throw new ExportError('Choose a real project folder and an out folder without links, then retry.')
}

// A volume without links or exclusive rename can still reserve a new name.
// Never clean up a claim that another writer replaced or started using.
async function claim(out: string, source: string, target: string, check: () => void) {
  await directory(out)
  const handle = await open(target, 'wx', 0o600)
  const owns = async () => {
    await directory(out)
    const held = await handle.stat({ bigint: true })
    const now = await lstat(target, { bigint: true })
    return now.isFile() && now.dev === held.dev && now.ino === held.ino && now.size === 0n && now.nlink === 1n
  }
  try {
    check()
    if (!await owns()) throw new ExportError('The export name changed. Try again.')
    await rename(source, target)
  } catch (error) {
    if (await owns().catch(() => false)) await unlink(target).catch(() => {})
    throw error
  } finally {
    await handle.close()
  }
}

export async function publish(folder: string, source: string, composition: string, check: () => void) {
  const out = join(folder, 'out')
  await mkdir(out, { recursive: true })
  await directory(out)
  for (let n = 1; n <= 10_000; n++) {
    const file = `out/${composition}${n === 1 ? '' : '-' + n}.mp4`
    check()
    try {
      const target = join(folder, file)
      await directory(out)
      try {
        await publishFile(source, target)
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'ENOTSUP') throw error
        await claim(out, source, target, check)
      }
      return file
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error
    }
  }
  throw new ExportError('Move older exports out of the out folder, then retry.')
}
