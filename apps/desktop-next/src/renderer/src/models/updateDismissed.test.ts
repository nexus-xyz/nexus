import { beforeEach, expect, it, vi } from 'vitest'
import type { LocalView } from '@shared/contract'

const storage = vi.hoisted(() => ({ disk: new Map<string, unknown>(), heard: [] as ((key: string) => void)[] }))
vi.mock('@/services/persist', async (real) => ({
  ...(await real<object>()),
  readJson: (key: string, fallback: unknown) => storage.disk.get(key) ?? fallback,
  writeJson: (key: string, value: unknown) => (storage.disk.set(key, value), true),
  forget: (key: string) => void storage.disk.delete(key),
  onOtherWindow: (listener: (key: string) => void) => void storage.heard.push(listener),
}))
vi.mock('@/services/core', () => ({ reconnectCore: () => {} }))

const { dismissUpdate, setLocal, useUpdateDismissed } = await import('./connection')
const waiting: LocalView = { state: 'ready', error: null, update: { waitsFor: [{ kind: 'turn', session: 'a', title: 'A' }] } }
const dismissed = () => useUpdateDismissed.getState()

beforeEach(() => {
  setLocal({ state: 'ready', error: null })
  setLocal(waiting)
})

it('stays dismissed until the update came, and the next update shows again', () => {
  dismissUpdate()
  // A quiet moment, then work again: the same update still waits.
  setLocal({ ...waiting, update: { waitsFor: [] } })
  setLocal(waiting)
  // The connection drops and comes back.
  setLocal({ state: 'offline', error: null })
  setLocal(waiting)
  expect(dismissed()).toBe(true)

  setLocal({ state: 'ready', error: null })
  expect(dismissed()).toBe(false)
  expect(storage.disk.size).toBe(0)
})

it('follows what another window dismissed', () => {
  const [key] = (dismissUpdate(), [...storage.disk.keys()])
  setLocal({ state: 'ready', error: null })
  expect(dismissed()).toBe(false)
  storage.disk.set(key!, true)
  for (const listener of storage.heard) listener(key!)
  expect(dismissed()).toBe(true)
})
