import { createHash } from 'node:crypto'
import { chmod, mkdir, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

// The files of messages that are not sent yet: one folder for each person and organization, one file each, which only
// this user of the computer may read. The page keeps their names beside the draft (renderer models/kept.ts).

/** As the composer's limit for one file. */
const MAX = 100 * 1024 * 1024
const OLD = 60 * 60 * 1000

export function draftFiles(root: string) {
  // Hashed: what the page says never becomes a path.
  const folder = (scope: unknown) => (typeof scope === 'string' && scope ? join(root, createHash('sha256').update(scope).digest('hex')) : undefined)
  const file = (scope: unknown, id: unknown) => {
    const at = folder(scope)
    return at && typeof id === 'string' && /^[\w-]{1,100}$/.test(id) ? join(at, id) : undefined
  }
  return {
    async keep(scope: unknown, id: unknown, data: unknown): Promise<boolean> {
      const path = file(scope, id)
      const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : undefined
      if (!path || !bytes || bytes.byteLength > MAX) return false
      try {
        await mkdir(folder(scope)!, { recursive: true, mode: 0o700 })
        // Whole or not at all: a crash while writing leaves no half of a file under its name.
        await writeFile(`${path}.part`, bytes, { mode: 0o600 })
        await chmod(`${path}.part`, 0o600)
        await rename(`${path}.part`, path)
        return true
      } catch {
        await rm(`${path}.part`, { force: true }).catch(() => {})
        return false
      }
    },
    async read(scope: unknown, id: unknown): Promise<ArrayBuffer | null> {
      const path = file(scope, id)
      if (!path) return null
      const bytes = await readFile(path).catch(() => null)
      return bytes && (bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer)
    },
    async drop(scope: unknown, id: unknown): Promise<void> {
      const path = file(scope, id)
      if (path) await rm(path, { force: true })
    },
    async sweep(scope: unknown, keep: unknown, now = Date.now()): Promise<void> {
      const at = folder(scope)
      if (!at || !Array.isArray(keep)) return
      const named = new Set(keep)
      for (const name of await readdir(at).catch(() => [])) {
        if (named.has(name)) continue
        const { mtimeMs } = await stat(join(at, name)).catch(() => ({ mtimeMs: now }))
        if (now - mtimeMs > OLD) await rm(join(at, name), { force: true })
      }
    },
  }
}
