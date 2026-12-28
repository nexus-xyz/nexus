import { beforeEach, expect, test, vi } from 'vitest'
import type { StartArgs } from './cloudStarts'

const server = vi.hoisted(() => ({ calls: [] as Record<string, unknown>[], error: undefined as Error | undefined }))
vi.mock('./create', () => {
  type Made = (session: string) => void
  const start = async (args: object, key?: string, _?: unknown, made?: Made) => {
    server.calls.push({ ...args, key })
    if (server.error) throw server.error
    made?.('cs_new')
    return 'cs_new'
  }
  return { createSession: (_: string, args: object, key?: string, tell?: unknown, made?: Made) => start(args, key, tell, made), createOnPlan: start }
})
vi.mock('./outbox', () => ({ post: (session: string, text: string, { key }: { key: string }) => (server.calls.push({ session, text, key }), Promise.resolve('sent')), unsentOf: () => [['u1', { text: 'late' }]] }))

const { againOf, keepAgain, repeats, startOnceMore, wordsOf } = await import('./startAgain')
const { cloudStart, keepStart, waits } = await import('./cloudStarts')
const core = (more = {}): StartArgs => ({ by: 'core', args: { project: 'pr', text: 'first', provider: 'nexus', attachments: ['f1'], ...more } })
const plan = (login: string, text = 'first'): StartArgs => ({ by: 'plan', args: { project: 'pr', agent: 'claude', login, text } })

beforeEach(() => {
  server.calls = []
  server.error = undefined
  keepAgain(undefined)
})

test('the start goes with a key from the old session, and each later message after it with its own', async () => {
  keepStart('cs_old', core())
  waits('cs_old', [{ turn: 't1', text: 'second' }])
  const again = againOf('cs_old')!
  expect(wordsOf(again)).toBe('first\n\nsecond\n\nlate')
  expect(await startOnceMore(again)).toBe('cs_new')
  expect(server.calls).toEqual([
    { ...core().args, key: 'again:cs_old' },
    { session: 'cs_new', text: 'second', key: 'again:t1' },
    { session: 'cs_new', text: 'late', key: 'again:u1' },
  ])
  expect(cloudStart('cs_new')?.start).toEqual(core())
})

test('the same key with other words starts nothing and says so', async () => {
  keepStart('cs_old', core())
  server.error = Object.assign(new Error('This key went with other arguments.'), { code: 'idempotency_key_reused' })
  await expect(startOnceMore(againOf('cs_old')!)).rejects.toThrow("This message wasn't sent.")
  expect(server.calls).toHaveLength(1)
})

test('only the same words, files and payer from New session are the start that nobody answered', () => {
  const again = { of: 'cs_old', start: core(), rest: [{ key: 'again:t1', text: 'second' }], at: Date.now() }
  expect(repeats('first', core())).toBeUndefined()
  keepAgain(again)
  expect(repeats('first\n\nsecond', core())?.of).toBe('cs_old')
  expect(repeats('first', core())).toBeUndefined()
  expect(repeats('first\n\nsecond', core({ attachments: [] }))).toBeUndefined()
  expect(repeats('first\n\nsecond', core({ provider: 'other' }))).toBeUndefined()
  expect(repeats('first\n\nsecond', core({ project: 'pr2' }))).toBeUndefined()
  expect(repeats('first\n\nsecond', plan('pln_1'))).toBeUndefined()
  keepAgain({ ...again, start: plan('pln_1'), rest: [] })
  expect(repeats('first', plan('pln_1'))?.of).toBe('cs_old')
  expect(repeats('first', plan('pln_2'))).toBeUndefined()
  keepAgain({ ...again, at: Date.now() - 2 * 60 * 60_000 })
  expect(repeats('first\n\nsecond', core())).toBeUndefined()
})
