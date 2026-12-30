import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AuthState } from '@shared/contract'

// Windows of one app: each its own modules, over one storage and one BroadcastChannel bus. A new start of the app is a
// new bus with the same storage.
const disk = new Map<string, string>()
type Listener = (event: { key: string }) => void
let windows: { heard: Listener[] }[] = []
let now: (typeof windows)[number]

class Bus {
  static open = new Set<Bus>()
  private listeners: ((event: { data: unknown }) => void)[] = []
  constructor(readonly name: string) {
    Bus.open.add(this)
  }
  addEventListener(_: 'message', listener: (event: { data: unknown }) => void) {
    this.listeners.push(listener)
  }
  postMessage(data: unknown) {
    const copy = structuredClone(data)
    for (const other of Bus.open) if (other !== this && other.name === this.name) queueMicrotask(() => other.listeners.forEach((listener) => listener({ data: copy })))
  }
}

vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore: () => {}, newKey: () => 'k', core: () => ({}), doWindowWork: () => {} }))

/** The app starts: no window is open. */
function start() {
  windows = []
  Bus.open = new Set()
}

beforeEach(() => {
  disk.clear()
  start()
  vi.stubGlobal('BroadcastChannel', Bus)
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
  const { restoreHere } = await import('@/models/interface')
  const { useShown } = await import('./shown')
  setAuth(person)
  await new Promise((done) => setTimeout(done))
  // What this window does, it does as the window the person is in.
  const here = <T>(act: () => T) => ((now = mine), act())
  return { ...preview, here, restoreHere, useShown }
}

const night = { dark: { main: '#101014', text: '#e6e6e6' } }
const tick = (ms = 0) => new Promise((done) => setTimeout(done, ms))

describe('colours an agent proposed and the person kept', () => {
  it('show in every open window, and go from every window', async () => {
    const one = await open()
    const two = await open()
    const id = one.here(() => one.propose(night, 'Calmer.').change_id!)
    // A preview is the asking window's alone.
    await tick()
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

  it('are there in a window opened later while the app runs', async () => {
    const one = await open()
    one.here(() => one.keep(one.propose(night, 'Calmer.').change_id!))
    const later = await open()
    await vi.waitFor(() => expect(later.showing()).toEqual(night))
  })

  it('go from every window with Restore default interface, and a preview goes back', async () => {
    const one = await open()
    const two = await open()
    one.here(() => one.keep(one.propose(night, 'Calmer.').change_id!))
    await vi.waitFor(() => expect(two.showing()).toEqual(night))
    one.here(() => one.propose({ light: { primary: '#0047ab' } }, 'Bluer.'))
    expect(one.useShown.getState().shown).not.toBeNull()
    // Main pushes the restore to every open window.
    one.here(() => one.restoreHere())
    two.here(() => two.restoreHere())
    await vi.waitFor(() => expect(two.showing()).toBeUndefined())
    expect(one.showing()).toBeUndefined()
    expect(one.useShown.getState().shown).toBeNull()
    await tick()
    expect(one.read().worn).toBeNull()
  })

  it('go from every window when only one window restores (main did not answer)', async () => {
    const one = await open()
    const two = await open()
    one.here(() => one.keep(one.propose(night, 'Calmer.').change_id!))
    await vi.waitFor(() => expect(two.showing()).toEqual(night))
    two.here(() => two.restoreHere())
    await vi.waitFor(() => expect(one.showing()).toBeUndefined())
  })

  it('last only while the app runs: nothing is written, and a new start wears none', async () => {
    const one = await open()
    one.here(() => one.keep(one.propose(night, 'Calmer.').change_id!))
    await tick()
    expect([...disk.keys()].filter((key) => key.includes('agent-colours'))).toEqual([])
    start()
    const after = await open()
    await tick(10)
    expect(after.showing()).toBeUndefined()
    expect(after.read().worn).toBeNull()
  })
})
