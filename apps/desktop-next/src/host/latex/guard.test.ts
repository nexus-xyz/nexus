import { spawnSync } from 'node:child_process'
import { mkdir, mkdtemp, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { guardOf } from './guard'

test('requires trust without confinement', async () => {
  expect((await guardOf('linux')).needs).toBe('trust')
  expect((await guardOf('win32')).needs).toBe('trust')
})

const confined = test.skipIf(process.platform !== 'darwin' || process.env.NEXUS_NO_NESTED_SANDBOX === '1')
confined('starts a system executable without project or network access', async () => {
  const guard = await guardOf('darwin')
  expect(guard.needs).toBe('nothing')
  const [program, ...args] = guard.wrap(['/usr/bin/true'], { read: [], write: [], network: false })
  const result = spawnSync(program!, args, { encoding: 'utf8', timeout: 3000 })
  expect(result.error).toBeUndefined()
  expect(result.signal, result.stderr).toBeNull()
  expect(result.status, result.stderr).toBe(0)
})

confined('denies outbound connections', async () => {
  const guard = await guardOf('darwin')
  expect(guard.needs).toBe('nothing')
  const [program, ...args] = guard.wrap(['/usr/bin/nc', '-vz', '127.0.0.1', '1'], { read: [], write: [], network: false })
  const result = spawnSync(program!, args, { encoding: 'utf8', timeout: 3000 })
  expect(result.stderr).toMatch(/operation not permitted/i)
})

test.skipIf(process.platform !== 'darwin')('resolves linked paths before building the sandbox profile', async ({ onTestFinished }) => {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'linked-')))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const paths = ['program', 'cache', 'project', 'data'].map(name => join(root, name))
  for (const path of paths) {
    if (path === paths[0]) await writeFile(path, '')
    else await mkdir(path)
    await symlink(path, path + '-link')
  }
  const guard = await guardOf('darwin')
  const args = guard.wrap([paths[0] + '-link'], {
    read: [paths[1] + '-link', paths[2] + '-link'], write: [paths[3] + '-link'], network: false,
  })
  const values = args.filter(arg => /^P\d+=/.test(arg)).map(arg => arg.slice(arg.indexOf('=') + 1))
  for (const path of paths) expect(values).toContain(path)
})
