import type { PDFDocumentProxy } from 'pdfjs-dist'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { fakeIndexWorker } from './read/fakeIndexWorker'
import { Book } from './book'
import { FRESH } from './reading'
import { cachedIndex, saveIndex } from './cache'
import { cachedIdentity, saveIdentity } from './read/alias'

const fake = vi.hoisted(() => ({
  metadata: vi.fn(async () => ({ info: {} })), viewer: vi.fn(), links: vi.fn(), cleanup: vi.fn(), close: vi.fn(), page: vi.fn(),
}))
vi.mock('pdfjs-dist', () => ({ AnnotationMode: { ENABLE_STORAGE: 1 } }))
vi.mock('pdfjs-dist/web/pdf_viewer.mjs', () => ({
  EventBus: class { on() {} },
  PDFLinkService: class {
    goToDestination() {}
    setViewer() {}
    setDocument = fake.links
  },
  PDFViewer: class {
    renderingQueue = { getHighestPriority() {} }
    setDocument = fake.viewer
    cleanup = fake.cleanup
  },
  RenderingStates: {},
}))
vi.mock('./read/alias', () => ({ cachedIdentity: vi.fn(), saveIdentity: vi.fn(async () => {}) }))
vi.mock('./cache', () => ({ cachedIndex: vi.fn(), saveIndex: vi.fn() }))
vi.mock('./file', () => ({
  measure: () => 1,
  openPdf: () => ({
    close: fake.close,
    pdf: Promise.resolve({
      numPages: 11, getPage: vi.fn(() => { throw new Error('Unexpected render document read') }),
      getPageLabels: async () => Array(11).fill('i'),
      getMetadata: fake.metadata,
      getOutline: async () => null,
    }),
  }),
}))

let book: Book
beforeEach(async () => {
  vi.stubGlobal('ResizeObserver', class { disconnect() {} })
  vi.stubGlobal('document', { addEventListener() {}, createElement: () => ({ remove() {}, prepend() {}, addEventListener() {} }) })
  fake.page.mockImplementation(async (number: number) => ({
    cleanup() {},
    getViewport: () => ({ width: 100, height: 100, transform: [1, 0, 0, 1, 0, 0] }),
    getTextContent: async () => ({
      items: [{ str: number === 1 ? 'Café' : 'Tea', transform: [10, 0, 0, 10, 0, 0], width: 20, fontName: 'body' }],
      styles: {},
    }),
  }))
  fakeIndexWorker(async () => ({ getPage: fake.page } as unknown as PDFDocumentProxy))
  const host = document.createElement('div')
  book = new Book(host, Uint8Array.of(1), FRESH)
  await book.opened
})
afterEach(() => {
  book.close()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

it('detaches the document and releases the viewer before closing the file', async () => {
  await book.key
  expect(book['viewer']).toBeDefined()
  book.close()
  expect(fake.viewer).toHaveBeenLastCalledWith(null)
  expect(fake.links).toHaveBeenLastCalledWith(null)
  expect(fake.cleanup).toHaveBeenCalledBefore(fake.close)
  expect(book['viewer']).toBeUndefined()
  expect(book['keyed']).toBeUndefined()
  expect(book['bytes']).toEqual(new Uint8Array())
})

it('evicts letters ten pages back and restores the original spelling for find', async () => {
  for (let page = 1; page <= 11; page++) await book.text(page)
  expect(book.held(1)).toBeUndefined()
  expect(book.held(5)).toBeUndefined()
  expect(book.held(6)).toBeDefined()
  expect(book.index[0]?.textStarts).toHaveLength(0)
  expect(book.leaf(1)?.text).toBe('cafe')
  book.findAgain('cafe', true)
  await book.readAll()
  expect(book.state.matches?.hits[0]?.found).toBe('Café')
  expect(book.state.matches?.left).toBe(0)
})

it('restores trimmed snippets from disk without rereading PDF pages', async () => {
  vi.mocked(saveIndex).mockImplementationOnce(async (_, pages) => {
    vi.mocked(cachedIndex).mockResolvedValueOnce([...pages])
  })
  await book.readAll()
  expect(book.index[0]?.text).toBe('')
  fake.page.mockClear()
  book.findAgain('cafe', true)
  await book.readAll()
  expect(book.state.matches?.hits[0]?.found).toBe('Café')
  expect(fake.page).not.toHaveBeenCalled()
  book.closeFind()
  expect(book.index[0]?.text).toBe('')
})

it('discards a page that finishes indexing after close', async () => {
  const started = Promise.withResolvers<void>()
  const content = Promise.withResolvers<{ items: []; styles: object }>()
  fake.page.mockResolvedValueOnce({
    cleanup() {},
    getViewport: () => ({ width: 100, height: 100, transform: [1, 0, 0, 1, 0, 0] }),
    getTextContent: () => {
      started.resolve()
      return content.promise
    },
  })
  const reading = book.readAll()
  await started.promise
  book.close()
  content.resolve({ items: [], styles: {} })
  await reading
  expect(book.index).toHaveLength(0)
  expect(saveIndex).not.toHaveBeenCalled()
})

it('sends a form a copy with its password, and lets go of both when it closes', async () => {
  vi.stubGlobal('location', { protocol: 'app:' })
  fake.metadata.mockResolvedValueOnce({ info: { IsXFAPresent: true, IsAcroFormPresent: false } })
  book.store.setState({ failure: 'password' })
  book.unlock('example')
  await vi.waitFor(() => expect(book.state.failure).toBe('xfa'))
  expect(JSON.stringify(book.state)).not.toContain('example')
  const postMessage = vi.fn((value, transfer) => structuredClone(value, { transfer }))
  const port = { postMessage } as unknown as MessagePort
  book.sendForm(port)
  expect(postMessage.mock.results[0]!.value).toEqual({ data: Uint8Array.of(1), password: 'example' })
  expect(postMessage.mock.calls[0]![0].data.byteLength).toBe(0)
  book.close()
  book.sendForm(port)
  expect(postMessage).toHaveBeenCalledOnce()
  expect(book.locked).toBe(false)
})

it('reads and writes no cache for a file that a password opened', async () => {
  vi.mocked(cachedIndex).mockClear()
  book.store.setState({ failure: 'password' })
  book.unlock('example')
  await vi.waitFor(() => expect(book.locked).toBe(true))
  await book.readAll()
  expect(book.index.filter(Boolean)).toHaveLength(11)
  expect(cachedIndex).not.toHaveBeenCalled()
  expect(saveIndex).not.toHaveBeenCalled()
})

it('keeps the regular reader when both form types are present', async () => {
  book.close()
  fake.metadata.mockResolvedValueOnce({ info: { IsXFAPresent: true, IsAcroFormPresent: true } })
  book = new Book(document.createElement('div'), Uint8Array.of(1), FRESH)
  await book.opened
  await Promise.resolve()
  expect(book.state.failure).toBeUndefined()
  expect(book.state.pages).toBe(11)
})

it('reports a range failure before opening and after the first page', async () => {
  const { bytesSource } = await import('./source')
  for (const early of [true, false]) {
    const source = bytesSource(Uint8Array.of(1))
    const reader = new Book(document.createElement('div'), source, FRESH)
    if (!early) {
      await reader.opened
      reader['allowMarks']?.(Promise.resolve())
    }
    source.close(new Error('Offline'))
    expect(reader.state).toMatchObject({ failed: true, failure: 'unavailable' })
    reader.close()
  }
})

it('restores the notes key and id from an alias without reading another block', async () => {
  const { bytesSource } = await import('./source')
  const source = bytesSource(Uint8Array.of(1))
  const read = vi.spyOn(source, 'read')
  const key = '1-' + 'a'.repeat(32)
  const id = '0123456789abcdef'
  vi.mocked(cachedIdentity).mockResolvedValueOnce({ key, id })
  book.close()
  book = new Book(document.createElement('div'), source, FRESH)
  expect(await book.key).toBe(key)
  expect(book.id).toBe(id)
  expect(read).not.toHaveBeenCalled()
})

it('waits for paint before hashing and never saves an alias for a locked source', async () => {
  const { bytesSource } = await import('./source')
  const source = bytesSource(Uint8Array.of(1))
  const read = vi.spyOn(source, 'read')
  book.close()
  book = new Book(document.createElement('div'), source, FRESH)
  await book.opened
  book.store.setState({ failure: 'password' })
  book.unlock('example')
  await vi.waitFor(() => expect(book.locked).toBe(true))
  expect(read).not.toHaveBeenCalled()
  book['allowMarks']?.(Promise.resolve())
  expect(await book.key).toMatch(/^1-/)
  expect(read).toHaveBeenCalledOnce()
  expect(saveIdentity).not.toHaveBeenCalled()
})

it('reopens changed bytes at the same page and zoom with the pending search', async () => {
  const { placeIn, resumeSearch } = await import('./resume')
  const { bytesSource } = await import('./source')
  const spot = { page: 5, down: 0.25 }
  const zoom = { scale: 1.5 }
  book.store.setState({ spot, zoom, finding: true, typed: 'Te' })
  book.type('Tea')
  const place = placeIn(book, FRESH.contents, false)
  book.close()
  book = new Book(document.createElement('div'), bytesSource(Uint8Array.of(2)), place.reading)
  resumeSearch(book, place.search)
  await book.opened
  expect(book.state).toMatchObject({ page: 5, spot, zoom, finding: true, typed: 'Tea' })
  expect(book.asksCursor).toBe(false)
})
