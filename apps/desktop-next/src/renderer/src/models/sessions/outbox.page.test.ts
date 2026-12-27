import { expect, it, vi } from 'vitest'
import type { AuthState } from '@shared/contract'

// A page that closes while a message is on its way, and the page after it. Each is the modules anew, over one storage.

const disk = new Map<string, string>()
const sent: string[] = []
vi.stubGlobal('window', { addEventListener: () => {} })
vi.stubGlobal('localStorage', {
  get length() {
    return disk.size
  },
  key: (at: number) => [...disk.keys()][at] ?? null,
  getItem: (key: string) => disk.get(key) ?? null,
  setItem: (key: string, value: string) => void disk.set(key, value),
  removeItem: (key: string) => void disk.delete(key),
})
vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({
  reconnectCore: () => {},
  newKey: () => `k${Math.random()}`,
  core: () => ({
    hello: () => ({ features: [] }),
    // No answer ever comes.
    request: (name: string, args: { idempotencyKey: string }) => (name === 'sendSessionMessage' && sent.push(args.idempotencyKey), new Promise(() => {})),
    statusChanges: () => () => {},
  }),
}))
vi.mock('./lists', () => ({ knownSession: () => ({ server: 'cloud', row: { state: 'running', where: { kind: 'cloud' } } }) }))
vi.mock('./sidebar', () => ({ sessionOf: () => 's' }))

const ada: AuthState = { status: 'signed-in', account: { gateway: 'https://gw', user: 'ada', org: 'acme', orgName: null, userName: null, email: null, avatar: null } }
const settled = () => new Promise((done) => setTimeout(done, 30))
async function open() {
  vi.resetModules()
  const { setAuth } = await import('../account')
  const outbox = await import('./outbox')
  const { stop } = await import('./stopHold')
  setAuth(ada)
  await settled()
  return { ...outbox, stop, states: () => outbox.unsentOf('s').map(([, { state, paused }]) => (paused ? 'paused' : state)) }
}

it('a message on its way goes again in the next page, and after a Stop it waits there for the person', async () => {
  const first = await open()
  void first.post('s', 'one', { key: 'a' })
  void first.post('s', 'two', { key: 'b' })
  await settled()
  expect(sent).toEqual(['a'])
  const second = await open()
  expect(sent).toEqual(['a', 'a'])
  void second.stop('s')
  await settled()
  const third = await open()
  expect(third.states()).toEqual(['paused', 'paused'])
  expect(sent).toEqual(['a', 'a'])
  // It keeps its key: the server knows it if it had it.
  third.sendHeld('a')
  await settled()
  expect(sent).toEqual(['a', 'a', 'a'])
})
