import { plain, type Section } from './find'
import type { Cell, Output } from './notebook'
import { words } from './output/words'
import { splitProse, type Part } from './prose'
import { rendered, source } from './rendered'

// The Markdown parser and the HTML fallback need the DOM, so all of this stays off the worker.
// Pause even inside a single cell with many HTML outputs. Only text crosses to the worker.
export function* parts(cells: readonly Cell[], extract = words): Generator<Section> {
  for (const entry of cells) {
    if (entry.kind === 'broken') continue
    const cell = entry.at - 1
    if (entry.kind === 'markdown') yield { cell, output: -1, text: prose(entry.source, extract) }
    else yield { cell, output: -1, text: entry.source }
    if (entry.kind !== 'code') continue
    for (const [output, item] of entry.outputs.entries()) {
      if (item.kind === 'markdown') yield { cell, output, text: rendered(item.text), drawn: true }
      else yield { cell, output, text: outputText(item, extract) }
    }
  }
}

function outputText(item: Exclude<Output, { kind: 'markdown' }>, extract: typeof words) {
  switch (item.kind) {
    case 'text': return item.text
    case 'error': return item.trace || [item.name, item.message].filter(Boolean).join(': ') || 'Error'
    case 'html': return item.plain?.trim() ? item.plain : extract(item.html) ?? ''
    case 'latex': return item.plain || item.tex
    default: return item.plain ?? ''
  }
}

// The parts that a Markdown cell draws. A picture draws no words.
function prose(text: string, extract: typeof words) {
  const whole = source(text)
  if (whole !== undefined) return whole
  function drawn(part?: Part): string {
    if (part?.kind === 'markdown') return part.plain ? part.text : rendered(part.text, index => drawn(part.inner?.[index]))
    return part?.kind === 'html' ? plain(extract(part.html) ?? '') : ''
  }
  return splitProse(text, new Map()).map(drawn).filter(Boolean).join('\n')
}
