import { createHash } from 'node:crypto'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

export const keyOf = (...parts: unknown[]) => createHash('sha256').update(JSON.stringify(parts)).digest('hex')

// One grant per real project folder, independent of the account and of names in manifests.
export class Allow {
  constructor(private readonly home: string) {}

  async has(folder: string) {
    return (await readFile(join(this.home, keyOf(folder)), 'utf8').catch(() => '')) === 'yes'
  }

  async give(folder: string) {
    await mkdir(this.home, { recursive: true, mode: 0o700 })
    await writeFile(join(this.home, keyOf(folder)), 'yes', { mode: 0o600 })
  }
}
