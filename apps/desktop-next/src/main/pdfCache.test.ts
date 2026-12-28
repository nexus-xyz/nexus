import { mkdtemp, readdir, rm, stat, truncate, utimes } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { pdfCache } from './pdfCache'

let folder: string
beforeEach(async () => {
  folder = await mkdtemp(join(tmpdir(), 'nexus-pdf-cache-'))
})
afterEach(async () => {
  await rm(folder, { recursive: true, force: true })
})

const key = '1-' + 'a'.repeat(32)
const other = '2-' + 'b'.repeat(32)
const newest = '3-' + 'c'.repeat(32)
const bytes = Uint8Array.of(0, 255, 3, 7)

it('reads each part after reopening the cache', async () => {
  const cache = pdfCache(folder)
  await cache.put(key, 'index', 1, bytes)
  await cache.put(key, 'marks', 1, bytes.subarray(1, 3))
  await cache.put(key, 'words', 1, new Uint8Array())
  const reopened = pdfCache(folder)
  expect(await reopened.get(key, 'index', 1)).toEqual(bytes)
  expect(await reopened.get(key, 'marks', 1)).toEqual(bytes.subarray(1, 3))
  expect(await reopened.get(key, 'words', 1)).toEqual(new Uint8Array())
  if (process.platform !== 'win32') expect((await stat(join(folder, key, 'index-v1.bin'))).mode & 0o777).toBe(0o600)
})

it('misses a different format version', async () => {
  const cache = pdfCache(folder)
  await cache.put(key, 'words', 1, bytes)
  expect(await cache.get(key, 'words', 2)).toBeNull()
  expect(await cache.get(key, 'words', 1)).toEqual(bytes)
})

it('discards a truncated entry', async () => {
  const cache = pdfCache(folder)
  await cache.put(key, 'marks', 1, bytes)
  const file = join(folder, key, 'marks-v1.bin')
  await truncate(file, (await stat(file)).size - 1)
  expect(await cache.get(key, 'marks', 1)).toBeNull()
  expect(await readdir(join(folder, key))).toEqual([])
})

it('evicts the least recently used PDF with all its parts', async () => {
  const cache = pdfCache(folder, 24)
  await cache.put(key, 'index', 1, bytes)
  await cache.put(other, 'marks', 1, bytes)
  await cache.put(other, 'words', 1, bytes)
  await utimes(join(folder, key), 1, 1)
  await utimes(join(folder, other), 2, 2)
  expect(await cache.get(key, 'index', 1)).toEqual(bytes)
  await cache.put(newest, 'index', 1, bytes)
  expect((await readdir(folder)).sort()).toEqual([key, newest])
})

it('neither reads nor writes when local saving is off', async () => {
  await pdfCache(folder).put(key, 'index', 1, bytes)
  const disabled = pdfCache(folder, undefined, false)
  expect(await disabled.get(key, 'index', 1)).toBeNull()
  await disabled.put(other, 'index', 1, bytes)
  expect(await readdir(folder)).toEqual([key])
})

it('rejects invalid paths and oversized writes', async () => {
  const cache = pdfCache(folder, 32)
  await cache.put('bad/key', 'marks', 1, bytes)
  // @ts-expect-error A renderer can send a part outside the contract.
  await cache.put(key, '../bad', 1, bytes)
  await cache.put(key, 'index', NaN, bytes)
  await cache.put(key, 'words', 1, new Uint8Array(33))
  expect(await readdir(folder)).toEqual([])
})

it('keeps the last complete write from two windows', async () => {
  const cache = pdfCache(folder)
  await Promise.all([cache.put(key, 'index', 1, bytes), cache.put(key, 'index', 1, bytes.subarray(2))])
  expect(await cache.get(key, 'index', 1)).toEqual(bytes.subarray(2))
  expect(await readdir(join(folder, key))).toEqual(['index-v1.bin'])
})
