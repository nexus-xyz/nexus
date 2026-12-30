import { drawsImage } from './scan'
import { cachedIdentity, saveIdentity } from './alias'
import { cachedIndex, cachedMarks, saveIndex, saveMarks } from '../cache'
import { pageText } from './glyphs'
import { idOf, keyOf } from './key'
import { marksIn, type OtherMark } from './marks'
import { INDEX_FORMAT, indexForReader, type PageIndex } from './pageIndex'

export async function hasIndex(sha256: string) {
  return (await cachedIdentity(sha256))?.indexed === INDEX_FORMAT
}

export async function indexPdf(bytes: Uint8Array, sha256: string, signal: AbortSignal, idle: () => Promise<void>) {
  await idle()
  const key = await keyOf(bytes)
  await idle()
  // The reader may have filled either cache already.
  const cached = await cachedIndex(key)
  let complete = true
  const needText = !cached?.length || !cached.every(Boolean)
  await idle()
  const needMarks = !(await cachedMarks(key))
  if (needText || needMarks) {
    const { measure, openPdf } = await import('../file')
    await idle()
    const file = openPdf(bytes)
    signal.addEventListener('abort', file.close, { once: true })
    try {
      const pdf = await file.pdf
      if (needText) {
        const pages: PageIndex[] = []
        for (let n = 1; n <= pdf.numPages; n++) {
          await idle()
          const page = await pdf.getPage(n)
          await idle()
          const content = await page.getTextContent({ includeMarkedContent: true, disableNormalization: true })
          await idle()
          const text = pageText(content, page.getViewport({ scale: 1 }), measure)
          await idle()
          if (!text.glyphs.some(glyph => glyph.text.trim()) && await drawsImage(page)) {
            page.cleanup()
            break
          }
          pages.push(indexForReader(text))
          page.cleanup()
        }
        await idle()
        if (pages.length === pdf.numPages) await saveIndex(key, pages)
        else complete = false
      }
      if (needMarks) {
        const marks: OtherMark[] = []
        for (let n = 1; n <= pdf.numPages; n++) {
          await idle()
          for (const mark of await marksIn(pdf, () => signal.aborted, { from: n, to: n })) marks.push(mark)
        }
        await idle()
        await saveMarks(key, marks)
      }
    } finally {
      signal.removeEventListener('abort', file.close)
      if (!signal.aborted) file.close()
    }
  }
  await idle()
  await saveIdentity(sha256, { key, id: idOf(bytes), indexed: complete ? INDEX_FORMAT : undefined })
}
