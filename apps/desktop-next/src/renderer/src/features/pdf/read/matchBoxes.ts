import { type Blocks, spanBoxes } from './blocks'
import { type Matches, onPage } from './find'
import type { Box, Glyph } from './glyphs'

/** Group the page's matches by tint, with the current match last. */
export function matchBoxes(glyphs: readonly Glyph[], blocks: Blocks | undefined, matches: Matches, page: number) {
  const boxes: [Box[], Box[]] = [[], []]
  const { from, hits } = onPage(matches, page)
  hits.forEach((hit, n) => {
    const tint = boxes[from + n === matches.current ? 1 : 0]
    for (const box of spanBoxes(glyphs, blocks, hit.first, hit.last)) tint.push(box)
  })
  return boxes
}
