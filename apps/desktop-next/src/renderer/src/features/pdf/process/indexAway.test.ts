import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { PdfHead } from '@/models/workbench/files'

const request = vi.fn(async (_asked: unknown): Promise<unknown> => new Uint8Array(4))
vi.mock('./access', () => ({ access: () => request }))
vi.mock('@/services/platform', () => ({ call: vi.fn(), platform: () => ({ os: 'mac' }) }))
import { indexAway } from './indexAway'
import { readerOpened } from './readers'

const source: PdfHead = { bytes: new Uint8Array(4), sha256: 'abc', width: 4, size: 8, cut: false, block: vi.fn() }

class FrameFake {
  sandbox = new Set()
  style = {}
  hidden = false
  contentWindow?: { postMessage: unknown }
  onload?: () => void
  setAttribute() {}
  remove() { shown = shown.filter(one => one !== this) }
}
let shown: FrameFake[] = []
const frame = () => shown.at(-1)
const turn = () => new Promise(done => setTimeout(done, 20))
let sent: { message: unknown; port: MessagePort }[]

/** The frame's side of the channel. */
async function loaded() {
  await turn()
  const post = vi.fn((message: unknown, _origin: string, [port]: MessagePort[]) => void sent.push({ message, port: port! }))
  frame()!.contentWindow = { postMessage: post }
  frame()!.onload!()
  return sent.at(-1)!
}
beforeEach(() => {
  sent = []
  shown = []
  vi.stubGlobal('document', { createElement: () => new FrameFake(), body: { append: (one: FrameFake) => shown.push(one) } })
})
afterEach(() => { vi.unstubAllGlobals(); request.mockClear() })

it('indexes in a frame that is not shown, and takes it away', async () => {
  const done = indexAway(source, new AbortController().signal)
  const { message, port } = await loaded()
  expect(frame()!.hidden).toBe(true)
  expect(message).toMatchObject({ kind: 'index', source: { size: 8, sha256: 'abc' } })
  port.postMessage({ kind: 'indexed' })
  expect(await done).toBe(true)
  expect(frame()).toBeUndefined()
})

it('hands out blocks and the cache, and nothing that a person wrote', async () => {
  const done = indexAway(source, new AbortController().signal)
  const { port } = await loaded()
  port.postMessage({ kind: 'block', id: 1, offset: 4 })
  port.postMessage({ kind: 'call', id: 2, method: 'app.pdf.notes', params: { key: 'a'.repeat(64) } })
  port.postMessage({ kind: 'call', id: 3, method: 'app.pdf.reading', params: {} })
  await turn()
  expect(request.mock.calls.map(([asked]) => asked)).toEqual([{ kind: 'block', id: 1, offset: 4 }])
  port.postMessage({ kind: 'failed' })
  expect(await done).toBe(true)
})

it('gives way to a reader, and waits for it to go', async () => {
  const done = indexAway(source, new AbortController().signal)
  await loaded()
  const closed = readerOpened()
  expect(await done).toBe(false)
  expect(frame()).toBeUndefined()

  const again = indexAway(source, new AbortController().signal)
  await turn()
  expect(frame()).toBeUndefined()
  closed()
  const { port } = await loaded()
  port.postMessage({ kind: 'indexed' })
  expect(await again).toBe(true)
})

it('ends with its session', async () => {
  const session = new AbortController()
  const done = indexAway(source, session.signal)
  await loaded()
  session.abort()
  expect(await done).toBe(false)
  expect(frame()).toBeUndefined()
})
