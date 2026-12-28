import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { SocketEvents, Transport } from '@shared/nexus-kit/protocol/client'
import { type Limited, Limits, PatientClient } from './limits'

// The shared client itself, on a server that is written here.

interface Asked {
  id: number
  call: string
  args: Record<string, unknown>
}
const HELLO = { hello: { protocol: 1, server: { name: 's', version: '1' }, features: [], now: new Date(0).toISOString(), limits: {} } }
let sockets: { events: SocketEvents; open: boolean }[] = []
let calls: (Asked & { at: number })[] = []
/** What the server says to each call: a refusal, or undefined for yes. */
let refuses: (asked: Asked) => object | undefined = () => undefined
let greets: () => object = () => HELLO
const transport: Transport = {
  open(events) {
    const socket = { events, open: true }
    sockets.push(socket)
    const say = (frame: object) => queueMicrotask(() => socket.open && events.text(JSON.stringify(frame)))
    queueMicrotask(() => events.open())
    return {
      send(text) {
        const frame = JSON.parse(text) as Asked & { hello?: object }
        if (frame.hello) {
          const answer = greets()
          say(answer)
          if ('error' in answer) queueMicrotask(() => ((socket.open = false), events.closed(1013)))
          return
        }
        if (frame.call === 'ping') return say({ id: frame.id, ok: {} })
        calls.push({ ...frame, at: Date.now() })
        const error = refuses(frame)
        say(error ? { id: frame.id, error } : { id: frame.id, ok: frame.call.startsWith('watch') ? { sub: frame.id, head: 0 } : { done: frame.id } })
      },
      close: () => void (socket.open = false),
    }
  },
}
const limited = (wait?: number) => ({ type: 'rate_limit_error', code: 'rate_limited', message: 'Too many calls.', ...(wait !== undefined && { nexus: { retryAfterMs: wait } }) })
const full = { type: 'rate_limit_error', code: 'subscription_limit', message: 'Your apps watch as much as one person may.' }
const open: PatientClient[] = []
let limits = new Limits()
let told: Limited[] = []
const start = () => {
  const client = new PatientClient({ client: { name: 't', version: '1' }, screenWork: {} }, limits.on(transport), limits.calls)
  open.push(client)
  return client
}
const names = () => calls.map(({ call }) => call)
const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms)

beforeEach(() => {
  vi.useFakeTimers()
  sockets = []
  calls = []
  refuses = () => undefined
  greets = () => HELLO
  limits = new Limits()
  told = []
  limits.changes(() => told.push(limits.now()))
})
afterEach(() => {
  for (const client of open.splice(0)) client.close()
  vi.useRealTimers()
})

it('waits as long as the server says, then sends the same call again, once', async () => {
  const client = start()
  await pass(10)
  let full = true
  refuses = () => (full ? limited(20_000) : undefined)
  const answer = client.request('sendSessionMessage', { text: 'hello', idempotencyKey: 'k' })
  await pass(19_900)
  expect(calls).toHaveLength(1)
  expect(told).toEqual(['some'])
  full = false
  await pass(4_200)
  await expect(answer).resolves.toEqual({ done: expect.any(Number) as number })
  expect(calls.map(({ args }) => args)).toEqual([{ text: 'hello', idempotencyKey: 'k' }, { text: 'hello', idempotencyKey: 'k' }])
  expect(told).toEqual(['some', undefined])
})

it('keeps the order of what is asked meanwhile, and does not send all of it at once', async () => {
  const client = start()
  await pass(10)
  let left = 0
  refuses = () => (left-- > 0 ? undefined : limited(5_000))
  const answers = ['one', 'stop', 'two', 'three', 'four', 'five'].map((call) => client.request(call, { idempotencyKey: call }))
  await pass(100)
  expect(names()).toHaveLength(6)
  answers.push(client.request('six', {}))
  await pass(100)
  // It is not even tried while the server takes nothing.
  expect(names()).toHaveLength(6)
  left = 2
  await pass(6_000)
  // One, then two more: the second of those is refused, and what follows stays in the line.
  expect(names().slice(6)).toEqual(['one', 'stop', 'two'])
  left = 100
  await pass(12_100)
  expect(names().slice(9)).toEqual(['two', 'three', 'four', 'five', 'six'])
  await Promise.all(answers)
})

it('says no after three minutes, and passes any other refusal on at once', async () => {
  const client = start()
  await pass(10)
  refuses = () => limited(0)
  const never = client.request('listThings').catch((error: { code: string }) => error.code)
  await pass(4 * 60_000)
  await expect(never).resolves.toBe('rate_limited')
  // 1, 2, 4, 8, 16 and then 30 seconds: no loop.
  expect(calls.length).toBeLessThan(12)
  calls = []
  refuses = () => ({ ...limited(), code: 'cloud_trial_limit' })
  await expect(client.request('createSession').catch((error: { code: string }) => error.code)).resolves.toBe('cloud_trial_limit')
  await pass(60_000)
  expect(calls).toHaveLength(1)
})

it('drops what waits when somebody else comes', async () => {
  const client = start()
  await pass(10)
  refuses = () => limited(5_000)
  const answer = client.request('sendSessionMessage', { idempotencyKey: 'k' }).catch((error: { code: string }) => error.code)
  await pass(100)
  client.forget()
  await expect(answer).resolves.toBe('rate_limited')
  await pass(60_000)
  expect(calls).toHaveLength(1)
})

it('a subscription past the limit is asked for again until there is room, and the page hears no end', async () => {
  const client = start()
  await pass(10)
  let room = false
  refuses = ({ call }) => (call === 'watchSession' && !room ? full : undefined)
  const items: string[] = []
  client.watchSession('cs_1', 0, ({ kind }) => items.push(kind))
  await pass(60_000)
  expect(items).toEqual([])
  expect(limits.now()).toBe('some')
  expect(calls.length).toBeLessThan(9)
  room = true
  await pass(31_000)
  expect(items).toEqual(['started'])
  expect(limits.now()).toBeUndefined()
})

it('a page that no longer waits for a refused subscription says nothing after a while', async () => {
  const client = start()
  await pass(10)
  refuses = () => full
  const watch = client.watchMachines(() => {})
  await pass(100)
  expect(limits.now()).toBe('some')
  watch.end()
  await pass(46_000)
  expect(limits.now()).toBeUndefined()
})

it('a connection past the limit of a person is opened again as the server says', async () => {
  greets = () => ({ error: limited(5_000) })
  const client = start()
  await pass(4_900)
  expect(sockets).toHaveLength(1)
  expect(limits.now()).toBe('tab')
  greets = () => HELLO
  await pass(1_200)
  expect(client.status().kind).toBe('up')
  expect(told).toEqual(['tab', undefined])
})
