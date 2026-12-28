import { list, num, obj, str } from '../read'
import type { BoardShape, DocBlock, Preview, SheetCell } from '../library'

// The first of what is in a page, small enough for a card: a few blocks of a doc, a corner of a sheet, the shapes of a
// whiteboard. Only words and numbers leave here, never HTML.

const BLOCKS = 16
const LONG = 260
const ROWS = 11
const COLUMNS = 6
const SHAPES = 160

const cut = (text: string, most = LONG) => (text.length > most ? `${[...text.slice(0, most)].join('')}…` : text)
/** The words of a line, without what Markdown puts around them. */
const plain = (text: string) =>
  text
    .replace(/<[^>\n]{0,400}>/g, '')
    .replace(/!\[([^\]\n]*)\]\([^)\n]*\)/g, '$1')
    .replace(/\[([^\]\n]*)\]\([^)\n]*\)/g, '$1')
    .replace(/(\*\*|__|~~|`)/g, '')
    .replace(/(^|[\s(])[*_](\S(?:[^*_\n]*\S)?)[*_](?=$|[\s).,:;!?])/g, '$1$2')
    .replace(/\\([\\`*_{}[\]()#+.!|-])/g, '$1')
    .trim()

export function docOf(source: string): Preview | null {
  const blocks: DocBlock[] = []
  let code = false
  /** The lines of one paragraph are one. */
  let open = false
  const add = (is: DocBlock['is'], text: string) => (is === 'line' || text) && blocks.push({ is, text: cut(text) })
  const text = source.slice(0, 20_000).replace(/^\uFEFF?---\r?\n[\s\S]*?\r?\n---\r?\n/, '').replace(/<!--[\s\S]*?-->/g, '')
  for (const raw of text.split(/\r?\n/)) {
    if (blocks.length >= BLOCKS) break
    const line = raw.trim()
    const was = open
    open = false
    if (/^(```|~~~)/.test(line)) code = !code
    else if (code) add('code', raw.trimEnd())
    else if (!line) continue
    else if (/^([-*_])(\s*\1){2,}$/.test(line)) add('line', '')
    else if (/^#{1,6}\s/.test(line)) add(/^#\s/.test(line) ? 'h1' : 'h2', plain(line.replace(/^#+\s+/, '').replace(/\s+#+$/, '')))
    else if (/^\|?[\s:|-]+\|[\s:|-]*$/.test(line)) continue
    else if (line.startsWith('|')) add('row', plain(line.replace(/^\||\|$/g, '')).split('|').map((one) => one.trim()).join('  |  '))
    else if (/^>/.test(line)) add('quote', plain(line.replace(/^[>\s]+/, '')))
    else if (/^([-*+]|\d+[.)])\s/.test(line)) add('li', plain(line.replace(/^([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?/, '')))
    else {
      const last = blocks.at(-1)
      if (was && last?.is === 'p') last.text = cut(`${last.text} ${plain(line)}`)
      else add('p', plain(line))
      open = true
    }
  }
  return blocks.length ? { kind: 'doc', blocks } : null
}

/** A number as the sheet's own page writes it, near enough for a card. */
function numberOf(value: number, format: Record<string, unknown>): string {
  const digits = num(format.decimals)
  const to = (usual: number) => ({ minimumFractionDigits: Math.min(digits ?? usual, 10), maximumFractionDigits: Math.min(digits ?? Math.max(usual, 2), 10) })
  if (format.number === 'percent') return new Intl.NumberFormat('en-US', { style: 'percent', ...to(0) }).format(value)
  if (format.number === 'currency') return new Intl.NumberFormat('en-US', { style: 'currency', currency: /^[A-Z]{3}$/.test(str(format.currency)) ? str(format.currency) : 'USD', ...to(value % 1 ? 2 : 0) }).format(value)
  if (format.number === 'number') return new Intl.NumberFormat('en-US', to(0)).format(value)
  return String(value)
}

export function sheetOf(source: unknown): Preview | null {
  const cells = list(obj(source).tabs).map((tab) => obj(tab.cells)).find((all) => Object.keys(all).length)
  if (!cells) return null
  const rows: SheetCell[][] = []
  let [last, wide] = [0, 0]
  for (let row = 1; row <= ROWS; row++) {
    const line = Array.from({ length: COLUMNS }, (_, at): SheetCell => {
      const cell = obj(cells[`${String.fromCharCode(65 + at)}${row}`])
      const { value } = cell
      const format = obj(cell.format)
      const formula = !!str(cell.formula)
      const text = formula ? '' : typeof value === 'number' ? numberOf(value, format) : typeof value === 'string' ? cut(value, 60) : typeof value === 'boolean' ? String(value).toUpperCase() : ''
      if (text || formula) [last, wide] = [row, Math.max(wide, at + 1)]
      return { text, ...(typeof value === 'number' && { number: true as const }), ...(format.bold === true && { bold: true as const }), ...(formula && { formula: true as const }) }
    })
    rows.push(line)
  }
  // A small table still looks like a sheet.
  return last ? { kind: 'sheet', rows: rows.slice(0, Math.max(last, 10)).map((line) => line.slice(0, Math.max(wide, 4))) } : null
}

const KINDS = ['rect', 'ellipse', 'diamond', 'sticky', 'text', 'frame'] as const

export function boardOf(source: unknown): Preview | null {
  const all = obj(obj(source).shapes)
  const placed = (id: string): [number, number, number, number] | undefined => {
    const shape = obj(Object.hasOwn(all, id) ? all[id] : undefined)
    const at = [num(shape.x), num(shape.y), num(shape.w) ?? 0, num(shape.h) ?? 0]
    return at[0] === undefined || at[1] === undefined ? undefined : (at as [number, number, number, number])
  }
  const middle = ([x, y, w, h]: [number, number, number, number]): [number, number] => [x + w / 2, y + h / 2]
  /** Where the way from the middle of `box` to `to` leaves it. */
  const edge = (box: [number, number, number, number], to: [number, number]): [number, number] => {
    const [x, y] = middle(box)
    const [dx, dy] = [to[0] - x, to[1] - y]
    const part = Math.min(dx ? box[2] / 2 / Math.abs(dx) : Infinity, dy ? box[3] / 2 / Math.abs(dy) : Infinity, 1)
    return [x + dx * part, y + dy * part]
  }
  const end = (value: unknown): [number, number, number, number] | undefined => {
    const { shape, x, y } = obj(value)
    if (typeof shape === 'string') return placed(shape)
    return num(x) === undefined || num(y) === undefined ? undefined : [num(x)!, num(y)!, 0, 0]
  }
  const order = (a: [string, unknown], b: [string, unknown]) => {
    const [x, y] = [str(obj(a[1]).z), str(obj(b[1]).z)]
    return x < y ? -1 : x > y ? 1 : a[0] < b[0] ? -1 : 1
  }
  const shapes: BoardShape[] = []
  for (const [id, value] of Object.entries(all).sort(order)) {
    if (shapes.length >= SHAPES) break
    const shape = obj(value)
    const look = { color: str(shape.color), fill: str(shape.fill) || undefined, size: str(shape.size) || undefined }
    if (shape.type === 'connector') {
      const [from, to] = [end(shape.from), end(shape.to)]
      if (!from || !to) continue
      const line = [edge(from, middle(to)), edge(to, middle(from))]
      shapes.push({ is: 'line', at: boxOf(line), ...look, line, ...(shape.arrows !== 'none' && { arrow: true as const }) })
      continue
    }
    const at = placed(id)
    if (!at) continue
    if (shape.type === 'stroke') {
      const points = Array.isArray(shape.points) ? shape.points : []
      const step = Math.max(1, Math.ceil(points.length / 2 / 60))
      const line: [number, number][] = []
      for (let n = 0; n + 1 < points.length; n += 2 * step) line.push([at[0] + (num(points[n]) ?? 0), at[1] + (num(points[n + 1]) ?? 0)])
      if (line.length > 1) shapes.push({ is: 'line', at: boxOf(line), ...look, line })
      continue
    }
    const is = KINDS.find((one) => one === shape.type)
    if (is) shapes.push({ is, at, ...look, ...(str(shape.text) && { text: cut(str(shape.text), 120) }) })
  }
  return shapes.length ? { kind: 'board', box: boxOf(shapes.flatMap(({ at: [x, y, w, h] }): [number, number][] => [[x, y], [x + w, y + h]])), shapes } : null
}

function boxOf(points: readonly [number, number][]): [number, number, number, number] {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity]
  for (const [x, y] of points) [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x), Math.max(bottom, y)]
  return [left, top, right - left, bottom - top]
}
