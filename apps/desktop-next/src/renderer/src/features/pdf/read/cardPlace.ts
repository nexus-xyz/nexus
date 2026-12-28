import type { Pair } from '@shared/pdfNotes'
import type { Box, Glyph } from './glyphs'

// Where the card of a new note on a passage goes: beside it in a margin, above it or below, where it covers the fewest
// letters and none of the passage. It keeps that distance from then on (nexus #2895).

const GAP = 6

export function cardPlace({ first, bottom, glyphs, page: [width, height] }: { first: Box; bottom: number; glyphs: readonly Glyph[]; page: Pair }, [wide, tall]: Pair): Pair {
  const [left, top, right, end] = first
  const [from, to] = glyphs.reduce(([l, r], { box }) => [Math.min(l, box[0]), Math.max(r, box[2])] as const, [left, right] as const)
  const covers = (x: number, y: number) => ([l, t, r, b]: Box) => l < x + wide && r > x && t < y + tall && b > y
  const places: Pair[] = [
    [to + GAP, top],
    [from - GAP - wide, top],
    [left, top - GAP - tall],
    [left, bottom + GAP],
  ]
  const scored = places.map(([x, y]) => {
    const at: Pair = [Math.max(Math.min(x, width - wide), 0), Math.max(Math.min(y, height - tall), 0)]
    const over = covers(...at)
    return { at, on: over(first) || (bottom > end && over([from, end, to, bottom])), letters: glyphs.filter(({ box }) => over(box)).length }
  })
  const best = scored.reduce((a, b) => (Number(b.on) - Number(a.on) || b.letters - a.letters) < 0 ? b : a)
  return [best.at[0] - left, best.at[1] - top]
}
