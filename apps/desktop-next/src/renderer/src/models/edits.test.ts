import { expect, it, vi } from 'vitest'

const disk = new Map<string, string>()
/** The windows that live, by the lock each holds. */
const alive: string[] = []
vi.stubGlobal('localStorage', { get length() { return disk.size }, key: (n: number) => [...disk.keys()][n] ?? null, getItem: (k: string) => disk.get(k) ?? null, setItem: (k: string, v: string) => void disk.set(k, v), removeItem: (k: string) => void disk.delete(k) })
vi.stubGlobal('navigator', { locks: { request: async (name: string) => void alive.push(name), query: async () => ({ held: alive.map((name) => ({ name })) }) } })
vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore() {} }))
vi.setConfig({ testTimeout: 30_000 })

/** `late`: the page of a session loads after the person is known, as in the app. */
async function open(late = false) {
  vi.resetModules()
  const { setAuth } = await import('./account')
  const { flushKept } = await import('./kept')
  if (!late) await import('./edits')
  setAuth({ status: 'signed-in', account: { gateway: 'https://gw', user: 'ana', org: 'acme', orgName: null, userName: null, email: null, avatar: null } })
  const edits = await import('./edits')
  const { readDraft } = await import('./drafts')
  await new Promise((go) => setTimeout(go, 20))
  return { ...edits, readDraft, flushKept }
}

it.each([false, true])('the new words of a message are in the message box after a quit, and only then (a session loads late: %s)', async (late) => {
  disk.clear()
  alive.length = 0
  const one = await open()
  one.keepEdit('t1', 's', 'better words')
  one.keepEdit('t2', 's', 'saved words')
  one.dropEdit('t2')
  one.flushKept()
  // A second window, while the first one still types.
  expect((await open(late)).readDraft('s')).toBe('')
  alive.length = 0
  const next = await open(late)
  expect(next.readDraft('s')).toBe('better words')
  next.flushKept()
  alive.length = 0
  expect((await open()).readDraft('s')).toBe('better words')
})
