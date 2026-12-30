import type { PDFDocumentProxy } from 'pdfjs-dist'
import type { OcrLine } from '@shared/pdfOcr'
import { call } from '@/services/platform'
import { cachedScan, saveScan } from '../cache'
import { lettered } from './letters'
import { SCAN_SCALE, SCAN_SIDE } from './ocrText'

/** A second drawing keeps the recognition independent of zoom, theme and screen resolution. */
export async function recognize(pdf: PDFDocumentProxy, key: string, page: number, locked: boolean, wanted: () => boolean): Promise<OcrLine[] | null | undefined> {
  const cached = locked ? null : await cachedScan(key, page)
  if (cached) return cached
  if (!wanted()) return
  const source = await pdf.getPage(page)
  const { width, height } = source.getViewport({ scale: 1 })
  const viewport = source.getViewport({ scale: Math.min(SCAN_SCALE, SCAN_SIDE / Math.max(width, height)) })
  if (!wanted()) return
  const canvas = lettered(document.createElement('canvas'))
  const pixels = { width: Math.ceil(viewport.width), height: Math.ceil(viewport.height) }
  let blob: Blob | null
  try {
    canvas.width = pixels.width
    canvas.height = pixels.height
    await source.render({ canvas, viewport, background: 'white' }).promise
    if (!wanted()) return
    blob = await new Promise<Blob | null>(done => canvas.toBlob(done, 'image/png'))
  } finally {
    // Background pages never enter the viewer's own eviction queue.
    canvas.width = canvas.height = 0
    source.cleanup()
  }
  if (!blob) throw new Error('Cannot draw scanned page.')
  const png = new Uint8Array(await blob.arrayBuffer())
  if (!wanted()) return
  const lines = await call('app.pdf.ocr', { key, page, ...pixels, png })
  if (lines && !locked) await saveScan(key, page, lines)
  return lines ?? null
}
