import { mkdtemp, readdir, rm, stat, utimes } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, expect, it } from 'vitest'
import { draftFiles } from './draftFiles'

const made: string[] = []
afterAll(() => Promise.all(made.map((folder) => rm(folder, { recursive: true, force: true }))))
const fresh = async () => {
  const root = await mkdtemp(join(tmpdir(), 'nexus-drafts-'))
  made.push(root)
  return { root, files: draftFiles(root) }
}
const bytes = (text: string) => new TextEncoder().encode(text).buffer as ArrayBuffer
const text = (data: ArrayBuffer | null) => data && new TextDecoder().decode(data)

it('keeps a file privately, for its person only, until it is dropped', async () => {
  const { root, files } = await fresh()
  expect(await files.keep('ana', 'a1', bytes('salary'))).toBe(true)
  expect(text(await files.read('ana', 'a1'))).toBe('salary')
  expect(await files.read('bob', 'a1')).toBeNull()
  const [folder] = await readdir(root)
  if (process.platform !== 'win32') expect((await stat(join(root, folder!, 'a1'))).mode & 0o777).toBe(0o600)
  await files.drop('ana', 'a1')
  expect(await files.read('ana', 'a1')).toBeNull()
})

it('takes no path for a name, and nothing over the limit', async () => {
  const { files } = await fresh()
  expect(await files.keep('ana', '../../x', bytes('x'))).toBe(false)
  expect(await files.keep('', 'a', bytes('x'))).toBe(false)
  expect(await files.keep('ana', 'big', new ArrayBuffer(100 * 1024 * 1024 + 1))).toBe(false)
})

it('sweeps only what is old and no draft names', async () => {
  const { root, files } = await fresh()
  for (const id of ['named', 'orphan', 'new']) await files.keep('ana', id, bytes(id))
  const [folder] = await readdir(root)
  const then = new Date(Date.now() - 2 * 60 * 60 * 1000)
  for (const id of ['named', 'orphan']) await utimes(join(root, folder!, id), then, then)
  await files.sweep('ana', ['named'])
  expect((await readdir(join(root, folder!))).sort()).toEqual(['named', 'new'])
})
