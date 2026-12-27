import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { ErrorSeen } from '@shared/errorReport'

const world = vi.hoisted(() => ({ lock: undefined as { by: string; on?: boolean } | undefined, sent: [] as string[][], fails: undefined as number | undefined, desktop: true, earlier: null as boolean | null, told: [] as object[], store: new Map<string, string>() }))
vi.stubGlobal('localStorage', { getItem: (key: string) => world.store.get(key) ?? null, setItem: (key: string, value: string) => void world.store.set(key, value), removeItem: (key: string) => void world.store.delete(key) })
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: { desktop: world.desktop } }),
  on: () => () => {},
  call: async (method: string, params: { errors: ErrorSeen[] }) => {
    if (method === 'org.settings') return { errorLock: world.lock }
    if (method === 'app.earlierReports') return world.earlier
    if (method === 'app.info') return { version: '1', system: 'web' }
    if (method === 'errors.tell') return void world.told.push(...params.errors)
    if (method !== 'errors.send') throw new Error(method)
    world.sent.push(params.errors.map(({ stack }) => stack[0]!))
    if (world.fails !== undefined) throw Object.assign(new Error('no'), { status: world.fails })
  },
}))

const one = (at: string, kind: ErrorSeen['kind'] = 'error'): ErrorSeen => ({ kind, fatal: false, name: 'Error', message: '', stack: [at], occurredAt: '' })
const account = (user: string) => ({ status: 'signed-in' as const, account: { gateway: 'g', user, org: 'o' } as never })
const load = async () => {
  vi.resetModules()
  const [{ add }, { useAccount, setAuth }, { setErrorReports }] = await Promise.all([import('./send'), import('../account'), import('./choice')])
  return { add, useAccount, setAuth, setErrorReports }
}
beforeEach(() => {
  vi.useFakeTimers()
  Object.assign(world, { lock: undefined, sent: [], fails: undefined, desktop: true, earlier: null, told: [] })
  world.store.clear()
  world.store.set('nexus.errorReports', '1')
  world.store.set('nexus.errorReports.others', '1')
})
afterEach(() => vi.useRealTimers())
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms)

it('sends a burst as one, and the same error once', async () => {
  const { add, setAuth } = await load()
  setAuth(account('ana'))
  for (let time = 0; time < 50; time++) add([one('a'), one('b')])
  await wait(3_000)
  add([one('a')])
  await wait(60_000)
  expect(world.sent).toEqual([['a', 'b']])
  // Also after a reload of the page.
  const again = await load()
  again.setAuth(account('ana'))
  again.add([one('a'), one('c')])
  await wait(3_000)
  expect(world.sent).toEqual([['a', 'b'], ['c']])
})

it('asks both switches, and the organization wins', async () => {
  const { add, setAuth, setErrorReports } = await load()
  setAuth(account('ana'))
  setErrorReports(false, 'error')
  add([one('a')])
  await wait(3_000)
  world.lock = { by: 'Ana', on: true }
  add([one('b')])
  await wait(3_000)
  setErrorReports(true, 'error')
  world.lock = { by: 'Ana', on: false }
  add([one('c')])
  await wait(3_000)
  // A lock that says no value holds what each person chose.
  world.lock = { by: 'Ana' }
  add([one('d')])
  await wait(3_000)
  expect(world.sent).toEqual([['b'], ['d']])
})

it('sends nothing from the desktop app until the person turned it on', async () => {
  world.store.clear()
  const { add, setAuth, setErrorReports } = await load()
  setAuth(account('ana'))
  add([one('a')])
  await wait(3_000)
  expect(world.sent).toEqual([])
  // The organization's lock wins.
  world.lock = { by: 'Ana', on: true }
  add([one('b')])
  await wait(3_000)
  world.lock = undefined
  setErrorReports(true, 'error')
  add([one('c'), one('crash', 'crash')])
  await wait(3_000)
  expect(world.sent).toEqual([['b'], ['c']])
})

it("takes over what the person chose in today's app for crashes alone, until they choose here", async () => {
  world.store.clear()
  world.earlier = true
  const { add, setAuth, setErrorReports } = await load()
  setAuth(account('ana'))
  // Its words there: "When Nexus crashes, it sends what failed".
  add([one('no crash')])
  await wait(3_000)
  expect(world.sent).toEqual([])
  add([one('no crash, too'), one('a', 'crash')])
  await wait(3_000)
  expect(world.sent).toEqual([['a']])
  // Also after a start, when it is this app that keeps it.
  const later = await load()
  later.setAuth(account('ana'))
  later.add([one('still no crash')])
  await wait(3_000)
  expect(world.sent).toEqual([['a']])
  setErrorReports(false)
  const again = await load()
  again.setAuth(account('ana'))
  again.add([one('b', 'crash')])
  await wait(3_000)
  expect(world.sent).toEqual([['a']])
})

it("takes the website's own switch", async () => {
  world.desktop = false
  world.store.set('nexus.errorReports', '0')
  const { add, setAuth } = await load()
  setAuth(account('ana'))
  add([one('a')])
  await wait(3_000)
  expect([world.sent, world.told]).toEqual([[], []])
})

it('waits for a sign-in, and gives nothing of one person to the next', async () => {
  const { add, setAuth } = await load()
  add([one('early')])
  await wait(60_000)
  expect(world.sent).toEqual([])
  setAuth(account('ana'))
  await wait(3_000)
  expect(world.sent).toEqual([['early']])
  add([one('hers')])
  setAuth(account('bo'))
  await wait(60_000)
  expect(world.sent).toEqual([['early']])
})

it('gives up after a refusal, and after a few tries of a server that is down', async () => {
  const { add, setAuth } = await load()
  setAuth(account('ana'))
  world.fails = 404
  add([one('a')])
  await wait(3_600_000)
  expect(world.sent).toHaveLength(1)
  world.fails = 429
  add([one('busy')])
  await wait(3_600_000)
  expect(world.sent).toHaveLength(2)
  world.fails = 503
  add([one('b')])
  await wait(24 * 3_600_000)
  expect(world.sent.slice(2)).toEqual([['b'], ['b'], ['b']])
})

it('says it in fixed words from a browser, with no place in the build', async () => {
  world.desktop = false
  // The website's own default.
  world.store.clear()
  const { add, setAuth } = await load()
  setAuth(account('ana'))
  add([{ ...one('at index-Ab12.js:1:1'), name: 'TypeError', caught: true, view: 'inbox' }])
  await wait(3_000)
  expect(world.sent).toEqual([])
  expect(world.told).toMatchObject([{ app: 'web', kind: 'render', component: 'app.inbox', code: 'type_error' }])
  expect(JSON.stringify(world.told)).not.toContain('index-Ab12')
})
