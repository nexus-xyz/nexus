import * as pdfjs from 'pdfjs-dist'
import rendererUrl from 'pdfjs-dist/build/pdf.renderer.min.mjs?url'
import PdfWorker from 'pdfjs-dist/build/pdf.worker.min.mjs?worker'
import { Assets } from '@/services/pdfAssets'
import { cachedWords, saveWords } from './cache'
import { keyOf } from './read/key'
import { indexPage } from './read/pageIndex'
import { pageText } from './read/glyphs'
import { type Labels, printedLabels } from './read/labels'

/**
 * Opens a file in a worker of its own. It is untrusted: no scripts and no forms that run, and nothing from the
 * network. What pdf.js needs for old fonts and pictures comes with the app.
 */
export function openPdf(bytes: Uint8Array, { render = false } = {}) {
  if (render) pdfjs.GlobalWorkerOptions.rendererSrc = rendererUrl
  const port = new PdfWorker()
  const worker = pdfjs.PDFWorker.create({ port })
  // pdf.js takes the buffer for its worker: give it a copy.
  const task = pdfjs.getDocument({ data: bytes.slice(), worker, disableWorkerRendering: !render, enableHWA: true, BinaryDataFactory: Assets, useWorkerFetch: false, enableXfa: false, isEvalSupported: false } as Parameters<typeof pdfjs.getDocument>[0])
  const close = () =>
    void task.destroy().finally(() => {
      worker.destroy()
      port.terminate()
    })
  return { pdf: task.promise, close }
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
