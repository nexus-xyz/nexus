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
  const name = 'marks-v1.bin'
  const file = join(folder, key, name)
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

it('accepts only bounded page numbers, scale buckets and paper names', async () => {
  const cache = pdfCache(folder)
  for (const part of ['page-1-1-light', 'page-123456-123.125-dark', 'page-2-0.5-sepia'] as const) {
    await cache.put(key, part, 1, bytes)
    expect(await cache.get(key, part, 1)).toEqual(bytes)
  }
  for (const part of ['page-1234567-1-dark', 'page-1-1000-light', 'page-1-1.0001-dark', 'page-1-1x5-light', 'page-1-1-blue', 'page-1-1-dark/..', 'page-1--1-light']) {
    // @ts-expect-error IPC input can bypass the contract.
    await cache.put(other, part, 1, bytes)
    // @ts-expect-error IPC input can bypass the contract.
    expect(await cache.get(other, part, 1)).toBeNull()
  }
  expect(await readdir(folder)).toEqual([key])
})

it('stores only positive scan page numbers up to six digits and honors disabled saving', async () => {
  const cache = pdfCache(folder)
  for (const n of [0, -1, 1.5, 1_000_000]) {
    await cache.put(key, `ocr-${n}`, 1, bytes)
    expect(await cache.get(key, `ocr-${n}`, 1)).toBeNull()
  }
  await cache.put(key, 'ocr-999999', 1, bytes)
  expect(await cache.get(key, 'ocr-999999', 1)).toEqual(bytes)
  const disabled = pdfCache(folder, undefined, false)
  expect(await disabled.get(key, 'ocr-999999', 1)).toBeNull()
  await disabled.put(key, 'ocr-1', 1, bytes)
  expect(await cache.get(key, 'ocr-1', 1)).toBeNull()
})
