import { beforeEach, expect, test, vi } from 'vitest'
import type * as Ready from './readyMachine'

const world = vi.hoisted(() => ({ call: vi.fn(), keys: 0 }))
vi.mock('@/services/platform', () => ({ call: world.call }))
vi.mock('@/services/core', () => ({ newKey: () => `k${++world.keys}` }))

const WEB = { project: 'prj_web', onPlan: true }
let ready: typeof Ready
beforeEach(async () => {
  vi.useFakeTimers()
  vi.resetModules()
  world.keys = 0
  world.call.mockReset().mockResolvedValue(undefined)
  ready = await import('./readyMachine')
})

test('typing asks once, and the start has the same key', () => {
  ready.typesFor(WEB)
  ready.typesFor(WEB)
  expect(world.call.mock.calls).toEqual([['readyMachine.make', { ...WEB, key: 'k1' }]])
  expect(ready.readyKey(WEB)).toBe('k1')
  expect(ready.readyKey(WEB)).toBeUndefined()
})

test('who types on keeps it, and an old one is not used', () => {
  ready.typesFor(WEB)
  vi.advanceTimersByTime(3 * 60_000)
  ready.typesFor(WEB)
  expect(world.call).toHaveBeenLastCalledWith('readyMachine.make', { ...WEB, key: 'k1' })
  vi.advanceTimersByTime(5 * 60_000)
  expect(ready.readyKey(WEB)).toBeUndefined()
})

test('another choice asks for another machine', () => {
  ready.typesFor(WEB)
  ready.typesFor({ onPlan: false })
  expect(ready.readyKey(WEB)).toBeUndefined()
  ready.typesFor({ onPlan: false })
  expect(ready.readyKey({ onPlan: false })).toBe('k3')
})

test('a server without it is asked once', async () => {
  world.call.mockRejectedValue(Object.assign(new Error('no such endpoint'), { status: 404 }))
  ready.typesFor(WEB)
  await vi.advanceTimersByTimeAsync(0)
  ready.typesFor(WEB)
  expect(world.call).toHaveBeenCalledTimes(1)
  expect(ready.readyKey(WEB)).toBeUndefined()
})

test('a machine that is gone costs the start nothing but a new key', async () => {
  ready.typesFor(WEB)
  const start = vi.fn(async (key?: string) => {
    if (key) throw Object.assign(new Error('gone'), { code: 'prepared_machine_gone' })
    return 'cs_1'
  })
  expect(await ready.startReady(WEB, start)).toBe('cs_1')
  expect(start.mock.calls).toEqual([['k1'], []])
  ready.typesFor(WEB)
  await expect(ready.startReady(WEB, () => Promise.reject(new Error('no credits')))).rejects.toThrow('no credits')
})
