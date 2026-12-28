import type { Row } from './timeline'

const plain = (text: string) => text.replace(/\s+/g, ' ').trim()

/**
 * The key of the last message that has `part` of a text in it. Gateway cuts such a part out of a message: its white space
 * is one space, and `…` stands where it is cut. `later`: so many messages after it have the part too.
 */
export function rowSaying(rows: readonly Row[], part: string, later = 0): string | undefined {
  const words = plain(part.replace(/^…|…$/g, ''))
  let left = later
  return words ? rows.findLast((row) => (row.kind === 'user' || row.kind === 'text') && plain(row.text).includes(words) && left-- === 0)?.key : undefined
}
