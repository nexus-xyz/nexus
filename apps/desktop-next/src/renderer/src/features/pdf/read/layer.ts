import { glyphAtOffset, type PageText } from './glyphs'

// PDF.js removes the role from linked spans. Its div list stays in item order across
// links and marked content. Each new rendering has its own list.
const layers = new WeakMap<readonly Node[], Map<Node, number>>()

export function layerGlyph(text: PageText, divs: readonly Node[], node: Node, offset: number): number {
  let runs = layers.get(divs)
  if (!runs) {
    runs = new Map()
    for (const div of divs) if (div.textContent) runs.set(div, runs.size)
    layers.set(divs, runs)
  }
  for (let span: Node | null = node; span; span = span.parentNode) {
    const run = runs.get(span)
    if (run === undefined) continue
    // Search can split the run into text nodes and nested highlights.
    if (node !== span.firstChild || node.nodeType !== Node.TEXT_NODE) {
      const prefix = document.createRange()
      prefix.setStart(span, 0)
      prefix.setEnd(node, offset)
      offset = prefix.toString().length
    }
    return glyphAtOffset(text, run, offset)
  }
  // A boundary between runs, including the end of a marked-content wrapper.
  const point = document.createRange()
  point.setStart(node, offset)
  point.collapse(true)
  for (const [span, run] of runs) if (point.comparePoint(span, 0) > 0) return glyphAtOffset(text, run, 0)
  return text.glyphs.length
}
