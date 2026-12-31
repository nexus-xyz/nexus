import { clean, notShown, sourceName } from './notShown'

// Keep parsing on the reader's thread small. Padding an entire column to match one huge cell
// would multiply the size of the input by the number of rows.
const LIMIT = 128 * 1024
const ROWS = 2_000
const skip = new Set(['script', 'style', 'template', 'noscript', 'head', 'title', 'iframe', 'object', 'video', 'audio'])
const blocks = new Set(['p', 'br', 'li', 'div', 'table', 'tr', 'pre', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6'])

// A link stays text, so its address follows the words. Undefined: nothing to add.
function address(link: Element) {
  const href = link.getAttribute('href') ?? ''
  const said = link.textContent!.replace(/\s+/g, ' ').trim()
  if (!said || !URL.canParse(href)) return
  const url = new URL(href)
  if (!['http:', 'https:', 'mailto:'].includes(url.protocol)) return
  url.username = ''
  url.password = ''
  const bare = url.href.replace(/^(https?:\/\/|mailto:)/, '').replace(/\/$/, '')
  if (said.replace(/\/$/, '') === bare || (URL.canParse(said) && new URL(said).href === url.href)) return
  return '(' + clean(url.href, 120) + ')'
}

// An override left open in the words would also reorder the address after them.
const unordered = (text: string) => text.replace(/[\u202a-\u202e\u2066-\u2069]/g, '')

// Only text leaves the detached document. Keep the notice separate from searchable text.
export function words(html: string): string | undefined {
  return readHtml(html).text
}

export function readHtml(html: string) {
  const body = new DOMParser().parseFromString(html.slice(0, LIMIT), 'text/html').body
  const lines: string[] = []
  const table: string[][] = []
  let row: string[] | undefined
  // Addresses in a cell would widen its whole column, so a row's addresses follow its last one.
  const links = new Map<string[], string[]>()
  let count = 0
  let notice: string | undefined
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
      const line = cells.map((cell, i) => i ? cell.padStart(widths[i]!) : cell.padEnd(widths[i]!)).join('  ')
      const after = links.get(cells)
      lines.push(after ? unordered(line) + '  ' + after.join(' ') : line.trimEnd())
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
      if (!notice && element && ['img', 'iframe', 'object', 'video', 'audio'].includes(tag)) {
        const kind = tag === 'img' ? 'image' : tag === 'video' || tag === 'audio' ? tag : 'embedded page'
        const src = element.getAttribute(tag === 'object' ? 'data' : 'src') || element.getElementsByTagName('source')[0]?.getAttribute('src')
        notice = notShown(kind, sourceName(src ?? ''))
      }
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
    const to = leaving && tag === 'a' ? address(element!) : undefined
    if (to && row) links.set(row, [...links.get(row) ?? [], to])
    else if (to) text = unordered(text) + ' ' + to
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
  return { text: lines.join('\n') || (notice ? undefined : ''), notice }
}
