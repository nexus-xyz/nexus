import type { PDFDocumentProxy } from 'pdfjs-dist'
import { type Measure, pageText, type PageText } from './glyphs'
import { indexPage, type PageIndex } from './pageIndex'

export type RangeRequest = { type: 'range'; id: number; begin: number; end: number }
export type RangeAnswer = { type: 'range'; id: number; bytes: Uint8Array }
export type Request = { type: 'open'; bytes: Uint8Array; size?: number; password?: string } | { type: 'page'; n: number; mode: 'content' | 'index' | 'text' }
export type Content = { content: Parameters<typeof pageText>[0]; viewport: Parameters<typeof pageText>[1] }
export type Read = { index: PageIndex; text?: PageText }
export type Reply = { n: number } & (Content | Read | { error: string })

export function indexed({ content, viewport }: Content, measure: Measure) {
  const text = pageText(content, viewport, measure)
  return { text, index: indexPage(text.glyphs) }
}

/** Keep pdf.js objects on their own thread. Only the text and the scale-one geometry cross over. */
async function readContent(pdf: PDFDocumentProxy, n: number): Promise<Content> {
  const page = await pdf.getPage(n)
  try {
    const content = await page.getTextContent({ includeMarkedContent: true, disableNormalization: true })
    const { width, height, transform } = page.getViewport({ scale: 1 })
    return { content, viewport: { width, height, transform } }
  } finally {
    page.cleanup()
  }
}

export function indexReader(open: (bytes: Uint8Array, password?: string, size?: number) => Promise<PDFDocumentProxy>, measure: Measure) {
  let document: Promise<PDFDocumentProxy>
  return async (request: Request): Promise<Reply | undefined> => {
    if (request.type === 'open') {
      document = Promise.resolve().then(() => open(request.bytes, request.password, request.size))
      // A rejected open belongs to the first page request, which arrives in a later task.
      void document.catch(() => {})
      return
    }
    const { n, mode } = request
    try {
      const pdf = await document
      const data = await readContent(pdf, n)
      if (mode === 'content') return { n, ...data }
      const { text, index } = indexed(data, measure)
      return { n, index, text: mode === 'text' ? text : undefined }
    } catch (error) {
      return { n, error: String(error) }
    }
  }
}
