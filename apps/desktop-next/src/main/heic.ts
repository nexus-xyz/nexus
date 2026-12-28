import { execFile } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { nativeImage } from 'electron'
import { log } from './log'

// A HEIC or HEIF picture, such as a Mac screenshot or an iPhone photo, as a JPEG. The page cannot draw HEIC, and agents
// take no HEIC either. The Mac reads it with `sips`; Windows with its own thumbnails, when the HEIF extension is there.

const LARGEST = 100 * 1024 * 1024
const SIDE = 4096
const run = promisify(execFile)

/** The JPEG, or null when this computer cannot read the picture. */
export async function jpegOf(data: unknown): Promise<ArrayBuffer | null> {
  if (!(data instanceof ArrayBuffer) || data.byteLength === 0 || data.byteLength > LARGEST) return null
  if (process.platform !== 'darwin' && process.platform !== 'win32') return null
  const folder = await mkdtemp(join(tmpdir(), 'nexus-heic-'))
  try {
    const from = join(folder, 'in.heic')
    await writeFile(from, Buffer.from(data))
    let jpeg: Buffer
    if (process.platform === 'darwin') {
      const to = join(folder, 'out.jpg')
      await run('/usr/bin/sips', ['-s', 'format', 'jpeg', '-s', 'formatOptions', '90', from, '--out', to], { timeout: 20_000 })
      jpeg = await readFile(to)
    } else {
      const picture = await nativeImage.createThumbnailFromPath(from, { width: SIDE, height: SIDE })
      if (picture.isEmpty()) return null
      jpeg = picture.toJPEG(90)
    }
    return jpeg.length ? (jpeg.buffer.slice(jpeg.byteOffset, jpeg.byteOffset + jpeg.byteLength) as ArrayBuffer) : null
  } catch (error) {
    log('info', `a HEIC picture didn't convert: ${error instanceof Error ? error.message : 'unknown'}`)
    return null
  } finally {
    await rm(folder, { recursive: true, force: true }).catch(() => {})
  }
}
