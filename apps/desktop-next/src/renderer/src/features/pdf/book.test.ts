import type { PDFDocumentProxy } from 'pdfjs-dist'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { fakeIndexWorker } from './read/fakeIndexWorker'
import { Book } from './book'
import * as keys from './read/key'
import { FRESH } from './reading'
import { cachedIndex, saveIndex, cachedScan, saveScan } from './cache'
import { cachedIdentity, saveIdentity } from './read/alias'

const fake = vi.hoisted(() => ({
  call: vi.fn(), render: vi.fn(), view: vi.fn(),
  metadata: vi.fn(async () => ({ info: {} })), viewer: vi.fn(), links: vi.fn(), cleanup: vi.fn(), close: vi.fn(), page: vi.fn(),
}))
vi.mock('@/services/platform', () => ({ call: fake.call }))
vi.mock('pdfjs-dist', () => ({ OPS: { paintImageXObject: 85 }, AnnotationMode: { ENABLE_STORAGE: 1 } }))
vi.mock('pdfjs-dist/web/pdf_viewer.mjs', () => ({
  EventBus: class { on() {} },
  PDFLinkService: class {
    goToDestination() {}
    setViewer() {}
    setDocument = fake.links
  },
  PDFViewer: class {
    renderingQueue = { getHighestPriority() {} }
    getPageView = fake.view
    setDocument = fake.viewer
    cleanup = fake.cleanup
  },
  RenderingStates: {},
}))
vi.mock('./read/alias', () => ({ cachedIdentity: vi.fn(), saveIdentity: vi.fn(async () => {}) }))
vi.mock('./cache', () => ({ cachedIndex: vi.fn(), saveIndex: vi.fn(), cachedScan: vi.fn(), saveScan: vi.fn() }))
vi.mock('./file', () => ({
  measure: () => 1,
  openPdf: () => ({
    close: fake.close,
    pdf: Promise.resolve({
      numPages: 11, getPage: fake.render,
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

it('can retry a failed key lookup for the same open PDF', async () => {
  const lookup = vi.spyOn(keys, 'keyOf').mockRejectedValueOnce(new Error('Unavailable'))
  book.close()
  try {
    book = new Book(document.createElement('div'), Uint8Array.of(1), FRESH)
    await expect(book.key).rejects.toThrow('Unavailable')
    await expect(book.key).resolves.toMatch(/^1-/)
  } finally {
    lookup.mockRestore()
  }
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

const lines = [{ text: 'A😀B', box: [0, 0, 1, 0.2] as [number, number, number, number], words: [], confidence: 1 }]
function scan() {
  const ordinary = fake.page.getMockImplementation()!
  fake.page.mockImplementation(async n => n !== 1 ? ordinary(n) : {
    cleanup() {},
    getViewport: () => ({ width: 100, height: 100, transform: [1, 0, 0, 1, 0, 0] }),
    getTextContent: async () => ({ items: [], styles: {} }),
    getOperatorList: async () => ({ fnArray: [85] }),
  })
  fake.render.mockResolvedValue({
    cleanup: vi.fn(),
    getViewport: ({ scale }: { scale: number }) => ({ width: 100 * scale, height: 100 * scale }),
    render: () => ({ promise: Promise.resolve() }),
  })
  fake.call.mockResolvedValue(lines)
  vi.stubGlobal('document', { createElement: () => ({ toBlob: (done: (blob: Blob) => void) => done(new Blob()) }) })
}

it('reads the scan cache first, recognizes once and finds only the image page', async () => {
  scan()
  book.findAgain('A😀', true)
  await book.readAll()
  expect(cachedScan).toHaveBeenCalledBefore(fake.call)
  expect(fake.call).toHaveBeenCalledExactlyOnceWith('app.pdf.ocr', expect.objectContaining({ page: 1, width: 200, height: 200 }))
  expect(saveScan).toHaveBeenCalledWith(await book.key, 1, lines)
  expect(book.state.matches?.hits.map(hit => hit.page)).toEqual([0])
  expect(book.state.matches?.left).toBe(0)
  expect((await book.text(1)).glyphs.map(g => g.text)).toEqual(['A', '😀', 'B'])
  expect(fake.call).toHaveBeenCalledOnce()
  expect(saveIndex).toHaveBeenCalledOnce()
})

it('reuses cached words and maps a selection after an emoji to the next letter', async () => {
  scan()
  class NodeStub {
    dataset = { pageNumber: '1', themed: '' }
    style = { setProperty() {} }
    children: NodeStub[] = []
    className = ''
    textContent = ''
    parent?: NodeStub
    classList = { contains: (name: string) => this.className.split(' ').includes(name) }
    append(child: NodeStub) { this.children.push(child); child.parent = this }
    setAttribute() {}
    closest(selector: string): NodeStub | undefined {
      return this.className.split(' ').includes(selector.slice(1)) ? this : this.parent?.closest(selector)
    }
    querySelector() { return this.children[0] }
    querySelectorAll() { return this.children }
  }
  const div = new NodeStub()
  div.className = 'page'
  fake.view.mockReturnValue({ div, canvas: new NodeStub() })
  vi.stubGlobal('Element', NodeStub)
  vi.stubGlobal('document', { createElement: () => new NodeStub() })
  vi.mocked(cachedScan).mockResolvedValueOnce(lines)
  book.store.setState({ frames: [{ page: 1, left: 0, top: 0, height: 100, width: 100, scale: 1 }] })
  await book.text(1)
  await book['scanning']
  const span = div.children[0]!.children[0]!
  expect(span.textContent).toBe('A😀B')
  const word = { parentElement: span, parentNode: span, nodeType: 3 }
  Object.assign(span, { firstChild: word })
  vi.stubGlobal('Node', { TEXT_NODE: 3 })
  expect(book['markOf'](word as unknown as Node, 3)).toEqual({ page: 0, glyph: 2 })
  expect(fake.render).not.toHaveBeenCalled()
  expect(fake.call).not.toHaveBeenCalled()
})

it('never reads or saves scan data for a locked file', async () => {
  scan()
  book['password'] = 'example'
  book.openFind()
  await book.readAll()
  expect(fake.call).toHaveBeenCalledOnce()
  expect(cachedScan).not.toHaveBeenCalled()
  expect(saveScan).not.toHaveBeenCalled()
  expect(saveIndex).not.toHaveBeenCalled()
})

it('does not persist an incomplete index when recognition is unavailable', async () => {
  scan()
  fake.call.mockResolvedValueOnce(null)
  book.findAgain('missing', true)
  await book.readAll()
  expect(book.state.matches?.left).toBe(0)
  expect(saveIndex).not.toHaveBeenCalled()
})

it('drops a visible scan that leaves before idle and resumes it for find', async () => {
  scan()
  fake.view.mockReturnValue({ canvas: { dataset: { themed: '' } } })
  book.store.setState({ frames: [{ page: 1, left: 0, top: 0, height: 100, width: 100, scale: 1 }] })
  await book.text(1)
  book.store.setState({ frames: [] })
  await book['scanning']
  expect(fake.call).not.toHaveBeenCalled()
  book.openFind()
  await book.readAll()
  expect(fake.call).toHaveBeenCalledOnce()
})

it('waits for recognition before reporting that a scan has no text', async () => {
  scan()
  const empty = Promise.withResolvers<[]>()
  fake.call.mockReturnValueOnce(empty.promise)
  const ordinary = fake.page.getMockImplementation()!
  fake.page.mockImplementation(async n => {
    const page = await ordinary(1)
    return n === 1 ? page : { ...page, getOperatorList: async () => ({ fnArray: [] }) }
  })
  book.openFind()
  await vi.waitFor(() => expect(book.state.scanning).toEqual({ done: 0, total: 1 }))
  expect(book.state.noText).toBe(false)
  empty.resolve([])
  await book.readAll()
  expect(book.state.noText).toBe(true)
  expect(book.state.scanning).toBeUndefined()
})

it('stops background recognition once the note has a place', async () => {
  scan()
  const page = fake.page.getMockImplementation()!
  fake.page.mockImplementation(() => page(1))
  await book.readAll(() => !book.leaf(1))
  expect(fake.call).toHaveBeenCalledOnce()
  expect(book.leaf(1)?.text).toBe('a😀b')
  expect(book.leaf(2)).toBeUndefined()
  expect(saveIndex).not.toHaveBeenCalled()
})

it.each([false, true])('finds a word on a clockwise page already on screen (restored %s)', async restored => {
  fake.page.mockResolvedValueOnce({
    cleanup() {},
    getViewport: () => ({ width: 800, height: 600, transform: [0, 1, 1, 0, 0, 0] }),
    getTextContent: async () => ({
      items: [{ str: 'Aster', transform: [20, 0, 0, 20, 120, 405], width: 46.68, fontName: 'body' }],
      styles: {},
    }),
  })
  const page = await book.text(1)
  if (restored) {
    book.close()
    book = new Book(document.createElement('div'), Uint8Array.of(1), FRESH)
    await book.opened
    book.restoreTexts([[1, structuredClone(page)]])
  }
  book.findAgain('aster', true)
  await book.readAll()
  expect(book.state.matches?.hits).toMatchObject([{ page: 0, first: 0, last: 4, found: 'Aster' }])
  expect(book.leaf(1)?.text).toBe('a s t e r')
})
