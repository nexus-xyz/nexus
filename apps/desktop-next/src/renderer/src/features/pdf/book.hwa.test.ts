import { afterEach, expect, it, vi } from 'vitest'
import { Book } from './book'
import { FRESH } from './reading'

const { viewer, events } = vi.hoisted(() => ({
  viewer: vi.fn(class {
    renderingQueue = { getHighestPriority() {} }
    setDocument() {}
    cleanup() {}
    getPageView() {}
  }),
  events: new Map<string, (event: unknown) => void>(),
}))
vi.mock('pdfjs-dist', () => ({ AnnotationMode: { ENABLE_STORAGE: 3 } }))
vi.mock('pdfjs-dist/web/pdf_viewer.mjs', () => ({
  PDFViewer: viewer,
  EventBus: class {
    on = events.set.bind(events)
  },
  PDFLinkService: class {
    goToDestination() {}
    setViewer() {}
    setDocument() {}
  },
  RenderingStates: {},
}))
vi.mock('./file', () => ({ openPdf: () => ({ pdf: new Promise(() => {}), close() {} }) }))

afterEach(() => vi.unstubAllGlobals())

it('requests hardware acceleration and keeps the alpha context for dark paper', async () => {
  vi.stubGlobal('ResizeObserver', class { disconnect() {} })
  vi.stubGlobal('document', { createElement: () => ({ remove() {}, prepend() {}, addEventListener() {} }), addEventListener() {} })
  const host = document.createElement('div')
  const book = new Book(host, Uint8Array.of(1), { ...FRESH, theme: 'dark' })
  try {
    await vi.waitFor(() => expect(viewer).toHaveBeenCalledWith(expect.objectContaining({ enableHWA: true })))
    const canvas = { getContext: vi.fn() }
    events.get('pagerender')!({ source: { canvas } })
    expect(canvas.getContext).toHaveBeenCalledWith('2d', { alpha: true })
  } finally {
    book.close()
  }
})
