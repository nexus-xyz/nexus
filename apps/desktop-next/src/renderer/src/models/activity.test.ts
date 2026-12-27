import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const world = vi.hoisted(() => ({ hidden: false, focused: true, lock: undefined as { by: string; on?: boolean } | undefined, asked: 0, sent: [] as { surface: string }[], hears: new Map<string, () => void>(), store: new Map<string, string>() }))
vi.stubGlobal('localStorage', { getItem: (key: string) => world.store.get(key) ?? null, setItem: (key: string, value: string) => void world.store.set(key, value), removeItem: (key: string) => void world.store.delete(key) })
vi.stubGlobal('document', { get hidden() { return world.hidden }, hasFocus: () => world.focused, getElementById: () => null, addEventListener: (name: string, hear: () => void) => void world.hears.set(name, hear) })
vi.stubGlobal('window', { addEventListener: (name: string, hear: () => void) => void world.hears.set(name, hear) })
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: { desktop: false } }),
  on: () => () => {},
  call: async (method: string, params: { surface: string }) => {
    if (method === 'org.settings') return { errorLock: (world.asked++, world.lock) }
    if (method === 'app.info') return { version: '1', system: 'web' }
    if (method !== 'errors.active') throw new Error(method)
    world.sent.push(params)
  },
}))

const start = async (signedIn = true) => {
  vi.resetModules()
  const [{ startActivity }, { useAccount }] = await Promise.all([import('./activity'), import('./account')])
  if (signedIn) useAccount.setState({ auth: { status: 'signed-in', account: { gateway: 'g', user: 'ana', org: 'o' } as never } })
  startActivity()
}
const press = () => world.hears.get('keydown')!()
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms)
const see = (hidden: boolean) => {
  world.hidden = hidden
  world.hears.get('visibilitychange')!()
}

beforeEach(() => {
  vi.useFakeTimers()
  Object.assign(world, { hidden: false, focused: true, lock: undefined, asked: 0, sent: [] })
  world.hears.clear()
  world.store.clear()
})
afterEach(() => vi.useRealTimers())

it('tells once a minute while the person does something, and asks nothing when they do not', async () => {
  await start()
  await wait(10 * 60_000)
  expect([world.asked, world.sent.length]).toEqual([0, 0])
  for (let second = 0; second < 115; second += 5) {
    press()
    await wait(5_000)
  }
  expect(world.sent).toHaveLength(2)
  // The last press was a moment ago, so one more goes. Then it is quiet.
  await wait(10 * 60_000)
  expect(world.sent).toHaveLength(3)
  // The organization's lock is read once in five minutes.
  expect(world.asked).toBe(1)
  expect(world.hears.has('scroll')).toBe(false)
})

it('says nothing and runs no timer in a hidden tab, and nothing without the focus or an account', async () => {
  await start()
  see(true)
  expect(vi.getTimerCount()).toBe(0)
  press()
  await wait(60_000)
  see(false)
  expect(vi.getTimerCount()).toBe(1)
  world.focused = false
  press()
  await wait(60_000)
  expect(world.asked).toBe(0)
  world.focused = true
  world.hears.clear()
  await start(false)
  press()
  await wait(60_000)
  expect([world.asked, world.sent.length]).toEqual([0, 0])
})

it('goes by the two switches, and the organization wins', async () => {
  world.store.set('nexus.errorReports', '0')
  await start()
  press()
  await wait(61_000)
  expect(world.sent).toHaveLength(0)
  world.lock = { by: 'Ana', on: true }
  await wait(5 * 60_000)
  press()
  await wait(61_000)
  expect(world.sent).toHaveLength(1)
  world.store.clear()
  world.lock = { by: 'Ana', on: false }
  await wait(5 * 60_000)
  press()
  await wait(61_000)
  expect(world.sent).toHaveLength(1)
})
