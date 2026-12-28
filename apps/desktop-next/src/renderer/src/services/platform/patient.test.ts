import { afterEach, expect, it, vi } from 'vitest'
import { Client, type SocketEvents } from '@shared/nexus-kit/protocol/client'
import { patient } from './patient'

afterEach(() => void vi.useRealTimers())

async function closesWith(first: (events: SocketEvents) => void, counts = true) {
  vi.useFakeTimers()
  const lines: SocketEvents[] = []
  const client = new Client({ client: { name: 'test', version: '1' }, tokens: async () => 'token' }, patient({ open: (events) => (lines.push(events), { send() {}, close() {} }) }, { counts: async () => counts }))
  client.reconnect()
  await vi.advanceTimersByTimeAsync(0)
  lines[0]!.open()
  await vi.advanceTimersByTimeAsync(0)
  first(lines[0]!)
  await vi.advanceTimersByTimeAsync(60_000)
  return lines.length
}

it('connects again when the server gave up on a page that was too slow to say hello', async () => {
  expect(await closesWith((line) => line.closed(1008))).toBeGreaterThan(1)
})

it('does not when the sign-in is what ended', async () => {
  expect(await closesWith((line) => line.closed(1008), false)).toBe(1)
})

it('takes a refusal as one', async () => {
  const refused = JSON.stringify({ error: { type: 'invalid_request_error', code: 'unsupported_version', message: 'no' } })
  expect(await closesWith((line) => (line.text(refused), line.closed(1008)))).toBe(1)
})

const HELLO = JSON.stringify({ hello: { protocol: 2, now: new Date(0).toISOString(), server: { kind: 'gateway' }, limits: {} } })

/** A server that took the token back: it refuses the calls of the first `bad` connections. */
async function takesBack(bad: number, how: 'answer' | 'close') {
  vi.useFakeTimers()
  const asked: boolean[] = []
  let lines = 0
  const client = new Client(
    { client: { name: 'test', version: '1' }, tokens: async (fresh) => (asked.push(fresh), 'token') },
    patient(
      {
        open(events) {
          const line = ++lines
          setTimeout(() => events.open())
          return {
            send(text) {
              const { hello, id } = JSON.parse(text) as { hello?: object; id?: number }
              if (hello) return void setTimeout(() => events.text(HELLO))
              if (line > bad) return void setTimeout(() => events.text(JSON.stringify({ id, ok: { line } })))
              setTimeout(() => (how === 'close' ? events.closed(1008) : events.text(JSON.stringify({ id, error: { type: 'authentication_error', code: 'invalid_token', message: 'no' } }))))
            },
            close() {},
          }
        },
      },
      { counts: async () => true },
    ),
  )
  const said = client.request('sendSessionMessage', { idempotencyKey: 'one' }).then((ok) => ok.line, (error: Error) => error.message)
  await vi.advanceTimersByTimeAsync(10_000)
  client.close()
  return { said: await said, fresh: asked }
}

it.each(['answer', 'close'] as const)('a token taken back while the line is open is replaced, and what was sent goes again (%s)', async (how) => {
  expect(await takesBack(1, how)).toEqual({ said: 2, fresh: [false, true] })
})

it('does so once: a server that refuses the new one too is believed', async () => {
  expect((await takesBack(9, 'answer')).said).toBe('no')
})
