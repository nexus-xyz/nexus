import { beforeEach, expect, it, vi } from 'vitest'

const engine = vi.hoisted(() => ({ sent: [] as string[], queue: [] as { turn: string; text: string }[], keys: 0 }))
vi.mock('@/services/core', () => ({
  reconnectCore: () => {},
  newKey: () => `k${++engine.keys}`,
  core: () => ({
    hello: () => ({ features: ['messageDelivery', 'queueHeldBy', 'pullRequestWatch'] }),
    request: async (_: string, { text }: { text: string }) => (engine.sent.push(text), { turn: `t-${text}`, queued: false }),
    statusChanges: () => () => {},
  }),
}))
vi.mock('./lists', () => ({ knownSession: () => ({ server: 'local', row: { state: 'running', where: { kind: 'local' } } }) }))
vi.mock('./sidebar', () => ({ sessionOf: () => 's' }))
vi.mock('./live', () => ({ liveNow: () => ({ turn: 'q', queue: engine.queue }), lastSeen: () => undefined }))
const { followSent, pausedHere, sendHeld, useOutbox } = await import('./outbox')
const { stopComes } = await import('./stopHold')

const soon = (ms = 20) => new Promise((done) => setTimeout(done, ms))
/** Two that a Stop held before they left this device. */
beforeEach(() => {
  engine.sent = []
  engine.queue = []
  const at = Date.now() - 5_000
  const waits = (key: string, n: number) => ({ session: 's', server: 'local' as const, key, text: key, attachments: [], state: 'held' as const, at: at + n, paused: at + 100 })
  useOutbox.setState({ one: waits('one', 1), two: waits('two', 2) }, true)
})

it('what a Stop held on this device follows the message of the queue that the person lets go, once that one is gone from it', async () => {
  engine.queue = [{ turn: 'q', text: 'the first' }]
  const follows = followSent('s', 'q')
  await soon(150)
  expect(engine.sent).toEqual([])
  engine.queue = []
  await follows
  await soon()
  expect(engine.sent).toEqual(['one', 'two'])
})

it('a Stop meanwhile keeps it', async () => {
  engine.queue = [{ turn: 'q', text: 'the first' }]
  const follows = followSent('s', 'q')
  void stopComes('s')
  engine.queue = []
  await follows
  await soon()
  expect(engine.sent).toEqual([])
  expect(pausedHere('s')).toEqual({ first: 'one', count: 2 })
})

it('the next one follows the first that the person sends', async () => {
  sendHeld('one')
  await soon()
  expect(engine.sent).toEqual(['one', 'two'])
})
