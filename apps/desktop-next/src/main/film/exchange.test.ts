import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { link, mkdtemp, open, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { copyAttributes, exchange, linux, startExchange, watchExchange } from './exchange'

vi.mock('node:child_process', { spy: true })
const supported = it.runIf(['darwin', 'linux'].includes(process.platform))

supported('swaps literal paths repeatedly and exits when its parent pipe closes', async () => {
  const root = await mkdtemp(join(await realpath(tmpdir()), 'film-'))
  const a = join(root, 'a"\n💡%20')
  const b = join(root, 'b $(echo)')
  const helper = startExchange()
  try {
    const exit = once(helper.child, 'close')
    await writeFile(a, 'one')
    await writeFile(b, 'two')
    expect(await helper.request([a, b])).toBe('Y')
    expect(await readFile(a, 'utf8')).toBe('two')
    expect(await readFile(b, 'utf8')).toBe('one')
    expect(await helper.request([a, b])).toBe('Y')
    expect(await readFile(a, 'utf8')).toBe('one')
    expect(await helper.request([a, join(root, 'missing')])).toBe('N')
    helper.child.stdin.end()
    expect(await exit).toEqual([0, null])
  } finally {
    helper.stop()
    await rm(root, { recursive: true, force: true })
  }
})

supported('shares one helper until the last visible film leaves', async () => {
  const first = {}
  const second = {}
  const calls = vi.mocked(spawn)
  calls.mockClear()
  watchExchange(first, true)
  watchExchange(second, true)
  const child = calls.mock.results[0]!.value
  const exit = once(child, 'close')
  watchExchange(first, false)
  await Promise.resolve()
  expect(calls).toHaveBeenCalledOnce()
  expect(child.killed).toBe(false)
  watchExchange(second, false)
  await exit
  expect(child.killed).toBe(true)
})

supported('checks both paths after a dead helper and retries only a known original pair', async () => {
  const root = await mkdtemp(join(await realpath(tmpdir()), 'film-'))
  const a = join(root, 'a')
  const b = join(root, 'b')
  const owner = {}
  try {
    await writeFile(a, 'one')
    await writeFile(b, 'two')
    for (const state of ['unknown', 'swapped', 'original'] as const) {
      watchExchange(owner, true)
      const child = vi.mocked(spawn).mock.results.at(-1)!.value
      const exit = once(child, 'close')
      child.kill('SIGKILL')
      await exit
      const check = vi.fn(async () => state)
      const run = exchange(a, b, check)
      if (state === 'unknown') await expect(run).rejects.toThrow()
      else await run
      expect(check).toHaveBeenCalledOnce()
      expect(await readFile(a, 'utf8')).toBe(state === 'original' ? 'two' : 'one')
      watchExchange(owner, false)
      await Promise.resolve()
    }
  } finally {
    watchExchange(owner, false)
    await rm(root, { recursive: true, force: true })
  }
})

supported('drops the idle helper even while the same video stays open', async () => {
  const owner = {}
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  try {
    watchExchange(owner, true)
    const child = vi.mocked(spawn).mock.results.at(-1)!.value
    const exit = once(child, 'close')
    await once(child.stdout, 'data')
    await vi.advanceTimersByTimeAsync(10_000)
    expect(child.killed).toBe(true)
    await exit
  } finally {
    watchExchange(owner, false)
    vi.useRealTimers()
  }
})

supported('distinguishes empty metadata from an unsafe linked target and recovers a lost helper', async () => {
  const root = await mkdtemp(join(await realpath(tmpdir()), 'film-'))
  const owner = {}
  const from = await open(join(root, 'source'), 'wx+')
  const to = await open(join(root, 'target'), 'wx+')
  try {
    await from.writeFile('source')
    await to.writeFile('target')
    watchExchange(owner, true)
    const child = vi.mocked(spawn).mock.results.at(-1)!.value
    const exit = once(child, 'close')
    child.kill('SIGKILL')
    await exit
    expect(await copyAttributes(from, to)).toBe('empty')
    await link(join(root, 'target'), join(root, 'other'))
    expect(await copyAttributes(from, to)).toBe('unavailable')
    expect(await readFile(join(root, 'target'), 'utf8')).toBe('target')
  } finally {
    watchExchange(owner, false)
    await Promise.all([from.close(), to.close()])
    await rm(root, { recursive: true, force: true })
  }
})

supported('copies user metadata and the Linux access list without touching system security labels', () => {
  const disk = `
import ctypes, os
ctypes.CDLL = lambda _: type('Lib', (), {'renameat2': None})
os.listxattr = lambda _: ['security.selinux', 'user.tag', 'trusted.file', 'system.posix_acl_access']
os.getxattr = lambda path, name: b'value'
written = []
os.setxattr = lambda path, name, value: written.append(name)
`
  const answer = execFileSync('/usr/bin/python3', ['-IS', '-c', disk + linux + 'print(written)'], {
    input: '["from","to","attributes"]\n', encoding: 'utf8',
  })
  expect(answer.trim()).toBe("RY['user.tag', 'system.posix_acl_access']")
})
