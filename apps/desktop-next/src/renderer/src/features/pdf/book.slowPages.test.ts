import { afterEach, expect, it, vi } from 'vitest'
import { Book } from './book'
import { Painter } from './read/painter'
import { FRESH } from './reading'

const call = vi.hoisted(() => vi.fn())
const keyOf = vi.hoisted(() => vi.fn(async () => 'book'))
const events = new Map<string, (event: object) => void>()
const view = { id: 1, div: { prepend: vi.fn(), querySelector: vi.fn() }, canvas: page() }

vi.mock('@/services/platform', () => ({ call }))
vi.mock('pdfjs-dist', () => ({ AnnotationMode: { ENABLE_STORAGE: 1 } }))
vi.mock('./file', () => ({ openPdf: () => ({ pdf: new Promise(() => {}), close() {} }) }))
vi.mock('./read/key', () => ({ keyOf }))
vi.mock('pdfjs-dist/web/pdf_viewer.mjs', () => ({
  RenderingStates: {},
  EventBus: class {
    on(name: string, handler: (event: object) => void) { events.set(name, handler) }
  },
  PDFLinkService: class {
    goToDestination() {}
    setViewer() {}
    setDocument() {}
  },
  PDFViewer: class {
    renderingQueue = { getHighestPriority() {} }
    getPageView() { return view }
    setDocument() {}
    cleanup() {}
  },
}))

function page() {
  return {
    width: 2, height: 2, dataset: {}, getContext: () => null, cloneNode: () => page(),
    toBlob: (done: (blob: Blob) => void) => done(new Blob([Uint8Array.of(7)])),
  }
}

afterEach(() => {
  events.clear()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
  call.mockReset()
})

async function open(theme: 'light' | 'dark' = 'light') {
  const idle = vi.fn()
  const transferFromImageBitmap = vi.fn()
  const preview = { dataset: {}, getContext: () => ({ transferFromImageBitmap }), remove: vi.fn() }
  view.div.querySelector.mockReturnValue(preview)
  view.canvas = page()
  vi.stubGlobal('requestIdleCallback', idle)
  vi.stubGlobal('requestAnimationFrame', () => 1)
  vi.stubGlobal('cancelAnimationFrame', () => {})
  vi.stubGlobal('ResizeObserver', class { disconnect() {} })
  vi.stubGlobal('document', { createElement: (tag: string) => tag === 'canvas' ? preview : { remove() {} }, addEventListener() {} })
  vi.stubGlobal('createImageBitmap', async () => ({ width: 2, height: 2, close() {} }))
  const host = { prepend() {}, addEventListener() {} } as unknown as HTMLDivElement
  const book = new Book(host, Uint8Array.of(1), { ...FRESH, theme })
  await vi.waitFor(() => expect(events.has('pagerendered')).toBe(true))
  const now = vi.spyOn(performance, 'now').mockReturnValue(0)
  const start = (source = view) => events.get('pagerender')!({ source })
  const finish = (ms: number, flags = {}, source = view) => {
    now.mockReturnValue(ms)
    events.get('pagerendered')!({ source, ...flags })
  }
  return { book, start, finish, idle, preview, transferFromImageBitmap }
}

it('stores a 60 ms draw once at idle and shows it until the next draw finishes', async () => {
  const { book, start, finish, idle, preview, transferFromImageBitmap } = await open()
  call.mockResolvedValueOnce(null)
  start()
  view.canvas = page()
  finish(60)
  expect(call).toHaveBeenCalledTimes(1)
  expect(view.canvas.dataset).toHaveProperty('themed')
  expect(idle).toHaveBeenCalledTimes(1)
  idle.mock.calls[0]![0]()
  await vi.waitFor(() => expect(call).toHaveBeenCalledTimes(2))
  const entry = { key: 'book', part: 'page-1-1-light', version: 1 }
  expect(call).toHaveBeenLastCalledWith('app.pdf.cachePut', { ...entry, bytes: Uint8Array.of(7) })
  call.mockResolvedValueOnce(Uint8Array.of(7))
  view.canvas = page()
  start()
  await vi.waitFor(() => expect(view.div.prepend).toHaveBeenCalledWith(preview))
  expect(call).toHaveBeenLastCalledWith('app.pdf.cacheGet', entry)
  expect(transferFromImageBitmap).toHaveBeenCalledOnce()
  expect(preview.dataset).toHaveProperty('standin')
  expect(preview.remove).not.toHaveBeenCalled()
  finish(125)
  expect(preview.remove).toHaveBeenCalledOnce()
  expect(idle).toHaveBeenCalledOnce()
  book.close()
})

it('skips fast draws, detail views, transforms and failed renders', async () => {
  const { book, start, finish, idle } = await open()
  const detail = { ...view, canvas: page() }
  start(detail)
  finish(60, { isDetailView: true }, detail)
  expect(call).not.toHaveBeenCalled()
  start()
  finish(100)
  start()
  finish(160, { cssTransform: true })
  start()
  finish(220, { error: new Error() })
  expect(idle).not.toHaveBeenCalled()
  book.close()
})

it('discards a decode that finishes after the page leaves the window', async () => {
  const { book, start } = await open()
  const close = vi.fn()
  let resolve!: (image: object) => void
  const decoded = new Promise((done) => { resolve = done })
  vi.stubGlobal('createImageBitmap', vi.fn(() => decoded))
  call.mockResolvedValueOnce(Uint8Array.of(7))
  start()
  await vi.waitFor(() => expect(createImageBitmap).toHaveBeenCalledOnce())
  Object.assign(view, { canvas: null })
  resolve({ width: 2, height: 2, close })
  await decoded
  expect(close).toHaveBeenCalledOnce()
  expect(view.div.prepend).not.toHaveBeenCalled()
  book.close()
})

it('skips a draw that starts before the notes key resolves', async () => {
  let ready!: (key: string) => void
  const key = new Promise<string>((done) => { ready = done })
  keyOf.mockReturnValueOnce(key)
  const { book, start, finish, idle } = await open()
  start()
  ready('book')
  await key
  finish(60)
  expect(call).not.toHaveBeenCalled()
  expect(idle).not.toHaveBeenCalled()
  start()
  expect(call).toHaveBeenCalledOnce()
  book.close()
})

it('drops a draw when zoom changes within the same bucket', async () => {
  const { book, start, finish, idle } = await open()
  start()
  events.get('scalechanging')!({ scale: 1.01 })
  finish(60)
  expect(idle).not.toHaveBeenCalled()
  book.close()
})

it('reveals and caches a dark page only after the shader finishes', async () => {
  let done!: () => void
  const drawn = new Promise<void>((resolve) => { done = resolve })
  vi.spyOn(Painter.prototype, 'draw').mockReturnValue(drawn)
  const { book, start, finish, idle } = await open('dark')
  call.mockResolvedValueOnce(null)
  start()
  finish(60)
  expect(view.canvas.dataset).not.toHaveProperty('themed')
  expect(idle).not.toHaveBeenCalled()
  done()
  await drawn
  expect(view.canvas.dataset).toHaveProperty('themed')
  expect(idle).toHaveBeenCalledOnce()
  book.close()
})
