import { afterAll, beforeAll, expect, it, vi } from 'vitest'
import WebSocket from 'ws'
import type { News } from '@shared/news'
import { webSocketTransport } from '@shared/nexus-kit/protocol/client'
import { type Fake, startFake } from '../../dev/fake/server'

// The list of sessions on the real fake, with the engine of this computer starting again beside the cloud: what main
// makes of it for the Browsers and the notifications.

vi.mock('./log', () => ({ toMain() {}, log() {} }))
const { NewsWatch } = await import('./watch')
const { Deleted, Moments } = await import('../main/news-rules')

let fake: Fake
beforeAll(async () => void (fake = await startFake()), 60_000)
afterAll(() => fake?.close())

it('takes no session as deleted, and tells of nothing again, when the engine starts again', { timeout: 60_000 }, async () => {
  const base = fake.at('default', 'news').replace('http', 'ws')
  const told: News[] = []
  let url = ''
  const watch = new NewsWatch('0', () => webSocketTransport(url, WebSocket as never), (news) => void told.push(news), () => {})
  // `slow`: the engine takes a while to be there again, longer than the news takes to be told.
  const start = (name: 'local' | 'cloud', slow = 0) => {
    url = base + (name === 'cloud' ? '/v1/core' : '/engine')
    watch.start(name, { name, token: () => new Promise((done) => setTimeout(done, slow, 't')), open: () => ({}) } as never)
  }
  const whole = () => vi.waitFor(() => {
    const last = told.at(-1)
    expect(last?.loaded).toMatchObject({ local: true, cloud: true })
    expect(last!.sessions.some(({ server, waiting }) => server === 'local' && waiting > 0)).toBe(true)
    expect(last!.sessions.some(({ settling }) => settling)).toBe(false)
  }, { timeout: 25_000 })
  start('cloud')
  start('local')
  await whole()
  const before = told.length
  start('local', 500)
  await vi.waitFor(() => expect(told.length).toBeGreaterThan(before), { timeout: 10_000 })
  await whole()
  watch.stop('cloud')
  watch.stop('local')

  // The gap is real: for a moment only the cloud's sessions were in the list.
  expect(told.slice(before).some(({ loaded, sessions }) => loaded.cloud && !loaded.local && sessions.length > 0)).toBe(true)
  const deleted = new Deleted()
  const moments = new Moments()
  expect(told.flatMap((news) => deleted.read(news, 'ana'))).toEqual([])
  expect(told.flatMap((news) => moments.read(news, 'ana', 0).map(({ kind, session }) => `${kind} ${session.id}`))).toEqual([])
})
