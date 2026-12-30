import { createCanvas } from '@napi-rs/canvas'
import { OPS, type PDFPageProxy } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { pdfOcr } from '../../src/main/pdfOcr'
import { drawsImage } from '../../src/renderer/src/features/pdf/read/scan'
import { SCAN_SCALE, SCAN_SIDE } from '../../src/renderer/src/features/pdf/read/ocrText'
import type { PageText } from '../../src/renderer/src/features/pdf/read/glyphs'
import type { Block, PageTruth, Rect } from './truth'

const recognize = process.env.PDF_OCR && pdfOcr(process.env.PDF_OCR)

/** Use Vision's original words as the reference for selection and search on scans.
 * This checks how the reader handles recognition, not Vision's accuracy. */
export async function scanPage(page: PDFPageProxy, native: PageText) {
  if (!recognize || native.glyphs.some(glyph => glyph.text.trim())) return
  if (!(await drawsImage(page, OPS))) return
  const { width, height } = native
  const viewport = page.getViewport({ scale: Math.min(SCAN_SCALE, SCAN_SIDE / Math.max(width, height)) })
  const canvas = createCanvas(Math.ceil(viewport.width), Math.ceil(viewport.height))
  await page.render({ canvas: canvas as unknown as HTMLCanvasElement, viewport, background: 'white' }).promise
  // This runner keeps no disk cache.
  const lines = await recognize({ key: '1-' + '0'.repeat(32), page: page.pageNumber, width: canvas.width, height: canvas.height, png: canvas.toBuffer('image/png') })
  if (!lines) return
  const rect = ([l, t, r, b]: Rect): Rect => [l * width, t * height, r * width, b * height]
  const blocks: Block[] = []
  for (const line of lines) {
    const box = rect(line.box)
    const previous = blocks.at(-1)
    const gap = previous && box[1] - previous.rect[3]
    const block: Block = previous && gap !== undefined && gap >= -2 && gap <= box[3] - box[1] && box[0] < previous.rect[2] && previous.rect[0] < box[2]
      ? previous : { rect: box, lines: [] }
    if (block !== previous) blocks.push(block)
    block.rect = [Math.min(block.rect[0], box[0]), block.rect[1], Math.max(block.rect[2], box[2]), box[3]]
    block.lines.push({ rect: box, words: line.words.map(word => ({ text: word.text, rect: rect(word.box) })) })
  }
  const reference: PageTruth = { size: [width, height], blocks, plain: lines.map(line => line.text).join(' ') }
  return { lines, reference }
}
