import { mkdir, mkdtemp, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { findProjects } from '../../film/worker/projects'
import { discover, fromRoot, lookAgain, whyNot } from './access'

let root: string
const signal = new AbortController().signal
const manifest = '{"dependencies":{"remotion":"4"}}'
const path = 'one/two/three/four'

beforeEach(async () => {
  root = await realpath(await mkdtemp(join(tmpdir(), 'film-access-')))
  for (const dir of [path, 'another']) {
    await mkdir(join(root, dir), { recursive: true })
    await writeFile(join(root, dir, 'package.json'), manifest)
  }
})
afterEach(() => rm(root, { recursive: true, force: true }))

function services() {
  return {
    place: vi.fn(async () => ({ folder: root, trusted: true })),
    findProjects: vi.fn(findProjects),
    allow: { has: vi.fn(async () => true), give: vi.fn(async () => {}) },
  }
}

it('rechecks the canonical folder, manifest and grant without scanning the picker on reopen', async () => {
  const access = services()
  const first = await discover(access, 'session', signal)
  access.allow.has.mockResolvedValueOnce(false)
  const next = await discover(access, 'session', signal, path)
  expect(next).toMatchObject({ folder: join(root, path), projects: first.projects, none: { why: 'ask' } })
  expect(access.findProjects).toHaveBeenCalledOnce()
  expect(access.allow.has).toHaveBeenLastCalledWith(join(root, path))
  access.place.mockResolvedValueOnce({ folder: root, trusted: false })
  expect((await discover(access, 'session', signal, path, next)).none?.why).toBe('untrusted')
  expect(access.allow.give).not.toHaveBeenCalled()
})

it.each(['oversize', 'missing', 'link'])('falls back to discovery on a %s manifest', async (change) => {
  const access = services()
  await discover(access, 'session', signal)
  const file = join(root, path, 'package.json')
  await rm(file)
  if (change === 'oversize') await writeFile(file, manifest + ' '.repeat(512 * 1024))
  if (change === 'link') await symlink(join(root, 'another', 'package.json'), file)
  expect((await discover(access, 'session', signal, path)).none?.why).toBe('no-project')
  expect(access.findProjects).toHaveBeenCalledTimes(2)
  expect(access.allow.has).toHaveBeenCalledOnce()
})

it('never authorizes hidden, excluded or linked paths', async () => {
  const access = services()
  await discover(access, 'session', signal)
  await symlink(join(root, path), join(root, 'alias'), 'junction')
  for (const dir of ['.hidden', 'dist/item', 'target/item', 'node_modules/movie']) {
    await mkdir(join(root, dir), { recursive: true })
    await writeFile(join(root, dir, 'package.json'), manifest)
  }
  for (const dir of ['alias', '.hidden', 'dist/item', 'target/item', 'node_modules/movie', '../other']) {
    expect((await discover(access, 'session', signal, dir)).none?.why).toBe('no-project')
  }
  expect(access.allow.has).toHaveBeenCalledOnce()
})

it('opens a project that somebody names below the depth of the search, and lists it', async () => {
  const access = services()
  const deep = path + '/five/six/seven/eight'
  await mkdir(join(root, deep), { recursive: true })
  await writeFile(join(root, deep, 'package.json'), manifest)
  expect((await discover(access, 'session', signal)).projects.map((one) => one.path)).toEqual(['another', path])
  expect(await discover(access, 'session', signal, deep)).toMatchObject({ project: deep, none: null, projects: expect.arrayContaining([expect.objectContaining({ path: deep })]) })
  expect((await lookAgain(access, 'session', deep))?.map((one) => one.path)).toContain(deep)
})

it('finds a project made since the last look', async () => {
  const access = services()
  await discover(access, 'session', signal)
  await mkdir(join(root, 'new'))
  await writeFile(join(root, 'new', 'package.json'), manifest)
  expect((await lookAgain(access, 'session', 'another'))?.map((one) => one.path)).toEqual(['another', 'new', path])
  access.place.mockResolvedValueOnce({ folder: root, trusted: false })
  expect(await lookAgain(access, 'session', 'another')).toBeNull()
})

it('takes an absolute path inside the folder, and says what is wrong with any other', async () => {
  expect(fromRoot(root, join(root, path))).toBe(path)
  expect(fromRoot(root, './another/')).toBe('another')
  expect(fromRoot(root, root)).toBe('')
  const outside = join(root, '..', 'elsewhere')
  expect(await whyNot(root, fromRoot(root, outside), outside)).toContain(`${JSON.stringify(outside)} is outside this session's folder`)
  expect(await whyNot(root, '.hidden/film')).toContain('Video skips')
  expect(await whyNot(root, 'nothing')).toContain('There is no folder')
  expect(await whyNot(root, 'one')).toContain('is no Remotion project')
})
