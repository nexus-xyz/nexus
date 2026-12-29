import type * as FileSystem from 'node:fs/promises'
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { publish } from './exportFile'

vi.mock('node:fs/promises', async (load) => ({
  ...await load<typeof FileSystem>(),
  link: async () => { throw Object.assign(new Error('No hard links'), { code: 'ENOTSUP' }) },
}))

it('publishes on a linkless disk without replacing an intervening export', async () => {
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'movie ')))
  try {
    const source = join(folder, 'temp.mp4')
    writeFileSync(source, 'finished')
    const first = join(folder, 'out/Film.mp4')
    let calls = 0
    const name = await publish(folder, source, 'Film', () => {
      if (++calls === 1) writeFileSync(first, 'someone else')
    })
    expect(name).toBe('out/Film-2.mp4')
    expect(readFileSync(first, 'utf8')).toBe('someone else')
    expect(readFileSync(join(folder, name), 'utf8')).toBe('finished')
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
})
