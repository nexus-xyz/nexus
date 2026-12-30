import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { Book } from './book'
import * as keys from './read/key'
import { FRESH } from './reading'
import { cachedIndex, saveIndex } from './cache'

const fake = vi.hoisted(() => ({
  viewer: vi.fn(), links: vi.fn(), cleanup: vi.fn(), close: vi.fn(), page: vi.fn(),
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
vi.mock('./cache', () => ({ cachedIndex: vi.fn(), saveIndex: vi.fn() }))
vi.mock('./file', () => ({
  measure: () => 1,
  openPdf: () => ({
    close: fake.close,
    pdf: Promise.resolve({
      numPages: 11, getPage: fake.page,
      getPageLabels: async () => Array(11).fill('i'),
      getMetadata: async () => ({ info: {} }),
      getOutline: async () => null,
    }),
  }),
}))

let book: Book
beforeEach(async () => {
  vi.stubGlobal('ResizeObserver', class { disconnect() {} })
  vi.stubGlobal('document', { addEventListener() {}, createElement: () => ({ remove() {}, prepend() {}, addEventListener() {} }) })
  fake.page.mockImplementation(async (number: number) => ({
    getViewport: () => ({ width: 100, height: 100, transform: [1, 0, 0, 1, 0, 0] }),
    getTextContent: async () => ({
      items: [{ str: number === 1 ? 'Café' : 'Tea', transform: [10, 0, 0, 10, 0, 0], width: 20, fontName: 'body' }],
      styles: {},
    }),
  }))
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
  expect(book['bytes'].length).toBe(0)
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

it('finds a word in a page already on screen when the PDF turns the line clockwise', async () => {
  fake.page.mockResolvedValueOnce({
    getViewport: () => ({ width: 800, height: 600, transform: [0, 1, 1, 0, 0, 0] }),
    getTextContent: async () => ({
      items: [{ str: 'Aster', transform: [20, 0, 0, 20, 120, 405], width: 46.68, fontName: 'body' }],
      styles: {},
    }),
  })
  await book.text(1)
  book.findAgain('aster', true)
  await book.readAll()
  expect(book.state.matches?.hits).toMatchObject([{ page: 0, first: 0, last: 4, found: 'Aster' }])
  expect(book.leaf(1)?.text).toBe('a s t e r')
})
