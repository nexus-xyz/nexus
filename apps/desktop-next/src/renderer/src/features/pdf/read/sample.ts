import type { Glyph } from './glyphs'
import type { Page } from './text'

/** For tests: lines of type of 10 points, each letter 5 wide, at the heights given or 12 apart from 100. */
export function typeset(lines: readonly (string | [text: string, top: number, em?: number])[], left = 50): Glyph[] {
  let top = 88
  return lines.flatMap((line) => {
    const [text, at, em = 10] = typeof line === 'string' ? [line, top + 12] : line
    top = at
    return [...text].map((letter, n): Glyph => ({ text: letter, em, box: [left + n * em * 0.5, at, left + (n + 1) * em * 0.5, at + em * 0.96] }))
  })
}
export const sheet = (...lines: Parameters<typeof typeset>[0]): Page => ({ glyphs: typeset(lines), height: 800 })
