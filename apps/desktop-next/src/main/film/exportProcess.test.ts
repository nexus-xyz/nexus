import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { render } from './exportProcess'

it('cancels a pipe-holding descendant after the CLI exits and accepts no late progress', async () => {
  const folder = await mkdtemp(join(tmpdir(), 'video-tree-'))
  const cli = join(folder, 'cli.cjs')
  const stop = new AbortController()
  const progress = vi.fn()
  const child = `
    require('node:fs').writeFileSync('child', String(process.pid))
    setTimeout(() => console.log('Rendered 1/2'), 1500)
  `
  await writeFile(cli, `
    require('node:fs').writeFileSync('leader', String(process.pid))
    require('node:child_process').spawn(process.execPath, ['-e', ${JSON.stringify(child)}], { stdio: 'inherit', detached: process.platform === 'win32' }).unref()
  `)
  const done = render(folder, { node: process.execPath, cli, path: dirname(process.execPath) }, [], stop.signal, progress)
  try {
    const pid = async (name: string) => Number(await readFile(join(folder, name), 'utf8'))
    await vi.waitFor(async () => {
      const leader = await pid('leader')
      expect(() => process.kill(leader, 0)).toThrow()
      expect(process.kill(await pid('child'), 0)).toBe(true)
    })
    const started = Date.now()
    stop.abort()
    await done
    expect(Date.now() - started).toBeLessThan(1200)
    expect(progress).not.toHaveBeenCalled()
    const descendant = await pid('child')
    await vi.waitFor(() => expect(() => process.kill(descendant, 0)).toThrow())
  } finally {
    stop.abort()
    await done
    await rm(folder, { recursive: true, force: true })
  }
})

it('does not start a CLI once the caller is gone', () => {
  const stop = new AbortController()
  stop.abort()
  expect(() => render(tmpdir(), { node: process.execPath, cli: 'unused', path: '' }, [], stop.signal, vi.fn())).toThrow()
})

it('limits Windows tree cleanup to children created during the lifetime of the exited CLI', async () => {
  const { childrenOf } = await import('./exportProcess')
  const rows = ['912 320 500', '320 1 700', '913 320 705', '914 321 505', '915 320 530', '916 320 410']
  expect(childrenOf(rows.join('\r\n'), 320, 450, 600)).toEqual([912, 915])
})
