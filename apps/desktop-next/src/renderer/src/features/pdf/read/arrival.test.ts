// @vitest-environment node
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { afterEach, expect, it, vi } from 'vitest'
import { createStore } from 'zustand'
import { Book, NO_BOOK } from '../book'
import { cachedMarks } from '../cache'
import { ArrivalQueue, watchArrival } from './arrival'
import { hasIndex, indexPdf } from './arrivalIndex'
import { fakeIndexWorker } from './fakeIndexWorker'
import { keyOf } from './key'

vi.mock('@/models/change', () => ({}))
vi.mock('@/models/kept', () => ({}))
vi.mock('@/models/workbench/files', () => ({ isPdfPath: (path: string) => /\.pdf$/i.test(path) }))
vi.mock('@/models/workbench/server', () => ({}))
vi.mock('pdfjs-dist', async () => ({ OPS: (await import('pdfjs-dist/legacy/build/pdf.mjs')).OPS }))
vi.mock('pdfjs-dist/web/pdf_viewer.mjs', () => ({}))
vi.mock('../file', () => ({
  measure: () => 1,
  openPdf(bytes: Uint8Array) {
    const task = getDocument({ data: bytes.slice(), verbosity: 0 })
    return { pdf: task.promise, close: () => void task.destroy() }
  },
}))
const disk = new Map<string, Uint8Array>()
vi.mock('@/services/platform', () => ({
  call: async (method: string, { key, part, version, bytes }: { key: string; part: string; version: number; bytes: Uint8Array }) => {
    const id = [key, part, version].join('/')
    if (method === 'app.pdf.cacheGet') return disk.get(id)
    disk.set(id, bytes)
  },
}))

afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
  disk.clear()
})

const a = { path: 'a.PDF', size: 5 }
const b = { path: 'b.pdf', size: 6 }
const advance = (ms = 2000) => vi.advanceTimersByTimeAsync(ms)
function setup(overrides: Partial<ConstructorParameters<typeof ArrivalQueue>[0]> = {}) {
  vi.useFakeTimers()
  const paths: string[] = []
  const queue = new ArrivalQueue({
    budget: { maxFile: 10, perHour: 20, charges: [] },
    idle: async () => {},
    has: async () => false,
    index: async (path) => { paths.push(path) },
    ...overrides,
  })
  return { queue, paths }
}

it('indexes only PDFs within the file limit', async () => {
  const { queue, paths } = setup()
  queue.offer([a, { path: 'a.pdf.txt', size: 1 }, { path: 'large.pdf', size: 11 }])
  await advance()
  expect(paths).toEqual([a.path])
})

it('takes newly arrived PDFs before older pending files', async () => {
  const { queue, paths } = setup()
  queue.pause()
  queue.offer([a])
  await advance(500)
  queue.offer([a, b])
  await advance()
  queue.resume()
  await advance(0)
  expect(paths).toEqual([b.path, a.path])
})

it('skips the full read when the probe finds a cached hash', async () => {
  const { queue, paths } = setup({ probe: async () => ({ size: 5, sha256: 'known' }), has: async (sha) => sha === 'known' })
  queue.offer([{ path: a.path }, b])
  await advance()
  expect(paths).toEqual([b.path])
})

it('pauses before the next file and continues on resume', async () => {
  const seen: string[] = []
  const { queue } = setup({ index: async (path) => { seen.push(path); queue.pause() } })
  queue.offer([a, b])
  await advance()
  expect(seen).toEqual([a.path])
  queue.resume()
  await advance(0)
  expect(seen).toEqual([a.path, b.path])
})

it('waits for the viewer scroll container and the hidden window to become idle', async () => {
  const { queue, paths } = setup()
  class Host extends EventTarget {
    visibilityState = 'visible'
    closest() { return null }
    querySelector(selector: string) { return selector.endsWith('.pdfViewer') ? this : null }
  }
  const host = new Host()
  vi.stubGlobal('document', host)
  vi.stubGlobal('Element', Host)
  const end = watchArrival(queue)
  queue.offer([a])
  await advance(1500)
  host.dispatchEvent(new Event('scroll'))
  await advance(1000)
  expect(paths).toEqual([])
  host.visibilityState = 'hidden'
  host.dispatchEvent(new Event('visibilitychange'))
  await advance()
  expect(paths).toEqual([])
  host.visibilityState = 'visible'
  host.dispatchEvent(new Event('visibilitychange'))
  await advance(0)
  expect(paths).toEqual([a.path])
  end()
})

it('resumes when the oldest bytes leave the hourly budget', async () => {
  const { queue, paths } = setup({ budget: { maxFile: 10, perHour: 10, charges: [] } })
  queue.offer([a, b])
  await advance()
  await advance(3_599_999)
  expect(paths).toEqual([a.path])
  await advance(1)
  expect(paths).toEqual([a.path, b.path])
})

it('waits for two quiet seconds after a change and drops removed paths', async () => {
  const { queue, paths } = setup()
  queue.offer([a, b])
  await advance(1500)
  queue.offer([{ ...a, size: 7 }])
  await advance(1999)
  expect(paths).toEqual([])
  await advance(1)
  expect(paths).toEqual([a.path])
})

it('cancels the active index and discards pending work on close', async () => {
  const aborted = vi.fn()
  const index = vi.fn((_path: string, signal: AbortSignal) => new Promise<void>((done) => {
    signal.addEventListener('abort', () => { aborted(); done() })
  }))
  const { queue } = setup({ index })
  queue.offer([a, b])
  await advance()
  queue.close()
  await advance()
  expect(aborted).toHaveBeenCalledOnce()
  expect(index).toHaveBeenCalledOnce()
})

it.each([0, 90])('gives Book the same matches and index bytes as a cold read with page rotation %i', async (rotation) => {
  const { pdfOf } = await vi.importActual<{ pdfOf(n: number, words: Record<number, string>, rotation: number): string }>('../../../../../../dev/fake/pdf')
  const bytes = Uint8Array.from(atob(pdfOf(3, { 1: 'Neural', 3: 'neural neural' }, rotation)), (c) => c.charCodeAt(0))
  const task = getDocument({ data: bytes.slice(), verbosity: 0 })
  const pdf = await task.promise
  const getPage = vi.spyOn(pdf, 'getPage')
  fakeIndexWorker(async () => pdf)
  async function search() {
    // Supply an already open document and omit scrolling to the first hit.
    const book: Book = Object.assign(Object.create(Book.prototype), {
      pdf, bytes, index: [], waiting: new Set(), opened: Promise.resolve(), show: async () => {},
      store: createStore(() => ({ ...NO_BOOK.getState(), pages: pdf.numPages })),
    })
    book.find('neural')
    await book.readAll()
    book['pool']?.close()
    return book.state.matches
  }
  try {
    const cold = await search()
    expect(cold?.hits.map((hit) => hit.page)).toEqual([0, 2, 2])
    expect(getPage).toHaveBeenCalledTimes(3)
    const [index] = disk.entries()
    disk.clear()
    getPage.mockClear()
    const sha = 'a'.repeat(64)
    await indexPdf(bytes, sha, new AbortController().signal, async () => {})
    expect(await hasIndex(sha)).toBe(true)
    expect(await cachedMarks(await keyOf(bytes))).toEqual([])
    expect(disk.get(index![0])).toEqual(index![1])
    expect(await search()).toEqual(cold)
    expect(getPage).not.toHaveBeenCalled()
  } finally {
    await task.destroy()
  }
})

it('warms highlights, cards and ink from a marked PDF', async () => {
  const { bookOf } = await vi.importActual<{ bookOf(n: number, marked: boolean): string }>('../../../../../../dev/fake/pdf')
  const bytes = Uint8Array.from(atob(bookOf(4, true)), (c) => c.charCodeAt(0))
  await indexPdf(bytes, 'b'.repeat(64), new AbortController().signal, async () => {})
  const marks = await cachedMarks(await keyOf(bytes))
  expect(marks?.map((mark) => mark.kind)).toEqual(['highlight', 'card', 'card', 'ink'])
})

it('checks alias keys and ids and distinguishes notes from a complete index', async () => {
  const { cachedIdentity, saveIdentity } = await import('./alias')
  const sha = 'a'.repeat(64)
  const key = await keyOf(Uint8Array.of(1))
  const identity = { key, id: '0123456789abcdef' }
  await saveIdentity(sha, identity)
  expect(await cachedIdentity(sha)).toEqual(identity)
  expect(await hasIndex(sha)).toBe(false)
  for (const bad of ['bad json', JSON.stringify({ key: 'x' }), JSON.stringify({ key, id: 'abcd' }), JSON.stringify({ key, id: 1 })]) {
    disk.set([...disk.keys()][0]!, new TextEncoder().encode(bad))
    expect(await cachedIdentity(sha)).toBeUndefined()
  }
})

it('leaves the index incomplete when a page draws only a picture', async () => {
  const { pdfOf } = await vi.importActual<{ pdfOf(n: number): string }>('../../../../../../dev/fake/pdf')
  const original = atob(pdfOf(1))
  // Keep the stream length and all cross-reference positions.
  const image = 'BI /W 1 /H 1 /CS /G /BPC 8 ID X EI'
  const bytes = Uint8Array.from(original.replace(/BT .* ET/, stream => image.padEnd(stream.length)), c => c.charCodeAt(0))
  const sha = 'e'.repeat(64)
  await indexPdf(bytes, sha, new AbortController().signal, async () => {})
  expect(await hasIndex(sha)).toBe(false)
  expect([...disk.keys()].some(key => key.includes('/index/'))).toBe(false)
})
