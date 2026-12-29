import { drawsImage } from './scan'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import { type Measure, pageText, type PageText } from './glyphs'
import { indexPage, type PageIndex } from './pageIndex'

export type RangeRequest = { type: 'range'; id: number; begin: number; end: number }
export type RangeAnswer = { type: 'range'; id: number; bytes: Uint8Array }
export type Request = { type: 'open'; bytes: Uint8Array; size?: number; password?: string } | { type: 'page'; n: number; mode: 'index' | 'text' }
type Content = { scan?: boolean; content: Parameters<typeof pageText>[0]; viewport: Parameters<typeof pageText>[1] }
export type Read = { index: PageIndex; text?: PageText }
export type Reply = { n: number } & (Read | { error: string })

function indexed({ content, viewport, scan }: Content, measure: Measure) {
  const text = pageText(content, viewport, measure)
  const index = indexPage(text.glyphs)
  if (scan && !text.glyphs.some(glyph => glyph.text.trim())) index.scan = { width: text.width, height: text.height }
  return { text, index }
}

/** Keep pdf.js objects on their own thread. Only the text and the scale-one geometry cross over. */
async function readContent(pdf: PDFDocumentProxy, n: number, release: boolean): Promise<Content> {
  const page = await pdf.getPage(n)
  try {
    const content = await page.getTextContent({ includeMarkedContent: true, disableNormalization: true })
    const { width, height, transform } = page.getViewport({ scale: 1 })
    const blank = !content.items.some(item => 'str' in item && item.str.trim())
    const scan = blank && await drawsImage(page)
    return { content, scan, viewport: { width, height, transform } }
  } finally {
    if (release) page.cleanup()
  }
}

/** One page from a document that is open for drawing too: what it drew stays. */
export async function readHere(pdf: PDFDocumentProxy, n: number, measure: Measure) {
  return indexed(await readContent(pdf, n, false), measure)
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
      const { text, index } = indexed(await readContent(pdf, n, true), measure)
      return { n, index, text: mode === 'text' ? text : undefined }
    } catch (error) {
      return { n, error: String(error) }
    }
  }
}
