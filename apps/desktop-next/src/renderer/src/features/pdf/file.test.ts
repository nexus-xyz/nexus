import { afterEach, expect, it, vi } from 'vitest'
import { openPdf, wordsOf } from './file'

const disk = vi.hoisted(() => new Map<string, Uint8Array>())
vi.mock('@/services/platform', () => ({
  call: async (method: string, { key, bytes }: { key: string; bytes: Uint8Array }) => {
    if (method === 'app.pdf.cacheGet') return disk.get(key)
    disk.set(key, bytes)
  },
}))
const open = vi.hoisted(() => vi.fn((_input: { range?: { requestDataRange(begin: number, end: number): void } }) => ({
  promise: Promise.resolve({
    numPages: 1,
    getPageLabels: async () => ['iv'],
    getPage: async () => ({
      getTextContent: async () => ({ items: [{ str: 'Café', transform: [10, 0, 0, 10, 0, 0], width: 20, fontName: 'body' }], styles: {} }),
      getViewport: () => ({ transform: [1, 0, 0, 1, 0, 0] }),
      cleanup() {},
    }),
  }),
  destroy: async () => {},
})))
vi.mock('pdfjs-dist', () => ({ PDFDataRangeTransport: class { abort() {} }, GlobalWorkerOptions: {}, getDocument: open, PDFWorker: { create: () => ({ destroy() {} }) } }))
vi.mock('pdfjs-dist/build/pdf.worker.min.mjs?worker', () => ({ default: class { terminate() {} } }))

afterEach(() => {
  open.mockClear()
  vi.unstubAllGlobals()
})

it('requests hardware acceleration when opening a PDF', () => {
  const file = openPdf(Uint8Array.of(1))
  expect(open).toHaveBeenCalledWith(expect.objectContaining({ enableHWA: true }))
  file.close()
})

it('reserves the renderer worker for viewer documents', () => {
  openPdf(Uint8Array.of(1), { render: true }).close()
  expect(open).toHaveBeenLastCalledWith(expect.objectContaining({ disableWorkerRendering: false }))
  openPdf(Uint8Array.of(1)).close()
  expect(open).toHaveBeenLastCalledWith(expect.objectContaining({ disableWorkerRendering: true }))
})

it('reuses quote text and printed labels only for identical bytes', async () => {
  vi.stubGlobal('document', { createElement: () => ({ getContext: () => null }) })
  const bytes = Uint8Array.of(1, 2)
  const first = await wordsOf(bytes)
  expect(first).toEqual({ pages: ['cafe'], labels: ['iv'] })
  expect(await wordsOf(bytes.slice())).toEqual(first)
  expect(open).toHaveBeenCalledTimes(1)
  await wordsOf(Uint8Array.of(2, 1))
  expect(open).toHaveBeenCalledTimes(2)
})

it('rejects a pending open and destroys the task when a range fails', async () => {
  const { PdfSource } = await import('./source')
  const source = new PdfSource({
    bytes: Uint8Array.of(1), size: 2, width: 1, cut: false, sha256: 'a',
    block: async () => { throw new Error('Offline') },
  })
  const destroy = vi.fn(async () => {})
  // Simulate a worker waiting indefinitely for the requested bytes.
  open.mockReturnValueOnce({ promise: new Promise(() => {}), destroy })
  const file = openPdf(source)
  open.mock.calls.at(-1)![0].range!.requestDataRange(1, 2)
  await expect(file.pdf).rejects.toThrow('Offline')
  file.close()
  expect(destroy).toHaveBeenCalledOnce()
})
