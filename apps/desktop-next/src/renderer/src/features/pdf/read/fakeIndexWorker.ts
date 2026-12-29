import type { PDFDocumentProxy } from 'pdfjs-dist'
import { vi } from 'vitest'
import type { Measure } from './glyphs'
import { indexReader, type Reply, type Request } from './indexReader'

/** Exercise the same messages and document handler without browser threads. */
export function fakeIndexWorker(open: (bytes: Uint8Array, password?: string) => Promise<PDFDocumentProxy>, measure: Measure = () => 1) {
  const pages: number[] = []
  const terminate = vi.fn<() => void>()
  vi.stubGlobal('Worker', class {
    constructor(url: URL) {
      if (!url.href.includes('index.worker')) throw new Error('Only the index worker is available')
    }
    private read = indexReader(open, measure)
    onmessage?: (event: { data: Reply }) => void
    onerror?: () => void
    terminate = terminate
    postMessage(request: Request, transfer: Transferable[] = []) {
      if (request.type === 'page') pages.push(request.n)
      void this.read(structuredClone(request, { transfer })).then((data) => {
        if (data) this.onmessage?.({ data: structuredClone(data) })
      })
    }
  })
  vi.stubGlobal('requestIdleCallback', (run: IdleRequestCallback) => setTimeout(() => run({ didTimeout: false, timeRemaining: () => 8 })))
  vi.stubGlobal('cancelIdleCallback', clearTimeout)
  return { pages, terminate }
}
