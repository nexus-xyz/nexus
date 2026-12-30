import { type CellFormat, columnIndex, columnName, FUNCTIONS, offsetFormula, parseAddress, parseFormula, parseRange, type Sheet, SHEET_LIMITS, type SheetCell, type SheetTab } from '@shared/nexus-kit/sheet'
import type { Node as Formula } from '@shared/nexus-kit/sheet-formula'
import { cut } from './csv'
import { BUILT_IN, lookOf, timeOf } from './numbers'
import { cleanName, type Read } from './read'
import { attribute, child, children, type Node, numberIn, readXml } from './xml'
import { unzip } from './zip'
import { DIGIT } from './xlsxWrite'

// An Excel workbook as a sheet. What a sheet can't hold is named, so that nobody finds out later.

const NO_BOOK = "This file isn't an Excel workbook (.xlsx)."
/** Between the first day of the two calendars that Excel has. */
const LATER = 1462
const many = (count: number) => count.toLocaleString('en-US')
const on = (node: Node | undefined) => !!node && !/^(0|false|none)$/.test(attribute(node, 'val') ?? '1')
const letters = (text: string) => text.replace(/_x([0-9A-Fa-f]{4})_/g, (_, hex: string) => String.fromCharCode(parseInt(hex, 16)))
/** The words of a cell: some have a look of their own on each part. How they are read out (`rPh`) is not one of them. */
const wordsIn = (node: Node): string => letters(node.inside.map((one) => (one.name === 't' ? one.text : one.name === 'r' ? children(one, 't').map(({ text }) => text).join('') : '')).join(''))

type Look = CellFormat & { time?: true }
/** `tint`: how far it goes to white, or to black. */
function tinted(hex: string, tint: number): string {
  const part = (at: number) => ((value) => Math.round(tint < 0 ? value * (1 + tint) : value + (255 - value) * tint))(parseInt(hex.slice(at, at + 2), 16))
  return `#${[0, 2, 4].map((at) => part(at).toString(16).padStart(2, '0')).join('')}`
}
function looksOf(styles: Node | undefined, theme: Node | undefined): Look[] {
  const scheme = child(theme, 'theme', 'themeElements', 'clrScheme')?.inside.map((one) => attribute(one.inside[0], 'lastClr') ?? attribute(one.inside[0], 'val')) ?? []
  // The file has dark before light, and the numbers in the cells mean light before dark.
  const colors = [1, 0, 3, 2, 4, 5, 6, 7, 8, 9, 10, 11].map((at) => scheme[at])
  const colorOf = (node: Node | undefined) => {
    const named = numberIn(node, 'theme')
    const hex = attribute(node, 'rgb')?.slice(-6) ?? (named === undefined ? undefined : colors[named])
    return hex && /^[0-9a-f]{6}$/i.test(hex) ? tinted(hex, numberIn(node, 'tint') ?? 0) : undefined
  }
  const sheet = child(styles, 'styleSheet')
  const codes = new Map(children(child(sheet, 'numFmts'), 'numFmt').map((one) => [numberIn(one, 'numFmtId'), attribute(one, 'formatCode') ?? '']))
  const fonts = children(child(sheet, 'fonts'), 'font').map((font): CellFormat => {
    const color = colorOf(child(font, 'color'))
    // Black is what a cell without a color is, and a dark window shows it in white.
    return { ...(on(child(font, 'b')) && { bold: true }), ...(on(child(font, 'i')) && { italic: true }), ...(on(child(font, 'u')) && { underline: true }), ...(color && !/^#0{6}$/.test(color) && { color }) }
  })
  const fills = children(child(sheet, 'fills'), 'fill').map((fill): CellFormat => {
    const pattern = child(fill, 'patternFill')
    const background = attribute(pattern, 'patternType') === 'solid' ? colorOf(child(pattern, 'fgColor')) : undefined
    return background ? { background } : {}
  })
  return children(child(sheet, 'cellXfs'), 'xf').map((one) => {
    const code = numberIn(one, 'numFmtId') ?? 0
    const placed = child(one, 'alignment')
    const align = attribute(placed, 'horizontal')
    return {
      ...fonts[numberIn(one, 'fontId') ?? 0],
      ...fills[numberIn(one, 'fillId') ?? 0],
      ...lookOf(codes.get(code) ?? BUILT_IN[code] ?? 'General'),
      ...((align === 'left' || align === 'center' || align === 'right') && { align }),
      ...(/^(1|true)$/.test(attribute(placed, 'wrapText') ?? '') && { wrap: true }),
    }
  })
}

/** A formula that a sheet can work out. */
function works(formula: string): boolean {
  if (formula.length > SHEET_LIMITS.formulaChars) return false
  const all = (node: Formula): boolean => {
    if (node.kind === 'value') return !(typeof node.value === 'object' && node.value && node.value.error === '#NAME?')
    if (node.kind === 'call') return node.name in FUNCTIONS && node.args.every(all)
    if (node.kind === 'binary') return all(node.left) && all(node.right)
    return node.kind === 'ref' || all(node.arg)
  }
  const tree = parseFormula(formula)
  return !('error' in tree) && all(tree)
}

export async function readXlsx(bytes: Uint8Array<ArrayBuffer>): Promise<Read> {
  // An old workbook, and one with a password, are in another kind of file.
  if (bytes[0] === 0xd0 && bytes[1] === 0xcf) throw new Error('This Excel file is an old one (.xls), or has a password. Save it as .xlsx without a password first.')
  const files = unzip(bytes)
  const read = async (name: string) => ((text) => (text === undefined ? undefined : readXml(text)))(await files?.get(name.toLowerCase())?.())
  const start = child(await read('_rels/.rels'), 'Relationships')
  const main = children(start, 'Relationship').find((one) => attribute(one, 'Type')?.endsWith('/officeDocument'))
  const path = (attribute(main, 'Target') ?? 'xl/workbook.xml').replace(/^\//, '')
  const book = child(await read(path), 'workbook')
  if (!book) throw new Error(NO_BOOK)
  const [folder, file] = [path.slice(0, path.lastIndexOf('/') + 1), path.slice(path.lastIndexOf('/') + 1)]
  const parts = children(child(await read(`${folder}_rels/${file}.rels`), 'Relationships'), 'Relationship').map((one) => {
    const target = attribute(one, 'Target') ?? ''
    return { id: attribute(one, 'Id'), kind: attribute(one, 'Type')?.split('/').at(-1), path: target.startsWith('/') ? target.slice(1) : `${folder}${target}`.replace(/[^/]+\/\.\.\//g, '') }
  })
  const part = async (kind: string) => ((one) => one && read(one.path))(parts.find((one) => one.kind === kind))
  const [shared, styles, theme] = await Promise.all([part('sharedStrings'), part('styles'), part('theme')])
  const texts = children(child(shared, 'sst'), 'si').map(wordsIn)
  const looks = looksOf(styles, theme)
  const later = /^(1|true)$/.test(attribute(child(book, 'workbookPr'), 'date1904') ?? '') ? LATER : 0

  const notes = new Set<string>()
  const tabs: SheetTab[] = []
  let left: number = SHEET_LIMITS.cells
  const all = children(child(book, 'sheets'), 'sheet')
  for (const one of all) {
    if (tabs.length === SHEET_LIMITS.tabs) {
      notes.add(`The file has ${all.length} tabs. The sheet has the first ${SHEET_LIMITS.tabs}.`)
      break
    }
    const where = parts.find(({ id }) => id === (attribute(one, 'r:id') ?? attribute(one, 'id')))
    const name = cleanName(attribute(one, 'name') ?? '', tabs.map((tab) => tab.name))
    const sheet = where?.kind === 'worksheet' ? child(await read(where.path), 'worksheet') : undefined
    if (!sheet) {
      notes.add(`${name} is not a table, so it isn't in the sheet.`)
      continue
    }
    const { cells, lost } = cellsOf(sheet, { texts, looks, later, left })
    left -= Object.keys(cells).length
    tabs.push({ id: `t${tabs.length + 1}`, name, cells, ...aroundOf(sheet, name, notes) })
    lost.forEach((note) => notes.add(note(name)))
  }
  if (!tabs.length) throw new Error('This workbook has no tables in it.')
  const sheet: Sheet = { tabs }
  return { sheet, notes: [...notes] }
}

interface Book {
  texts: readonly string[]
  looks: readonly Look[]
  later: number
  /** How many cells the sheet still has room for. */
  left: number
}
function cellsOf(sheet: Node, { texts, looks, later, left }: Book): { cells: Record<string, SheetCell>; lost: ((name: string) => string)[] } {
  const cells: Record<string, SheetCell> = {}
  /** Cells with a color and nothing in them. They come last: what cells hold matters more. */
  const colored: Record<string, SheetCell> = {}
  const first = new Map<string, { formula: string; row: number; column: number }>()
  let [row, count, outside, kept, times, over] = [0, 0, false, 0, false, false]
  for (const line of children(child(sheet, 'sheetData'), 'row')) {
    row = numberIn(line, 'r') ?? row + 1
    let column = 0
    for (const node of line.inside) {
      if (node.name !== 'c') continue
      const at = /^([A-Z]+)/.exec(attribute(node, 'r') ?? '')?.[1]
      column = at ? columnIndex(at) : column + 1
      const { time, ...format } = looks[numberIn(node, 's') ?? 0] ?? {}
      const made = child(node, 'f')
      let value = valueOf(node, texts)
      if (typeof value === 'number' && later && (format.number === 'date' || time)) value += later
      let formula: string | undefined
      if (made) {
        const [kind, group] = [attribute(made, 't'), attribute(made, 'si') ?? '']
        const plain = made.text.trim() && `=${letters(made.text).replace(/_xlfn\.|_xlws\./g, '').trim()}`
        const from = first.get(group)
        if (kind === 'shared' && plain) first.set(group, { formula: plain, row, column })
        const whole = kind === 'shared' && !plain ? from && offsetFormula(from.formula, row - from.row, column - from.column) : kind === 'array' || kind === 'dataTable' ? undefined : plain
        if (whole && works(whole)) formula = whole
        else {
          kept++
          // Some programs save a formula without what it came to.
          if (value === undefined && plain) value = plain
        }
      }
      if (value === undefined && formula === undefined && !format.background) continue
      if (row > SHEET_LIMITS.rows || column > SHEET_LIMITS.columns) {
        outside ||= value !== undefined || formula !== undefined
        continue
      }
      if (time && typeof value === 'number' && formula === undefined) [value, times] = [timeOf(value), true]
      const cell: SheetCell = { ...(formula ? { formula } : value !== undefined && { value: typeof value === 'string' ? cut(value) : value }), ...(Object.keys(format).length && { format }) }
      const address = `${columnName(column)}${row}`
      if (value === undefined && formula === undefined) colored[address] = cell
      else if (count < left) {
        cells[address] = cell
        count++
      } else over = true
    }
  }
  for (const [address, cell] of Object.entries(colored)) if (count++ < left) cells[address] = cell
  const lost = [
    kept > 0 && ((name: string) => `${name}: ${kept === 1 ? '1 formula' : `${many(kept)} formulas`} can't be worked out here. ${kept === 1 ? 'Its last value stays' : 'Their last values stay'}, or the formula as text.`),
    times && ((name: string) => `${name}: times of the day are text.`),
    outside && ((name: string) => `${name} has the first ${many(SHEET_LIMITS.rows)} rows and ${many(SHEET_LIMITS.columns)} columns.`),
    over && (() => `The file has more than ${many(SHEET_LIMITS.cells)} filled cells. The sheet has the first ${many(SHEET_LIMITS.cells)}.`),
  ].filter((note) => note !== false)
  return { cells, lost }
}
function valueOf(node: Node, texts: readonly string[]): SheetCell['value'] {
  const kind = attribute(node, 't')
  if (kind === 'inlineStr') return ((is) => is && wordsIn(is))(child(node, 'is'))
  const held = child(node, 'v')?.text
  if (held === undefined || (held === '' && kind !== 'str')) return undefined
  if (kind === 's') return texts[Number(held)]
  if (kind === 'str' || kind === 'e') return letters(held)
  if (kind === 'b') return held.trim() === '1'
  // A day by its name, and not by its number.
  if (kind === 'd') return ((ms) => (Number.isNaN(ms) ? held : ms / 86_400_000 + 25_569))(Date.parse(/T/.test(held) && !/Z$/.test(held) ? `${held}Z` : held))
  return Number.isFinite(Number(held)) ? Number(held) : undefined
}

/** What is around the cells: widths, what stays in view, and the lists to choose from. */
function aroundOf(sheet: Node, name: string, notes: Set<string>): Pick<SheetTab, 'columns' | 'frozen' | 'dropdowns'> {
  const columns: Record<string, number> = {}
  for (const one of children(child(sheet, 'cols'), 'col')) {
    const [from, to, width] = [numberIn(one, 'min') ?? 0, numberIn(one, 'max') ?? 0, numberIn(one, 'width')]
    if (width === undefined || /^(1|true)$/.test(attribute(one, 'hidden') ?? '')) continue
    // One that goes on to the end of the sheet is no width that somebody set.
    if (to > SHEET_LIMITS.columns) continue
    for (let column = Math.max(1, from); column <= to; column++) columns[columnName(column)] = Math.round(Math.min(SHEET_LIMITS.maxWidth, Math.max(SHEET_LIMITS.minWidth, width * DIGIT)))
  }
  const pane = child(sheet, 'sheetViews', 'sheetView', 'pane')
  const holds = attribute(pane, 'state')?.startsWith('frozen')
  const [rows, across] = [Math.min(SHEET_LIMITS.frozenRows, (holds && numberIn(pane, 'ySplit')) || 0), Math.min(SHEET_LIMITS.frozenColumns, (holds && numberIn(pane, 'xSplit')) || 0)]
  const dropdowns: NonNullable<SheetTab['dropdowns']> = []
  for (const one of children(child(sheet, 'dataValidations'), 'dataValidation')) {
    if (attribute(one, 'type') !== 'list') continue
    const list = /^"((?:[^"]|"")*)"$/.exec(child(one, 'formula1')?.text.trim() ?? '')?.[1]
    const options = list?.replace(/""/g, '"').split(',').map((option) => [...option.trim()].slice(0, SHEET_LIMITS.optionChars).join('')).filter(Boolean).slice(0, SHEET_LIMITS.options)
    if (!options?.length) {
      notes.add(`${name}: a dropdown takes its options from other cells, so it isn't in the sheet.`)
      continue
    }
    for (const range of (attribute(one, 'sqref') ?? '').split(/\s+/)) {
      const area = parseRange(inside(range))
      if (area && dropdowns.length < SHEET_LIMITS.dropdowns) dropdowns.push({ range: inside(range), options })
    }
  }
  if (child(sheet, 'mergeCells')) notes.add(`${name}: merged cells are separate cells.`)
  if (child(sheet, 'drawing')) notes.add(`${name}: charts and pictures aren't in the sheet.`)
  return { ...(Object.keys(columns).length && { columns }), ...((rows || across) && { frozen: { ...(rows && { rows }), ...(across && { columns: across }) } }), ...(dropdowns.length && { dropdowns }) }
}
/** A list on a whole column ends where a sheet does. */
const inside = (range: string) => range.replace(/\$/g, '').replace(/:([A-Z]+)(\d+)$/, (was, column: string, row: string) => (parseAddress(`${column}${row}`) ? was : `:${columnName(Math.min(columnIndex(column), SHEET_LIMITS.columns))}${Math.min(Number(row), SHEET_LIMITS.rows)}`))
