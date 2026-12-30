import { expect, it, vi } from 'vitest'

vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: true } }), call: async () => ({ localSaving: true }), on: () => () => {} }))
// A server that says nothing: only what is kept counts here.
vi.mock('@/services/core', () => ({ reconnectCore: () => {}, newKey: () => 'k', core: () => new Proxy({}, { get: () => () => Object.assign(() => {}, { end: () => {} }) }) }))

it('keeps the last choices of each server for the next start, for one person, until they sign out', async () => {
  const disk = new Map<string, string>()
  vi.stubGlobal('localStorage', { get length() { return disk.size }, key: (at: number) => [...disk.keys()][at] ?? null, getItem: (key: string) => disk.get(key) ?? null, setItem: (key: string, value: string) => disk.set(key, value), removeItem: (key: string) => disk.delete(key) })
  const { setAuth } = await import('@/models/account')
  const { startSaved } = await import('@/models/sessions/saved')
  startSaved()
  const { keepUsual, lastStart } = await import('./startWith')
  const as = (user: string, org = 'acme') => setAuth({ status: 'signed-in', account: { gateway: 'https://gw', user, org, orgName: null, userName: null, email: null } })
  const start = (branches: number) => ({ start: {}, choices: { base: Array.from({ length: branches }, (_, at) => ({ name: `b${at}` })) } }) as unknown as Parameters<typeof keepUsual>[1]
  const local = { id: 'a', server: 'local' } as const
  as('ana')
  keepUsual(local, start(3_000))
  as('ben')
  expect(lastStart(local)).toBeUndefined()
  as('ana', 'other')
  expect(lastStart(local)).toBeUndefined()
  as('ana')
  // One row shows, not the thousands of branches of a repository.
  expect(lastStart(local)?.choices.base).toHaveLength(20)
  expect(lastStart({ id: 'c', server: 'cloud' })).toBeUndefined()
  setAuth({ status: 'signed-out' })
  as('ana')
  expect(lastStart(local)).toBeUndefined()
  expect([...disk.keys()].filter((key) => key.includes('last-start'))).toEqual([])
  vi.unstubAllGlobals()
})

it('shows the project and the choices of the last run to the person who made them, and nothing of theirs to another', async () => {
  vi.resetModules()
  const disk = new Map<string, string>()
  vi.stubGlobal('localStorage', { get length() { return disk.size }, key: (at: number) => [...disk.keys()][at] ?? null, getItem: (key: string) => disk.get(key) ?? null, setItem: (key: string, value: string) => disk.set(key, value), removeItem: (key: string) => disk.delete(key) })
  // A run of the app: its modules are new, and it does not know yet who opened it.
  const open = async () => {
    vi.resetModules()
    const { setAuth } = await import('@/models/account')
    const { keepLast, lastProject } = await import('./start')
    const { keepUsual, lastStart } = await import('./startWith')
    return {
      as: (user: string) => setAuth({ status: 'signed-in', account: { gateway: 'https://gw', user, org: 'acme', orgName: null, userName: null, email: null } }),
      out: () => setAuth({ status: 'signed-out' }),
      choose: (id: string) => (keepLast(id), keepUsual({ id, server: 'local' }, { start: { of: id }, choices: { base: [] } } as unknown as Parameters<typeof keepUsual>[1])),
      shows: () => [lastProject(), (lastStart({ id: 'any', server: 'local' })?.start as unknown as { of: string } | undefined)?.of],
    }
  }
  const nothing = ['', undefined]
  const first = await open()
  first.as('ana')
  first.choose('ana-project')
  const second = await open()
  expect(second.shows()).toEqual(nothing)
  second.as('ben')
  expect(second.shows()).toEqual(nothing)
  second.choose('ben-project')
  second.as('ana')
  expect(second.shows()).toEqual(['ana-project', 'ana-project'])
  second.out()
  expect(second.shows()).toEqual(nothing)
  const third = await open()
  third.as('ben')
  expect(third.shows()).toEqual(['ben-project', 'ben-project'])
  vi.unstubAllGlobals()
})

it('shows the last project before the website says who it is, only to the person whose page it is', async () => {
  const disk = new Map<string, string>()
  vi.stubGlobal('localStorage', { get length() { return disk.size }, key: (at: number) => [...disk.keys()][at] ?? null, getItem: (key: string) => disk.get(key) ?? null, setItem: (key: string, value: string) => disk.set(key, value), removeItem: (key: string) => disk.delete(key) })
  const none = { sessions: [], projects: [] }
  const open = async (person: string, org = 'acme') => {
    vi.resetModules()
    vi.doMock('@/services/site', () => ({ site: { person, org }, onSite: {} }))
    const { setAuth } = await import('@/models/account')
    const start = await import('./start')
    return { ...start, known: () => setAuth({ status: 'signed-in', account: { gateway: 'https://gw', user: person, org, orgName: null, userName: null, email: null } }) }
  }
  const project = { id: 'pr_a', name: 'Bakery', server: 'cloud' as const }
  const first = await open('ana')
  expect(first.lastProject()).toBe('')
  first.known()
  first.keepShown(project)
  const again = await open('ana')
  expect(again.savedProject(again.savedNow(none), undefined, again.lastProject())).toEqual(project)
  // From here on the lists say it.
  again.known()
  expect([again.savedNow(none), again.lastProject()]).toEqual([none, ''])
  for (const [person, org] of [['ben', 'acme'], ['ana', 'other']] as const) {
    const other = await open(person, org)
    expect([other.savedNow(none), other.lastProject()]).toEqual([none, ''])
  }
  const { forgetPerson } = await import('@/services/forgetPerson')
  await forgetPerson('ana').catch(() => {})
  expect((await open('ana')).lastProject()).toBe('')
  vi.doUnmock('@/services/site')
  vi.unstubAllGlobals()
})
