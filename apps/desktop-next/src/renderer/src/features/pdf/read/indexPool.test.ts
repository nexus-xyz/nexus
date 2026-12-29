// @vitest-environment node
import { createCanvas } from '@napi-rs/canvas'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeIndexWorker } from './fakeIndexWorker'
import { pageText } from './glyphs'
import { IndexPool } from './indexPool'
import { indexPage } from './pageIndex'

const { pdfOf } = await vi.importActual<{ pdfOf(n: number, words: Record<number, string>): string }>('../../../../../../dev/fake/pdf')
const bytes = Uint8Array.from(atob(pdfOf(3, { 1: 'Wide iii', 2: 'Two words', 3: 'End' })), (c) => c.charCodeAt(0))
const tasks: ReturnType<typeof getDocument>[] = []
function open(data: Uint8Array) {
  const task = getDocument({ data, verbosity: 0 })
  tasks.push(task)
  return task.promise
}
const ruler = createCanvas(1, 1).getContext('2d')
function measure(letter: string, family: string) {
  ruler.font = `30px ${family}`
  return ruler.measureText(letter).width
}

afterEach(async () => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  await Promise.all(tasks.splice(0).map((task) => task.destroy()))
})

it('delivers each page once, nearest first, and opens the file once per worker', async () => {
  const start = vi.fn(open)
  const { pages } = fakeIndexWorker(start)
  const pool = new IndexPool(bytes, 3, 1)
  expect(start).not.toHaveBeenCalled()
  const delivered: number[] = []
  await pool.all(2, (n) => delivered.push(n))
  expect(pages).toEqual([2, 3, 1])
  expect(delivered).toEqual(pages)
  expect(start).toHaveBeenCalledOnce()
  pool.close()
})

it('keeps distance order when the first worker finishes last', async () => {
  const first = Promise.withResolvers<void>()
  let count = 0
  const { pages } = fakeIndexWorker(async (data) => {
    if (++count === 1) await first.promise
    return open(data)
  })
  const pool = new IndexPool(bytes, 3, 2)
  const delivered: number[] = []
  const all = pool.all(2, (n) => delivered.push(n))
  await vi.waitFor(() => expect(pages).toEqual([2, 3, 1]))
  expect(delivered).toEqual([])
  first.resolve()
  await all
  expect(delivered).toEqual([2, 3, 1])
  expect(count).toBe(2)
  pool.close()
})

it('serves a visible page before the next background page', async () => {
  const { pages } = fakeIndexWorker(open)
  const pool = new IndexPool(bytes, 3, 1)
  const order: string[] = []
  const all = pool.all(1, (n) => order.push(String(n)))
  await pool.page(3).then(() => order.push('visible'))
  await all
  expect(pages).toEqual([1, 3, 2, 3])
  expect(order).toEqual(['1', 'visible', '2', '3'])
  pool.close()
})

it('rejects running and queued reads on close', async () => {
  const { terminate } = fakeIndexWorker(() => new Promise(() => {}))
  const pool = new IndexPool(bytes, 3, 1)
  const pending = [pool.all(1, vi.fn()), pool.page(2)]
  pool.close()
  await Promise.all(pending.map((read) => expect(read).rejects.toThrow('Index closed')))
  await expect(pool.page(1)).rejects.toThrow('Index closed')
  expect(terminate).toHaveBeenCalledOnce()
})

it('matches page glyphs and indexes for a generated three-page PDF', async () => {
  fakeIndexWorker(open, measure)
  const pool = new IndexPool(bytes, 3, 2)
  const pdf = await open(bytes.slice())
  for (const n of [1, 2, 3]) {
    const page = await pdf.getPage(n)
    const content = await page.getTextContent({ includeMarkedContent: true, disableNormalization: true })
    const text = pageText(content, page.getViewport({ scale: 1 }), measure)
    expect(text.glyphs.length).toBeGreaterThan(0)
    expect(await pool.page(n)).toEqual({ text, index: indexPage(text.glyphs) })
  }
  pool.close()
})

it('measures returned content on the page for visible and background reads', async () => {
  const workerMeasure = vi.fn(measure)
  const pageMeasure = vi.fn(measure)
  fakeIndexWorker(open, workerMeasure)
  const pool = new IndexPool(bytes, 3, 2, pageMeasure)
  const visible = await pool.page(1)
  expect(pageMeasure).toHaveBeenCalled()
  pageMeasure.mockClear()
  const folded: string[] = []
  await pool.all(1, (_, index) => folded.push(index.folded))
  expect(folded[0]).toBe(visible.index.folded)
  expect(pageMeasure).toHaveBeenCalled()
  expect(workerMeasure).not.toHaveBeenCalled()
  pool.close()
})

it('releases idle workers and reopens the file on demand', async () => {
  const { terminate } = fakeIndexWorker(open)
  const pool = new IndexPool(bytes, 3, 1)
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  await pool.page(1)
  vi.advanceTimersByTime(10_000)
  expect(terminate).toHaveBeenCalledOnce()
  expect((await pool.page(2)).index.folded).toContain('two words')
  pool.close()
})

it('hands the password of a locked file to each worker', async () => {
  const start = vi.fn((data: Uint8Array, _password?: string) => open(data))
  fakeIndexWorker(start)
  const pool = new IndexPool(bytes, 3, 1, undefined, 'user')
  await pool.page(1)
  expect(start.mock.calls[0]![1]).toBe('user')
  pool.close()
})

it('goes on after a page ends its worker', async () => {
  const made: Worker[] = []
  fakeIndexWorker((data) => (made.length > 1 ? open(data) : new Promise(() => {})))
  const Fake = Worker
  vi.stubGlobal('Worker', class extends Fake { constructor(url: URL) { super(url); made.push(this) } })
  const pool = new IndexPool(bytes, 3, 1)
  const lost = pool.page(1)
  made[0]!.onerror!(new Event('error') as ErrorEvent)
  await expect(lost).rejects.toThrow('PDF index worker failed')
  expect((await pool.page(2)).index.folded).toContain('two words')
  pool.close()
})

it('answers worker ranges without sending the whole file on open', async () => {
  const { bytesSource } = await import('../source')
  const source = bytesSource(bytes)
  const sent: unknown[] = []
  vi.stubGlobal('Worker', class {
    onmessage!: (event: { data: unknown }) => void
    terminate() {}
    postMessage(message: { type: string; bytes?: Uint8Array }) {
      sent.push(message)
      if (message.type === 'page') this.onmessage({ data: { type: 'range', id: 7, begin: 2, end: 10 } })
      if (message.type === 'range') this.onmessage({ data: { n: 1, index: indexPage([]) } })
    }
  })
  const pool = new IndexPool(source, 3, 1)
  await pool.page(1)
  expect(sent[0]).toMatchObject({ type: 'open', size: bytes.length, bytes: new Uint8Array() })
  expect(sent[2]).toEqual({ type: 'range', id: 7, bytes: bytes.slice(2, 10) })
  pool.close()
  source.close()
})
