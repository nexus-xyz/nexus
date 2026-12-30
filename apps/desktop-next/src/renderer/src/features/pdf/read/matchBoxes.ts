import { type Blocks, spanBoxes } from './blocks'
import { type Matches, onPage } from './find'
import type { Box, PageText } from './glyphs'

/** Group the page's matches by tint, with the current match last. */
export function matchBoxes(text: PageText, blocks: Blocks | undefined, matches: Matches, page: number) {
  const boxes: [Box[], Box[]] = [[], []]
  const { from, hits } = onPage(matches, page)
  hits.forEach((hit, n) => {
    const tint = boxes[from + n === matches.current ? 1 : 0]
    for (const box of spanBoxes((text.forFind ?? text).glyphs, blocks, hit.first, hit.last)) {
      if (text.forFind) tint.push([text.width - box[3], box[0], text.width - box[1], box[2]])
      else tint.push(box)
    }
  })
  return boxes
}
