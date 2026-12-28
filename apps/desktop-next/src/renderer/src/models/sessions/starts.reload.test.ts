import { expect, test, vi } from 'vitest'
import type { AuthState } from '@shared/contract'

// A reload is new module instances over the same storage.

const disk = new Map<string, string>()
vi.stubGlobal('localStorage', {
  getItem: (key: string) => disk.get(key) ?? null,
  setItem: (key: string, value: string) => void disk.set(key, value),
  removeItem: (key: string) => void disk.delete(key),
  get length() {
    return disk.size
  },
  key: (at: number) => [...disk.keys()][at] ?? null,
})
vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore: () => {}, newKey: () => 'k', core: () => ({}) }))

const ana: AuthState = { status: 'signed-in', account: { gateway: 'https://gw', user: 'ana', org: 'acme', orgName: null, userName: null, email: null, avatar: null } }

async function open() {
  vi.resetModules()
  const { setAuth } = await import('../account')
  const starts = await import('./starts')
  const { arriveAs } = await import('./arrive')
  const { flushKept } = await import('../kept')
  setAuth(ana)
  await new Promise((done) => setTimeout(done))
  return { ...starts, arriveAs, flushKept }
}

test('a session that its server gave no title keeps its name over a reload', async () => {
  const first = await open()
  const start = first.keepBegun({ text: 'Fix the login\nand its test', server: 'cloud', cloud: true })
  first.arriveAs(start, 'cs_1')
  // A moment later the start is let go: only the name is left of it.
  first.dropBegun(start)
  first.flushKept()
  const again = await open()
  expect(again.nameHere('cs_1')).toBe('Fix the login')
})
