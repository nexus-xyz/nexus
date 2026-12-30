import { words } from './output/words'
import type { Cell, Output } from './notebook'
import { terminal } from './output/ansi'

export interface Section {
  cell: number
  output: number // -1 for the source
  text: string
}

export interface Hit extends Omit<Section, 'text'> {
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

// Pause even inside a single cell with many HTML outputs. Only text crosses to the worker.
export function* parts(cells: readonly Cell[], extract = words): Generator<Section> {
  for (const entry of cells) {
    if (entry.kind === 'broken') continue
    const cell = entry.at - 1
    yield { cell, output: -1, text: entry.source }
    if (entry.kind !== 'code') continue
    for (const [output, item] of entry.outputs.entries()) {
      yield { cell, output, text: outputText(item, extract) }
    }
  }
}

function outputText(item: Output, extract: typeof words) {
  switch (item.kind) {
    case 'text': case 'markdown': return item.text
    case 'error': return item.trace || [item.name, item.message].filter(Boolean).join(': ') || 'Error'
    case 'html': return item.plain?.trim() ? item.plain : extract(item.html) ?? ''
    case 'latex': return item.plain || item.tex
    default: return item.plain ?? ''
  }
}

export function indexText(parts: Iterable<Section>) {
  const sections: Section[] = []
  for (const part of parts) {
    const text = part.output < 0 ? part.text : terminal(part.text).map(run => run.text).join('')
    if (text) sections.push({ ...part, text })
  }
  return sections
}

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
      const excerpt = output < 0 ? undefined : text.slice(Math.max(0, start - 100), Math.min(start + 2048, end + 100))
      hits.push({ cell, output, length: text.length, start, end, excerpt })
    }
  }
  return { hits, more: false }
}
