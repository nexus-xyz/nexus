import { start } from '@/features/pdf/process/frame'
import { fromPane } from '@/features/pdf/process/protocol'
import { replay, capture } from '@/features/pdf/process/input'
import { fling } from './book'

// Only the hidden benchmark loads this entry. Its parent is the loopback engine.
function receive(event: MessageEvent) {
  const port = event.ports[0]
  if (event.source !== parent || !/^http:\/\/127\.0\.0\.1:\d+$/.test(event.origin) || !port || !fromPane(event.data) || event.data.kind !== 'open') return
  window.removeEventListener('message', receive)
  const live = start(port, event.data)
  Object.assign(window, {
    wheel: () => replay(live()!.notebook.book.host, [capture(new WheelEvent('wheel', { clientX: 220, clientY: 350, deltaY: 120 }))]),
    key: () => replay(live()!.notebook.book.host, [capture(new KeyboardEvent('keydown', { key: 'PageDown', code: 'PageDown' }))]),
    pages: () => live()!.notebook.book.state.pages,
    index: async () => {
      const book = live()!.notebook.book
      const before = performance.now()
      await book.readAll()
      return performance.now() - before
    },
    fling: async () => {
      const book = live()!.notebook.book
      const seen = globalThis as { pdfPaints?: number[] }
      seen.pdfPaints = []
      const result = await fling(book)
      const paints: number[] = seen.pdfPaints
      // Words from edge to edge: each scroll changes the picture.
      book.jump({ page: 30, down: 0 })
      return { ...result, paintedPages: paints.length, paintMs: paints.reduce((sum, one) => sum + one, 0) }
    },
    scrollTopOfBook: () => live()?.notebook.book.host.scrollTop,
  })
}
window.addEventListener('message', receive)
