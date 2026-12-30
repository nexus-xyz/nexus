import { expect, it, vi } from 'vitest'
import { Worker, environment, type Fork } from './worker'

function setup() {
  const runs: { hear(value: unknown): void; exit(): void; send: ReturnType<typeof vi.fn>; kill: ReturnType<typeof vi.fn> }[] = []
  const fork: Fork = (hear, exit) => {
    const child = { hear, exit, send: vi.fn(), kill: vi.fn() }
    runs.push(child)
    return child
  }
  const worker = new Worker('folder', 'cache', fork)
  return { worker, runs }
}

it('never forwards application settings, credentials or Node options', () => {
  const safe = { HOME: 'home', PATH: 'bin', LANG: 'en', TMPDIR: 'temp' }
  expect(environment({ ...safe, SECRET: 'private', NODE_OPTIONS: '--inspect', ELECTRON_RUN_AS_NODE: '1' })).toEqual(safe)
})

it('shares a worker, drops malformed messages and stops only after its last session', () => {
  const { worker, runs } = setup()
  const a = vi.fn()
  const b = vi.fn()
  worker.watch(a)
  worker.watch(b)
  expect(runs).toHaveLength(1)
  const child = runs[0]!
  expect(child.send).toHaveBeenCalledWith({ kind: 'open', folder: 'folder', cache: 'cache' })
  for (const value of [null, 4, {}, { kind: 'built', built: {} }, { kind: 'problem' }]) child.hear(value)
  expect(a).not.toHaveBeenCalled()
  worker.leave(a)
  expect(child.kill).not.toHaveBeenCalled()
  child.hear({ kind: 'building' })
  expect(a).not.toHaveBeenCalled()
  expect(b).toHaveBeenCalledOnce()
  worker.leave(b)
  expect(child.kill).toHaveBeenCalledOnce()
  child.exit()
  expect(runs).toHaveLength(1)
})

it('restarts once with the selected composition and ignores the dead process', () => {
  const { worker, runs } = setup()
  const hear = vi.fn()
  worker.watch(hear)
  worker.choose('Launch')
  runs[0]!.exit()
  expect(runs[1]!.send).toHaveBeenLastCalledWith({ kind: 'choose', composition: 'Launch' })
  runs[0]!.hear({ kind: 'building' })
  expect(hear).not.toHaveBeenCalled()
  runs[1]!.exit()
  expect(runs).toHaveLength(2)
  expect(hear).toHaveBeenCalledWith(expect.objectContaining({ kind: 'problem' }))
  worker.reload()
  expect(runs).toHaveLength(3)
  worker.leave(hear)
})
