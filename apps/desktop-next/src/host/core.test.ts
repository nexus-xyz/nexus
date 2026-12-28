import type { AddressInfo } from 'node:net'
import { afterEach, beforeEach, expect, test } from 'vitest'
import WebSocket, { WebSocketServer } from 'ws'
import { Client, messagePortTransport, type Status } from '@shared/nexus-kit/protocol/client'
import { bridge, type CorePort, type CoreServer, REFUSED, TOKEN_EXPIRED } from './core'

// The shared client on real ports, the bridge, and a real WebSocket server in place of Gateway or the service.

const HELLO = {
  protocol: 2,
  server: { kind: 'gateway', version: '1', connection: 'co_1' },
  features: [],
  limits: { reconnectBaseMs: 1, reconnectMaxMs: 5 },
  now: '2026-12-23T00:00:00Z',
}

let server: WebSocketServer
/** Every frame each connection got. */
let got: string[][]
let origins: (string | undefined)[]
let token: string | null
let client: Client | undefined
let ends: Set<(code: number | null) => void>
let sockets: WebSocket[]
/** The server says nothing, on the first so many connections. */
let mute: number

beforeEach(async () => {
  got = []
  origins = []
  sockets = []
  mute = 0
  ends = new Set()
  token = 'first'
  server = new WebSocketServer({ port: 0, host: '127.0.0.1' })
  await new Promise((r) => server.once('listening', r))
  server.on('connection', (socket, request) => {
    const frames: string[] = []
    got.push(frames)
    sockets.push(socket)
    origins.push(request.headers.origin)
    socket.on('message', (data) => {
      frames.push(data.toString())
      const frame = JSON.parse(data.toString())
      if (got.length <= mute) return
      if (frame.hello) socket.send(JSON.stringify({ hello: HELLO }))
      else if (frame.call === 'ping') socket.send(JSON.stringify({ id: frame.id, ok: {} }))
      else if (frame.call === 'listSessions') socket.send(JSON.stringify({ id: frame.id, ok: { rows: [], next: null } }))
    })
  })
})

afterEach(() => {
  client?.close()
  for (const socket of server.clients) socket.terminate()
  server.close()
})

/** Node's port with the events of Electron's `MessagePortMain`. */
function electronPort(port: MessagePort): CorePort {
  return {
    on: (event: 'message' | 'close', fn: (event: { data: unknown }) => void) =>
      port.addEventListener(event, (e) => fn({ data: (e as MessageEvent).data })),
    postMessage: (message) => port.postMessage(message),
    start: () => port.start(),
    close: () => port.close(),
  }
}

function open(over: Partial<CoreServer> = {}): Client {
  const to: CoreServer = {
    name: 'test',
    token: () => token,
    open: () => new WebSocket(`ws://127.0.0.1:${(server.address() as AddressInfo).port}/`),
    ...over,
  }
  client = new Client(
    { client: { name: 'test', version: '1' } },
    messagePortTransport(() => {
      const { port1, port2 } = new MessageChannel()
      const end = bridge(electronPort(port2), to, () => ends.delete(end))
      ends.add(end)
      return port1
    }),
  )
  return client
}

const becomes = (of: Client, kind: Status['kind']) =>
  new Promise<Status>((resolve) => {
    of.statusChanges((status) => {
      if (status.kind === kind) resolve(status)
    })
  })

test('adds the token to the hello and moves the other frames unchanged', async () => {
  const page = await open().call('listSessions', {})
  expect(page).toEqual({ rows: [], next: null })
  const [hello, call] = got[0]!
  expect(JSON.parse(hello!)).toEqual({ hello: { protocol: 2, token: 'first', client: { name: 'test', version: '1' }, features: [] } })
  expect(JSON.parse(call!)).toMatchObject({ call: 'listSessions', args: {} })
  // The service refuses an Origin.
  expect(origins).toEqual([undefined])
})

test('the page never hears the token', async () => {
  const heard: unknown[] = []
  const { port1, port2 } = new MessageChannel()
  port1.onmessage = ({ data }) => heard.push(data)
  bridge(electronPort(port2), { name: 'test', token: () => 'secret', open: () => new WebSocket(`ws://127.0.0.1:${(server.address() as AddressInfo).port}/`) })
  port1.postMessage(JSON.stringify({ hello: { protocol: 2, token: 'mine', client: { name: 'page', version: '1' }, features: [] } }))
  await expect.poll(() => heard.length).toBe(1)
  expect(JSON.stringify(heard)).not.toContain('secret')
  expect(JSON.parse(got[0]![0]!).hello.token).toBe('secret')
  port1.close()
})

test('a first frame that is not a hello never reaches the server', async () => {
  const { port1, port2 } = new MessageChannel()
  const closed = new Promise((resolve) => (port1.onmessage = ({ data }) => resolve(data)))
  bridge(electronPort(port2), { name: 'test', token: () => 'secret', open: () => new WebSocket(`ws://127.0.0.1:${(server.address() as AddressInfo).port}/`) })
  port1.postMessage('{"id":1,"call":"listSessions","args":{}}')
  expect(await closed).toEqual({ closed: REFUSED })
  expect(got.flat()).toEqual([])
})

test('connects again with the new token when the sign-in changes', async () => {
  const mine = open()
  await becomes(mine, 'up')
  token = 'second'
  for (const end of [...ends]) end(TOKEN_EXPIRED)
  await expect.poll(() => got.length).toBe(2)
  await becomes(mine, 'up')
  expect(JSON.parse(got[1]![0]!).hello.token).toBe('second')
})

test('stops while the person is signed out, and starts after a sign-in', async () => {
  token = null
  const mine = open()
  expect(await becomes(mine, 'stopped')).toMatchObject({ code: REFUSED })
  expect(got).toEqual([])
  token = 'first'
  mine.reconnect()
  await becomes(mine, 'up')
})

test('a server that gave up on a late hello is connected to again', async () => {
  mute = 1
  const mine = open()
  await expect.poll(() => sockets.length).toBe(1)
  sockets[0]!.close(1008)
  await becomes(mine, 'up')
})

test("gives the client the server's close code, and tries again when a server is not there", async () => {
  const mine = open()
  await becomes(mine, 'up')
  sockets[0]!.close(1008)
  expect(await becomes(mine, 'stopped')).toMatchObject({ code: 1008 })
  mine.close()

  let tries = 0
  const other = open({
    open: () => {
      if (++tries < 3) throw new Error('not there')
      return new WebSocket(`ws://127.0.0.1:${(server.address() as AddressInfo).port}/`)
    },
  })
  await becomes(other, 'up')
  expect(tries).toBe(3)
})

test('closes the socket when the client closes', async () => {
  const mine = open()
  await becomes(mine, 'up')
  const code = new Promise((resolve) => sockets[0]!.on('close', resolve))
  mine.close()
  expect(await code).toBe(1000)
  await expect.poll(() => ends.size).toBe(0)
})
