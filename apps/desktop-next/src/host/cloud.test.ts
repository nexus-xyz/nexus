import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { expect, it, vi } from 'vitest'
import { WebSocketServer } from 'ws'
import type { CloudOff } from '@shared/contract'
import { Client, type Status, type Transport } from '@shared/nexus-kit/protocol/client'
import { servedTransport } from '@shared/served'
import { Cloud, cloudCore, HOLD_MS } from './cloud'
import { bridge, type CoreServer, heldTransport } from './core'
import { wsTransport } from './local'

/** A Gateway that answers each dial of /v1/core with 503 and `code`, until it is `on`. It counts the dials. */
async function gateway(code = () => 'core_socket_off') {
  const seen = { dials: 0, on: false }
  const sockets = new WebSocketServer({ noServer: true })
  const server = createServer().on('upgrade', (request, socket, head) => {
    seen.dials++
    if (seen.on) return sockets.handleUpgrade(request, socket, head, (page) =>
        page.on('message', (data) => {
          const { hello, id } = JSON.parse(String(data as Buffer)) as { hello?: object; id?: number }
          page.send(JSON.stringify(hello ? { hello: { protocol: 2, server: { kind: 'gateway', version: '1', connection: 'c' }, features: ['sessions'] } } : { id, ok: { sub: 1, now: '2026-12-25T00:00:00Z' } }))
        }),
      )
    const body = JSON.stringify({ error: { code: code() } })
    socket.end(`HTTP/1.1 503 Service Unavailable\r\nContent-Length: ${body.length}\r\nConnection: close\r\n\r\n${body}`)
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  const base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
  return { seen, base, close: () => server.close() }
}

/** What a window hears from one connection over the bridge, up to its end. */
async function connectOnce(core: CoreServer): Promise<unknown[]> {
  const heard: unknown[] = []
  const { port1, port2 } = new MessageChannel()
  const ended = new Promise<void>((done) => {
    port1.onmessage = ({ data }) => {
      heard.push(data)
      if (typeof data === 'object' && data !== null && 'closed' in data) done()
    }
  })
  bridge(
    {
      on: (event: 'message' | 'close', fn: (event: { data: unknown }) => void) => port2.addEventListener(event, (e) => fn({ data: (e as MessageEvent).data })),
      postMessage: (message) => port2.postMessage(message),
      start: () => port2.start(),
      close: () => port2.close(),
    },
    core,
  )
  port1.postMessage(JSON.stringify({ hello: { protocol: 2, client: { name: 'page', version: '1' }, features: [] } }))
  await ended
  port1.close()
  return heard
}

it('knows a Gateway that has the core protocol switched off from one that is down', async () => {
  let code = 'core_socket_off'
  const { base, close } = await gateway(() => code)
  const said: CloudOff[] = []
  const core = cloudCore({ gateway: { base, token: 't' } } as never, 'test/1', Promise.resolve(), (off) => said.push(off))
  const end = async () => {
    const socket = await core.open()
    socket.on('error', () => {})
    await new Promise((done) => socket.on('close', done))
  }
  await end()
  expect(said).toEqual(['server'])
  code = 'draining'
  await end()
  expect(said).toEqual(['server'])
  close()
})

it('reads over REST while the organization is refused, looks again after an hour, and then lets go of it', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  let answer: object = { error: { type: 'permission_error', code: 'core_socket_off', message: 'No.' } }
  const server = new WebSocketServer({ port: 0, host: '127.0.0.1' })
  server.on('connection', (socket) => socket.once('message', () => socket.send(JSON.stringify(answer))))
  await new Promise((done) => server.once('listening', done))
  const base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
  const heard: CloudOff[] = []
  const say = async () => {
    const socket = await cloud.core.open()
    socket.once('open', () => socket.send('{}'))
    await new Promise((done) => socket.once('message', done))
    socket.terminate()
  }
  const look = vi.fn()
  const cloud = new Cloud({ gateway: { base, token: 't' }, account: { org: 'org_a', orgName: 'A' } } as never, 'test/1', Promise.resolve(), { changed: (off) => heard.push(off), look })
  expect(await cloud.reads()).toBeUndefined()
  cloud.turnTo('ana@a')
  await say()
  expect(heard).toEqual(['org'])
  const reads = await cloud.reads()
  expect(await cloud.reads()).toBe(reads)
  vi.advanceTimersByTime(3_600_000)
  expect(look).toHaveBeenCalledTimes(1)
  // Another organization is not refused until its own answer says so.
  cloud.turnTo('ana@b')
  expect(cloud.off).toBe(false)
  expect(await cloud.reads()).not.toBe(reads)
  await say()
  answer = { hello: { protocol: 2 } }
  await say()
  expect(heard).toEqual(['org', false, 'org', false])
  vi.useRealTimers()
  server.close()
})

const QUIET = { changed: () => {}, look: () => {} }

it('dials a Gateway that has the core protocol off again only after the hold, or in a new session', async () => {
  const { seen, base, close } = await gateway()
  let time = 0
  const auth = { gateway: { base, token: 't' } } as never
  const start = () => new Cloud(auth, 'test/1', Promise.resolve(), QUIET, () => time).core
  const core = start()

  expect(await connectOnce(core)).toEqual([{ closed: null }])
  expect(seen.dials).toBe(1)

  // Within the hold the answer comes from here, and says how long is left.
  time = HOLD_MS - 1
  const [refusal, closed] = await connectOnce(core)
  expect(JSON.parse(refusal as string)).toMatchObject({ error: { type: 'server_error', code: 'core_socket_off', nexus: { retryAfterMs: 1 } } })
  expect(closed).toEqual({ closed: 1013 })
  expect(seen.dials).toBe(1)

  time = HOLD_MS
  await connectOnce(core)
  expect(seen.dials).toBe(2)

  // A new start of the app asks once.
  await connectOnce(start())
  expect(seen.dials).toBe(3)
  close()
})

it("a client waits out the hold instead of trying again within seconds", async () => {
  const { seen, base, close } = await gateway()
  const { core } = new Cloud({ gateway: { base, token: 't' } } as never, 'test/1', Promise.resolve(), QUIET)
  await connectOnce(core)
  const dialed = seen.dials
  const unused: Transport = {
    open() {
      throw new Error('dialed during the hold')
    },
  }
  const client = new Client({ client: { name: 'test', version: '1' } }, heldTransport(core, unused))
  const waiting = await new Promise<Status>((done) => client.statusChanges((status) => status.kind === 'waiting' && done(status)))
  client.close()
  expect(waiting.kind === 'waiting' && waiting.retryInMs).toBeGreaterThanOrEqual(600_000)
  expect(seen.dials).toBe(dialed)
  close()
})

it('an hour of three windows and the news watch is one dial, while the sessions are read over REST', async () => {
  const { seen, base, close } = await gateway()
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date', 'performance'] })
  const counted = vi.fn(async () => ({ sessions: [], nextCursor: null }))
  const windows: Client[] = []
  const cloud = new Cloud({ gateway: { base, token: 't', get: counted }, account: { org: 'org_a', orgName: 'A' } } as never, 'test/1', Promise.resolve(), { changed: () => windows.forEach((window) => window.reconnect()), look: () => {} })
  cloud.turnTo('ana@a')
  const dialing = wsTransport(async () => cloud.core.open())
  const client = (transport: Transport) => new Client({ client: { name: 'test', version: '1' }, tokens: async () => 't' }, transport)
  // As `open` in ./index.ts: the reads stand in once Gateway said that the protocol is off.
  const page: Transport = { open: (events) => (cloud.off ? servedTransport(cloud.reads) : heldTransport(cloud.core, dialing)).open(events) }
  const news = client(heldTransport(cloud.core, dialing))
  news.watchSessions({}, () => {})
  for (let n = 0; n < 3; n++) {
    const window = client(page)
    window.watchSessions({}, () => {})
    windows.push(window)
  }
  // The dial goes over a real socket, which takes real time.
  const real = async () => {
    for (let n = 0; n < 20; n++) await new Promise((done) => setImmediate(done))
  }
  for (let n = 0; n < 200 && !cloud.off; n++) await real()
  expect(cloud.off).toBe('server')
  const pass = async (minutes: number) => {
    for (let n = 0; n < minutes * 6; n++) {
      cloud.looked()
      await vi.advanceTimersByTimeAsync(10_000)
      await real()
    }
  }
  await pass(59)
  expect(seen.dials).toBe(1)
  expect(windows.map((window) => window.status().kind)).toEqual(['up', 'up', 'up'])
  expect(counted).toHaveBeenCalled()
  // Then the news watch asks once more, for all of them.
  await pass(12)
  expect(seen.dials).toBe(2)
  // Gateway switches it on: at the end of this hour everybody is let in, without a restart.
  seen.on = true
  await pass(40)
  expect([seen.dials, cloud.off]).toEqual([2, 'server'])
  await pass(32)
  expect(cloud.off).toBe(false)
  // The news watch, and then each window its own.
  expect(seen.dials).toBe(6)
  for (const one of [news, ...windows]) one.close()
  cloud.turnTo(null)
  vi.useRealTimers()
  close()
})
