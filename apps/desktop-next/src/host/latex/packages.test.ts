import { mkdir, mkdtemp, readFile, readdir, rm, utimes, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { packagesOf } from './packages'

let dir: string
beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), 'latex-packages-'))
})
afterEach(() => rm(dir, { recursive: true, force: true }))

it('uses only the shipped executable and an isolated cache without a seed', async () => {
  const packages = packagesOf(dir, join(dir, 'data'))
  expect(packages.program()).toBeNull()
  const file = join(dir, process.platform === 'win32' ? 'tectonic.exe' : 'tectonic')
  await writeFile(file, '')
  expect(packages.program()).toBe(file)
  await packages.ready()
  const cache = join(dir, 'data/cache')
  expect(packages.env()).toEqual({ TECTONIC_CACHE_DIR: cache })
  expect(packages.folders.write).toEqual([])
  expect(await readdir(cache)).toEqual([])
})

it('publishes one complete copy and keeps later downloads across restarts', async () => {
  const root = join(dir, 'data')
  await mkdir(join(dir, 'cache/formats'), { recursive: true })
  const format = 'cache/formats/latex.fmt'
  await writeFile(join(dir, format), 'original')
  const first = packagesOf(dir, root)
  await Promise.all([first.ready(), first.ready(), packagesOf(dir, root).ready()])
  expect(await readdir(root)).toEqual(['cache'])
  expect(await readFile(join(root, format), 'utf8')).toBe('original')
  await writeFile(join(root, format), 'updated')
  await packagesOf(dir, root).ready()
  expect(await readFile(join(root, format), 'utf8')).toBe('updated')
  expect(await readFile(join(dir, format), 'utf8')).toBe('original')
})

it('updates the shared format after a hook change without losing downloaded packages', async () => {
  const root = join(dir, 'data')
  expect(await packagesOf(dir, root).recipe('main.tex')).toEqual({ args: [], beside: {} })
  const bundle = 'a'.repeat(64)
  const format = 'cache/formats/' + bundle + '-nexus-33.fmt'
  await mkdir(join(dir, 'cache/formats'), { recursive: true })
  for (const key of ['first', 'second']) {
    await mkdir(join(dir, 'cache/bundles'), { recursive: true })
    await writeFile(join(dir, 'cache/bundles', key), 'package')
    await writeFile(join(dir, 'cache/format.json'), JSON.stringify({ bundle, key }))
    await writeFile(join(dir, format), key)
    const packages = packagesOf(dir, root)
    await packages.ready()
    expect(await packages.recipe('main.tex')).toEqual({ args: ['--format', 'nexus'], beside: {} })
    expect(await readFile(join(root, format), 'utf8')).toBe(key)
    expect(await readFile(join(root, 'cache/bundles', key), 'utf8')).toBe('package')
    if (key === 'first') await writeFile(join(root, 'cache/download'), 'kept')
  }
  expect(await readFile(join(root, 'cache/download'), 'utf8')).toBe('kept')
})

it('cleans only abandoned install folders even when the cache exists', async () => {
  const root = join(dir, 'data')
  await packagesOf(dir, root).ready()
  for (const name of ['cache-123456', 'format-ABCdef', 'cache-backup', 'format-recent']) {
    const path = join(root, name)
    await mkdir(path)
    if (name !== 'format-recent') await utimes(path, 1, 1)
  }
  await packagesOf(dir, root).ready()
  expect((await readdir(root)).sort()).toEqual(['cache', 'cache-backup', 'format-recent'])
})

it.skipIf(process.platform !== 'darwin')('uses the directory helper and falls back if the volume refuses the clone', async () => {
  const seed = join(dir, 'cache')
  const helper = join(dir, 'clone-cache')
  await mkdir(seed)
  await writeFile(join(seed, 'article.cls'), 'seed')
  await writeFile(helper, '#!/bin/sh\n/bin/cp -R "$1" "$2" && /usr/bin/touch "$2/cloned"\n', { mode: 0o755 })
  const first = join(dir, 'first')
  await packagesOf(dir, first).ready()
  expect((await readdir(join(first, 'cache'))).sort()).toEqual(['article.cls', 'cloned'])
  await writeFile(helper, '#!/bin/sh\nexit 1\n')
  const other = join(dir, 'other')
  await packagesOf(dir, other).ready()
  expect(await readFile(join(other, 'cache/article.cls'), 'utf8')).toBe('seed')
  expect(await readdir(other)).toEqual(['cache'])
})
