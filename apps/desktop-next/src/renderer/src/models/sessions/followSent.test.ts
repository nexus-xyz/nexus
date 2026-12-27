import { beforeEach, expect, it, vi } from 'vitest'

const engine = vi.hoisted(() => ({ sent: [] as string[], queue: [] as { turn: string; text: string }[], looks: 0, keys: 0 }))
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
vi.mock('./live', () => ({ liveNow: () => (engine.looks++, { turn: 'q', queue: engine.queue }), lastSeen: () => undefined }))

// As a browser's: refused while somebody has it. Not every Node has them.
const locks = new Set<string>()
vi.stubGlobal('navigator', {
  locks: {
    async request(name: string, _: object, run: (lock: object | null) => unknown) {
      if (locks.has(name)) return run(null)
      locks.add(name)
      await Promise.resolve(run({})).finally(() => locks.delete(name))
    },
  },
})
const { followSent, pausedHere, sendHeld, unsentOf, useOutbox } = await import('./outbox')
const { stopComes } = await import('./stopHold')

/** Two that a Stop held before they left this device. */
const held = () => {
  const at = Date.now() - 5_000
  const waits = (key: string, n: number) => ({ session: 's', server: 'local' as const, key, text: key, attachments: [], state: 'held' as const, at: at + n, paused: at + 100 })
  useOutbox.setState({ one: waits('one', 1), two: waits('two', 2) }, true)
}
const sent = (...texts: string[]) => vi.waitFor(() => expect(engine.sent).toEqual(texts), { timeout: 4_000 })
beforeEach(() => {
  // The last test's messages are no longer on their way.
  locks.clear()
  Object.assign(engine, { sent: [], queue: [], looks: 0 })
  held()
})

it('what a Stop held on this device follows the message of the queue that the person lets go, once that one is gone from it', async () => {
  engine.queue = [{ turn: 'q', text: 'the first' }]
  const follows = followSent('s', 'q')
  await vi.waitFor(() => expect(engine.looks).toBeGreaterThan(2))
  expect(pausedHere('s').count).toBe(2)
  engine.queue = []
  await follows
  await sent('one', 'two')
})

it('a Stop meanwhile keeps it', async () => {
  engine.queue = [{ turn: 'q', text: 'the first' }]
  const follows = followSent('s', 'q')
  const stopped = stopComes('s')
  engine.queue = []
  await Promise.all([follows, stopped])
  // Held, nothing sends them.
  expect(pausedHere('s')).toEqual({ first: 'one', count: 2 })
  expect(engine.sent).toEqual([])
})

it('the next one follows the first that the person sends', async () => {
  sendHeld('one')
  await sent('one', 'two')
})

it('one that is let go again right after it went, as when a Stop came and no answer, goes again', async () => {
  sendHeld('one')
  await sent('one', 'two')
  await vi.waitFor(() => expect(unsentOf('s').every(([, { state }]) => state === 'sent')).toBe(true))
  held()
  sendHeld('one')
  await sent('one', 'two', 'one', 'two')
})
