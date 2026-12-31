import { mkdir, readdir, readFile, rename, stat, unlink, writeFile } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'
import { join } from 'node:path'

// All projects share one limit. A failed write must never cost the caller its picture.
export class Pictures {
  #files = new Map<string, number>()
  #size = 0
  #ready?: Promise<void>
  #writes = Promise.resolve()

  constructor(private readonly home: string, private readonly limit = 200_000_000) {}

  async #read() {
    await mkdir(this.home, { recursive: true, mode: 0o700 })
    const names = await readdir(this.home, { withFileTypes: true })
    const files = await Promise.all(names.filter((item) => item.isFile() && /^[a-f0-9]{64}$/.test(item.name)).map(async ({ name }) => {
      const { size, mtimeMs } = await stat(join(this.home, name))
      return { name, size, mtimeMs }
    }))
    for (const { name, size } of files.sort((a, b) => a.mtimeMs - b.mtimeMs)) {
      this.#files.set(name, size)
      this.#size += size
    }
    await this.#trim(0)
  }

  async #trim(extra: number) {
    for (const [name, size] of this.#files) {
      if (this.#size + extra <= this.limit) break
      await unlink(join(this.home, name)).catch((error: NodeJS.ErrnoException) => {
        if (error.code !== 'ENOENT') throw error
      })
      this.#files.delete(name)
      this.#size -= size
    }
  }

  async get(key: string): Promise<Buffer | null> {
    await (this.#ready ??= this.#read())
    const size = this.#files.get(key)
    if (!size) return null
    this.#files.delete(key)
    this.#files.set(key, size)
    const data = await readFile(join(this.home, key)).catch(() => null)
    return data?.length === size ? data : null
  }

  put(key: string, data: Buffer) {
    this.#writes = this.#writes.then(async () => {
      if (!data.length || data.length > this.limit || !/^[a-f0-9]{64}$/.test(key)) return
      await (this.#ready ??= this.#read())
      if (this.#files.has(key)) return
      await this.#trim(data.length)
      const temp = join(this.home, randomUUID())
      try {
        await writeFile(temp, data, { flag: 'wx', mode: 0o600 })
        await rename(temp, join(this.home, key))
      } finally {
        await unlink(temp).catch(() => {})
      }
      this.#files.set(key, data.length)
      this.#size += data.length
    }).catch(() => {})
    return this.#writes
  }
}
