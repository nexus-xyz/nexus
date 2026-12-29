import { expect, it, vi } from 'vitest'
import type { WatchItem } from '@shared/nexus-kit/protocol/client'
import type { AccountChanged, ProjectsChanged, SessionRow, SessionsChanged } from '@shared/nexus-kit/protocol/types'

const watches: ((item: WatchItem<SessionsChanged>) => void)[] = []
const statuses: ((status: { kind: string }) => void)[] = []
const projects: ((item: WatchItem<ProjectsChanged>) => void)[] = []
const listed: unknown[] = []
/** How often the engine was asked for its projects, and what holds its answer back. */
const asks = { count: 0, held: Promise.resolve() }
const has = { localEngine: false }
const accounts: ((item: WatchItem<AccountChanged>) => void)[] = []
vi.mock('@/services/core', () => ({
  newKey: () => 'k',
  refusesOrg: ({ error }: { error?: { code?: string } }) => error?.code === 'core_socket_off',
  core: () => ({
    statusChanges: (onItem: (typeof statuses)[number]) => (statuses.push(onItem), () => {}),
    watchProjects: (onItem: (typeof projects)[number]) => (projects.push(onItem), { end() {} }),
    watchSessions: (_filter: unknown, onItem: (typeof watches)[number]) => (watches.push(onItem), { end() {} }),
    watchAccount: (onItem: (typeof accounts)[number]) => (accounts.push(onItem), { end() {} }),
    call: (name: string) => (name === 'listProjects' ? (asks.count++, asks.held.then(() => ({ projects: [...listed] }))) : Promise.resolve(undefined)),
  }),
}))
const shared = vi.fn()
vi.mock('@/services/platform', () => ({ call: shared, platform: () => ({ has }) }))

const { familyOf, hasMachine, isListed, readCloudProjects, readProjects, retryLists, useLists } = await import('./lists')

it('says when a list was refused, and asks again on "Try again"', () => {
  retryLists()
  watches.at(-1)!({ kind: 'ended', error: { type: 'api_error', code: 'internal', message: 'no' } })
  expect(useLists.getState().failed).toEqual({ cloud: true })
  const before = watches.length
  retryLists()
  expect(useLists.getState().failed).toEqual({})
  expect(watches.length).toBe(before + 1)
})

const row = (id: string, more = {}) => ({ id, title: id, parent: null, ...more }) as unknown as SessionRow

it('says a list did not load once its connection stays shut, and no longer when a list arrives', async () => {
  vi.useFakeTimers()
  retryLists()
  const says = statuses.at(-1)!
  says({ kind: 'waiting' })
  vi.advanceTimersByTime(3_000)
  // It tries again meanwhile, and that starts no new wait.
  says({ kind: 'connecting' })
  says({ kind: 'waiting' })
  expect(useLists.getState().failed).toEqual({})
  vi.advanceTimersByTime(1_000)
  expect(useLists.getState().failed).toEqual({ cloud: true })
  vi.useRealTimers()
  watches.at(-1)!({ kind: 'push', push: { rows: [row('s1')], reset: true, more: false } } as unknown as WatchItem<SessionsChanged>)
  await vi.waitFor(() => expect(useLists.getState().loaded.cloud).toBe(true))
  expect(useLists.getState().failed).toEqual({})
})

it('a connection that opens in a moment, or refuses the organization, is no failure', () => {
  vi.useFakeTimers()
  for (const then of [{ kind: 'up' }, { kind: 'stopped', error: { code: 'core_socket_off' } }]) {
    retryLists()
    statuses.at(-1)!({ kind: 'waiting' })
    statuses.at(-1)!(then)
    vi.advanceTimersByTime(10_000)
    expect(useLists.getState().failed).toEqual({})
  }
  vi.useRealTimers()
})

it('a session has a machine as soon as its server says so, and no longer when it does not', async () => {
  retryLists()
  const watch = watches.at(-1)!
  const says = async (kind: string) => {
    watch({ kind: 'push', push: { rows: [row('s', { kind })], more: false } } as unknown as Parameters<typeof watch>[0])
    await vi.waitFor(() => expect(useLists.getState().sessions.get('s')?.row.kind).toBe(kind))
    return hasMachine('s')
  }
  expect([await says('chat'), await says('code'), await says('chat')]).toEqual([false, true, false])
  // One that is not in the lists yet is not judged.
  expect(hasMachine('unknown')).toBe(true)
})

it('a push of one session leaves the others and their families as they were', async () => {
  retryLists()
  const watch = watches.at(-1)!
  const push = (rows: SessionRow[], reset = false) => watch({ kind: 'push', push: { rows, reset, more: false } } as unknown as Parameters<typeof watch>[0])
  push([row('a'), row('b', { parent: 'a' }), row('c', { parent: 'b' }), row('other')], true)
  await vi.waitFor(() => expect(useLists.getState().sessions.size).toBe(4))
  const { sessions: before, projects } = useLists.getState()
  let draws = 0
  const stop = useLists.subscribe(() => draws++)
  // Many pushes before the next frame are one change.
  for (const title of ['1', '2', '3']) push([row('other', { title })])
  await vi.waitFor(() => expect(useLists.getState().sessions.get('other')?.row.title).toBe('3'))
  stop()
  const { sessions: after } = useLists.getState()
  expect(draws).toBe(1)
  expect(after.get('a')).toBe(before.get('a'))
  expect(useLists.getState().projects).toBe(projects)
  expect(familyOf(after, 'a').map(({ id }) => id)).toEqual(['a', 'b', 'c'])
  expect(familyOf(after, 'a').every((one, at) => one === familyOf(before, 'a')[at])).toBe(true)
  expect(familyOf(after, 'c', true).map(({ id }) => id)).toEqual(['c', 'b', 'a'])
})

it('sessions that come first do not say that there are no projects', async () => {
  retryLists()
  watches.at(-1)!({ kind: 'push', push: { rows: [row('a')], reset: true, more: false } } as unknown as WatchItem<SessionsChanged>)
  await vi.waitFor(() => expect(useLists.getState().loaded.cloud).toBe(true))
  expect(useLists.getState().projectsIn.cloud).toBe(false)
  // They would all stand under "No project".
  expect(isListed(useLists.getState(), 'cloud')).toBe(false)
  // None at all is an answer too.
  accounts.at(-1)!({ kind: 'push', push: { orgs: [], projects: [], reset: true, more: false } } as unknown as WatchItem<AccountChanged>)
  await vi.waitFor(() => expect(isListed(useLists.getState(), 'cloud')).toBe(true))
})

it('a project that something else added or took away shows at once', async () => {
  has.localEngine = true
  listed.push({ id: 'pr_a', name: 'a' })
  retryLists()
  const push = (change: Partial<ProjectsChanged>) => projects.at(-1)!({ kind: 'push', push: change } as unknown as WatchItem<ProjectsChanged>)
  const names = () => useLists.getState().projects.map(({ name }) => name)
  push({ reset: true, projects: listed.slice() as ProjectsChanged['projects'] })
  await vi.waitFor(() => expect(names()).toEqual(['a']))
  listed.push({ id: 'pr_b', name: 'b' })
  push({ projects: [listed[1]] as ProjectsChanged['projects'] })
  await vi.waitFor(() => expect(names()).toEqual(['a', 'b']))
  listed.shift()
  push({ removed: ['pr_a'] })
  await vi.waitFor(() => expect(names()).toEqual(['b']))
  has.localEngine = false
})

it('a project of the cloud shows as soon as it was made, and goes as soon as it was deleted', async () => {
  retryLists()
  const push = (change: Partial<AccountChanged>) => accounts.at(-1)!({ kind: 'push', push: change } as unknown as WatchItem<AccountChanged>)
  const names = () => useLists.getState().projects.map(({ name }) => name)
  listed.splice(0, listed.length, { id: 'prj_1', name: 'one' })
  // Before the whole list came, an answer would be half of it.
  await readCloudProjects()
  expect(names()).not.toContain('one')
  push({ orgs: [], projects: listed.slice() as AccountChanged['projects'], reset: true })
  await vi.waitFor(() => expect(names()).toEqual(['one']))
  listed.push({ id: 'prj_2', name: 'two' })
  await readCloudProjects()
  expect(names()).toEqual(['one', 'two'])
  // Gateway's own word comes later, and changes nothing.
  push({ projects: [listed[1]] as AccountChanged['projects'] })
  listed.shift()
  await readCloudProjects()
  expect(names()).toEqual(['two'])
})

it('a long list in many parts asks for the projects once, and once more for what came meanwhile', async () => {
  has.localEngine = true
  listed.splice(0, Infinity, { id: 'pr_a', name: 'a' })
  let answer = () => {}
  asks.held = new Promise((done) => (answer = done))
  asks.count = 0
  retryLists()
  const watch = watches.at(-1)!
  watch({ kind: 'started' } as unknown as Parameters<typeof watch>[0])
  for (let part = 0; part < 20; part++) watch({ kind: 'push', push: { rows: [row(`s${part}`, { project: 'pr_a' })], reset: part === 0, more: part < 19 } } as unknown as Parameters<typeof watch>[0])
  expect(asks.count).toBe(1)
  // Who asks after a change has it when their question ends.
  const changed = readProjects()
  answer()
  asks.held = Promise.resolve()
  await vi.waitFor(() => expect(useLists.getState().projects.map(({ name }) => name)).toEqual(['a']))
  listed.splice(0, Infinity, { id: 'pr_a', name: 'renamed' })
  await changed
  expect(asks.count).toBe(2)
  await readProjects()
  expect(useLists.getState().projects.map(({ name }) => name)).toEqual(['renamed'])
  expect(asks.count).toBe(3)
  has.localEngine = false
})

it('keeps folders joined across a rename, a failed read and a restart, but not a change of organization', async () => {
  const { savedLinks } = await import('./lists')
  const { resetScope } = await import('../scope')
  has.localEngine = true
  const folder = { id: 'folder', name: 'mine', repositories: ['github.com/acme/docs'] }
  listed.splice(0, listed.length, folder)
  const cloud = () => accounts.at(-1)!({ kind: 'push', push: { reset: true, projects: [{ id: 'docs', name: 'Docs' }] } } as unknown as WatchItem<AccountChanged>)
  shared.mockResolvedValueOnce([{ id: 'docs', repos: [{ name: 'acme/docs' }] }]).mockRejectedValue(new Error('offline'))
  retryLists()
  cloud()
  await readProjects()
  const group = () => useLists.getState().joined.aliases.get('folder')
  await vi.waitFor(() => expect(group()).toBe('docs'))
  const seen: (string | undefined)[] = []
  const stop = useLists.subscribe(() => seen.push(group()))
  listed[0] = { ...folder, name: 'renamed' }
  await readProjects()
  stop()
  expect(seen.length).toBeGreaterThan(0)
  expect(new Set(seen)).toEqual(new Set(['docs']))
  retryLists()
  cloud()
  await readProjects()
  expect(group()).toBe('docs')
  resetScope(false, true)
  expect(savedLinks.getState().cloud).toBeUndefined()
  expect(group()).toBeUndefined()
  has.localEngine = false
})
