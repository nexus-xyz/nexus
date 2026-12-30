import { mkdir, mkdtemp, readFile, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { cacheFor } from './cache'
import { packagesOf } from './packages'

test.skipIf(process.platform === 'win32')('clones a linked seed and rejects a linked writable copy', async ({ onTestFinished }) => {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'linked-cache-')))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const seed = join(root, 'seed')
  const cwd = join(root, 'doc/run')
  await mkdir(cwd, { recursive: true })
  await mkdir(seed)
  await symlink(seed, join(root, 'cache'))
  await writeFile(join(seed, 'package'), 'original')
  const packages = packagesOf(root, root)
  const local = join(root, 'doc/packages/cache')
  for (let attempt = 0; attempt < 2; attempt++) {
    const { write } = await cacheFor(packages, cwd, true)
    expect(write).toEqual([cwd, local])
    await writeFile(join(local, 'package'), 'private')
    expect(await readFile(join(seed, 'package'), 'utf8')).toBe('original')
    await rm(local, { recursive: true })
    await symlink(seed, local)
  }
})
