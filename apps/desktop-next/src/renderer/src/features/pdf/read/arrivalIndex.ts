import { isNotesKey } from '@shared/pdfNotes'
import { call } from '@/services/platform'
import { cachedIndex, cachedMarks, saveIndex, saveMarks } from '../cache'
import { pageText } from './glyphs'
import { keyOf } from './key'
import { marksIn, type OtherMark } from './marks'
import { INDEX_FORMAT, indexForReader, type PageIndex } from './pageIndex'

const alias = (sha256: string) => ({ key: 'sha-' + sha256, part: 'alias' as const, version: INDEX_FORMAT })

export async function hasIndex(sha256: string) {
  const bytes = await call('app.pdf.cacheGet', alias(sha256))
  return !!bytes && isNotesKey(new TextDecoder().decode(bytes))
}

export async function indexPdf(bytes: Uint8Array, sha256: string, signal: AbortSignal, idle: () => Promise<void>) {
  await idle()
  const key = await keyOf(bytes)
  await idle()
  // The reader may have finished first, without writing an alias.
  const cached = await cachedIndex(key)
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
          pages.push(indexForReader(text))
          page.cleanup()
        }
        await idle()
        await saveIndex(key, pages)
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
  await call('app.pdf.cachePut', { ...alias(sha256), bytes: new TextEncoder().encode(key) })
}
