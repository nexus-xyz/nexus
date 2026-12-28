import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { FINISH_WAIT, isSpeechConnect, type SpeechNews, type SpeechSocket, speechAddress, speechLine } from './speech'

class Socket implements SpeechSocket {
  binaryType = ''
  readyState = 0
  onopen: SpeechSocket['onopen'] = null
  onmessage: SpeechSocket['onmessage'] = null
  onclose: SpeechSocket['onclose'] = null
  onerror: SpeechSocket['onerror'] = null
  sent: (string | ArrayBuffer)[] = []
  closed = false
  send = (data: string | ArrayBuffer) => void this.sent.push(data)
  close = () => void (this.closed = true)
  says = (message: object) => this.onmessage?.({ data: JSON.stringify(message) })
  turn = (transcript: string, done = false, turn_order = 0) => this.says({ type: 'Turn', transcript, end_of_turn: done, turn_is_formatted: done, turn_order })
}

const SECRET = 'wss://speech.example/v3?token=SECRET'
async function connect(address: () => Promise<string> = async () => SECRET) {
  const socket = new Socket()
  const news: SpeechNews[] = []
  const line = speechLine(address, () => socket, (one) => news.push(one))
  await Promise.resolve()
  await Promise.resolve()
  return { socket, news, line, open: () => socket.onopen?.(undefined as never) }
}
beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())

test('the words come live, and a finished turn comes once', async () => {
  const { socket, news, open } = await connect()
  open()
  socket.says({ type: 'Begin' })
  socket.turn('find a gi')
  socket.turn(' Find a gift. ', true)
  socket.turn('Find a gift.', true)
  socket.onmessage?.({ data: 'not json' })
  expect(news).toEqual([{ kind: 'open' }, { kind: 'words', words: 'find a gi' }, { kind: 'turn', words: 'Find a gift.' }])
})

test('sound from before the connection goes first, and what is no sound never goes', async () => {
  const { socket, line, open } = await connect()
  const [first, second] = [new ArrayBuffer(2), new ArrayBuffer(4)]
  line.send(first)
  open()
  line.send(second)
  line.send(new ArrayBuffer(1_000_000))
  line.send('Terminate' as never)
  expect(socket.sent).toEqual([first, second])
})

test('finish waits for the last words, and then for no longer than it may', async () => {
  const { socket, news, line, open } = await connect()
  open()
  line.finish()
  expect(socket.sent).toEqual(['{"type":"Terminate"}'])
  socket.turn('Last words.', true)
  expect(news.at(-1)).toEqual({ kind: 'turn', words: 'Last words.' })
  vi.advanceTimersByTime(FINISH_WAIT)
  expect(news.at(-1)).toEqual({ kind: 'closed', over: true, heard: true })
  expect(socket.closed).toBe(true)
})

test('a connection that breaks failed, and one that the service ends is over', async () => {
  const broken = await connect()
  broken.open()
  broken.socket.onclose?.(undefined as never)
  expect(broken.news.at(-1)).toEqual({ kind: 'closed', over: false, heard: false, problem: 'failed' })
  const over = await connect()
  over.open()
  over.socket.says({ type: 'Termination' })
  expect(over.news.at(-1)).toEqual({ kind: 'closed', over: true, heard: false })
})

test('after close nothing more is said', async () => {
  const { socket, news, line, open } = await connect()
  open()
  line.close()
  expect(socket.onmessage).toBeNull()
  vi.advanceTimersByTime(10_000)
  expect(news).toEqual([{ kind: 'open' }])
})

test('no speech service is not the same as no connection, and neither says the address', async () => {
  for (const [status, problem] of [[503, 'unavailable'], [403, 'unavailable'], [429, 'failed'], [0, 'failed']] as const) {
    const { news } = await connect(() => Promise.reject(Object.assign(new Error(SECRET), { status })))
    expect(news).toEqual([{ kind: 'closed', over: false, heard: false, problem }])
  }
})

test('sound goes over a protected connection only', () => {
  expect(speechAddress({ url: SECRET })).toBe(SECRET)
  expect(speechAddress({ url: 'ws://127.0.0.1:4000/speech' })).toBe('ws://127.0.0.1:4000/speech')
  for (const url of ['ws://speech.example/', 'https://speech.example/', 'ws://127.0.0.1.example.com/', '', undefined]) expect(() => speechAddress({ url })).toThrow()
  expect(isSpeechConnect({ kind: 'nexus:core-connect' })).toBe(false)
})
