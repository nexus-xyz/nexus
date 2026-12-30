import { mkdir, mkdtemp, readFile, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { cacheFor } from './cache'
import { packagesOf } from './packages'
import type { Guard } from './guard'
import { compile } from './run'

test('only the downloading document can write its package copy and reuse it', async ({ onTestFinished }) => {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'packages-')))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const cache = join(root, 'cache')
  await mkdir(join(cache, 'bundles'), { recursive: true })
  await writeFile(join(cache, 'article.cls'), 'original')
  const permissions: Parameters<Guard['wrap']>[1][] = []
  const guard: Guard = {
    needs: 'nothing',
    wrap(_, may) {
      permissions.push(may)
      return [process.execPath, '-e', `
        const fs = require('node:fs')
        const path = require('node:path')
        const file = path.join(process.env.TECTONIC_CACHE_DIR, 'article.cls')
        if (${may.network}) fs.writeFileSync(file, 'private')
        console.log(fs.readFileSync(file, 'utf8') === 'original' ? 'note: downloading extra.sty' : 'ok')
        fs.writeFileSync('out/main.pdf', 'pdf')
      `]
    },
  }
  async function build(doc: string, run: string) {
    const cwd = join(root, doc, run)
    await mkdir(join(cwd, 'out'), { recursive: true })
    const result = await compile({
      cwd, guard, tree: { folder: root, inside: root, main: join(root, 'main.tex') },
      program: process.execPath, signal: AbortSignal.timeout(10000), args: [], progress: () => {},
      packages: {
        ready: async () => {}, program: () => process.execPath, env: () => ({ TECTONIC_CACHE_DIR: cache }),
        recipe: async () => ({ args: [], beside: {} }), folders: { read: [cache], write: [cache] },
      },
    })
    expect(result.ok).toBe(true)
  }
  await build('one', 'r-1')
  await build('one', 'r-2')
  await build('two', 'r-1')
  expect(await readFile(join(cache, 'article.cls'), 'utf8')).toBe('original')
  expect(permissions.map(p => p.network)).toEqual([false, true, false, false, true])
  for (const p of permissions) expect(p.write).not.toContain(cache)
  expect(permissions[0]!.write).toEqual([join(root, 'one/r-1')])
  expect(permissions[1]!.write[1]).not.toBe(permissions[4]!.write[1])
  await writeFile(join(cache, 'format.json'), 'updated')
  await build('one', 'r-3')
  expect(permissions.slice(5).map(p => p.network)).toEqual([false, true])
})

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
