import type { AddressInfo } from 'node:net'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { WebSocketServer } from 'ws'
import type { SpeechNews } from '@shared/speech'
import { serveSpeech, type SpeechPort } from './speech'

// Real ports and a real WebSocket server in place of the speech service.

let service: WebSocketServer
/** What the service got: bytes of sound, and its messages. */
let got: (number | string)[]
let asked: string[]

beforeEach(async () => {
  got = []
  asked = []
  service = new WebSocketServer({ port: 0, host: '127.0.0.1' })
  await new Promise((r) => service.once('listening', r))
  service.on('connection', (socket) =>
    socket.on('message', (data, binary) => {
      if (binary) {
        got.push((data as Buffer).byteLength)
        return socket.send(JSON.stringify({ type: 'Turn', transcript: 'fix it', end_of_turn: false }))
      }
      got.push(data.toString())
      socket.send(JSON.stringify({ type: 'Turn', transcript: 'Fix it.', end_of_turn: true, turn_is_formatted: true, turn_order: 0 }))
      socket.send(JSON.stringify({ type: 'Termination' }))
    }),
  )
})
afterEach(() => {
  for (const socket of service.clients) socket.terminate()
  service.close()
})

/** Node's port with the events of Electron's `MessagePortMain`. */
const electronPort = (port: MessagePort): SpeechPort => ({
  on: (event: 'message' | 'close', fn: (event: { data: unknown }) => void) => port.addEventListener(event, (e) => fn({ data: (e as MessageEvent).data })),
  postMessage: (news) => port.postMessage(news),
  start: () => port.start(),
  close: () => port.close(),
})
const gateway = (answer: () => unknown) => () => ({ post: async (path: string) => (asked.push(path), answer()) }) as never
const address = () => ({ url: `ws://127.0.0.1:${(service.address() as AddressInfo).port}/?token=secret` })

function open(answer: () => unknown = address) {
  const { port1, port2 } = new MessageChannel()
  const news: SpeechNews[] = []
  const ended = new Promise<void>((done) => {
    port1.onmessage = ({ data }) => {
      news.push(data)
      if (data.kind === 'closed') done()
    }
  })
  serveSpeech(electronPort(port2), gateway(answer))
  return { port: port1, news, ended }
}

it('carries sound one way and words the other, and never the address', async () => {
  const { port, news, ended } = open()
  port.postMessage(new ArrayBuffer(3_200))
  port.postMessage('finish')
  await ended
  expect(asked).toEqual(['/v1/chat/voice-token'])
  expect(got).toEqual([3_200, '{"type":"Terminate"}'])
  expect(news).toEqual([{ kind: 'open' }, { kind: 'words', words: 'fix it' }, { kind: 'turn', words: 'Fix it.' }, { kind: 'closed', over: true, heard: true }])
  expect(JSON.stringify(news)).not.toContain('secret')
})

it('says that there is no speech here, and lets go of the service when the window goes', async () => {
  const { news, ended } = open(() => {
    throw Object.assign(new Error('no'), { status: 503 })
  })
  await ended
  expect(news).toEqual([{ kind: 'closed', over: false, heard: false, problem: 'unavailable' }])

  const { port } = open()
  await expect.poll(() => service.clients.size).toBe(1)
  port.close()
  await expect.poll(() => service.clients.size).toBe(0)
})

it('opens three at once at most', async () => {
  const three = [open(), open(), open()]
  const { news, ended } = open()
  await ended
  expect(news).toEqual([{ kind: 'closed', over: false, heard: false, problem: 'failed' }])
  for (const { port } of three) port.close()
  await expect.poll(() => service.clients.size).toBe(0)
  const again = open()
  await expect.poll(() => again.news.length).toBe(1)
  again.port.close()
})
