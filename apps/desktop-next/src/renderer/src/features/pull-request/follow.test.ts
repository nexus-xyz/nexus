import { beforeEach, expect, it, vi } from 'vitest'
import type { SessionRow, WatchedPullRequests } from '@shared/nexus-kit/protocol/types'

// What the app asks of the engine's watch, and when it goes back to asking by itself.

const calls: string[] = []
let refuse: string | undefined
let features = ['pullRequestWatch']
let status: (status: { kind: string }) => void
let give: ((item: object) => void) | undefined
vi.stubGlobal('localStorage', { getItem: () => null, setItem() {}, removeItem() {} })
vi.mock('@/models/change', () => ({
  ask: async (_server: string, _name: string, { session, change }: { session: string; change: { kind: string; on: boolean } }) => {
    calls.push(`${session} ${change.kind} ${change.on}`)
    if (refuse) throw Object.assign(new Error(refuse), { code: refuse })
  },
}))
vi.mock('@/models/workbench/server', () => ({ codeOf: (error: { code?: string }) => error.code }))
vi.mock('@/services/core', () => ({
  core: () => ({ hello: () => ({ features }), statusChanges: (hear: typeof status) => void (status = hear), watchPullRequests: (hear: typeof give) => ((give = hear), { end() {} }) }),
}))
vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: true } }), call: async () => {} }))
const outdated = vi.fn()
vi.mock('@/services/query', () => ({ readAgain: outdated }))
const { covers } = await import('./follow')
const { arrange, follow } = await import('./engine')
const { setWatch } = await import('@/models/pullWatch')

const url = 'https://github.com/o/r/pull/7'
const row = (more: object = {}) => ({ id: 's1', where: { kind: 'local' }, archived: false, updatedAt: new Date().toISOString(), details: { pullRequests: [url] }, ...more }) as unknown as SessionRow
const state = (more: object = {}, asked: object = {}, pull: object = {}) =>
  ({ session: 's1', pullRequests: [{ url, number: 7, state: 'open', checks: [], reviews: [], ...pull }], watching: true, readAt: new Date().toISOString(), needsYou: false, asked: { byAgent: false, byPerson: true, tellsAgent: false, ...asked }, ...more }) as unknown as WatchedPullRequests
const push = (...sessions: WatchedPullRequests[]) => give!({ kind: 'push', push: { event: 'pullRequestsChanged', payload: { sessions } } })

beforeEach(() => {
  calls.length = 0
  refuse = undefined
  features = ['pullRequestWatch']
  setWatch('s1', { off: false, send: false })
  outdated.mockClear()
  give?.({ kind: 'ended' })
  give = undefined
  follow(() => {}, () => {})
  status({ kind: 'up' })
  give!({ kind: 'started' })
})

it('asks for a session once, and never for the agent unless the person turned that on', () => {
  arrange('s1', row())
  arrange('s1', row())
  expect(calls).toEqual(['s1 person true'])
  setWatch('s1', { send: true })
  arrange('s1', row())
  expect(calls).toEqual(['s1 person true', 's1 tellAgent true'])
})

it('turns off what the engine still has on', () => {
  push(state({}, { tellsAgent: true }))
  setWatch('s1', { off: true })
  arrange('s1', row())
  expect(calls).toEqual(['s1 tellAgent false', 's1 person false'])
})

it('a merged pull request is not asked for again, and a new one is', () => {
  arrange('s1', row())
  push(state({ watching: false }, { byPerson: false }, { state: 'merged' }))
  arrange('s1', row())
  expect(covers('s1')).toBe(true)
  expect(calls).toHaveLength(1)
  arrange('s1', row({ details: { pullRequests: [url, `${url}1`] } }))
  expect(calls).toEqual(['s1 person true', 's1 person true'])
})

it('the app asks by itself while an older app has the watch, until the engine connects again', async () => {
  refuse = 'watch_elsewhere'
  arrange('s1', row())
  expect(covers('s1')).toBe(true)
  await vi.waitFor(() => expect(covers('s1')).toBe(false))
  refuse = undefined
  give!({ kind: 'started' })
  arrange('s1', row())
  expect(covers('s1')).toBe(true)
})

it('the app asks by itself for a session that the engine went silent about', () => {
  push(state({ readAt: new Date(Date.now() - 7 * 60_000).toISOString() }))
  expect(covers('s1')).toBe(false)
  // It cannot read it either, and says why.
  push(state({ readAt: new Date(Date.now() - 7 * 60_000).toISOString(), problem: 'gh: rate limit' }))
  expect(covers('s1')).toBe(true)
})

it('an engine without the word is not asked', () => {
  give!({ kind: 'ended' })
  give = undefined
  features = []
  status({ kind: 'up' })
  arrange('s1', row())
  expect([give, calls, covers('s1')]).toEqual([undefined, [], false])
})

it('an open page is read again when something changed, not at each read', () => {
  push(state())
  push(state({ readAt: new Date(Date.now() + 1000).toISOString() }))
  expect(outdated).not.toHaveBeenCalled()
  push(state({}, {}, { state: 'merged' }))
  expect(outdated).toHaveBeenCalledTimes(1)
})
