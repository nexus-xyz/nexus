// Keep parsing on the reader's thread small. Padding an entire column to match one huge cell
// would multiply the size of the input by the number of rows.
const LIMIT = 128 * 1024
const ROWS = 2_000
const skip = new Set(['script', 'style', 'template', 'noscript', 'head', 'title', 'iframe', 'object', 'video', 'audio'])
const blocks = new Set(['p', 'br', 'li', 'div', 'table', 'tr', 'pre', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6'])

// Only text leaves the detached document. An empty wrapper is silent. Media without words
// returns undefined so the caller can explain that the content is unavailable.
export function words(html: string): string | undefined {
  const body = new DOMParser().parseFromString(html.slice(0, LIMIT), 'text/html').body
  const lines: string[] = []
  const table: string[][] = []
  let row: string[] | undefined
  let count = 0
  let media = false
  let text = ''

  function flush() {
    const value = text.replace(/\s+/g, ' ').trim()
    if (value) lines.push(value)
    text = ''
  }
  function align() {
    const widths: number[] = []
    for (const cells of table) cells.forEach((cell, i) => {
      widths[i] = Math.max(widths[i] ?? 0, Math.min(cell.length, 80))
    })
    for (const cells of table) {
      lines.push(cells.map((cell, i) => i ? cell.padStart(widths[i]!) : cell.padEnd(widths[i]!)).join('  ').trimEnd())
    }
    table.length = 0
  }

  // Walk down and back up without recursion, even for thousands of nested tags.
  let node: Node | null = body.firstChild
  let leaving = false
  while (node && node !== body) {
    const element = node.nodeType === 1 ? node as Element : undefined
    const tag = element?.localName.toLowerCase() ?? ''
    let descend = !leaving
    if (!leaving && element?.hasAttribute('hidden')) descend = false
    else if (!leaving && tag === 'tr' && ++count > ROWS) {
      if (html.length > LIMIT) break
      descend = false
    } else if (!leaving && (skip.has(tag) || tag === 'img')) {
      if (['img', 'iframe', 'object', 'video', 'audio'].includes(tag)) media = true
      descend = false
    } else if (node.nodeType === 3) text += node.nodeValue
    else if (tag === 'tr') {
      if (leaving || !node.firstChild) row = undefined
      else {
        flush()
        row = []
        table.push(row)
      }
    } else if (row) {
      if (tag === 'td' || tag === 'th') {
        if (leaving || !node.firstChild) row.push(text.replace(/\s+/g, ' ').trim())
        text = ''
      } else if (blocks.has(tag)) text += ' '
    } else if (blocks.has(tag)) {
      flush()
      if (tag === 'table' && leaving) align()
    }
    if (descend && node.firstChild) {
      node = node.firstChild
      leaving = false
    } else {
      leaving = !node.nextSibling
      node = node.nextSibling ?? node.parentNode
    }
  }
  // A truncated fragment may end before its table closes.
  align()
  flush()
  if (html.length > LIMIT) lines.unshift(count > ROWS ? 'Only the first 2,000 table rows and part of this output are shown.' : 'Only the first part of this output is shown.')
  else if (count > ROWS) lines.unshift('Showing the first 2,000 of ' + count.toLocaleString('en-US') + ' table rows in this output.')
  return lines.join('\n') || (media ? undefined : '')
}
