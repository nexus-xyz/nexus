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

// A long paste can exceed the engine's pattern limit. Match the rest at the exact
// end of the first piece. Split before escaping and never split a Unicode character.
export function pattern(words: string) {
  const clean = words.trim().replace(/\s+/g, ' ')
  const pieces = clean.match(/.{1,1024}/gu) ?? []
  const expressions = pieces.map((piece, i) => new RegExp(piece.replace(/[.*+?^$(){}|[\]\\]/g, '\\$&').replace(/ /g, '\\s+'), i ? 'iuy' : 'giu'))
  return function* (text: string) {
    const first = expressions[0]
    if (!first || clean.length > text.length) return
    first.lastIndex = 0
    candidates: for (let match = first.exec(text); match; match = first.exec(text)) {
      for (let i = 1; i < expressions.length; i++) {
        const next = expressions[i]!
        next.lastIndex = first.lastIndex
        if (!next.test(text)) {
          // A later, overlapping start may still match the whole paste.
          first.lastIndex = match.index + (text.codePointAt(match.index)! > 0xffff ? 2 : 1)
          continue candidates
        }
        first.lastIndex = next.lastIndex
      }
      yield { start: match.index, end: first.lastIndex }
    }
  }
}

export function find(sections: Section[], words: string): Matches {
  const hits: Hit[] = []
  if (!words.trim()) return { hits, more: false }
  const query = pattern(words)
  for (const { cell, output, text } of sections) {
    for (const { start, end } of query(text)) {
      if (hits.length === LIMIT) return { hits, more: true }
      const excerpt = output < 0 ? undefined : text.slice(Math.max(0, start - 100), Math.min(start + 2048, end + 100))
      hits.push({ cell, output, length: text.length, start, end, excerpt })
    }
  }
  return { hits, more: false }
}
