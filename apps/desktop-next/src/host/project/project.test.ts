import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeAll, expect, test } from 'vitest'
import { changesIn, readPage, readStatus } from './files'

let root = ''
beforeAll(() => {
  root = realpathSync(mkdtempSync(join(tmpdir(), 'nexus-project-')))
  mkdirSync(join(root, 'repo/app'), { recursive: true })
  writeFileSync(join(root, 'secret'), 'no')
  symlinkSync(join(root, 'secret'), join(root, 'repo/app/link'))
  writeFileSync(join(root, 'repo/app/old.ts'), 'a')
  writeFileSync(join(root, 'repo/other.ts'), 'a')
  const git = (...args: string[]) => execFileSync('git', ['-C', join(root, 'repo'), '-c', 'user.name=T', '-c', 'user.email=t@example.com', ...args])
  git('init', '-q')
  git('add', '.')
  git('commit', '-qm', 'one')
  writeFileSync(join(root, 'repo/app/old.ts'), 'b')
  writeFileSync(join(root, 'repo/other.ts'), 'b')
  writeFileSync(join(root, 'repo/app/new.ts'), 'x'.repeat(600_000))
})
afterAll(() => rmSync(root, { recursive: true, force: true }))

test('a file comes in pages, and nothing outside of the folder is read', async () => {
  const folder = join(root, 'repo/app')
  const first = await readPage(folder, 'new.ts', 0)
  expect(first.next).toBe(512 * 1024)
  const last = await readPage(folder, 'new.ts', first.next!)
  expect(Buffer.from(last.content, 'base64').length).toBe(600_000 - 512 * 1024)
  expect(last.next).toBeNull()
  expect(last.version).toBe(first.version)
  await expect(readPage(folder, '../other.ts', 0)).rejects.toThrow('outside')
  await expect(readPage(folder, 'link', 0)).rejects.toThrow('outside')
})

test('changes are named from the folder, not from its repository, and only those in it', async () => {
  expect(await changesIn(join(root, 'repo/app'))).toEqual([
    { path: 'old.ts', status: 'modified' },
    { path: 'new.ts', status: 'added' },
  ])
  expect(await changesIn(root)).toEqual([])
})

test('a renamed file takes two parts of the output', () => {
  expect(readStatus('R  to.ts\0from.ts\0 D gone.ts\0')).toEqual([
    { path: 'to.ts', status: 'renamed' },
    { path: 'gone.ts', status: 'deleted' },
  ])
})
