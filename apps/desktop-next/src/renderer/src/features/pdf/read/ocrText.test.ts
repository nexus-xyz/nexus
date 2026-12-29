import { expect, it } from 'vitest'
import type { OcrLine } from '@shared/pdfOcr'
import { Blocks } from './blocks'
import { glyphAtOffset } from './glyphs'
import { ocrText } from './ocrText'
import { indexPage } from './pageIndex'

const size = { width: 100, height: 200 }
function line(text: string, box: OcrLine['box']): OcrLine {
  return { text, box, words: [{ text, box }], confidence: 1 }
}

it('splits word boxes by measured width and inserts a searchable blank', () => {
  const row = line('Wi Café', [0, 0, 1, 0.1])
  row.words = [{ text: 'Wi', box: [0, 0, 0.3, 0.1] }, { text: 'Café', box: [0.4, 0, 1, 0.1] }]
  const { glyphs } = ocrText([row], size, c => c === 'W' ? 2 : 1)
  expect(glyphs.slice(0, 3).map(g => g.box)).toEqual([[0, 0, 20, 20], [20, 0, 30, 20], [30, 0, 40, 20]])
  expect(indexPage(glyphs).folded).toBe('wi cafe')
})

it('uses rotated dimensions once and keeps emoji and combining accents at DOM offsets', () => {
  const text = ocrText([line('😀a', [0.25, 0, 0.75, 0.1]), line('éb', [0, 0.2, 1, 0.3])], { width: 200, height: 100 }, () => 1)
  expect(text.glyphs[0]!.box).toEqual([50, 0, 100, 10])
  expect(text.glyphs.map(g => g.text)).toEqual(['😀', 'a', 'é', 'b'])
  expect(glyphAtOffset(text, 0, 2)).toBe(1)
  expect(glyphAtOffset(text, 1, 2)).toBe(3)
})

it('reads the left column first through Blocks', () => {
  const rows = [0.55, 0.1].flatMap(x => Array.from({ length: 5 }, (_, i) =>
    line((x > 0.5 ? 'Right' : 'Left') + ' column has a sentence here.', [x, 0.1 + i * 0.02, x + 0.35, 0.115 + i * 0.02])))
  const { glyphs } = ocrText(rows, { width: 600, height: 800 }, () => 1)
  const blocks = Blocks.of(glyphs)
  expect(blocks.empty).toBe(false)
  expect(indexPage(glyphs, blocks).text).toMatch(/^Left.*Right/)
})
