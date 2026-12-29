import { expect, it, vi } from 'vitest'
import { layerGlyph } from './layer'
import { typeset } from './sample'

it('keeps linked text in run order, skipping empty items on each redraw', () => {
  const page = {
    glyphs: typeset(['[1]abc']), width: 100, height: 100,
    runs: [{ first: 0, offsets: [0, 1, 2] }, { first: 3, offsets: [0, 1, 2] }],
  }
  vi.stubGlobal('Node', { TEXT_NODE: 3 })
  try {
    for (const linked of [true, false]) {
      const link = { textContent: '[1]', role: linked ? null : 'presentation' }
      const word = { textContent: 'abc', role: 'presentation', parentNode: { className: 'markedContent' } }
      const start = { parentNode: word, nodeType: 3 }
      const divs = [link, { textContent: '' }, Object.assign(word, { firstChild: start })] as unknown as Node[]
      expect(layerGlyph(page, divs, start as unknown as Node, 1)).toBe(4)
    }
  } finally {
    vi.unstubAllGlobals()
  }
})
