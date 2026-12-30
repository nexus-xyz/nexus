import { expect, it, vi } from 'vitest'
import { madeAt } from './projects'

vi.mock('node:fs/promises', () => ({
  lstat: async () => ({ isFile: () => true }),
  open: async () => {
    const manifest = Buffer.from('{"dependencies":{"remotion":"4"}}')
    let offset = 0
    return {
      stat: async () => ({ isFile: () => true, size: manifest.length + 4, birthtimeMs: 123 }),
      read: async (buffer: Buffer) => {
        const bytesRead = manifest.copy(buffer, 0, offset, offset + 7)
        offset += bytesRead
        return { bytesRead, buffer }
      },
      close: async () => {},
    }
  },
}))

it('recognizes a manifest returned in short reads even if it shrinks after stat', async () => {
  expect(await madeAt('film')).toBe(123)
})
