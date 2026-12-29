import { randomUUID } from 'node:crypto'
import { lstat, mkdir, readdir, readFile, rename, rm, utimes, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { PdfCacheEntry } from '../shared/contract/app'
import { isNotesKey } from '../shared/pdfNotes'

type Part = PdfCacheEntry['part']
export interface PdfCache {
  get(key: string, part: Part, version: number): Promise<Uint8Array | null>
  put(key: string, part: Part, version: number, bytes: Uint8Array): Promise<void>
}

const MAX_BYTES = 1 << 30
const HEADER = 4
const PAGE = /^page-\d{1,6}-\d{1,3}(\.\d{1,3})?-(light|dark|sepia)$/

const isAlias = (key: unknown) => typeof key === 'string' && /^sha-[0-9a-f]{64}$/.test(key)

function valid(key: string, part: Part, version: number) {
  if (!Number.isSafeInteger(version) || version < 0) return false
  if (part === 'alias') return isAlias(key)
  return isNotesKey(key) && (part === 'index' || part === 'marks' || part === 'words' || (typeof part === 'string' && (PAGE.test(part) || /^ocr-[1-9]\d{0,5}$/.test(part))))
}

export function pdfCache(folder: string, most = MAX_BYTES, saving = true): PdfCache {
  // All windows share one writer so eviction cannot remove another window's pending write.
  let writing = Promise.resolve()
  return {
    async get(key, part, version) {
      if (!saving || !valid(key, part, version)) return null
      const dir = join(folder, key)
      const path = join(dir, `${part}-v${version}.bin`)
      try {
        if (!(await lstat(dir)).isDirectory()) return null
        const file = await lstat(path)
        if (!file.isFile() || file.size > most) return null
        const data = await readFile(path)
        if (data.length < HEADER || data.readUInt32LE(0) !== data.length - HEADER) {
          await rm(path, { force: true })
          return null
        }
        const now = new Date()
        await utimes(dir, now, now)
        return new Uint8Array(data.buffer, data.byteOffset + HEADER, data.length - HEADER)
      } catch {
        return null
      }
    },
    async put(key, part, version, bytes) {
      if (!saving || !valid(key, part, version) || !(bytes instanceof Uint8Array) || bytes.byteLength + HEADER > most) return
      writing = writing.then(async () => {
        const dir = join(folder, key)
        await mkdir(dir, { recursive: true, mode: 0o700 })
        if (!(await lstat(dir)).isDirectory()) return
        await writeWhole(join(dir, `${part}-v${version}.bin`), bytes)
        await trim(folder, most)
      }).catch(() => {})
      return writing
    },
  }
}

/** The length prefix lets us discard a short file without knowing the reader's format. */
async function writeWhole(path: string, bytes: Uint8Array) {
  const temp = `${path}.${randomUUID()}.new`
  const length = Buffer.alloc(HEADER)
  length.writeUInt32LE(bytes.byteLength)
  try {
    await writeFile(temp, [length, bytes], { flag: 'wx', mode: 0o600 })
    await rename(temp, path)
  } catch (error) {
    await rm(temp, { force: true })
    throw error
  }
}

async function trim(folder: string, most: number) {
  const keys = []
  let total = 0
  for (const entry of await readdir(folder, { withFileTypes: true })) {
    if (!entry.isDirectory() || (!isNotesKey(entry.name) && !isAlias(entry.name))) continue
    const dir = join(folder, entry.name)
    const { mtimeMs } = await lstat(dir)
    let size = 0
    for (const name of await readdir(dir)) {
      const file = await lstat(join(dir, name)).catch(() => undefined)
      if (file?.isFile()) size += file.size
    }
    total += size
    keys.push({ dir, mtimeMs, size })
  }
  for (const key of keys.sort((a, b) => a.mtimeMs - b.mtimeMs)) {
    if (total <= most) break
    await rm(key.dir, { recursive: true, force: true })
    total -= key.size
  }
}
