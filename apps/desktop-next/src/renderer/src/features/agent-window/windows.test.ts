import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AuthState } from '@shared/contract'

// Two windows: each its own modules over the one storage, as features/appearance/palette.test.ts opens them.
const disk = new Map<string, string>()
type Listener = (event: { key: string }) => void
let windows: { heard: Listener[] }[] = []
let now: (typeof windows)[number]

vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore: () => {}, newKey: () => 'k', core: () => ({}), doWindowWork: () => {} }))

beforeEach(() => {
  disk.clear()
  windows = []
  const tell = (key: string) => windows.filter((one) => one !== now).forEach(({ heard }) => heard.forEach((listener) => listener({ key })))
  vi.stubGlobal('window', { addEventListener: (name: string, listener: never) => void (name === 'storage' && now.heard.push(listener)) })
  vi.stubGlobal('localStorage', {
    get length() {
      return disk.size
    },
    key: (at: number) => [...disk.keys()][at] ?? null,
    getItem: (key: string) => disk.get(key) ?? null,
    setItem: (key: string, value: string) => (disk.set(key, value), tell(key)),
    removeItem: (key: string) => (disk.delete(key), tell(key)),
  })
})

const person: AuthState = { status: 'signed-in', account: { gateway: 'https://gw', user: 'ana', org: 'acme', orgName: null, userName: null, email: null } }

async function open() {
  vi.resetModules()
  const mine = (now = { heard: [] as Listener[] })
  windows.push(mine)
  const { setAuth } = await import('@/models/account')
  const preview = await import('./preview')
  setAuth(person)
  await new Promise((done) => setTimeout(done))
  // What this window does, it does as the window the person is in.
  const here = <T>(act: () => T) => ((now = mine), act())
  return { ...preview, here }
}

const night = { dark: { main: '#101014', text: '#e6e6e6' } }

describe('colours an agent proposed and the person kept', () => {
  it('show in every window, and go from every window', async () => {
    const one = await open()
    const two = await open()
    const id = one.here(() => one.propose(night, 'Calmer.').change_id!)
    // A preview is the asking window's alone.
    expect(two.showing()).toBeUndefined()
    one.here(() => one.keep(id))
    await vi.waitFor(() => expect(two.showing()).toEqual(night))
    expect(two.read()).toEqual({ worn: night, pending: false })
    // The agent's undo from the window it asked in takes it back everywhere.
    one.here(() => one.undo(id))
    await vi.waitFor(() => expect(two.showing()).toBeUndefined())
    one.here(() => one.keep(one.propose(night, 'Calmer.').change_id!))
    await vi.waitFor(() => expect(two.showing()).toEqual(night))
    two.here(() => two.forget())
    await vi.waitFor(() => expect(one.showing()).toBeUndefined())
  })

  it('are there in a window opened later', async () => {
    const one = await open()
    one.here(() => one.keep(one.propose(night, 'Calmer.').change_id!))
    const later = await open()
    expect(later.showing()).toEqual(night)
  })
})
