import { expect, it, vi } from 'vitest'

const engine = vi.hoisted(() => ({ sent: [] as string[], answer: (_: { turn: string; queued: boolean }) => {}, keys: 0 }))
vi.mock('@/services/core', () => ({
  reconnectCore: () => {},
  newKey: () => `k${++engine.keys}`,
  core: () => ({
    hello: () => ({ features: ['messageDelivery', 'queueHeldBy', 'pullRequestWatch'] }),
    request: (_: string, { text }: { text: string }) => (engine.sent.push(text), new Promise((resolve) => (engine.answer = resolve))),
    statusChanges: () => () => {},
  }),
}))
vi.mock('./lists', () => ({ knownSession: () => ({ server: 'local', row: { state: 'running', where: { kind: 'local' } } }) }))
vi.mock('./sidebar', () => ({ sessionOf: () => 's' }))
const { holdAll, post, unsentOf } = await import('./outbox')

it('before a quit that stops the agents, waits for the message on its way, and sends none after it', async () => {
  const first = post('s', 'on its way')
  await post('s', 'behind it')
  let over = false
  const held = holdAll().then(() => (over = true))
  await new Promise((done) => setTimeout(done, 20))
  expect(over).toBe(false)
  engine.answer({ turn: 't1', queued: true })
  await Promise.all([first, held])
  await new Promise((done) => setTimeout(done, 20))
  expect(engine.sent).toEqual(['on its way'])
  expect(unsentOf('s').map(([, { text, state, paused }]) => [text, state, !!paused])).toEqual([['behind it', 'held', true]])
})
