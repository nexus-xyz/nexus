import { terminal } from './output/ansi'

export interface Section {
  cell: number
  output: number // -1 for the source
  text: string
  /** The text already reads as it is drawn. Other outputs still hold terminal codes. */
  drawn?: boolean
}

export interface Hit extends Pick<Section, 'cell' | 'output'> {
  length: number
  start: number
  end: number
  excerpt?: string
}

export interface Matches {
  hits: Hit[]
  more: boolean
}

export const LIMIT = 5000
// Bound the pattern compiled on the reader thread when marking prose after a long paste.
export const MAX_QUERY = 1000

export function indexText(parts: Iterable<Section>) {
  const sections: Section[] = []
  for (const { cell, output, text, drawn } of parts) {
    const read = drawn || output < 0 ? text : plain(text)
    if (read) sections.push({ cell, output, text: read })
  }
  return sections
}

export const plain = (text: string) => terminal(text).map(run => run.text).join('')

export function pattern(words: string) {
  return new RegExp(words.trim().replace(/[.*+?^$(){}|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s+'), 'giu')
}

export function find(sections: Section[], words: string): Matches {
  const hits: Hit[] = []
  if (words.length > MAX_QUERY || !words.trim()) return { hits, more: false }
  const query = pattern(words)
  for (const { cell, output, text } of sections) {
    for (const match of text.matchAll(query)) {
      if (hits.length === LIMIT) return { hits, more: true }
      const start = match.index
      const end = start + match[0].length
      const excerpt = text.slice(Math.max(0, start - 100), Math.min(start + 2048, end + 100))
      hits.push({ cell, output, length: text.length, start, end, excerpt })
    }
  }
  return { hits, more: false }
}
