import { focusManager, QueryObserver } from '@tanstack/react-query'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { askAgain, queryClient } from '@/services/query'
import { closeTerminal, followTerminals, isListed, terminalsQuery } from './terminals'

// How soon a command that waits for the person shows, and how rarely the list is read when nothing happens.

// The library reads by the clock only where there is a window.
vi.hoisted(() => void Object.assign(globalThis, { window: { addEventListener() {}, removeEventListener() {} } }))
const server = vi.hoisted(() => ({ reads: 0, refuses: undefined as object | undefined, terminals: [] as object[], row: { busy: false } as { busy: boolean; background?: object }, tell: new Set<() => void>(), pushes: false, watches: [] as ((item: object) => void)[], ended: 0 }))
vi.mock('../change', () => ({ inSession: async (_: string, call: string) => (call === 'closeTerminal' ? server.refuses && Promise.reject(server.refuses) : (server.reads++, { terminals: server.terminals })) }))
vi.mock('../sessions/lists', () => ({
  knownSession: () => ({ server: 'cloud', row: server.row }),
  useLists: { subscribe: (tell: () => void) => (server.tell.add(tell), () => server.tell.delete(tell)) },
}))
vi.mock('./server', () => ({ offers: () => server.pushes, serverOf: () => 'local' }))
vi.mock('@/services/core', () => ({ core: () => ({ watchTerminals: (_: string, take: (item: object) => void) => (server.watches.push(take), { end: () => server.ended++ }) }) }))
vi.mock('../kept', () => ({ kept: () => ({}), bySession: {} }))
vi.mock('../sessions/personOnly', () => ({ isPersonOnly: () => false }))

const ask = { id: 't', kind: 'command', command: 'npm publish', state: 'awaitingUser' }
let observer: QueryObserver<unknown[]>
const ends: (() => void)[] = []
/** What the hook does when it draws again. */
const draw = () => observer.setOptions(terminalsQuery('s') as never)
const turn = (busy: boolean) => {
  server.row = { busy }
  server.tell.forEach((tell) => tell())
  draw()
}
const wait = (seconds: number) => vi.advanceTimersByTimeAsync(seconds * 1000)
const shown = () => (observer.getCurrentResult().data ?? []).length

beforeEach(async () => {
  vi.useFakeTimers()
  Object.assign(server, { reads: 0, terminals: [], row: { busy: false } })
  focusManager.setFocused(true)
  observer = new QueryObserver(queryClient, terminalsQuery('s') as never)
  // Two views look at the same session.
  ends.push(observer.subscribe(() => {}), followTerminals('s'), followTerminals('s'))
  await wait(1)
  server.reads = 0
})
afterEach(() => {
  ends.splice(0).forEach((end) => end())
  queryClient.clear()
  focusManager.setFocused(undefined)
  vi.useRealTimers()
})

test('with nothing at work the list is read every 30 seconds, and not at all while hidden', async () => {
  await wait(300)
  expect(server.reads).toBe(10)
  focusManager.setFocused(false)
  await wait(300)
  expect(server.reads).toBe(10)
})

test('a command that waits for an OK shows within 3 seconds of an agent at work, also right after an idle time', async () => {
  await wait(300)
  server.reads = 0
  turn(true)
  await wait(0)
  expect(server.reads).toBe(1)
  server.terminals = [ask]
  await wait(3)
  expect(shown()).toBe(1)
})

test('a command left by the turn shows at its end, and one that reaches the list a little later does too', async () => {
  turn(true)
  await wait(4)
  server.terminals = [ask]
  turn(false)
  await wait(0)
  expect(shown()).toBe(1)

  server.terminals = []
  turn(true)
  await wait(4)
  turn(false)
  await wait(5)
  server.terminals = [ask]
  await wait(3)
  expect(shown()).toBe(1)
})

test('while a command runs the list is read often, and after it seldom', async () => {
  server.terminals = [{ ...ask, state: 'running' }]
  await wait(30)
  server.reads = 0
  await wait(30)
  expect(server.reads).toBe(10)
  server.terminals = [{ ...ask, state: 'completed' }]
  await wait(3)
  server.reads = 0
  await wait(60)
  expect(server.reads).toBe(2)
})

test("the person's own shell at rest is nothing at work", async () => {
  server.terminals = [{ id: 'sh', kind: 'shell', state: 'running' }]
  await wait(30)
  server.reads = 0
  await wait(60)
  expect(server.reads).toBe(2)
})

test('hidden, the list is read while the agent works, once more when it ends, and at once back on screen', async () => {
  turn(true)
  focusManager.setFocused(false)
  await wait(4)
  server.terminals = [ask]
  await wait(3)
  expect(shown()).toBe(1)
  server.reads = 0
  turn(false)
  await wait(120)
  expect(server.reads).toBe(1)
  focusManager.setFocused(true)
  askAgain()
  await wait(0)
  expect(server.reads).toBe(2)
})

test('a server that says each change is watched once, however many look, and never read on a timer', async () => {
  ends.splice(0).forEach((end) => end())
  queryClient.clear()
  Object.assign(server, { pushes: true, reads: 0 })
  const looks = [followTerminals('s'), followTerminals('s')]
  expect(server.watches).toHaveLength(1)
  const push = (payload: object) => server.watches[0]!({ kind: 'push', push: payload })
  const listed = () => queryClient.getQueryData<{ id: string }[]>(['workbench', 's', 'terminals'])?.map(({ id }) => id)
  push({ reset: true, terminals: [ask] })
  push({ terminals: [{ ...ask, id: 'u' }] })
  push({ removed: ['t'] })
  expect(listed()).toEqual(['u'])
  await wait(300)
  expect(server.reads).toBe(0)
  looks[0]!()
  expect(server.ended).toBe(0)
  looks[1]!()
  expect(server.ended).toBe(1)
  server.pushes = false
})

test('a machine too old for the watch refuses it, and its list is read as before', async () => {
  ends.splice(0).forEach((end) => end())
  queryClient.clear()
  Object.assign(server, { pushes: true, reads: 0, ended: 0, watches: [], terminals: [ask] })
  const end = followTerminals('s')
  server.watches[0]!({ kind: 'ended', error: { code: 'unknown_call' } })
  await wait(60)
  expect(server.reads).toBeGreaterThan(1)
  expect(queryClient.getQueryData(['workbench', 's', 'terminals'])).toEqual([ask])
  end()
  server.reads = 0
  await wait(60)
  expect(server.reads).toBe(0)
  server.pushes = false
})

test('a pushed list counts as the one of now once the server said it, so the first shell opens', async () => {
  ends.splice(0).forEach((end) => end())
  Object.assign(server, { pushes: true, watches: [] })
  // Kept from a look before, and maybe old.
  queryClient.setQueryData(['workbench', 's', 'terminals'], [])
  await wait(1)
  const listed = () => isListed('s', { ...queryClient.getQueryState(['workbench', 's', 'terminals']), isFetchedAfterMount: false } as never)
  expect(listed()).toBe(false)
  const end = followTerminals('s')
  expect(listed()).toBe(false)
  await wait(1)
  server.watches[0]!({ kind: 'push', push: { reset: true, terminals: [] } })
  // Somebody who comes to look now gets no push of their own.
  await wait(60)
  expect(listed()).toBe(true)
  end()
  expect(listed()).toBe(false)
  server.pushes = false
})

test('a terminal that went with the older engine before its answer came is closed, and any other refusal is said', async () => {
  server.terminals = [ask]
  await wait(30)
  expect(shown()).toBe(1)
  server.refuses = { code: 'terminal_not_found' }
  server.terminals = []
  await closeTerminal('s', 't')
  expect(shown()).toBe(0)
  server.refuses = { code: 'server_error' }
  await expect(closeTerminal('s', 't')).rejects.toBe(server.refuses)
  server.refuses = undefined
})
