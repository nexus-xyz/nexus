import type { OcrLine } from '@shared/pdfOcr'
import { letters, type Measure, type PageText } from './glyphs'

export const SCAN_SCALE = 2
export const SCAN_SIDE = 4096
const EM_SHARE = 0.8

/** Vision saw the rotated page. Its top left is already the reader's top left. */
export function ocrText(lines: OcrLine[], { width, height }: Pick<PageText, 'width' | 'height'>, measure: Measure): PageText {
  const glyphs: PageText['glyphs'] = []
  const runs: PageText['runs'] = []
  for (const line of lines) {
    const first = glyphs.length
    const offsets: number[] = []
    let offset = 0
    const em = (line.box[3] - line.box[1]) * height * EM_SHARE
    for (const word of line.words.length ? line.words : [line]) {
      if (!word.text.trim()) continue
      const [left, top, right, bottom] = word.box
      let x = left * width
      if (glyphs.length > first) {
        offsets.push(offset++)
        glyphs.push({ text: ' ', em, box: [Math.min(x, glyphs.at(-1)!.box[2]), top * height, x, bottom * height] })
      }
      const parts = letters(word.text)
      const widths = parts.map(letter => measure(letter, 'sans-serif'))
      const sum = widths.reduce((a, b) => a + b, 0)
      for (const [n, text] of parts.entries()) {
        const start = x
        x += (right - left) * width * (sum ? widths[n]! / sum : 1 / parts.length)
        offsets.push(offset)
        glyphs.push({ text, em, box: [start, top * height, x, bottom * height] })
        offset += text.length
      }
    }
    if (offsets.length) runs.push({ first, offsets })
  }
  return { width, height, glyphs, runs }
}

/** A separate layer survives pdf.js finishing its empty layer and goes away with the page on reset. */
export function scanLayer(div: HTMLElement, text: PageText, measure: Measure) {
  if (!text.runs.length || div.querySelector('.ocrLayer')) return
  const layer = document.createElement('div')
  layer.className = 'textLayer ocrLayer'
  for (const run of text.runs) {
    const glyphs = text.glyphs.slice(run.first, run.first + run.offsets.length)
    const [left, top, , bottom] = glyphs[0]!.box
    const width = glyphs.at(-1)!.box[2] - left
    const span = document.createElement('span')
    span.setAttribute('role', 'presentation')
    span.textContent = glyphs.map(glyph => glyph.text).join('')
    span.style.left = left / text.width * 100 + '%'
    span.style.top = top / text.height * 100 + '%'
    const size = Math.max(bottom - top, 0.01)
    span.style.setProperty('--font-height', size + 'px')
    // The reader's ruler measures at 30px.
    const natural = glyphs.reduce((sum, glyph) => sum + measure(glyph.text, 'sans-serif'), 0) * size / 30
    span.style.setProperty('--scale-x', String(natural ? width / natural : 1))
    layer.append(span)
  }
  div.append(layer)
}
