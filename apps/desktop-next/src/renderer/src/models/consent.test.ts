import { QueryClient } from '@tanstack/react-query'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Connection } from '@shared/rest/connections'
import { connect, stopConsent, watchConsent } from './consent'
import { useNotices } from './notices'

const world = vi.hoisted(() => ({ org: 'acme', answer: (() => []) as () => unknown, reads: 0, opens: true }))
vi.mock('@/models/account', () => ({ useAccount: { getState: () => ({ auth: { status: 'signed-in', account: { org: world.org } } }) } }))
vi.mock('@/services/platform', () => ({
  call: async (name: string) => {
    if (name === 'connections.oauth') return { url: 'https://linear.example' }
    if (name === 'app.openExternal') return world.opens ? undefined : Promise.reject(new Error('no browser'))
    world.reads++
    return world.answer()
  },
}))

/** What is on the screen. */
const said = () => useNotices.getState().map(({ title, description }) => [title, description].filter(Boolean).join(' '))
const account = (id: string, status: Connection['status'] = 'active'): Connection => ({ connector: 'linear', account: id, label: `${id}@example.com`, scope: 'user', status })
const before = [account('sam', 'needs_reconnect')]
const watch = (client = new QueryClient()) => {
  void watchConsent(client, { connector: { id: 'linear', name: 'Linear' }, scope: 'user', reconnect: 'sam', before })
  return client
}
beforeEach(() => {
  vi.useFakeTimers()
  Object.assign(world, { org: 'acme', answer: () => before, reads: 0, opens: true })
  useNotices.setState([], true)
})
afterEach(() => vi.useRealTimers())

it('says that the chosen account works, and shows the list that proved it', async () => {
  const client = watch()
  await vi.advanceTimersByTimeAsync(3_000)
  expect(said()).toEqual([])
  world.answer = () => [account('sam')]
  await vi.advanceTimersByTimeAsync(3_000)
  expect(said()).toEqual(['Linear is connected as sam@example.com.'])
  expect(client.getQueryData(['connections', 'mine'])).toEqual([account('sam')])
})
it('says so when another account came back', async () => {
  watch()
  world.answer = () => [...before, account('ana')]
  await vi.advanceTimersByTimeAsync(3_000)
  expect(said()).toEqual(['That was another Linear account You signed in as ana@example.com. sam@example.com still needs to be reconnected.'])
})
it('one approval for several ends with any of them, and reads the list again', async () => {
  const client = new QueryClient()
  const again = vi.spyOn(client, 'invalidateQueries')
  void watchConsent(client, { connector: { id: 'gmail', name: 'Google' }, with: ['linear'], scope: 'user', before })
  world.answer = () => [account('sam')]
  await vi.advanceTimersByTimeAsync(3_000)
  expect(said()).toEqual(['Google is connected as sam@example.com.'])
  await vi.advanceTimersByTimeAsync(3_000)
  expect(again).toHaveBeenCalledOnce()
})
it('goes on over a list with a gap, and gives up after five minutes', async () => {
  world.answer = () => Promise.reject(new Error('incomplete'))
  watch()
  await vi.advanceTimersByTimeAsync(299_000)
  expect(said()).toEqual([])
  await vi.advanceTimersByTimeAsync(4_000)
  expect(said()).toHaveLength(1)
  expect(said()[0]).toContain("Couldn't confirm the Linear account")
})
it('ends with the organization, with the right to connect, and with another step on the account', async () => {
  const ends = [
    () => void (world.org = 'other'),
    (client: QueryClient) => void client.setQueryData(['me'], { permissions: [] }),
    () => stopConsent('linear', 'user'),
  ]
  for (const end of ends) {
    world.org = 'acme'
    const client = watch()
    end(client)
    world.answer = () => [account('sam')]
    await vi.advanceTimersByTimeAsync(9_000)
  }
  expect([world.reads, said()]).toEqual([0, []])
})

describe('one notice at a time for one connection', () => {
  const ask = 'Approve it in your browser.'
  const start = (client = new QueryClient(), shown?: () => boolean) => connect(client, { id: 'linear', name: 'Linear' }, 'user', { reconnect: 'sam', shown })

  it('the first one goes when the account is connected', async () => {
    await start()
    expect(said()).toEqual([ask])
    world.answer = () => [account('sam')]
    await vi.advanceTimersByTimeAsync(3_000)
    expect(said()).toEqual(['Linear is connected as sam@example.com.'])
  })
  it('no second one for who looks at the card that says it', async () => {
    await start(undefined, () => true)
    world.answer = () => [account('sam')]
    await vi.advanceTimersByTimeAsync(3_000)
    expect(said()).toEqual([])
  })
  it('it goes when it failed, also when the browser did not open', async () => {
    await start()
    await vi.advanceTimersByTimeAsync(5 * 60_000 + 3_000)
    expect(said()).toEqual([expect.stringContaining("Couldn't confirm the Linear account")])
    useNotices.setState([], true)
    world.opens = false
    await start()
    await vi.advanceTimersByTimeAsync(0)
    expect(said()).toEqual([expect.stringContaining("Couldn't open the browser")])
  })
  it('it goes when it is cancelled, and a second try has one of its own', async () => {
    const client = new QueryClient()
    await start(client)
    stopConsent('linear', 'user')
    expect(said()).toEqual([])
    await start(client)
    await start(client)
    await vi.advanceTimersByTimeAsync(6_000)
    expect(said()).toEqual([ask])
    client.setQueryData(['me'], { permissions: [] })
    await vi.advanceTimersByTimeAsync(3_000)
    expect(said()).toEqual([])
  })
})
