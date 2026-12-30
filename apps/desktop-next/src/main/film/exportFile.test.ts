import type * as FileSystem from 'node:fs/promises'
import { existsSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { publish } from './exportFile'

const fault = vi.hoisted(() => ({ action: '' }))
vi.mock('node:child_process', () => ({
  execFile: Object.assign(() => {}, { [Symbol.for('nodejs.util.promisify.custom')]: async () => ({ stdout: '-1' }) }),
}))
vi.mock('node:fs/promises', async (load) => ({
  ...await load<typeof FileSystem>(),
  rename: async (from: string, to: string) => {
    if (!fault.action) return (await load<typeof FileSystem>()).rename(from, to)
    if (fault.action === 'replace') {
      rmSync(to)
      writeFileSync(to, 'other writer')
    }
    throw Object.assign(new Error('Rename failed'), { code: 'EIO' })
  },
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

it.each(['fail', 'replace'])('removes only its own empty claim when publishing fails (%s)', async (action) => {
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'movie ')))
  try {
    const source = join(folder, 'temp.mp4')
    writeFileSync(source, 'finished')
    fault.action = action
    await expect(publish(folder, source, 'Film', () => {})).rejects.toThrow()
    const movie = join(folder, 'out/Film.mp4')
    if (action === 'fail') expect(existsSync(movie)).toBe(false)
    else expect(readFileSync(movie, 'utf8')).toBe('other writer')
    expect(readFileSync(source, 'utf8')).toBe('finished')
  } finally {
    fault.action = ''
    rmSync(folder, { recursive: true, force: true })
  }
})

it('leaves a claim another writer filled before the final check', async () => {
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'movie ')))
  try {
    const source = join(folder, 'temp.mp4')
    const target = join(folder, 'out/Film.mp4')
    writeFileSync(source, 'finished')
    const result = publish(folder, source, 'Film', () => {
      if (existsSync(target)) writeFileSync(target, 'another movie')
    })
    await expect(result).rejects.toThrow()
    expect(readFileSync(target, 'utf8')).toBe('another movie')
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
})
