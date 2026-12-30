import { computeSheet, formatCellValue, parseInput, type Sheet, SHEET_LIMITS, type SheetCell, type SheetTab } from '@shared/nexus-kit/sheet'
import { addressOf, cellAt, isFilled } from '../edit/sheet/places'
import { cleanName, type Read } from './read'

// A tab of a sheet as a CSV file, and a CSV file as a sheet.

/** A spreadsheet that opens the file takes words that begin like this for a formula, and runs it. */
const RUNS = /^[=+\-@\t\r]/
const quoted = (words: string) => (/[",\r\n]|^\s|\s$/.test(words) ? `"${words.replace(/"/g, '""')}"` : words)

/** Its cells as they are on screen. */
export function writeCsv(sheet: Sheet, tab: SheetTab): string {
  const values = computeSheet(sheet)
  const last = lastOf(tab)
  const lines: string[] = []
  for (let row = 1; row <= last.row; row++) {
    const line: string[] = []
    for (let column = 1; column <= last.column; column++) {
      const at = { row, column }
      const cell = cellAt(tab, at)
      const value = cell ? values.value(tab.id, addressOf(at)) : null
      const words = formatCellValue(value, cell?.format)
      line.push(quoted(typeof value === 'string' && RUNS.test(words) ? `'${words}` : words))
    }
    lines.push(`${line.join(',')}\r\n`)
  }
  // Without the mark at its start Excel takes the letters for others.
  return `\ufeff${lines.join('')}`
}
/** The last row and column that hold something: a color alone is nothing in a CSV file. */
function lastOf(tab: SheetTab) {
  const last = { row: 0, column: 0 }
  for (const [address, cell] of Object.entries(tab.cells ?? {})) {
    if (!isFilled(cell)) continue
    const letters = address.replace(/\d+/, '')
    last.row = Math.max(last.row, Number(address.slice(letters.length)))
    last.column = Math.max(last.column, [...letters].reduce((sum, letter) => sum * 26 + letter.charCodeAt(0) - 64, 0))
  }
  return last
}

/** What is between the fields: the one that the first line has the most of. */
export function separatorOf(text: string): string {
  const counts = new Map([[',', 0], [';', 0], ['\t', 0]])
  let inside = false
  for (const letter of text) {
    if (letter === '"') inside = !inside
    else if (!inside && (letter === '\n' || letter === '\r')) break
    else if (!inside && counts.has(letter)) counts.set(letter, counts.get(letter)! + 1)
  }
  return [...counts].reduce((best, one) => (one[1] > best[1] ? one : best))[0]
}
export function* linesOf(text: string, separator: string): Generator<string[]> {
  let [line, field, at]: [string[], string, number] = [[], '', 0]
  while (at < text.length) {
    if (field === '' && text[at] === '"') {
      let end = at + 1
      while (end < text.length && (text[end] !== '"' || text[end + 1] === '"')) end += text[end] === '"' ? 2 : 1
      field = text.slice(at + 1, end).replace(/""/g, '"')
      at = end + 1
    }
    let end = at
    while (end < text.length && text[end] !== separator && text[end] !== '\n' && text[end] !== '\r') end++
    line.push(field + text.slice(at, end))
    field = ''
    at = end + 1
    if (text[end] === separator) {
      if (at >= text.length) line.push('')
      continue
    }
    if (text[end] === '\r' && text[at] === '\n') at++
    yield line
    line = []
  }
  if (line.length) yield line
}

/** A field as if somebody typed it, but for numbers that are names: `007`, or one with more digits than a number keeps. */
function cellOf(field: string): SheetCell | undefined {
  if (field === '') return undefined
  const text = /^'[=+\-@]/.test(field) ? field.slice(1) : /^0\d+$/.test(field) || /^\d{16,}$/.test(field) ? field : undefined
  if (text !== undefined) return { value: cut(text) }
  const { cell, format } = parseInput(field)
  if (cell?.formula && cell.formula.length > SHEET_LIMITS.formulaChars) return { value: cut(field) }
  if (!cell || !format) return cell
  // Money keeps the digits that the file has: $1,900 is not $1,900.00.
  const decimals = format.number === 'currency' ? { decimals: Math.min(10, /\.(\d+)/.exec(field)?.[1]!.length ?? 0) } : {}
  return { ...cell, format: { ...format, ...decimals } }
}
export const cut = (text: string) => (text.length > SHEET_LIMITS.textChars ? [...text].slice(0, SHEET_LIMITS.textChars).join('') : text)

export function readCsv(text: string, title: string): Read {
  const many = (count: number) => count.toLocaleString('en-US')
  const cells: Record<string, SheetCell> = {}
  const plain = text.replace(/^\ufeff/, '')
  let [row, wide, count, full] = [0, 0, 0, false]
  for (const line of linesOf(plain, separatorOf(plain))) {
    row++
    wide = Math.max(wide, line.length)
    if (row > SHEET_LIMITS.rows || full) continue
    for (let at = 0; at < Math.min(line.length, SHEET_LIMITS.columns); at++) {
      const cell = cellOf(line[at]!)
      if (!cell) continue
      if (count === SHEET_LIMITS.cells) {
        full = true
        break
      }
      count++
      cells[addressOf({ row, column: at + 1 })] = cell
    }
  }
  const notes = [
    row > SHEET_LIMITS.rows && `The file has ${many(row)} rows. The sheet has the first ${many(SHEET_LIMITS.rows)}.`,
    wide > SHEET_LIMITS.columns && `The file has ${many(wide)} columns. The sheet has the first ${many(SHEET_LIMITS.columns)}.`,
    full && `The file has more than ${many(SHEET_LIMITS.cells)} filled cells. The sheet has the first ${many(SHEET_LIMITS.cells)}.`,
  ].filter((note) => note !== false)
  return { sheet: { tabs: [{ id: 't1', name: cleanName(title), cells }] }, notes }
}
