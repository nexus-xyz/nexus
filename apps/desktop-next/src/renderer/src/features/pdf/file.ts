import { ranges } from './range'
import type { PdfSource } from './source'
import * as pdfjs from 'pdfjs-dist'
import PdfWorker from 'pdfjs-dist/build/pdf.worker.min.mjs?worker'
import { Assets } from '@/services/pdfAssets'
import { cachedWords, saveWords } from './cache'
import { keyOf } from './read/key'
import { letters } from './read/letters'
import { indexPage } from './read/pageIndex'
import { pageText } from './read/glyphs'
import { type Labels, printedLabels } from './read/labels'

/**
 * Opens a file in a worker of its own. It is untrusted: no scripts and no forms that run, and nothing from the
 * network. What pdf.js needs for old fonts and pictures comes with the app.
 */
export function openPdf(bytes: Uint8Array | PdfSource, { password }: { password?: string } = {}) {
  const port = new PdfWorker()
  const worker = pdfjs.PDFWorker.create({ port })
  // pdf.js takes the buffer for its worker: give it a copy.
  const failure = Promise.withResolvers<never>()
  const input = bytes instanceof Uint8Array ? { data: bytes.slice() } : ranges(bytes, (error) => bytes.close(error))
  // On the graphics card a page's letters and pictures cost the GPU process hundreds of MB: they are drawn without it (also vite.pdfWorker.ts).
  const options = { ...input, password, worker, ownerDocument: letters(), enableHWA: false, isImageDecoderSupported: false, BinaryDataFactory: Assets, useWorkerFetch: false, enableXfa: false, isEvalSupported: false }
  const task = pdfjs.getDocument(options)
  let closed = false
  let unsubscribe: (() => void) | undefined
  const close = () => {
    if (closed) return
    closed = true
    unsubscribe?.()
    if ('range' in input) input.range.abort()
    void task.destroy().catch(() => {}).finally(() => {
      worker.destroy()
      port.terminate()
    })
  }
  if (!(bytes instanceof Uint8Array)) unsubscribe = bytes.onError((error) => {
    failure.reject(error)
    close()
  })
  return { pdf: Promise.race([task.promise, failure.promise]), close }
}

// Match the header search window in pdf.js.
const HEADER_BYTES = 1024

// Let pdf.js reject password requests so callers without a prompt can also close the worker.
export function openFailure(error: unknown, bytes: Uint8Array) {
  if (!(error instanceof Error)) return 'unknown'
  switch (error.name) {
    case 'PasswordException':
      return 'code' in error && error.code === pdfjs.PasswordResponses.INCORRECT_PASSWORD ? 'wrong-password' : 'password'
    case 'InvalidPDFException':
      return new TextDecoder().decode(bytes.subarray(0, HEADER_BYTES)).includes('%PDF-') ? 'damaged' : 'not-pdf'
    case 'ResponseException':
    case 'MissingPDFException':
      return 'unavailable'
    default:
      return 'unknown'
  }
}

let ruler: CanvasRenderingContext2D | null | undefined
const known = new Map<string, number>()
/** As wide as the text layer draws it: in the same family, at one size. */
export function measure(letter: string, family: string): number {
  const key = family + letter
  let width = known.get(key)
  if (width === undefined) {
    ruler ??= document.createElement('canvas').getContext('2d')
    if (!ruler) return 1
    ruler.font = `30px ${family}`
    known.set(key, (width = ruler.measureText(letter).width))
  }
  return width
}

export interface Words {
  /** Each page's, folded as find folds them. */
  pages: readonly string[]
  labels: Labels
}
/** All its words, to look a quote up in a file that is not on screen. */
export async function wordsOf(bytes: Uint8Array): Promise<Words> {
  const key = await keyOf(bytes)
  const cached = await cachedWords(key)
  if (cached) return cached
  const file = openPdf(bytes)
  try {
    const pdf = await file.pdf
    const labels = printedLabels(await pdf.getPageLabels().catch(() => null), pdf.numPages)
    const pages: string[] = []
    for (let n = 1; n <= pdf.numPages; n++) {
      const page = await pdf.getPage(n)
      const text = pageText(await page.getTextContent({ includeMarkedContent: true, disableNormalization: true }), page.getViewport({ scale: 1 }), measure)
      pages.push(indexPage(text.glyphs).folded)
      page.cleanup()
      // Let the window draw and hear.
      if (n % 8 === 0) await new Promise((done) => setTimeout(done))
    }
    const words = { pages, labels }
    void saveWords(key, words)
    return words
  } finally {
    file.close()
  }
}
